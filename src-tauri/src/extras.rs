//! Faixas extras: sax, metais, cordas... separados fora do Pitaya e
//! acrescentados a uma música que já está na biblioteca.
//!
//! Tudo vira FLAC de 44,1 kHz, do tamanho e no tempo da música. No template a faixa extra é
//! uma faixa comum, então o .pitaya abre em qualquer Player, inclusive nos antigos.
//!
//! O som de uma extra também está dentro das faixas do Demucs (quase todo em "Outros"). Com
//! `descontar`, ele é subtraído de lá; e o que duas extras têm em comum fica só na mais forte.
//! Os originais nunca são alterados: o resultado vai para outro arquivo e a faixa guarda o
//! original em `arquivo_base`. Assim, tirar ou pôr uma extra refaz a conta do zero.
//! Campos no template: `extra`, `descontar`, `arquivo_base` e `embutida` (veio num .pitaya,
//! onde só o resultado viaja: o desconto já está feito e não pode ser repetido).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use flacenc::component::BitRepr;
use flacenc::error::Verify;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::decode::decodificar;
use crate::library::{gravar_campos, ler_json};
use crate::mixer::SRC_RATE;
use crate::preparar::slug;

const TAXA: u32 = SRC_RATE as u32;
/// Faixas do Demucs onde os instrumentos das extras costumam cair.
const ONDE_VAZA: [&str; 2] = ["other", "vocals"];
/// O ganho do desconto é medido a cada meio segundo, em janelas de um segundo.
const BLOCO: usize = TAXA as usize / 2;
/// Maior desencontro procurado entre a extra e a música, em quadros (uns 140 ms).
const MAX_DESVIO: i64 = 6000;

#[derive(Deserialize, Clone)]
pub struct Nova {
    pub arquivo: PathBuf,
    pub nome: String,
}

// ------------------------------------------------------------------ áudio
fn energia(x: &[f32]) -> f64 {
    x.iter().map(|v| (*v as f64).powi(2)).sum()
}

/// Muda a taxa de um áudio estéreo com um filtro sinc: guarda os agudos e a fase, que a
/// interpolação linear das vozes estragaria (e o desconto depende da fase).
fn reamostrar(x: &[f32], de: u32) -> Vec<f32> {
    if de == TAXA {
        return x.to_vec();
    }
    const LADO: i64 = 24;
    let quadros = (x.len() / 2) as i64;
    let mdc = |mut a: u64, mut b: u64| {
        while b != 0 {
            (a, b) = (b, a % b);
        }
        a
    };
    let d = mdc(de as u64, TAXA as u64);
    let (num, den) = (de as u64 / d, TAXA as u64 / d);
    let corte = (TAXA as f64 / de as f64).min(1.0);
    let lado = (LADO as f64 / corte).ceil() as i64;
    // um conjunto de pesos para cada posição possível entre duas amostras
    let pesos: Vec<Vec<f32>> = (0..den)
        .map(|f| {
            let frac = f as f64 / den as f64;
            let p: Vec<f64> = (1 - lado..=lado)
                .map(|k| {
                    let t = k as f64 - frac;
                    let a = std::f64::consts::PI * t * corte;
                    let sinc = if a.abs() < 1e-9 { 1.0 } else { a.sin() / a };
                    let janela = (std::f64::consts::FRAC_PI_2 * t / (lado as f64 + 1.0)).cos().powi(2);
                    sinc * janela
                })
                .collect();
            let soma: f64 = p.iter().sum();
            p.iter().map(|v| (v / soma) as f32).collect()
        })
        .collect();
    let saida = quadros as u64 * den / num;
    let mut out = Vec::with_capacity(saida as usize * 2);
    for n in 0..saida {
        let i = (n * num / den) as i64;
        let p = &pesos[(n * num % den) as usize];
        let (mut l, mut r) = (0.0, 0.0);
        for (k, w) in p.iter().enumerate() {
            let j = i + 1 - lado + k as i64;
            if (0..quadros).contains(&j) {
                l += w * x[2 * j as usize];
                r += w * x[2 * j as usize + 1];
            }
        }
        out.extend([l, r]);
    }
    out
}

fn ler(caminho: &Path) -> Result<Vec<f32>, String> {
    let (x, taxa) = decodificar(caminho)?;
    Ok(reamostrar(&x, taxa))
}

fn gravar_flac(destino: &Path, x: &[f32]) -> Result<(), String> {
    let erro = |e: &dyn std::fmt::Debug| format!("Não consegui gravar {}: {e:?}", destino.display());
    let pcm: Vec<i32> = x.iter().map(|v| (v * 32768.0).round().clamp(-32768.0, 32767.0) as i32).collect();
    let cfg = flacenc::config::Encoder::default().into_verified().map_err(|e| erro(&e))?;
    let fonte = flacenc::source::MemSource::from_samples(&pcm, 2, 16, TAXA as usize);
    let fluxo = flacenc::encode_with_fixed_block_size(&cfg, fonte, cfg.block_size).map_err(|e| erro(&e))?;
    let mut bytes = flacenc::bitsink::ByteSink::new();
    fluxo.write(&mut bytes).map_err(|e| erro(&e))?;
    // O menor bloco no cabeçalho não pode contar o último, que é mais curto (RFC 9639, 8.2):
    // do jeito que o flacenc grava, o Symphonia acha que o arquivo é de outro tipo e não abre.
    let mut bytes = bytes.as_slice().to_vec();
    bytes.copy_within(10..12, 8);
    std::fs::write(destino, bytes).map_err(|e| erro(&e))
}

/// Mono, a um quarto da taxa se `reduzir`, e com os graves atenuados: assim o pico da
/// correlação fica estreito e não se confunde com a batida seguinte.
fn para_comparar(x: &[f32], reduzir: usize) -> Vec<f32> {
    let m: Vec<f32> = x.chunks_exact(2 * reduzir).map(|c| c.iter().sum::<f32>()).collect();
    (0..m.len()).map(|i| m[i] - if i > 0 { 0.95 * m[i - 1] } else { 0.0 }).collect()
}

/// Semelhança (0 a 1) entre `x` atrasado em `desvio` e a música, no trecho dado.
fn semelhanca(musica: &[f32], x: &[f32], trecho: std::ops::Range<usize>, desvio: i64) -> f64 {
    let (mut mx, mut mm, mut xx) = (0.0f64, 0.0f64, 0.0f64);
    let ini = (trecho.start as i64).max(-desvio).max(0) as usize;
    let fim = (trecho.end as i64).min(musica.len() as i64 - desvio).min(x.len() as i64).max(ini as i64) as usize;
    if ini == fim {
        return 0.0;
    }
    let j = (ini as i64 + desvio) as usize;
    for (a, b) in x[ini..fim].iter().zip(&musica[j..j + fim - ini]) {
        mx += (a * b) as f64;
        xx += (a * a) as f64;
        mm += (b * b) as f64;
    }
    if xx * mm > 0.0 { mx / (xx * mm).sqrt() } else { 0.0 }
}

/// Quantos quadros a extra está adiantada em relação à música, e a semelhança nesse ponto.
/// MP3 e alguns separadores põem uns milésimos de silêncio no começo do arquivo.
fn achar_desvio(musica: &[f32], x: &[f32]) -> (i64, f64) {
    const RED: usize = 4;
    let (m, y) = (para_comparar(musica, RED), para_comparar(x, RED));
    // os 8 segundos em que a extra soa mais forte
    let janela = 8 * TAXA as usize / RED;
    let ini = (0..y.len().saturating_sub(janela).max(1))
        .step_by(janela / 4)
        .max_by(|a, b| {
            let e = |i: usize| energia(&y[i..(i + janela).min(y.len())]);
            e(*a).total_cmp(&e(*b))
        })
        .unwrap_or(0);
    let trecho = ini..(ini + janela).min(y.len());
    let lim = MAX_DESVIO / RED as i64;
    let nota = |d: i64| (d, semelhanca(&m, &y, trecho.clone(), d));
    let Some(melhor) = (-lim..=lim).map(nota).max_by(|a, b| a.1.total_cmp(&b.1)) else { return (0, 0.0) };
    // acerto fino, amostra por amostra
    let (m, y) = (para_comparar(musica, 1), para_comparar(x, 1));
    let trecho = trecho.start * RED..trecho.end * RED;
    let nota = |d: i64| (d, semelhanca(&m, &y, trecho.clone(), d));
    let centro = melhor.0 * RED as i64;
    let fino = (centro - 5..=centro + 5).map(nota).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((0, 0.0));
    // só mexe no tempo quando a diferença é clara
    let parada = nota(0);
    if fino.1 > 0.1 && fino.1 > 1.3 * parada.1.max(0.0) { fino } else { (0, parada.1.max(melhor.1)) }
}

/// Desloca `x` e acerta o tamanho para `quadros`.
fn encaixar(x: &[f32], desvio: i64, quadros: usize) -> Vec<f32> {
    let mut out = vec![0.0; quadros * 2];
    let (de, para) = ((-desvio).max(0) as usize * 2, desvio.max(0) as usize * 2);
    if de < x.len() && para < out.len() {
        let n = (x.len() - de).min(out.len() - para);
        out[para..para + n].copy_from_slice(&x[de..de + n]);
    }
    out
}

/// Quanto de `x` existe dentro de `alvo` ao longo da música: um ganho por fronteira de bloco.
fn presenca(alvo: &[f32], x: &[f32], max: f64) -> Vec<f32> {
    let blocos: Vec<[f64; 3]> = alvo
        .chunks(2 * BLOCO)
        .zip(x.chunks(2 * BLOCO))
        .map(|(a, b)| {
            a.iter().zip(b).fold([0.0; 3], |[xx, xa, aa], (a, b)| {
                let (a, b) = (*a as f64, *b as f64);
                [xx + b * b, xa + a * b, aa + a * a]
            })
        })
        .collect();
    (0..=blocos.len())
        .map(|k| {
            let mut s = [0.0; 3];
            for b in blocos.iter().skip(k.saturating_sub(1)).take(if k == 0 { 1 } else { 2 }) {
                (0..3).for_each(|i| s[i] += b[i]);
            }
            // quase silêncio, ou semelhança que pode ser só coincidência: não mexe
            if s[0] < 1e-7 * BLOCO as f64 || s[1] < 0.1 * (s[0] * s[2]).sqrt() {
                return 0.0;
            }
            (s[1] / s[0]).min(max) as f32
        })
        .collect()
}

/// Tira `x` de `alvo`. Devolve a energia retirada.
fn subtrair(alvo: &mut [f32], x: &[f32], ganhos: &[f32]) -> f64 {
    let mut tirada = 0.0;
    for (b, (a, x)) in alvo.chunks_mut(2 * BLOCO).zip(x.chunks(2 * BLOCO)).enumerate() {
        let (g0, g1) = (ganhos[b], ganhos[b + 1]);
        if g0 == 0.0 && g1 == 0.0 {
            continue;
        }
        for (i, (a, x)) in a.iter_mut().zip(x).enumerate() {
            let v = x * (g0 + (g1 - g0) * (i / 2) as f32 / BLOCO as f32);
            *a -= v;
            tirada += (v as f64).powi(2);
        }
    }
    tirada
}

// --------------------------------------------------------------- template
fn marca(f: &Value, campo: &str) -> bool {
    f[campo].as_bool().unwrap_or(false)
}

/// Arquivo original da faixa, sem desconto nenhum.
fn original(pasta: &Path, f: &Value) -> Result<String, String> {
    let base = f["arquivo_base"].as_str().filter(|a| pasta.join(a).is_file());
    base.or(f["arquivo"].as_str()).map(str::to_string).ok_or_else(|| "Faixa sem arquivo no template.json.".into())
}

fn nome_da(f: &Value) -> &str {
    f["nome"].as_str().unwrap_or("Faixa")
}

/// Nome de arquivo que ainda não existe: nada é gravado por cima do que está em uso.
fn arquivo_livre(pasta: &Path, raiz: &str) -> String {
    (1..)
        .map(|n| if n == 1 { format!("stems/{raiz}.flac") } else { format!("stems/{raiz}-{n}.flac") })
        .find(|a| !pasta.join(a).exists())
        .unwrap_or_default()
}

/// Mudança em andamento: se der erro no meio, o que foi gravado é apagado e a música
/// continua como estava; se der certo, saem os resultados antigos que ninguém usa mais.
struct Obra<'a> {
    pasta: &'a Path,
    faixas: Vec<Value>,
    gravados: Vec<String>,
}

impl<'a> Obra<'a> {
    fn abrir(pasta: &'a Path) -> Result<Self, String> {
        let faixas = ler_json(pasta)?["faixas"].as_array().cloned().unwrap_or_default();
        if faixas.is_empty() {
            return Err("Esta música não tem faixas.".into());
        }
        Ok(Obra { pasta, faixas, gravados: Vec::new() })
    }

    fn gravar(&mut self, raiz: &str, x: &[f32]) -> Result<String, String> {
        let nome = arquivo_livre(self.pasta, raiz);
        self.gravados.push(nome.clone());
        gravar_flac(&self.pasta.join(&nome), x)?;
        Ok(nome)
    }

    fn concluir(mut self) -> Result<(), String> {
        let calculados = |fs: &[Value]| -> Vec<String> {
            fs.iter()
                .filter(|f| f["arquivo_base"].is_string())
                .filter_map(|f| f["arquivo"].as_str().map(str::to_string))
                .collect()
        };
        let antigos = ler_json(self.pasta)?["faixas"].as_array().map(|f| calculados(f)).unwrap_or_default();
        gravar_campos(self.pasta, &[("faixas", Value::Array(self.faixas.clone()))])?;
        self.gravados.clear(); // a partir daqui os arquivos novos são da música
        let em_uso: HashSet<&str> = self
            .faixas
            .iter()
            .flat_map(|f| [f["arquivo"].as_str(), f["arquivo_base"].as_str()])
            .flatten()
            .collect();
        for a in antigos.iter().filter(|a| a.starts_with("stems/") && !em_uso.contains(a.as_str())) {
            let _ = std::fs::remove_file(self.pasta.join(a));
        }
        Ok(())
    }

    /// Refaz os descontos a partir dos originais. Devolve avisos para a pessoa.
    fn recalcular(&mut self) -> Result<Vec<String>, String> {
        let mut avisos = Vec::new();
        let mut extras = Vec::new();
        for (i, f) in self.faixas.iter().enumerate() {
            if marca(f, "extra") && marca(f, "descontar") {
                extras.push((i, ler(&self.pasta.join(original(self.pasta, f)?))?));
            }
        }
        // a mais forte é a dona do que se repete nas outras
        extras.sort_by(|a, b| energia(&b.1).total_cmp(&energia(&a.1)));

        for k in 0..extras.len() {
            let (donas, resto) = extras.split_at_mut(k);
            let (i, x) = &mut resto[0];
            let antes = energia(x);
            let mut maior = (0.0, 0);
            for (j, dona) in donas.iter() {
                let ganhos = presenca(x, dona, 1.5);
                let tirada = subtrair(x, dona, &ganhos);
                if tirada > maior.0 {
                    maior = (tirada, *j);
                }
            }
            if maior.0 > 0.5 * antes {
                let (esta, dona) = (nome_da(&self.faixas[*i]), nome_da(&self.faixas[maior.1]));
                avisos.push(format!(
                    "a maior parte do som de \"{esta}\" já estava em \"{dona}\" e ficou só lá, para não tocar dobrado."
                ));
            }
            let (i, x) = (*i, x.clone());
            self.trocar(i, &x, maior.0 > 0.01 * antes)?;
        }

        for i in 0..self.faixas.len() {
            let f = &self.faixas[i];
            if marca(f, "extra") || !ONDE_VAZA.contains(&f["id"].as_str().unwrap_or("")) {
                continue;
            }
            // na maioria das músicas uma das duas não tem nada a descontar e fica como está
            let mut alvo = ler(&self.pasta.join(original(self.pasta, f)?))?;
            let mut mudou = false;
            for (j, x) in &extras {
                if marca(&self.faixas[*j], "embutida") {
                    continue;
                }
                let ganhos = presenca(&alvo, x, 1.2);
                let previsto: f64 = energia(x);
                let mut teste = alvo.clone();
                if subtrair(&mut teste, x, &ganhos) > 0.02 * previsto {
                    alvo = teste;
                    mudou = true;
                }
            }
            self.trocar(i, &alvo, mudou)?;
        }
        Ok(avisos)
    }

    /// Aponta a faixa para o resultado do desconto, ou de volta para o original.
    fn trocar(&mut self, i: usize, x: &[f32], mudou: bool) -> Result<(), String> {
        let base = original(self.pasta, &self.faixas[i])?;
        if mudou {
            let id = slug(self.faixas[i]["id"].as_str().unwrap_or("faixa"));
            let novo = self.gravar(&format!("{id}-ajustada"), x)?;
            self.faixas[i]["arquivo"] = novo.into();
            self.faixas[i]["arquivo_base"] = base.into();
        } else {
            self.faixas[i]["arquivo"] = base.into();
            if let Some(o) = self.faixas[i].as_object_mut() {
                o.remove("arquivo_base");
            }
        }
        Ok(())
    }

    fn achar(&self, id: &str) -> Result<usize, String> {
        self.faixas
            .iter()
            .position(|f| f["id"] == id && marca(f, "extra"))
            .ok_or_else(|| "Essa faixa extra não está mais na música.".into())
    }
}

impl Drop for Obra<'_> {
    fn drop(&mut self) {
        for a in &self.gravados {
            let _ = std::fs::remove_file(self.pasta.join(a));
        }
    }
}

fn nome_valido(nome: &str) -> Result<String, String> {
    let n: String = nome.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if n.is_empty() { Err("Dê um nome para a faixa.".into()) } else { Ok(n) }
}

// ---------------------------------------------------------------- comandos
/// Põe faixas novas na música. Devolve avisos (o que foi ajustado sozinho).
pub fn adicionar(pasta: &Path, novas: &[Nova], descontar: bool) -> Result<Vec<String>, String> {
    let mut obra = Obra::abrir(pasta)?;
    let mut avisos = Vec::new();
    // a música inteira, para conferir o tempo das novas: soma das faixas do jeito que tocam
    let mut musica: Vec<f32> = Vec::new();
    for f in &obra.faixas {
        let x = ler(&pasta.join(f["arquivo"].as_str().unwrap_or("")))?;
        if x.len() > musica.len() {
            musica.resize(x.len(), 0.0);
        }
        musica.iter_mut().zip(&x).for_each(|(m, v)| *m += v);
    }
    let quadros = musica.len() / 2;
    for n in novas {
        let nome = nome_valido(&n.nome)?;
        let x = ler(&n.arquivo)?;
        let (desvio, igual) = achar_desvio(&musica, &x);
        if desvio.abs() > TAXA as i64 / 100 {
            let ms = desvio.abs() * 1000 / TAXA as i64;
            let como = if desvio < 0 { "adiantada" } else { "atrasada" };
            avisos.push(format!("\"{nome}\" foi {como} em {ms} ms para casar com a música."));
        }
        if igual < 0.04 {
            avisos.push(format!("não reconheci \"{nome}\" dentro desta música. Confira se o arquivo é o certo."));
        }
        let diferenca = (x.len() / 2) as f64 / SRC_RATE - quadros as f64 / SRC_RATE;
        if diferenca > 1.0 {
            avisos.push(format!("\"{nome}\" é {diferenca:.0} s mais longa que a música e foi cortada no fim."));
        }
        let raiz = format!("extra-{}", slug(&nome));
        let id = (1..)
            .map(|k| if k == 1 { raiz.clone() } else { format!("{raiz}-{k}") })
            .find(|id| obra.faixas.iter().all(|f| f["id"] != id.as_str()))
            .unwrap_or_default();
        let arquivo = obra.gravar(&id, &encaixar(&x, desvio, quadros))?;
        obra.faixas.push(json!({
            "id": id, "nome": nome, "arquivo": arquivo, "extra": true, "descontar": descontar,
        }));
    }
    avisos.extend(obra.recalcular()?);
    obra.concluir()?;
    Ok(avisos)
}

/// Tira uma faixa extra; o som dela volta para a faixa de onde saiu. O arquivo da faixa é
/// entregue a `descartar` (a Lixeira).
pub fn remover(
    pasta: &Path,
    id: &str,
    descartar: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let mut obra = Obra::abrir(pasta)?;
    let i = obra.achar(id)?;
    let f = obra.faixas.remove(i);
    let arquivo = original(pasta, &f)?;
    if marca(&f, "embutida") {
        // veio num .pitaya: "Outros" já chegou sem este som, então ele é somado de volta
        if let Some(k) = obra.faixas.iter().position(|f| f["id"] == "other") {
            let mut x = ler(&pasta.join(original(pasta, &obra.faixas[k])?))?;
            let volta = ler(&pasta.join(&arquivo))?;
            x.iter_mut().zip(&volta).for_each(|(a, b)| *a += b);
            let novo = obra.gravar("other-com-tudo", &x)?;
            obra.faixas[k]["arquivo"] = novo.into();
            if let Some(o) = obra.faixas[k].as_object_mut() {
                o.remove("arquivo_base");
            }
        }
    }
    obra.recalcular()?;
    // o resultado do desconto não interessa a ninguém; o original vai para a Lixeira
    let calculado = f["arquivo"].as_str().filter(|a| *a != arquivo).map(str::to_string);
    obra.concluir()?;
    if let Some(c) = calculado {
        let _ = std::fs::remove_file(pasta.join(c));
    }
    descartar(&pasta.join(arquivo))
}

pub fn renomear(pasta: &Path, id: &str, nome: &str) -> Result<(), String> {
    let mut obra = Obra::abrir(pasta)?;
    let i = obra.achar(id)?;
    obra.faixas[i]["nome"] = nome_valido(nome)?.into();
    obra.concluir()
}

/// Template para viajar no .pitaya: só com os arquivos que vão junto.
pub fn para_exportar(tpl: &mut Value) {
    for f in tpl["faixas"].as_array_mut().into_iter().flatten() {
        let descontada = marca(f, "extra") && marca(f, "descontar");
        if let Some(o) = f.as_object_mut() {
            o.remove("arquivo_base");
            if descontada {
                o.insert("embutida".into(), true.into());
            }
        }
    }
}

#[derive(Serialize)]
pub struct Sugestao {
    pub arquivo: String,
    pub nome: String,
}

/// Nome provável da faixa pelo nome do arquivo ("..._o_saxophone_saxophone.flac" -> "Sax").
/// Vale a última pista: o começo do arquivo é o título da música ("10 Super Sax").
pub fn sugerir(arquivo: &str) -> Sugestao {
    const PISTAS: [(&str, &str); 28] = [
        ("saxophone", "Sax"), ("sax", "Sax"), ("trumpet", "Trompete"), ("trompete", "Trompete"),
        ("trombone", "Trombone"), ("brass", "Metais"), ("metais", "Metais"), ("strings", "Cordas"),
        ("cordas", "Cordas"), ("violin", "Violino"), ("cello", "Violoncelo"), ("flute", "Flauta"),
        ("flauta", "Flauta"), ("wind", "Sopros"), ("sopros", "Sopros"), ("piano", "Piano"),
        ("keys", "Teclado"), ("teclado", "Teclado"), ("organ", "Órgão"), ("synth", "Sintetizador"),
        ("acoustic", "Violão"), ("violao", "Violão"), ("guitar", "Guitarra"), ("guitarra", "Guitarra"),
        ("back", "Backing vocal"), ("choir", "Coral"), ("percussion", "Percussão"), ("clarinet", "Clarinete"),
    ];
    let raiz = Path::new(arquivo).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let limpo = slug(&raiz);
    let achado = limpo
        .split('-')
        .rev()
        .find_map(|p| PISTAS.iter().find(|(k, _)| p == *k || p.strip_suffix('s') == Some(*k)));
    let nome = match achado {
        Some((_, n)) => n.to_string(),
        None => raiz.replace('_', " ").trim().chars().take(24).collect::<String>().trim().to_string(),
    };
    Sugestao { arquivo: arquivo.to_string(), nome }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::decode::teste_util::{escrever_wav, PastaTemp};

    /// Ruído filtrado, diferente para cada semente: parecido com música para a correlação.
    fn som(semente: u32, quadros: usize, vol: f32) -> Vec<f32> {
        let mut s = semente.wrapping_mul(2654435761) | 1;
        let mut ant = 0.0f32;
        (0..quadros)
            .flat_map(|_| {
                s ^= s << 13;
                s ^= s >> 17;
                s ^= s << 5;
                ant = 0.6 * ant + 0.4 * (s as f32 / u32::MAX as f32 * 2.0 - 1.0);
                [ant * vol, ant * vol * 0.8]
            })
            .collect()
    }
    fn soma(a: &[f32], b: &[f32]) -> Vec<f32> {
        a.iter().zip(b).map(|(x, y)| x + y).collect()
    }
    fn db(a: &[f32]) -> f64 {
        10.0 * (energia(a) / a.len() as f64 + 1e-12).log10()
    }
    fn dif_db(a: &[f32], b: &[f32]) -> f64 {
        assert_eq!(a.len(), b.len());
        db(&a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>())
    }
    fn ler_faixa(p: &Path, id: &str) -> Vec<f32> {
        let t = ler_json(p).unwrap();
        let f = t["faixas"].as_array().unwrap().iter().find(|f| f["id"] == id).unwrap().clone();
        decodificar(&p.join(f["arquivo"].as_str().unwrap())).unwrap().0
    }
    fn arquivos(p: &Path) -> Vec<String> {
        let mut v: Vec<_> = std::fs::read_dir(p.join("stems")).unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        v.sort();
        v
    }
    const N: usize = 44100 * 12;

    /// Música com teclado + sax em "Outros". Devolve (raiz, pasta, teclado, sax).
    fn cenario(r: &str) -> (PastaTemp, PathBuf, Vec<f32>, Vec<f32>) {
        let raiz = PastaTemp::nova(r);
        let p = raiz.path().join("biblioteca").join("m");
        std::fs::create_dir_all(p.join("stems")).unwrap();
        let (teclado, sax) = (som(1, N, 0.3), som(2, N, 0.3));
        escrever_wav(&p.join("stems/drums.wav"), 2, 44100, &som(3, N, 0.3));
        escrever_wav(&p.join("stems/other.wav"), 2, 44100, &soma(&teclado, &sax));
        escrever_wav(&p.join("stems/vocals.wav"), 2, 44100, &som(4, N, 0.2));
        std::fs::write(p.join("template.json"), json!({"titulo": "M", "bpm": 120.0, "faixas": [
            {"id": "drums", "nome": "Bateria", "arquivo": "stems/drums.wav"},
            {"id": "other", "nome": "Outros", "arquivo": "stems/other.wav"},
            {"id": "vocals", "nome": "Voz", "arquivo": "stems/vocals.wav"}]}).to_string()).unwrap();
        (raiz, p, teclado, sax)
    }
    fn nova(raiz: &PastaTemp, nome: &str, taxa: u32, x: &[f32]) -> Nova {
        let arquivo = raiz.path().join(format!("{nome}.wav"));
        escrever_wav(&arquivo, 2, taxa, x);
        Nova { arquivo, nome: nome.into() }
    }
    fn apagar(p: &Path) -> Result<(), String> {
        std::fs::remove_file(p).map_err(|e| e.to_string())
    }

    #[test]
    fn flac_ida_e_volta() {
        let raiz = PastaTemp::nova("extras-flac");
        let x = som(9, 100_001, 0.9);
        gravar_flac(&raiz.path().join("a.flac"), &x).unwrap();
        let (y, taxa) = decodificar(&raiz.path().join("a.flac")).unwrap();
        assert_eq!((taxa, y.len()), (44100, x.len()));
        assert!(dif_db(&x, &y) < -90.0);
    }

    #[test]
    fn desconta_de_outros_e_devolve_ao_remover() {
        let (raiz, p, teclado, sax) = cenario("extras-desconto");
        let antes = arquivos(&p);
        let av = adicionar(&p, &[nova(&raiz, "Sax", 44100, &sax)], true).unwrap();
        assert!(av.is_empty(), "{av:?}");
        assert!(dif_db(&ler_faixa(&p, "other"), &teclado) < db(&sax) - 25.0, "sobrou sax em Outros");
        assert!(dif_db(&ler_faixa(&p, "extra-sax"), &sax) < -80.0);
        let t = ler_json(&p).unwrap();
        assert_eq!(t["faixas"][2]["arquivo"], "stems/vocals.wav", "a voz não tinha sax: fica igual");
        assert_eq!(t["faixas"][1]["arquivo_base"], "stems/other.wav");

        renomear(&p, "extra-sax", " Sax alto ").unwrap();
        assert_eq!(ler_json(&p).unwrap()["faixas"][3]["nome"], "Sax alto");
        assert!(renomear(&p, "other", "x").is_err() && renomear(&p, "extra-sax", " ").is_err());

        assert!(remover(&p, "drums", &apagar).is_err(), "só as extras podem sair");
        remover(&p, "extra-sax", &apagar).unwrap();
        assert_eq!(arquivos(&p), antes, "não pode sobrar arquivo");
        assert_eq!(ler_json(&p).unwrap()["faixas"].as_array().unwrap().len(), 3);
    }

    #[test]
    fn sem_desconto_nao_mexe_em_nada() {
        let (raiz, p, _, sax) = cenario("extras-sem");
        adicionar(&p, &[nova(&raiz, "Sax", 44100, &sax)], false).unwrap();
        assert_eq!(ler_json(&p).unwrap()["faixas"][1]["arquivo"], "stems/other.wav");
    }

    #[test]
    fn acerta_o_tempo_e_a_taxa() {
        let (raiz, p, teclado, sax) = cenario("extras-tempo");
        // 1105 quadros de silêncio no começo, como num MP3
        let mut tarde = vec![0.0; 1105 * 2];
        tarde.extend(&sax);
        let av = adicionar(&p, &[nova(&raiz, "Sax", 44100, &tarde)], true).unwrap();
        assert!(av.len() == 1 && av[0].contains("adiantada em 25 ms"), "{av:?}");
        assert_eq!(ler_faixa(&p, "extra-sax").len(), N * 2);
        assert!(dif_db(&ler_faixa(&p, "other"), &teclado) < db(&sax) - 25.0);
    }

    #[test]
    fn reamostra_48k_sem_perder_a_fase() {
        let tom = |taxa: f64, n: usize| -> Vec<f32> {
            (0..n).flat_map(|i| {
                let v = (i as f64 / taxa * std::f64::consts::TAU * 9000.0).sin() as f32 * 0.5;
                [v, -v]
            }).collect()
        };
        let y = reamostrar(&tom(48000.0, 48000), 48000);
        let certo = tom(44100.0, 44100);
        assert_eq!(y.len(), certo.len());
        assert!(dif_db(&y[2000..86000], &certo[2000..86000]) < -60.0);
    }

    #[test]
    fn o_que_se_repete_fica_so_na_mais_forte() {
        let (raiz, p, teclado, sax) = cenario("extras-repetida");
        // "Metais" é o próprio sax, mais baixo, e um pouco de trompete na segunda metade
        let mut metais: Vec<f32> = sax.iter().map(|v| v * 0.5).collect();
        let trompete = som(7, N, 0.02);
        metais.iter_mut().zip(&trompete).skip(N).for_each(|(m, t)| *m += t);
        let novas = [nova(&raiz, "Metais", 44100, &metais), nova(&raiz, "Sax", 44100, &sax)];
        let av = adicionar(&p, &novas, true).unwrap();
        assert!(av.iter().any(|a| a.contains("\"Metais\" já estava em \"Sax\"")), "{av:?}");
        assert!(db(&ler_faixa(&p, "extra-metais")[..N]) < db(&metais) - 25.0);
        assert!(dif_db(&ler_faixa(&p, "extra-sax"), &sax) < -80.0, "a mais forte fica inteira");
        assert!(dif_db(&ler_faixa(&p, "other"), &teclado) < db(&sax) - 20.0);
        // sem o sax, os metais voltam a ser o que eram
        remover(&p, "extra-sax", &apagar).unwrap();
        assert!(dif_db(&ler_faixa(&p, "extra-metais"), &metais) < -80.0);
    }

    #[test]
    fn pelo_pitaya_vai_e_volta() {
        let (raiz, p, _, sax) = cenario("extras-pitaya");
        let inteira = ler_faixa(&p, "other");
        adicionar(&p, &[nova(&raiz, "Sax", 44100, &sax)], true).unwrap();
        let arq = raiz.path().join("m.pitaya");
        crate::pacote::exportar(&p, &[], &arq).unwrap();
        let q = crate::pacote::importar(&arq, &raiz.path().join("outra"), slug, None).unwrap();
        assert_eq!(arquivos(&q).len(), 4, "o original de Outros não viaja");
        assert_eq!(ler_faixa(&q, "other"), ler_faixa(&p, "other"));
        let t = ler_json(&q).unwrap();
        assert!(t["faixas"][1].get("arquivo_base").is_none());

        // outra extra no computador novo não desconta o sax pela segunda vez
        adicionar(&q, &[nova(&raiz, "Pad", 44100, &som(8, N, 0.1))], true).unwrap();
        assert!(dif_db(&ler_faixa(&q, "other"), &ler_faixa(&p, "other")) < -60.0);
        remover(&q, "extra-sax", &apagar).unwrap();
        assert!(dif_db(&ler_faixa(&q, "other"), &inteira) < db(&sax) - 25.0);
    }

    #[test]
    fn erro_no_meio_nao_estraga_a_musica() {
        let (raiz, p, _, sax) = cenario("extras-erro");
        let (antes, tpl) = (arquivos(&p), std::fs::read(p.join("template.json")).unwrap());
        let ruim = raiz.path().join("ruim.flac");
        std::fs::write(&ruim, "nada").unwrap();
        let novas = [nova(&raiz, "Sax", 44100, &sax), Nova { arquivo: ruim, nome: "Metais".into() }];
        assert!(adicionar(&p, &novas, true).is_err());
        assert_eq!(arquivos(&p), antes);
        assert_eq!(std::fs::read(p.join("template.json")).unwrap(), tpl);
    }

    #[test]
    fn nome_pelo_arquivo() {
        let n = |a: &str| sugerir(a).nome;
        assert_eq!(n("C:/x/20261221-10-super-sax_o_brass_brass.flac"), "Metais");
        assert_eq!(n("C:/x/20261221-10-super-sax_o_saxophone_saxophone.flac"), "Sax");
        assert_eq!(n("musica_strings.mp3"), "Cordas");
        assert_eq!(n("Pad_base.wav"), "Pad base");
    }

    /// Com arquivos de verdade: PITAYA_REAL=<pasta com stems e template.json> e
    /// PITAYA_EXTRAS=<nome=arquivo;nome=arquivo>. Mexe na pasta: use uma cópia.
    #[test]
    #[ignore]
    fn musica_real() {
        let p = PathBuf::from(std::env::var("PITAYA_REAL").unwrap());
        let novas: Vec<Nova> = std::env::var("PITAYA_EXTRAS").unwrap().split(';')
            .map(|x| x.split_once('=').unwrap())
            .map(|(n, a)| Nova { arquivo: a.into(), nome: n.into() })
            .collect();
        let antes = ler_faixa(&p, "other");
        let t = std::time::Instant::now();
        println!("avisos: {:#?}", adicionar(&p, &novas, true).unwrap());
        println!("tempo: {:?}", t.elapsed());
        if let Ok(arq) = std::env::var("PITAYA_SAIDA") {
            crate::pacote::exportar(&p, &[], Path::new(&arq)).unwrap();
        }
        println!("Outros: {:.1} dB -> {:.1} dB", db(&antes), db(&ler_faixa(&p, "other")));
        for f in ler_json(&p).unwrap()["faixas"].as_array().unwrap() {
            println!("{f}");
        }
    }
}
