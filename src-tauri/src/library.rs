//! Biblioteca: lê/grava os templates (pasta com template.json + stems/) e monta
//! a música, os avisos de voz e a lista de partes.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};

use crate::decode::decodificar;
use crate::mixer::{Cue, Song, Track, SRC_RATE};

fn um() -> f64 {
    1.0
}
fn quatro() -> u32 {
    4
}

#[derive(Deserialize, Serialize, Clone)]
pub struct Parte {
    pub nome: String,
    pub inicio_s: f64,
    pub fim_s: f64,
    #[serde(default = "um")]
    pub confianca: f64,
    #[serde(default)]
    pub inicio_compasso: usize,
}

#[derive(Deserialize)]
struct FaixaArq {
    id: String,
    nome: String,
    arquivo: String,
    /// acrescentada depois do preparo (ver `extras.rs`)
    #[serde(default)]
    extra: bool,
}

#[derive(Deserialize)]
struct GuiaArq {
    #[serde(default = "quatro")]
    antecedencia_batidas: u32,
}

impl Default for GuiaArq {
    fn default() -> Self {
        GuiaArq { antecedencia_batidas: 4 }
    }
}

#[derive(Deserialize)]
struct TemplateArq {
    #[serde(default)]
    titulo: String,
    #[serde(default)]
    duracao_s: f64,
    #[serde(default)]
    fim_audio_s: f64,
    #[serde(default)]
    bpm: f64,
    #[serde(default)]
    primeiro_tempo_idx: usize,
    #[serde(default)]
    primeiro_tempo_confianca: f64,
    /// Tempo 1 achado pela análise; só existe depois de um ajuste manual.
    #[serde(default)]
    primeiro_tempo_detectado: Option<usize>,
    #[serde(default)]
    batidas_s: Vec<f64>,
    #[serde(default)]
    compassos_s: Vec<f64>,
    #[serde(default)]
    partes: Vec<Parte>,
    #[serde(default)]
    faixas: Vec<FaixaArq>,
    #[serde(default)]
    guia: GuiaArq,
}

#[derive(Serialize)]
pub struct FaixaInfo {
    pub id: String,
    pub nome: String,
    pub extra: bool,
}

#[derive(Serialize)]
pub struct InfoMusica {
    pub pasta: String,
    pub titulo: String,
    pub duracao_s: f64,
    pub fim_audio_s: f64,
    pub bpm: f64,
    pub primeiro_tempo_idx: usize,
    pub antecedencia_batidas: u32,
    pub compassos_s: Vec<f64>,
    pub faixas: Vec<FaixaInfo>,
    pub partes: Vec<Parte>,
    pub avisos: Vec<String>,
    /// Envelope da música inteira (0 a 1) para desenhar a forma de onda.
    pub picos: Vec<f32>,
}

#[derive(Serialize)]
pub struct ItemBiblioteca {
    pub pasta: String,
    pub titulo: String,
    pub bpm: f64,
    pub duracao_s: f64,
}

pub struct Carregada {
    pub song: Song,
    pub info: InfoMusica,
    pub cues: Vec<Cue>,
    /// Falas "1, 2, 3, 4" da contagem; vazio se faltar alguma.
    pub contagem: Vec<Arc<Vec<f32>>>,
}

fn ler_template(pasta: &Path) -> Result<TemplateArq, String> {
    let caminho = pasta.join("template.json");
    let texto = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("Não consegui ler {}: {e}", caminho.display()))?;
    serde_json::from_str(&texto)
        .map_err(|e| format!("template.json inválido em {}: {e}", pasta.display()))
}

fn compassos(t: &TemplateArq) -> Vec<f64> {
    if !t.compassos_s.is_empty() {
        return t.compassos_s.clone();
    }
    t.batidas_s
        .iter()
        .skip(t.primeiro_tempo_idx % 4)
        .step_by(4)
        .copied()
        .collect()
}

/// Confere se `pasta` pode ser excluída: tem de ser uma música (ter template.json) e estar
/// diretamente dentro da biblioteca. Nunca aceita a própria biblioteca nem algo fora dela.
pub fn pasta_para_excluir(base: &Path, pasta: &Path) -> Result<PathBuf, String> {
    let real = |p: &Path| {
        p.canonicalize().map_err(|_| format!("Pasta não encontrada: {}", p.display()))
    };
    if real(pasta)?.parent() != Some(real(base)?.as_path()) {
        return Err("Essa pasta não está dentro da biblioteca.".into());
    }
    if !pasta.join("template.json").is_file() {
        return Err("Essa pasta não é uma música do Pitaya (falta o template.json).".into());
    }
    // devolve o caminho comum: a Lixeira do Windows não aceita o prefixo \\?\ do canonicalize
    Ok(pasta.to_path_buf())
}

/// Tira a música da lista sem apagar nada: sem template.json a pasta deixa de ser listada.
/// Para voltar, basta renomear o template.json.removido para template.json.
pub fn tirar_da_lista(pasta: &Path) -> Result<(), String> {
    std::fs::rename(pasta.join("template.json"), pasta.join("template.json.removido"))
        .map_err(|e| format!("Não consegui tirar a música da lista: {e}"))
}

// ------------------------------------------------------------------ vozes
/// "Pré-refrão 2" -> "pre-refrao": nome do arquivo de voz que cobre esta parte.
pub fn chave_clip(nome: &str) -> String {
    let mut s = String::new();
    for c in nome.trim().to_lowercase().chars() {
        let c = match c {
            'á' | 'à' | 'â' | 'ã' => 'a',
            'é' | 'ê' => 'e',
            'í' => 'i',
            'ó' | 'ô' | 'õ' => 'o',
            'ú' | 'ü' => 'u',
            'ç' => 'c',
            x => x,
        };
        s.push(c);
    }
    let s = s.trim_end_matches(|c: char| c.is_ascii_digit() || c.is_whitespace());
    s.split_whitespace().collect::<Vec<_>>().join("-")
}

/// Pasta das vozes: <biblioteca>/../vozes (ex.: C:\Pitaya\vozes).
pub fn pasta_vozes(pasta_musica: &Path) -> Option<PathBuf> {
    Some(pasta_musica.parent()?.parent()?.join("vozes"))
}

fn reamostrar_estereo(dados: &[f32], de: u32) -> Vec<f32> {
    if de as f64 == SRC_RATE {
        return dados.to_vec();
    }
    let quadros = dados.len() / 2;
    let razao = de as f64 / SRC_RATE;
    let saida_quadros = (quadros as f64 / razao) as usize;
    let mut out = Vec::with_capacity(saida_quadros * 2);
    for k in 0..saida_quadros {
        let src = k as f64 * razao;
        let i = src as usize;
        let fr = (src - i as f64) as f32;
        let i1 = (i + 1).min(quadros - 1);
        for c in 0..2 {
            out.push(dados[2 * i + c] * (1.0 - fr) + dados[2 * i1 + c] * fr);
        }
    }
    out
}

/// Deixa todas as vozes no mesmo volume percebido: nível médio da fala em -16 dB,
/// sem o pico passar de 0,9. Só pelo pico, falas curtas como "um" saltavam das outras.
fn nivelar_voz(dados: &mut [f32]) {
    const NIVEL: f32 = 0.158;
    let pico = dados.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if pico <= 1e-4 {
        return;
    }
    // o silêncio entre as sílabas e no fim não conta
    let (soma, n) = dados
        .iter()
        .filter(|v| v.abs() > 0.011 * pico)
        .fold((0.0f64, 0u32), |(s, n), v| (s + (*v as f64).powi(2), n + 1));
    let medio = (soma / n.max(1) as f64).sqrt() as f32;
    let g = (0.9 / pico).min(NIVEL / medio);
    dados.iter_mut().for_each(|v| *v *= g);
}

pub fn carregar_vozes(dir: &Path) -> Result<HashMap<String, Arc<Vec<f32>>>, String> {
    if !dir.is_dir() {
        return Err(format!(
            "Pasta de vozes não encontrada: {}. Rode o gerar_vozes.ps1 para criá-la.",
            dir.display()
        ));
    }
    let entradas = std::fs::read_dir(dir)
        .map_err(|e| format!("Não consegui abrir a pasta de vozes {}: {e}", dir.display()))?;
    let mut mapa = HashMap::new();
    for e in entradas.flatten() {
        let p = e.path();
        let ext = p.extension().and_then(|x| x.to_str()).unwrap_or("").to_lowercase();
        if !["wav", "flac", "mp3", "ogg"].contains(&ext.as_str()) {
            continue;
        }
        let chave = match p.file_stem().and_then(|x| x.to_str()) {
            Some(n) => chave_clip(n),
            None => continue,
        };
        let (dados, taxa) = decodificar(&p)?;
        let mut dados = reamostrar_estereo(&dados, taxa);
        nivelar_voz(&mut dados);
        mapa.insert(chave, Arc::new(dados));
    }
    Ok(mapa)
}

/// Pasta "vozes" que acompanha o programa instalado (definida ao abrir o app).
static VOZES_DO_PROGRAMA: OnceLock<PathBuf> = OnceLock::new();
pub fn definir_vozes_do_programa(dir: PathBuf) {
    let _ = VOZES_DO_PROGRAMA.set(dir);
}

/// Onde procurar vozes, da menos para a mais importante: dentro da música (veio no .pitaya),
/// junto do programa e ao lado da biblioteca (para quem quiser trocar as vozes).
pub fn dirs_vozes(pasta: &Path) -> Vec<PathBuf> {
    let mut v = vec![pasta.join("vozes")];
    v.extend(VOZES_DO_PROGRAMA.get().cloned());
    v.extend(pasta_vozes(pasta));
    v
}

/// Junta as vozes das pastas; a última vence. O aviso só aparece quando não há nenhuma.
fn juntar_vozes(dirs: &[PathBuf]) -> (HashMap<String, Arc<Vec<f32>>>, Option<String>) {
    let mut mapa = HashMap::new();
    let mut erro = None;
    for d in dirs {
        match carregar_vozes(d) {
            Ok(v) => mapa.extend(v),
            Err(e) => erro = Some(e),
        }
    }
    let aviso = if mapa.is_empty() { erro } else { None };
    (mapa, aviso)
}

/// um.wav, dois.wav, tres.wav e quatro.wav (só números no nome não serviriam: ver `chave_clip`).
fn falas_contagem(clips: &HashMap<String, Arc<Vec<f32>>>) -> Vec<Arc<Vec<f32>>> {
    ["um", "dois", "tres", "quatro"]
        .iter()
        .map(|n| clips.get(*n).cloned())
        .collect::<Option<_>>()
        .unwrap_or_default()
}

/// Um aviso de voz por parte, começando `antecedencia` batidas antes da entrada da parte.
pub fn montar_cues(
    partes: &[Parte],
    batidas: &[f64],
    antecedencia: u32,
    clips: &HashMap<String, Arc<Vec<f32>>>,
) -> Vec<Cue> {
    let mut cues = Vec::new();
    for p in partes {
        let clip = match clips.get(&chave_clip(&p.nome)) {
            Some(c) => c,
            None => continue,
        };
        let idx = batidas.partition_point(|&b| b < p.inicio_s - 0.02);
        if idx < batidas.len() {
            cues.push(Cue {
                // sem batidas suficientes antes (Intro em 0:00): o motor fala antes da contagem
                time_s: idx.checked_sub(antecedencia as usize).map_or(-1.0, |i| batidas[i]),
                parte_s: p.inicio_s,
                clip: Arc::clone(clip),
            });
        }
    }
    cues
}

/// Resume a mixagem em `n` picos (0 a 1), para a forma de onda da linha do tempo.
pub fn calcular_picos(song: &Song, n: usize) -> Vec<f32> {
    if song.frames == 0 || n == 0 {
        return Vec::new();
    }
    let mut picos = vec![0.0f32; n];
    for i in 0..song.frames {
        let mut v = 0.0f32;
        for t in &song.tracks {
            let j = 2 * i;
            if j + 1 < t.data.len() {
                v += (t.data[j] + t.data[j + 1]) * 0.5;
            }
        }
        let b = ((i as u64 * n as u64) / song.frames as u64) as usize;
        let a = v.abs();
        if a > picos[b.min(n - 1)] {
            picos[b.min(n - 1)] = a;
        }
    }
    let max = picos.iter().cloned().fold(0.0f32, f32::max);
    if max > 1e-6 {
        picos.iter_mut().for_each(|x| *x /= max);
    }
    picos
}

// -------------------------------------------------------- carregar / salvar
/// Decodifica todos os stems do template e devolve a música pronta para o motor.
pub fn carregar(pasta: &Path) -> Result<Carregada, String> {
    let t = ler_template(pasta)?;
    if t.faixas.is_empty() {
        return Err("Este template não tem faixas.".into());
    }
    let mut tracks = Vec::new();
    for f in &t.faixas {
        let (dados, taxa) = decodificar(&pasta.join(&f.arquivo))?;
        if taxa as f64 != SRC_RATE {
            return Err(format!(
                "A faixa {} está a {taxa} Hz; o Pitaya espera {SRC_RATE} Hz.",
                f.nome
            ));
        }
        tracks.push(Track { id: f.id.clone(), name: f.nome.clone(), data: dados });
    }
    let song = Song::new(tracks, t.batidas_s.clone(), t.bpm, t.primeiro_tempo_idx);
    let duracao = if t.duracao_s > 0.0 { t.duracao_s } else { song.duration_s() };
    let titulo = if t.titulo.is_empty() {
        pasta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    } else {
        t.titulo.clone()
    };

    let mut avisos = Vec::new();
    let (clips, aviso_vozes) = juntar_vozes(&dirs_vozes(pasta));
    avisos.extend(aviso_vozes);
    let conf = t.primeiro_tempo_confianca;
    if conf > 0.0 && conf < 1.5 && t.primeiro_tempo_detectado.is_none() {
        avisos.push("o tempo 1 do compasso ficou incerto na análise. Ligue o Acento e, se cair no tempo errado, ajuste nas setas do Tempo 1.".into());
    }
    let cues = montar_cues(&t.partes, &t.batidas_s, t.guia.antecedencia_batidas, &clips);
    let contagem = falas_contagem(&clips);
    let picos = calcular_picos(&song, 800);

    let info = InfoMusica {
        pasta: pasta.to_string_lossy().into_owned(),
        titulo,
        duracao_s: duracao,
        fim_audio_s: if t.fim_audio_s > 0.0 { t.fim_audio_s } else { duracao },
        bpm: t.bpm,
        primeiro_tempo_idx: t.primeiro_tempo_idx,
        antecedencia_batidas: t.guia.antecedencia_batidas,
        compassos_s: compassos(&t),
        faixas: t
            .faixas
            .iter()
            .map(|f| FaixaInfo { id: f.id.clone(), nome: f.nome.clone(), extra: f.extra })
            .collect(),
        partes: t.partes.clone(),
        avisos,
        picos,
    };
    Ok(Carregada { song, info, cues, contagem })
}

/// Grava as partes editadas no template.json (guarda uma cópia template.json.bak na 1ª vez).
pub fn salvar_partes(pasta: &Path, partes: &[Parte]) -> Result<(), String> {
    if partes.is_empty() {
        return Err("A música precisa ter pelo menos uma parte.".into());
    }
    if partes.windows(2).any(|w| w[1].inicio_s <= w[0].inicio_s) {
        return Err("As partes precisam estar em ordem crescente.".into());
    }
    gravar_campos(pasta, &[("partes", serde_json::to_value(partes).map_err(|e| e.to_string())?)])
}

/// O template.json inteiro, com os campos que este módulo não conhece.
pub fn ler_json(pasta: &Path) -> Result<serde_json::Value, String> {
    let caminho = pasta.join("template.json");
    let texto = std::fs::read_to_string(&caminho)
        .map_err(|e| format!("Não consegui ler {}: {e}", caminho.display()))?;
    serde_json::from_str(&texto).map_err(|e| format!("template.json inválido: {e}"))
}

/// Troca só os campos dados no template.json; o resto do arquivo fica como está.
pub fn gravar_campos(pasta: &Path, campos: &[(&str, serde_json::Value)]) -> Result<(), String> {
    let caminho = pasta.join("template.json");
    let mut json = ler_json(pasta)?;
    let bak = pasta.join("template.json.bak");
    if !bak.exists() {
        std::fs::copy(&caminho, &bak)
            .map_err(|e| format!("Não consegui criar a cópia de segurança: {e}"))?;
    }
    for (nome, valor) in campos {
        json[*nome] = valor.clone();
    }
    let novo = serde_json::to_string_pretty(&json).map_err(|e| e.to_string())?;
    std::fs::write(&caminho, novo)
        .map_err(|e| format!("Não consegui gravar {}: {e}", caminho.display()))
}

#[derive(Serialize)]
pub struct NovoTempo1 {
    pub primeiro_tempo_idx: usize,
    pub compassos_s: Vec<f64>,
    pub partes: Vec<Parte>,
}

/// Quantas batidas `idx` está longe do tempo 1 detectado, pelo caminho mais curto (-1 a 2).
fn deslocamento(idx: usize, detectado: usize) -> isize {
    let d = (idx as isize - detectado as isize).rem_euclid(4);
    if d == 3 { -1 } else { d }
}

/// Move o tempo 1 do compasso em `delta` batidas e leva as fronteiras das partes junto, porque
/// elas foram encaixadas no compasso antigo. Grava no template.json.
/// O deslocamento é contado a partir do tempo 1 detectado: dar a volta completa (4 cliques)
/// devolve tudo exatamente ao lugar de antes.
pub fn mover_tempo_1(pasta: &Path, delta: i32) -> Result<NovoTempo1, String> {
    let t = ler_template(pasta)?;
    let b = &t.batidas_s;
    if b.len() < 8 {
        return Err("Esta música não tem batidas suficientes para ajustar o tempo 1.".into());
    }
    let atual = t.primeiro_tempo_idx % 4;
    let detectado = t.primeiro_tempo_detectado.unwrap_or(atual) % 4;
    let novo = (atual as isize + delta as isize).rem_euclid(4) as usize;
    let passo = deslocamento(novo, detectado) - deslocamento(atual, detectado);

    let mut partes = t.partes.clone();
    for i in 1..partes.len() {
        let ini = partes[i].inicio_s;
        let k = b.partition_point(|&x| x < ini);
        let k = if k > 0 && (k == b.len() || ini - b[k - 1] < b[k] - ini) { k - 1 } else { k };
        let alvo = (k as isize + passo).clamp(0, b.len() as isize - 1) as usize;
        partes[i].inicio_s = b[alvo];
        partes[i - 1].fim_s = b[alvo];
    }
    if partes.iter().any(|p| p.fim_s <= p.inicio_s) {
        return Err("Uma das partes é curta demais para mover o tempo 1. Junte essa parte antes.".into());
    }
    let compassos_s: Vec<f64> = b.iter().skip(novo).step_by(4).copied().collect();
    for p in partes.iter_mut() {
        let k = compassos_s.partition_point(|&c| c < p.inicio_s - 0.02);
        p.inicio_compasso = k.min(compassos_s.len() - 1) + 1;
    }
    gravar_campos(pasta, &[
        ("primeiro_tempo_idx", novo.into()),
        ("primeiro_tempo_detectado", detectado.into()),
        ("compassos_s", serde_json::to_value(&compassos_s).map_err(|e| e.to_string())?),
        ("partes", serde_json::to_value(&partes).map_err(|e| e.to_string())?),
    ])?;
    Ok(NovoTempo1 { primeiro_tempo_idx: novo, compassos_s, partes })
}

/// Refaz os avisos de voz depois de editar as partes (sem recarregar os stems).
pub fn cues_da_pasta(pasta: &Path, partes: &[Parte]) -> Result<Vec<Cue>, String> {
    let t = ler_template(pasta)?;
    let (clips, _) = juntar_vozes(&dirs_vozes(pasta));
    Ok(montar_cues(partes, &t.batidas_s, t.guia.antecedencia_batidas, &clips))
}

/// Lista as músicas da biblioteca: cada subpasta que tem um template.json.
pub fn listar(base: &Path) -> Result<Vec<ItemBiblioteca>, String> {
    if !base.exists() {
        return Ok(Vec::new());
    }
    let entradas = std::fs::read_dir(base)
        .map_err(|e| format!("Não consegui abrir a biblioteca {}: {e}", base.display()))?;
    let mut itens = Vec::new();
    for e in entradas.flatten() {
        let p = e.path();
        // ponto na frente = importação de .pitaya ainda em andamento
        let oculta = e.file_name().to_string_lossy().starts_with('.');
        if oculta || !p.is_dir() || !p.join("template.json").exists() {
            continue;
        }
        if let Ok(t) = ler_template(&p) {
            let titulo = if t.titulo.is_empty() {
                e.file_name().to_string_lossy().into_owned()
            } else {
                t.titulo
            };
            itens.push(ItemBiblioteca {
                pasta: p.to_string_lossy().into_owned(),
                titulo,
                bpm: t.bpm,
                duracao_s: t.duracao_s,
            });
        }
    }
    itens.sort_by(|a, b| a.titulo.to_lowercase().cmp(&b.titulo.to_lowercase()));
    Ok(itens)
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::decode::teste_util::{escrever_wav, PastaTemp};
    use serde_json::json;

    fn parte(nome: &str, ini: f64, fim: f64) -> Parte {
        Parte { nome: nome.into(), inicio_s: ini, fim_s: fim, confianca: 1.0, inicio_compasso: 0 }
    }

    /// Cria <raiz>/biblioteca/<slug>/template.json e devolve a pasta da música.
    fn criar_musica(raiz: &Path, slug: &str, tpl: &serde_json::Value) -> PathBuf {
        let p = raiz.join("biblioteca").join(slug);
        std::fs::create_dir_all(&p).unwrap();
        std::fs::write(p.join("template.json"), serde_json::to_string_pretty(tpl).unwrap()).unwrap();
        p
    }

    fn ler_json(p: &Path) -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    // ------------------------------------------------------------ nomes
    #[test]
    fn chave_clip_tira_acentos_numeros_e_espacos() {
        assert_eq!(chave_clip("Pré-refrão 2"), "pre-refrao");
        assert_eq!(chave_clip("  Refrão  "), "refrao");
        assert_eq!(chave_clip("VERSO 10"), "verso");
        assert_eq!(chave_clip("Solo de Guitarra"), "solo-de-guitarra");
        assert_eq!(chave_clip("Introdução"), "introducao");
        assert_eq!(chave_clip("pre-refrao"), "pre-refrao");
        assert_eq!(chave_clip("Ponte3"), "ponte");
    }

    #[test]
    fn excluir_so_aceita_musica_direto_na_biblioteca() {
        let raiz = PastaTemp::nova("lib-excluir");
        let base = raiz.path().join("biblioteca");
        let musica = base.join("samuel");
        let fora = raiz.path().join("fora");
        for p in [musica.join("stems"), base.join("solta"), fora.clone()] {
            std::fs::create_dir_all(p).unwrap();
        }
        for p in [&musica, &fora, &base, &musica.join("stems")] {
            std::fs::write(p.join("template.json"), "{}").unwrap();
        }
        assert_eq!(pasta_para_excluir(&base, &musica).unwrap(), musica);
        assert!(pasta_para_excluir(&base, &fora).is_err());
        assert!(pasta_para_excluir(&base, &base).is_err());
        assert!(pasta_para_excluir(&base, &base.join("..").join("fora")).is_err());
        assert!(pasta_para_excluir(&base, &musica.join("stems")).is_err());
        assert!(pasta_para_excluir(&base, &base.join("solta")).is_err());
        assert!(pasta_para_excluir(&base, &base.join("nao-existe")).is_err());
    }

    #[test]
    fn mover_tempo_1_leva_as_partes_e_da_a_volta() {
        let raiz = PastaTemp::nova("lib-tempo1");
        let batidas: Vec<f64> = (0..40).map(|k| k as f64 * 0.5).collect();
        let tpl = json!({
            "titulo": "x", "bpm": 120.0, "primeiro_tempo_idx": 1, "batidas_s": batidas, "extra": 7,
            "compassos_s": [0.5, 2.5, 4.5, 6.5, 8.5, 10.5, 12.5, 14.5, 16.5, 18.5],
            "partes": [parte("Intro", 0.0, 4.5), parte("Verso", 4.5, 12.5), parte("Final", 12.5, 20.0)]
        });
        let p = criar_musica(raiz.path(), "x", &tpl);
        let inicios = |n: &NovoTempo1| n.partes.iter().map(|q| q.inicio_s).collect::<Vec<_>>();

        let n = mover_tempo_1(&p, 1).unwrap();
        assert_eq!((n.primeiro_tempo_idx, n.compassos_s[0]), (2, 1.0));
        assert_eq!(inicios(&n), vec![0.0, 5.0, 13.0]);
        assert_eq!((n.partes[0].fim_s, n.partes[2].fim_s), (5.0, 20.0));
        assert!(n.partes[1..].iter().all(|q| n.compassos_s.contains(&q.inicio_s)));
        assert_eq!(n.partes[1].inicio_compasso, 3);
        let j = ler_json(&p.join("template.json"));
        assert_eq!((j["primeiro_tempo_idx"].as_u64(), j["extra"].as_u64()), (Some(2), Some(7)));
        assert!(p.join("template.json.bak").exists());

        // ida e volta, e a volta completa, devolvem as fronteiras ao lugar
        assert_eq!(inicios(&mover_tempo_1(&p, -1).unwrap()), vec![0.0, 4.5, 12.5]);
        let mut fim = None;
        for _ in 0..4 {
            let n = mover_tempo_1(&p, 1).unwrap();
            assert!(n.partes[1..].iter().all(|q| n.compassos_s.contains(&q.inicio_s)));
            fim = Some(n);
        }
        let fim = fim.unwrap();
        assert_eq!((fim.primeiro_tempo_idx, inicios(&fim)), (1, vec![0.0, 4.5, 12.5]));
        assert_eq!(inicios(&mover_tempo_1(&p, -1).unwrap()), vec![0.0, 4.0, 12.0]);
    }

    #[test]
    fn mover_tempo_1_sem_batidas_da_erro() {
        let raiz = PastaTemp::nova("lib-tempo1-erro");
        let p = criar_musica(raiz.path(), "x", &json!({"titulo": "x"}));
        assert!(mover_tempo_1(&p, 1).is_err());
    }

    #[test]
    fn tirar_da_lista_mantem_os_arquivos() {
        let raiz = PastaTemp::nova("lib-tirar");
        let musica = raiz.path().join("samuel");
        std::fs::create_dir_all(musica.join("stems")).unwrap();
        std::fs::write(musica.join("stems/drums.flac"), "x").unwrap();
        std::fs::write(musica.join("template.json"), "{\"titulo\":1}").unwrap();
        tirar_da_lista(&musica).unwrap();
        assert!(listar(raiz.path()).unwrap().is_empty());
        assert!(musica.join("stems/drums.flac").exists());
        assert_eq!(std::fs::read_to_string(musica.join("template.json.removido")).unwrap(), "{\"titulo\":1}");
        // preparar de novo e tirar outra vez não pode falhar
        std::fs::write(musica.join("template.json"), "{}").unwrap();
        tirar_da_lista(&musica).unwrap();
    }

    #[test]
    fn pasta_vozes_fica_ao_lado_da_biblioteca() {
        let p = Path::new("/x/Pitaya/biblioteca/samuel");
        assert_eq!(pasta_vozes(p).unwrap(), Path::new("/x/Pitaya/vozes"));
        assert!(pasta_vozes(Path::new("/")).is_none());
    }

    // ------------------------------------------------------- reamostragem
    #[test]
    fn reamostrar_44k_devolve_igual() {
        let d = vec![0.1, 0.2, 0.3, 0.4];
        assert_eq!(reamostrar_estereo(&d, 44100), d);
    }

    #[test]
    fn reamostrar_de_22k_dobra_e_interpola() {
        let d = vec![0.0, 0.0, 1.0, -1.0, 0.0, 0.0];
        let out = reamostrar_estereo(&d, 22050);
        assert_eq!(out.len(), 12);
        assert!((out[2] - 0.5).abs() < 1e-6 && (out[3] + 0.5).abs() < 1e-6);
        assert!((out[4] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn reamostrar_de_48k_encurta() {
        let d = vec![0.25f32; 48000 * 2];
        let out = reamostrar_estereo(&d, 48000);
        // arredondamento de ponto flutuante pode perder 1 quadro
        assert!((44099..=44100).contains(&(out.len() / 2)), "{}", out.len() / 2);
        assert!(out.iter().all(|&v| (v - 0.25).abs() < 1e-6));
    }

    // ------------------------------------------------------------- avisos
    fn clips(nomes: &[&str]) -> HashMap<String, Arc<Vec<f32>>> {
        nomes.iter().map(|n| (n.to_string(), Arc::new(vec![0.5f32; 4]))).collect()
    }

    #[test]
    fn montar_cues_comeca_antecedencia_batidas_antes() {
        let batidas: Vec<f64> = (0..32).map(|k| k as f64 * 0.5).collect();
        let partes = [parte("Verso 1", 4.0, 8.0), parte("Refrão", 8.01, 12.0)];
        let cues = montar_cues(&partes, &batidas, 4, &clips(&["verso", "refrao"]));
        assert_eq!(cues.len(), 2);
        assert!((cues[0].time_s - 2.0).abs() < 1e-9); // batida 8 - 4
        assert!((cues[1].time_s - 6.0).abs() < 1e-9, "tolera 20 ms de diferença: {}", cues[1].time_s);
    }

    #[test]
    fn montar_cues_pula_parte_sem_voz_e_guarda_a_primeira() {
        let batidas: Vec<f64> = (0..16).map(|k| k as f64 * 0.5).collect();
        let partes = [
            parte("Intro", 0.0, 1.0),       // vira anúncio antes da contagem
            parte("Coda", 4.0, 5.0),        // não existe coda.wav
            parte("Verso", 4.0, 6.0),
            parte("Final", 99.0, 100.0),    // depois da última batida
        ];
        let cues = montar_cues(&partes, &batidas, 4, &clips(&["intro", "verso", "final"]));
        assert_eq!(cues.len(), 2);
        assert!(cues[0].time_s < 0.0 && cues[0].parte_s == 0.0);
        assert!((cues[1].time_s - 2.0).abs() < 1e-9);
        // antecedência 0: a voz começa junto com a parte
        let cues0 = montar_cues(&partes[..1], &batidas, 0, &clips(&["intro"]));
        assert_eq!(cues0.len(), 1);
        assert_eq!(cues0[0].time_s, 0.0);
    }

    #[test]
    fn falas_da_contagem_so_com_as_quatro() {
        assert_eq!(falas_contagem(&clips(&["um", "dois", "tres", "quatro"])).len(), 4);
        assert!(falas_contagem(&clips(&["um", "dois", "tres"])).is_empty());
    }

    // -------------------------------------------------------------- picos
    #[test]
    fn picos_normalizados_e_com_tamanho_pedido() {
        let mut data = vec![0.0f32; 1000 * 2];
        for i in 500..1000 {
            data[2 * i] = 0.2;
            data[2 * i + 1] = 0.2;
        }
        data[2 * 750] = 0.8;
        data[2 * 750 + 1] = 0.8;
        let song = Song::new(vec![Track { id: "a".into(), name: "a".into(), data }], vec![], 0.0, 0);
        let p = calcular_picos(&song, 10);
        assert_eq!(p.len(), 10);
        assert!(p[..5].iter().all(|&v| v == 0.0));
        assert!((p[7] - 1.0).abs() < 1e-6);
        assert!((p[6] - 0.25).abs() < 1e-6);
        assert!(calcular_picos(&song, 0).is_empty());
        assert!(calcular_picos(&Song::new(vec![], vec![], 0.0, 0), 10).is_empty());
    }

    #[test]
    fn picos_com_mais_barras_que_quadros_nao_estoura() {
        let song = Song::new(
            vec![Track { id: "a".into(), name: "a".into(), data: vec![0.5; 6] }],
            vec![],
            0.0,
            0,
        );
        assert_eq!(calcular_picos(&song, 800).len(), 800);
    }

    // -------------------------------------------------------- compassos
    #[test]
    fn compassos_usa_lista_ou_deriva_das_batidas() {
        let mut t: TemplateArq = serde_json::from_value(json!({
            "batidas_s": [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 4.5],
            "primeiro_tempo_idx": 1
        }))
        .unwrap();
        assert_eq!(compassos(&t), vec![0.5, 2.5, 4.5]);
        t.compassos_s = vec![9.0];
        assert_eq!(compassos(&t), vec![9.0]);
    }

    #[test]
    fn template_minimo_usa_valores_padrao() {
        let t: TemplateArq = serde_json::from_value(json!({
            "partes": [{"nome": "Verso", "inicio_s": 1.0, "fim_s": 2.0}]
        }))
        .unwrap();
        assert_eq!(t.guia.antecedencia_batidas, 4);
        assert_eq!(t.partes[0].confianca, 1.0);
        assert_eq!(t.partes[0].inicio_compasso, 0);
        let t: TemplateArq = serde_json::from_value(json!({"guia": {"idioma": "pt-BR"}})).unwrap();
        assert_eq!(t.guia.antecedencia_batidas, 4);
    }

    // -------------------------------------------------------------- listar
    #[test]
    fn listar_ordena_e_ignora_pastas_sem_template() {
        let raiz = PastaTemp::nova("lib-listar");
        criar_musica(raiz.path(), "b", &json!({"titulo": "samuel", "bpm": 135.0, "duracao_s": 200.0}));
        criar_musica(raiz.path(), "a", &json!({"titulo": "Águas", "bpm": 70.0}));
        criar_musica(raiz.path(), "sem-titulo", &json!({}));
        std::fs::create_dir_all(raiz.path().join("biblioteca/vazia")).unwrap();
        let quebrada = raiz.path().join("biblioteca/quebrada");
        std::fs::create_dir_all(&quebrada).unwrap();
        std::fs::write(quebrada.join("template.json"), "{ nao e json").unwrap();
        std::fs::write(raiz.path().join("biblioteca/solto.txt"), "x").unwrap();

        let itens = listar(&raiz.path().join("biblioteca")).unwrap();
        let titulos: Vec<_> = itens.iter().map(|i| i.titulo.as_str()).collect();
        // sem-titulo usa o nome da pasta; ordem sem diferenciar maiúsculas.
        // Obs.: hoje "Águas" vai para o fim (o acento não é ignorado na ordenação).
        assert_eq!(titulos, ["samuel", "sem-titulo", "Águas"]);
        assert_eq!(itens[0].bpm, 135.0);
        assert_eq!(itens[0].duracao_s, 200.0);
    }

    #[test]
    fn listar_biblioteca_inexistente_devolve_vazio() {
        assert!(listar(Path::new("/nao/existe/biblioteca")).unwrap().is_empty());
    }

    // ------------------------------------------------------ salvar partes
    #[test]
    fn salvar_partes_cria_bak_e_preserva_campos() {
        let raiz = PastaTemp::nova("lib-salvar");
        let original = json!({
            "formato": "pitaya-template", "versao": 2, "titulo": "Samuel", "bpm": 135.0,
            "campo_futuro": {"x": [1, 2, 3]},
            "partes": [{"nome": "Verso", "inicio_s": 0.0, "fim_s": 10.0}]
        });
        let pasta = criar_musica(raiz.path(), "samuel", &original);

        salvar_partes(&pasta, &[parte("Intro", 0.0, 5.0), parte("Refrão", 5.0, 10.0)]).unwrap();
        let novo = ler_json(&pasta.join("template.json"));
        assert_eq!(novo["campo_futuro"], original["campo_futuro"]);
        assert_eq!(novo["titulo"], "Samuel");
        assert_eq!(novo["partes"].as_array().unwrap().len(), 2);
        assert_eq!(novo["partes"][1]["nome"], "Refrão");
        assert_eq!(ler_json(&pasta.join("template.json.bak")), original);

        // a 2ª gravação não sobrescreve o .bak
        salvar_partes(&pasta, &[parte("Final", 0.0, 10.0)]).unwrap();
        assert_eq!(ler_json(&pasta.join("template.json.bak")), original);
        assert_eq!(ler_json(&pasta.join("template.json"))["partes"][0]["nome"], "Final");
    }

    #[test]
    fn salvar_partes_recusa_lista_vazia_ou_fora_de_ordem() {
        let raiz = PastaTemp::nova("lib-salvar-erro");
        let pasta = criar_musica(raiz.path(), "m", &json!({"partes": []}));
        assert!(salvar_partes(&pasta, &[]).is_err());
        let e = salvar_partes(&pasta, &[parte("B", 5.0, 9.0), parte("A", 5.0, 6.0)]).unwrap_err();
        assert!(e.contains("ordem"), "{e}");
        assert!(!pasta.join("template.json.bak").exists(), "erro não pode mexer nos arquivos");
        assert!(salvar_partes(&raiz.path().join("nao-existe"), &[parte("A", 0.0, 1.0)]).is_err());
    }

    // ------------------------------------------------------- vozes e carregar
    #[test]
    fn carregar_vozes_normaliza_reamostra_e_ignora_outros_arquivos() {
        let raiz = PastaTemp::nova("lib-vozes");
        let dir = raiz.path().join("vozes");
        escrever_wav(&dir.join("Pré-refrão.wav"), 1, 22050, &[0.1, -0.3, 0.2, 0.0]);
        escrever_wav(&dir.join("verso.wav"), 2, 44100, &[0.45, 0.45, 0.0, 0.0]);
        std::fs::write(dir.join("leia.txt"), "não é voz").unwrap();

        let m = carregar_vozes(&dir).unwrap();
        let mut chaves: Vec<_> = m.keys().cloned().collect();
        chaves.sort();
        assert_eq!(chaves, ["pre-refrao", "verso"]);
        let pr = &m["pre-refrao"];
        assert_eq!(pr.len(), 8 * 2, "22050 Hz -> 44100 Hz dobra os quadros");
        assert!((m["verso"][0] - 0.158).abs() < 1e-3, "fala cheia: nível médio em 0,158");

        // fala fraca com um estalo: quem manda é o pico
        let mut v = vec![0.01f32; 1000];
        v[0] = 0.5;
        nivelar_voz(&mut v);
        assert!((v[0] - 0.9).abs() < 1e-3);
    }

    #[test]
    fn carregar_vozes_sem_pasta_explica_o_que_fazer() {
        let e = carregar_vozes(Path::new("/nao/existe/vozes")).unwrap_err();
        assert!(e.contains("gerar_vozes.ps1"), "{e}");
    }

    fn template_completo() -> serde_json::Value {
        let batidas: Vec<f64> = (0..8).map(|k| k as f64 * 0.25).collect();
        json!({
            "formato": "pitaya-template", "versao": 2, "titulo": "Teste",
            "duracao_s": 0.0, "bpm": 240.0, "primeiro_tempo_idx": 0,
            "batidas_s": batidas,
            "partes": [
                {"nome": "Intro", "inicio_s": 0.0, "fim_s": 1.0, "inicio_compasso": 0},
                {"nome": "Refrão 1", "inicio_s": 1.0, "fim_s": 2.0, "inicio_compasso": 1}
            ],
            "faixas": [
                {"id": "drums", "nome": "Bateria", "arquivo": "stems/drums.wav"},
                {"id": "bass", "nome": "Baixo", "arquivo": "stems/bass.wav"}
            ],
            "guia": {"idioma": "pt-BR", "antecedencia_batidas": 2, "ativo": true}
        })
    }

    fn escrever_stems(pasta: &Path, taxa: u32) {
        let n = taxa as usize * 2; // 2 s
        let drums: Vec<f32> = (0..n).flat_map(|i| {
            let v = if i % 100 == 0 { 0.8 } else { 0.0 };
            [v, v]
        }).collect();
        escrever_wav(&pasta.join("stems/drums.wav"), 2, taxa, &drums);
        escrever_wav(&pasta.join("stems/bass.wav"), 2, taxa, &vec![0.1; n * 2]);
    }

    #[test]
    fn carregar_monta_musica_info_e_avisos() {
        let raiz = PastaTemp::nova("lib-carregar");
        let pasta = criar_musica(raiz.path(), "teste", &template_completo());
        escrever_stems(&pasta, 44100);
        escrever_wav(&raiz.path().join("vozes/refrao.wav"), 1, 44100, &[0.5; 100]);

        let c = carregar(&pasta).unwrap();
        assert_eq!(c.song.tracks.len(), 2);
        assert_eq!(c.song.tracks[0].id, "drums");
        assert_eq!(c.song.frames, 88200);
        assert_eq!(c.song.bpm, 240.0);
        assert_eq!(c.info.titulo, "Teste");
        assert!((c.info.duracao_s - 2.0).abs() < 1e-9, "duração 0 no json -> usa a dos stems");
        assert_eq!(c.info.fim_audio_s, c.info.duracao_s);
        assert_eq!(c.info.antecedencia_batidas, 2);
        assert_eq!(c.info.compassos_s, vec![0.0, 1.0]);
        assert_eq!(c.info.faixas[1].nome, "Baixo");
        assert_eq!(c.info.picos.len(), 800);
        assert!(c.info.avisos.is_empty(), "{:?}", c.info.avisos);
        // só o refrão tem voz; ela começa 2 batidas antes (1,0 s - 0,5 s)
        assert_eq!(c.cues.len(), 1);
        assert!((c.cues[0].time_s - 0.5).abs() < 1e-9);

        // cues_da_pasta usa as partes novas, sem recarregar stems
        let cues = cues_da_pasta(&pasta, &[parte("Refrão", 1.5, 2.0)]).unwrap();
        assert_eq!(cues.len(), 1);
        assert!((cues[0].time_s - 1.0).abs() < 1e-9);
    }

    #[test]
    fn vozes_do_pitaya_so_completam_as_instaladas() {
        let raiz = PastaTemp::nova("lib-vozes-musica");
        let musica = raiz.path().join("biblioteca/x");
        for d in [musica.join("vozes"), raiz.path().join("vozes")] {
            std::fs::create_dir_all(d).unwrap();
        }
        escrever_wav(&musica.join("vozes/refrao.wav"), 1, 44100, &[0.5; 10]);
        escrever_wav(&musica.join("vozes/verso.wav"), 1, 44100, &[0.5; 10]);
        escrever_wav(&raiz.path().join("vozes/refrao.wav"), 1, 44100, &[0.5; 30]);
        let (m, aviso) = juntar_vozes(&dirs_vozes(&musica));
        assert_eq!((m["refrao"].len(), m["verso"].len()), (60, 20));
        assert!(aviso.is_none());
        std::fs::remove_dir_all(raiz.path().join("vozes")).unwrap();
        let (m, aviso) = juntar_vozes(&dirs_vozes(&musica));
        assert_eq!((m["refrao"].len(), aviso), (20, None));
    }

    #[test]
    fn carregar_sem_pasta_de_vozes_avisa_mas_carrega() {
        let raiz = PastaTemp::nova("lib-sem-vozes");
        let pasta = criar_musica(raiz.path(), "teste", &template_completo());
        escrever_stems(&pasta, 44100);
        let c = carregar(&pasta).unwrap();
        assert!(c.cues.is_empty());
        assert_eq!(c.info.avisos.len(), 1);
        assert!(c.info.avisos[0].contains("vozes"));
    }

    #[test]
    fn carregar_recusa_stem_fora_de_44k() {
        let raiz = PastaTemp::nova("lib-48k");
        let pasta = criar_musica(raiz.path(), "teste", &template_completo());
        escrever_stems(&pasta, 48000);
        let e = carregar(&pasta).err().expect("deveria recusar 48 kHz");
        assert!(e.contains("48000") && e.contains("Bateria"), "{e}");
    }

    #[test]
    fn carregar_erros_claros() {
        let raiz = PastaTemp::nova("lib-erros");
        let sem_faixas = criar_musica(raiz.path(), "sem-faixas", &json!({"titulo": "x"}));
        assert!(carregar(&sem_faixas).err().unwrap().contains("faixas"));
        let falta_stem = criar_musica(raiz.path(), "falta", &template_completo());
        assert!(carregar(&falta_stem).err().unwrap().contains("Não consegui abrir"));
        assert!(carregar(&raiz.path().join("nada")).err().unwrap().contains("template.json"));
    }
}
