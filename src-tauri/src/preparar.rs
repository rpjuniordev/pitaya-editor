//! "Preparar música": roda o analise/pitaya_proto.py (Demucs + BPM + partes) como
//! processo separado e repassa o progresso à interface pelos eventos
//! "preparo-progresso" e "preparo-fim". Só faz sentido no PC (no Android o botão some).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::sistema;

/// Processo em andamento (no máximo um por vez).
#[derive(Default)]
pub struct Preparo {
    filho: Arc<Mutex<Option<Child>>>,
    cancelado: Arc<AtomicBool>,
}

#[derive(Serialize, Clone)]
pub struct Progresso {
    /// 0 a 100
    pub pct: f32,
    pub etapa: String,
    /// linha nova do log (para o painel de detalhes), se houver
    pub linha: Option<String>,
}

#[derive(Serialize, Clone)]
pub struct Fim {
    pub ok: bool,
    pub cancelado: bool,
    pub pasta: Option<String>,
    pub erro: Option<String>,
}

#[derive(Serialize)]
pub struct Verificacao {
    /// pasta de destino na biblioteca (<base>\<slug>)
    pub pasta: String,
    pub titulo: String,
    pub tem_template: bool,
    pub tem_stems: bool,
}

#[derive(Serialize)]
pub struct Config {
    pub python: String,
    pub script: String,
}

#[derive(Deserialize)]
pub struct Opcoes {
    pub python: String,
    pub script: String,
    pub musica: String,
    pub base: String,
    pub bpm: Option<f64>,
    pub partes: Option<u32>,
    pub reusar_stems: bool,
}

// ---------------------------------------------------------------- caminhos

/// Mesma regra do slug() do pitaya_proto.py: tira acentos, troca o resto por "-".
/// (Por garantia o app passa a pasta pronta com --pasta, então o Python não recalcula.)
pub fn slug(texto: &str) -> String {
    let mut s = String::new();
    for c in texto.to_lowercase().chars() {
        let c = match c {
            'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            x if x.is_ascii() => x,
            _ => continue, // o Python descarta o que não vira ASCII
        };
        s.push(if c.is_ascii_alphanumeric() { c } else { '-' });
    }
    let mut out = String::new();
    for c in s.chars() {
        if c == '-' && (out.is_empty() || out.ends_with('-')) {
            continue;
        }
        out.push(c);
    }
    let out = out.trim_end_matches('-').to_string();
    if out.is_empty() { "musica".into() } else { out }
}

pub fn verificar(musica: &str, base: &str) -> Result<Verificacao, String> {
    let m = Path::new(musica);
    if !m.is_file() {
        return Err(format!("Arquivo não encontrado: {musica}"));
    }
    let titulo = m.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let pasta = Path::new(base).join(slug(&titulo));
    Ok(Verificacao {
        pasta: pasta.to_string_lossy().into_owned(),
        titulo,
        tem_template: pasta.join("template.json").exists(),
        tem_stems: pasta.join("stems").join("drums.flac").exists(),
    })
}

fn primeiro_existente(cands: &[PathBuf]) -> String {
    cands.iter().find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Procura o Python do pitaya-env e o pitaya_proto.py nos lugares mais prováveis.
/// `programa`: pasta de instalação, que traz o pitaya_proto.py da mesma versão do app.
/// `salvos`: caminhos usados da última vez; valem se ainda existirem (a pasta de um AppImage
/// muda a cada abertura).
pub fn detectar(base: &str, programa: Option<&Path>, salvos: Config) -> Config {
    let raiz = Path::new(base).parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from(r"C:\Pitaya"));
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    let mut py = vec![
        PathBuf::from(salvos.python),
        raiz.join("pitaya-env").join("Scripts").join("python.exe"),
        raiz.join("pitaya-env").join("python.exe"),
        raiz.join("pitaya-env").join("bin").join("python"),
    ];
    if let Some(h) = &home {
        for d in ["miniconda3", "anaconda3", "miniforge3", ".conda"] {
            py.push(h.join(d).join("envs").join("pitaya-env").join("python.exe"));
        }
        py.push(h.join("pitaya-env").join("Scripts").join("python.exe"));
        // Linux
        for d in [
            "pitaya-env",
            ".local/share/pitaya-env",
            ".local/share/pitaya/pitaya-env",
            ".local/share/pitaya-editor/pitaya-env",
            "Projetos/pitaya-env",
        ] {
            py.push(h.join(d).join("bin").join("python"));
        }
    }
    // venv criado num terminal de administrador, que abre em System32
    if let Some(w) = std::env::var_os("SystemRoot") {
        py.push(PathBuf::from(w).join("System32").join("pitaya-env").join("Scripts").join("python.exe"));
    }
    let mut sc = vec![PathBuf::from(salvos.script)];
    sc.extend(programa.map(|p| p.join("pitaya_proto.py")));
    sc.extend([
        raiz.join("pitaya-app").join("analise").join("pitaya_proto.py"),
        raiz.join("pitaya_proto.py"),
    ]);
    // durante o "npm run tauri dev" a pasta atual é src-tauri
    if let Ok(cwd) = std::env::current_dir() {
        sc.push(cwd.join("..").join("analise").join("pitaya_proto.py"));
        sc.push(cwd.join("analise").join("pitaya_proto.py"));
    }
    Config { python: primeiro_existente(&py), script: primeiro_existente(&sc) }
}

// ---------------------------------------------------------------- execução

/// Lê "NN%|" de uma linha de barra do tqdm (Demucs).
fn pct_tqdm(linha: &str) -> Option<f32> {
    let i = linha.find("%|")?;
    let ini = linha[..i].rfind(|c: char| !c.is_ascii_digit() && c != '.').map(|k| k + 1).unwrap_or(0);
    linha[ini..i].trim().parse().ok()
}

/// Se o modelo do Demucs já foi baixado ao lado do pitaya-env (pasta `torch`, como na
/// instalação do Linux), usa essa cópia e não vai à internet: o Demucs tentaria primeiro o
/// Hugging Face a cada preparo, o que demora e falha sem rede. Sem essa pasta, nada muda.
fn modelo_local(cmd: &mut Command, python: &Path) {
    cmd.env("HF_HUB_DISABLE_TELEMETRY", "1");
    let Some(env) = python.ancestors().find(|p| p.file_name().is_some_and(|n| n == "pitaya-env")) else { return };
    let Some(torch) = env.parent().map(|p| p.join("torch")).filter(|p| p.is_dir()) else { return };
    cmd.env("TORCH_HOME", &torch);
    if torch.join("hub/checkpoints/955717e8-8726e21a.th").is_file() {
        cmd.env("HF_HUB_OFFLINE", "1");
    }
}

/// Aviso do site do modelo pedindo cadastro. Não é erro e só confunde quem lê.
fn aviso_sem_importancia(linha: &str) -> bool {
    linha.contains("unauthenticated requests to the HF Hub")
}

struct Andamento {
    ini: f32,
    fim: f32,
    etapa: String,
    ultimo_pct: f32,
}

impl Preparo {
    pub fn rodando(&self) -> bool {
        self.filho.lock().map(|g| g.is_some()).unwrap_or(false)
    }

    pub fn cancelar(&self) {
        self.cancelado.store(true, Ordering::SeqCst);
        if let Ok(mut g) = self.filho.lock() {
            if let Some(c) = g.as_mut() {
                sistema::matar_tudo(c);
            }
        }
    }

    pub fn iniciar(&self, app: AppHandle, op: Opcoes) -> Result<(), String> {
        if self.rodando() {
            return Err("Já existe uma música sendo preparada.".into());
        }
        if !Path::new(&op.python).is_file() {
            return Err(format!("Python não encontrado: {}. Ajuste em \"Configurações\".", op.python));
        }
        if !Path::new(&op.script).is_file() {
            return Err(format!("pitaya_proto.py não encontrado: {}. Ajuste em \"Configurações\".", op.script));
        }
        let v = verificar(&op.musica, &op.base)?;
        let pasta = PathBuf::from(&v.pasta);
        // cópia de segurança: refazer a análise apaga os nomes/fronteiras editados no app
        if v.tem_template {
            let _ = std::fs::copy(pasta.join("template.json"), pasta.join("template.json.antes-de-preparar.bak"));
        }

        let mut cmd = sistema::comando(&op.python);
        cmd.arg("-u").arg(&op.script).arg(&op.musica)
            .arg("--saida").arg(&op.base)
            .arg("--pasta").arg(&pasta);
        if let Some(b) = op.bpm.filter(|b| *b > 0.0) {
            cmd.arg("--bpm").arg(b.to_string());
        }
        if let Some(n) = op.partes.filter(|n| *n > 0) {
            cmd.arg("--partes").arg(n.to_string());
        }
        if op.reusar_stems {
            cmd.arg("--reusar-stems");
        }
        if let Some(d) = Path::new(&op.script).parent() {
            cmd.current_dir(d);
        }
        modelo_local(&mut cmd, Path::new(&op.python));
        cmd.env("PYTHONUNBUFFERED", "1")
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut filho = sistema::em_grupo(&mut cmd).spawn().map_err(|e| format!("Não consegui iniciar o Python: {e}"))?;
        let saida = filho.stdout.take();
        let erros = filho.stderr.take();
        self.cancelado.store(false, Ordering::SeqCst);
        *self.filho.lock().map_err(|_| "estado travado")? = Some(filho);

        let and = Arc::new(Mutex::new(Andamento { ini: 0.0, fim: 3.0, etapa: "Iniciando o Python...".into(), ultimo_pct: -1.0 }));
        let cauda: Arc<Mutex<VecDeque<String>>> = Arc::default();
        let pasta_final: Arc<Mutex<Option<String>>> = Arc::default();
        let _ = app.emit("preparo-progresso", Progresso { pct: 0.0, etapa: "Iniciando o Python...".into(), linha: None });

        // stdout: mensagens [Pitaya] e marcadores de etapa
        let t_out = {
            let (app, and, pasta_final) = (app.clone(), and.clone(), pasta_final.clone());
            std::thread::spawn(move || {
                let Some(s) = saida else { return };
                for linha in BufReader::new(s).lines().map_while(Result::ok) {
                    let mut g = and.lock().unwrap();
                    if let Some(r) = linha.strip_prefix("[Pitaya:etapa] ") {
                        // "[Pitaya:etapa] <ini> <fim> <texto>"
                        let mut p = r.splitn(3, ' ');
                        let ini = p.next().and_then(|x| x.parse().ok()).unwrap_or(g.ini);
                        let fim = p.next().and_then(|x| x.parse().ok()).unwrap_or(ini);
                        g.ini = ini;
                        g.fim = fim;
                        g.etapa = p.next().unwrap_or("").to_string();
                        g.ultimo_pct = ini;
                        let _ = app.emit("preparo-progresso", Progresso { pct: ini, etapa: g.etapa.clone(), linha: None });
                    } else if let Some(r) = linha.strip_prefix("[Pitaya:pasta] ") {
                        *pasta_final.lock().unwrap() = Some(r.trim().to_string());
                    } else if !linha.trim().is_empty() {
                        let _ = app.emit("preparo-progresso", Progresso { pct: g.ultimo_pct.max(0.0), etapa: g.etapa.clone(), linha: Some(linha) });
                    }
                }
            })
        };

        // stderr: barra do tqdm (separação) + avisos/erros do Python
        let t_err = {
            let (app, and, cauda) = (app.clone(), and.clone(), cauda.clone());
            std::thread::spawn(move || {
                let Some(mut s) = erros else { return };
                let mut buf = [0u8; 4096];
                let mut atual: Vec<u8> = Vec::new();
                let tratar = |bytes: &[u8]| {
                    let linha = String::from_utf8_lossy(bytes).trim().to_string();
                    if linha.is_empty() || aviso_sem_importancia(&linha) {
                        return;
                    }
                    let mut g = and.lock().unwrap();
                    if let Some(p) = pct_tqdm(&linha) {
                        let pct = g.ini + (g.fim - g.ini) * (p / 100.0).clamp(0.0, 1.0);
                        if pct - g.ultimo_pct >= 0.5 {
                            g.ultimo_pct = pct;
                            let _ = app.emit("preparo-progresso", Progresso { pct, etapa: g.etapa.clone(), linha: None });
                        }
                    } else {
                        let mut c = cauda.lock().unwrap();
                        c.push_back(linha.clone());
                        if c.len() > 25 {
                            c.pop_front();
                        }
                        let _ = app.emit("preparo-progresso", Progresso { pct: g.ultimo_pct.max(0.0), etapa: g.etapa.clone(), linha: Some(linha) });
                    }
                };
                loop {
                    match s.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            for &b in &buf[..n] {
                                if b == b'\r' || b == b'\n' {
                                    tratar(&atual);
                                    atual.clear();
                                } else {
                                    atual.push(b);
                                }
                            }
                        }
                    }
                }
                tratar(&atual);
            })
        };

        // espera o fim sem segurar a trava (para o Cancelar conseguir matar o processo)
        let (filho_ref, cancelado) = (self.filho.clone(), self.cancelado.clone());
        std::thread::spawn(move || {
            let status = loop {
                {
                    let mut g = filho_ref.lock().unwrap();
                    match g.as_mut().map(|c| c.try_wait()) {
                        Some(Ok(Some(st))) => break Some(st),
                        Some(Ok(None)) => {}
                        _ => break None,
                    }
                }
                std::thread::sleep(Duration::from_millis(200));
            };
            let _ = t_out.join();
            let _ = t_err.join();
            *filho_ref.lock().unwrap() = None;
            let foi_cancelado = cancelado.load(Ordering::SeqCst);
            let ok = !foi_cancelado && status.map(|s| s.success()).unwrap_or(false);
            let erro = if ok || foi_cancelado {
                None
            } else {
                let c = cauda.lock().unwrap();
                let fim: Vec<_> = c.iter().rev().take(6).rev().cloned().collect();
                Some(if fim.is_empty() { "O Python terminou com erro.".to_string() } else { fim.join("\n") })
            };
            let pasta = pasta_final.lock().unwrap().clone().or(Some(pasta.to_string_lossy().into_owned()));
            let _ = app.emit("preparo-fim", Fim { ok, cancelado: foi_cancelado, pasta: if ok { pasta } else { None }, erro });
        });
        Ok(())
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn slug_igual_ao_python() {
        assert_eq!(slug("Pré-Refrão do Samuel (ao vivo)"), "pre-refrao-do-samuel-ao-vivo");
        assert_eq!(slug("  --Ação!! "), "acao");
        assert_eq!(slug("日本"), "musica");
        assert_eq!(slug("a€b"), "ab");
    }

    #[test]
    fn caminho_salvo_so_vale_se_ainda_existir() {
        let dir = std::env::temp_dir().join(format!("pitaya-detectar-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (do_app, salvo) = (dir.join("pitaya_proto.py"), dir.join("meu.py"));
        std::fs::write(&do_app, "").unwrap();
        std::fs::write(&salvo, "").unwrap();
        let texto = |p: &Path| p.to_string_lossy().into_owned();
        let script = |s: String| detectar("/x/biblioteca", Some(&dir), Config { python: String::new(), script: s }).script;
        assert_eq!(script(texto(&salvo)), texto(&salvo));
        assert_eq!(script(texto(&dir.join("sumiu.py"))), texto(&do_app));
        assert_eq!(script(String::new()), texto(&do_app));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn esconde_so_o_aviso_de_cadastro() {
        assert!(aviso_sem_importancia("Warning: You are sending unauthenticated requests to the HF Hub. Please set a HF_TOKEN"));
        assert!(!aviso_sem_importancia("OSError: We couldn't connect to 'https://huggingface.co'"));
    }

    #[test]
    fn le_barra_do_tqdm() {
        assert_eq!(pct_tqdm(" 45%|████▌     | 117.0/263.25 [00:59<01:14]"), Some(45.0));
        assert_eq!(pct_tqdm("100%|██████████| 263.25/263.25"), Some(100.0));
        assert_eq!(pct_tqdm("[Pitaya] Lendo musica.mp3..."), None);
    }
}
