//! Saídas de áudio (cpal: WASAPI no Windows, PulseAudio/PipeWire no Linux). Os streams vivem numa thread própria,
//! porque `cpal::Stream` não pode ser movido entre threads.
//!
//! A saída principal (a padrão do Windows ao abrir o app) está sempre aberta e chama o
//! `Renderer`. As outras só abrem quando algum som é mandado para elas (ver `rotas.rs`).

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, StreamTrait};
use serde::{Deserialize, Serialize};

use crate::mixer::{Barras, Cmd, Renderer, Shared};
use crate::rotas::{Anel, Destino, Leitor, Roteador, FOLGA_S};

/// Para onde vai um som. Sem `dispositivo` = saída principal.
#[derive(Deserialize, Clone, PartialEq, Default)]
pub struct DestinoPedido {
    pub dispositivo: Option<String>,
    pub canal: usize,
    pub mono: bool,
}

#[derive(Deserialize)]
pub struct AtrasoPedido {
    pub dispositivo: Option<String>,
    pub ms: f64,
}

#[derive(Deserialize, Default)]
pub struct Pedido {
    pub faixas: Vec<DestinoPedido>,
    pub metronomo: DestinoPedido,
    pub guia: DestinoPedido,
    pub atrasos: Vec<AtrasoPedido>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Saida {
    pub nome: String,
    pub canais: usize,
    pub principal: bool,
}

/// Nova configuração, trocada de uma vez só dentro da thread de áudio.
struct Config {
    roteador: Roteador,
    barras: Barras,
}

type Resposta = Sender<Vec<String>>;

pub struct Engine {
    tx: Sender<Cmd>,
    controle: Sender<(Pedido, Resposta)>,
    principal: Principal,
    pub shared: Arc<Shared>,
}

#[derive(Clone)]
struct Principal {
    nome: String,
    canais: usize,
    taxa: f64,
}

impl Engine {
    pub fn start() -> Result<Engine, String> {
        let (tx, rx) = channel::<Cmd>();
        let (controle, pedidos) = channel::<(Pedido, Resposta)>();
        let shared = Arc::new(Shared::new());
        let (pronto_tx, pronto_rx) = channel::<Result<Principal, String>>();
        let sh = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("pitaya-audio".into())
            .spawn(move || {
                let (cfg_tx, cfg_rx) = channel::<Config>();
                match abrir_principal(rx, cfg_rx, Arc::clone(&sh)) {
                    Ok((_mantem_vivo, principal)) => {
                        let _ = pronto_tx.send(Ok(principal.clone()));
                        let mut abertas = HashMap::new();
                        while let Ok((pedido, resposta)) = pedidos.recv() {
                            let _ = resposta.send(aplicar(&pedido, &principal, &mut abertas, &cfg_tx, &sh));
                        }
                        // o app solta o motor só ao fechar; até lá o som continua
                        loop {
                            std::thread::park();
                        }
                    }
                    Err(e) => {
                        let _ = pronto_tx.send(Err(e));
                    }
                }
            })
            .map_err(|e| format!("Não consegui iniciar a thread de áudio: {e}"))?;
        let principal = pronto_rx
            .recv()
            .map_err(|e| format!("A thread de áudio parou: {e}"))??;
        Ok(Engine { tx, controle, principal, shared })
    }

    pub fn send(&self, cmd: Cmd) -> Result<(), String> {
        self.tx
            .send(cmd)
            .map_err(|_| "O motor de áudio parou.".to_string())
    }

    pub fn sender(&self) -> Sender<Cmd> {
        self.tx.clone()
    }

    /// Aplica as saídas escolhidas. Devolve avisos (ex.: saída desconectada).
    pub fn definir_saidas(&self, pedido: Pedido) -> Result<Vec<String>, String> {
        let parou = |_| "O motor de áudio parou.".to_string();
        let (tx, rx) = channel();
        self.controle.send((pedido, tx)).map_err(|_| parou(()))?;
        rx.recv().map_err(|_| parou(()))
    }

    /// Saídas do computador, com a principal na frente.
    pub fn saidas(&self) -> Vec<Saida> {
        let p = &self.principal;
        let mut v = vec![Saida { nome: p.nome.clone(), canais: p.canais, principal: true }];
        for a in placa::listar() {
            if v.iter().all(|s| s.nome != a.nome) {
                v.push(Saida { nome: a.nome, canais: a.canais, principal: false });
            }
        }
        v
    }
}

// --------------------------------------------------------- escolher saídas
struct Secundaria {
    _stream: placa::Som,
    anel: Arc<Anel>,
    viva: Arc<AtomicBool>,
}

fn aplicar(
    pedido: &Pedido,
    principal: &Principal,
    abertas: &mut HashMap<String, Secundaria>,
    cfg: &Sender<Config>,
    shared: &Arc<Shared>,
) -> Vec<String> {
    let mut avisos = Vec::new();
    let nome_de = |d: &DestinoPedido| d.dispositivo.clone().filter(|n| *n != principal.nome);
    // aparelhos em uso, sem repetir (a posição aqui + 1 é o número dele no roteador)
    let mut nomes: Vec<String> = Vec::new();
    for d in pedido.faixas.iter().chain([&pedido.metronomo, &pedido.guia]) {
        if let Some(n) = nome_de(d) {
            if !nomes.contains(&n) {
                nomes.push(n);
            }
        }
    }
    abertas.retain(|n, s| nomes.contains(n) && s.viva.load(Ordering::Relaxed));
    nomes.retain(|n| {
        if abertas.contains_key(n) {
            return true;
        }
        match abrir_secundaria(n, principal.taxa, shared) {
            Ok(s) => {
                abertas.insert(n.clone(), s);
                true
            }
            Err(e) => {
                avisos.push(format!("{e} Os sons mandados para ela ficam mudos."));
                false
            }
        }
    });

    let canais: Vec<usize> =
        std::iter::once(principal.canais).chain(nomes.iter().map(|n| abertas[n].anel.canais)).collect();
    let mut destinos: Vec<Option<Destino>> = Vec::new();
    let mut barra = |d: &DestinoPedido| {
        let aparelho = match nome_de(d) {
            None => Some(0),
            Some(n) => nomes.iter().position(|x| *x == n).map(|i| i + 1),
        };
        // canal que não existe mais (ex.: 5.1 virou estéreo) também fica mudo
        let destino = aparelho
            .map(|aparelho| Destino { aparelho, canal: d.canal, mono: d.mono })
            .filter(|x| d.canal + if d.mono || canais[x.aparelho] == 1 { 1 } else { 2 } <= canais[x.aparelho]);
        if aparelho.is_some() && destino.is_none() {
            avisos.push("Um canal escolhido não existe mais nesta saída. O som dele fica mudo.".into());
        }
        destinos.iter().position(|x| *x == destino).unwrap_or_else(|| {
            destinos.push(destino);
            destinos.len() - 1
        })
    };
    let faixas = pedido.faixas.iter().map(&mut barra).collect();
    let metronomo = barra(&pedido.metronomo);
    let guia = barra(&pedido.guia);
    avisos.dedup();

    // as secundárias já tocam FOLGA_S depois: o principal espera o mesmo tanto
    let atrasos: Vec<usize> = std::iter::once(None)
        .chain(nomes.iter().map(Some))
        .map(|n| {
            let ms = pedido
                .atrasos
                .iter()
                .find(|a| a.dispositivo.as_ref().filter(|x| **x != principal.nome) == n)
                .map_or(0.0, |a| a.ms.clamp(0.0, 1000.0));
            let base = if n.is_none() && !nomes.is_empty() { FOLGA_S } else { 0.0 };
            ((ms / 1000.0 + base) * principal.taxa).round() as usize
        })
        .collect();
    let aneis = nomes.iter().map(|n| Arc::clone(&abertas[n].anel)).collect();
    let roteador = Roteador::novo(principal.canais, aneis, &destinos, &atrasos);
    let _ = cfg.send(Config { roteador, barras: Barras { faixas, metronomo, guia } });
    avisos
}

// ------------------------------------------------------------ aparelhos
/// Saídas de som do sistema. No Windows (e se o Linux não tiver PulseAudio/PipeWire), pela
/// cpal, como na versão aprovada. No Linux, pelo PulseAudio: cada saída aparece uma vez,
/// com o nome que o sistema mostra, e uma saída escolhida nunca é desviada para outra.
mod placa {
    use super::abrir_stream;
    use cpal::traits::{DeviceTrait, HostTrait};

    pub struct Aparelho {
        pub nome: String,
        pub canais: usize,
        pub taxa: f64,
        tipo: Tipo,
    }

    enum Tipo {
        Cpal(cpal::Device, cpal::SupportedStreamConfig),
        #[cfg(target_os = "linux")]
        Pulso(Option<String>),
    }

    pub enum Som {
        Cpal(#[allow(dead_code)] cpal::Stream),
        #[cfg(target_os = "linux")]
        Pulso(#[allow(dead_code)] super::pulso::Som),
    }

    #[cfg(target_os = "linux")]
    fn do_pulso(s: super::pulso::Sink, padrao: bool) -> Aparelho {
        let nome_sistema = (!padrao).then(|| s.nome.clone());
        Aparelho { nome: s.descricao, canais: s.canais, taxa: s.taxa, tipo: Tipo::Pulso(nome_sistema) }
    }

    fn do_cpal(d: cpal::Device) -> Option<Aparelho> {
        let c = d.default_output_config().ok()?;
        let nome = d.name().ok()?;
        Some(Aparelho { nome, canais: c.channels() as usize, taxa: c.sample_rate().0 as f64, tipo: Tipo::Cpal(d, c) })
    }

    /// A saída padrão do sistema (a principal).
    pub fn padrao() -> Result<Aparelho, String> {
        #[cfg(target_os = "linux")]
        if let Ok((lista, Some(p))) = super::pulso::saidas() {
            if let Some(s) = lista.into_iter().find(|s| s.nome == p) {
                return Ok(do_pulso(s, true));
            }
        }
        let d = cpal::default_host()
            .default_output_device()
            .ok_or_else(|| "Nenhuma saída de áudio encontrada.".to_string())?;
        let c = d
            .default_output_config()
            .map_err(|e| format!("Não consegui ler a configuração da saída de áudio: {e}"))?;
        let nome = d.name().unwrap_or_else(|_| "Saída padrão".into());
        Ok(Aparelho { nome, canais: c.channels() as usize, taxa: c.sample_rate().0 as f64, tipo: Tipo::Cpal(d, c) })
    }

    pub fn listar() -> Vec<Aparelho> {
        #[cfg(target_os = "linux")]
        if let Ok((lista, _)) = super::pulso::saidas() {
            return lista.into_iter().map(|s| do_pulso(s, false)).collect();
        }
        cpal::default_host().output_devices().into_iter().flatten().filter_map(do_cpal).collect()
    }

    pub fn achar(nome: &str) -> Result<Aparelho, String> {
        #[cfg(target_os = "linux")]
        if let Ok((lista, _)) = super::pulso::saidas() {
            return lista
                .into_iter()
                .find(|s| s.descricao == nome)
                .map(|s| do_pulso(s, false))
                .ok_or_else(|| format!("A saída \"{nome}\" não está conectada."));
        }
        cpal::default_host()
            .output_devices()
            .map_err(|e| format!("Não consegui listar as saídas de áudio: {e}."))?
            .find(|d| d.name().is_ok_and(|n| n == nome))
            .and_then(do_cpal)
            .ok_or_else(|| format!("A saída \"{nome}\" não está conectada."))
    }

    /// Começa a tocar: `gerar` preenche cada bloco (f32, todos os canais intercalados).
    pub fn tocar(
        a: &Aparelho,
        _fixa: bool,
        gerar: impl FnMut(&mut [f32]) + Send + 'static,
        mut erro: impl FnMut(String) + Send + 'static,
    ) -> Result<Som, String> {
        match &a.tipo {
            Tipo::Cpal(d, c) => {
                let s = abrir_stream(d, c, gerar, move |e| erro(e.to_string()))
                    .map_err(|e| if _fixa { format!("Saída \"{}\": {e}.", a.nome) } else { e })?;
                Ok(Som::Cpal(s))
            }
            #[cfg(target_os = "linux")]
            Tipo::Pulso(sink) => {
                super::pulso::tocar(sink.clone(), a.canais, a.taxa as u32, gerar, erro).map(Som::Pulso)
            }
        }
    }
}

// ------------------------------------------------------- PulseAudio (Linux)
#[cfg(target_os = "linux")]
mod pulso {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use std::sync::Arc;
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    use libpulse_binding as pa;
    use pa::callbacks::ListResult;
    use pa::context::{Context, FlagSet as CtxFlags, State as CtxState};
    use pa::def::BufferAttr;
    use pa::mainloop::standard::Mainloop;
    use pa::sample::{Format, Spec};
    use pa::stream::{FlagSet, SeekMode, State, Stream};
    use std::cell::RefCell;
    use std::rc::Rc;

    pub struct Sink {
        /// Nome interno (alsa_output...): é por ele que se abre a saída.
        pub nome: String,
        /// Nome que o sistema mostra ("Áudio interno Estéreo analógico").
        pub descricao: String,
        pub canais: usize,
        pub taxa: f64,
    }

    fn girar(ml: &mut Mainloop, ms: u64) -> Result<(), String> {
        let f = |e: pa::error::PAErr| e.to_string().unwrap_or_else(|| "erro de som".into());
        ml.prepare(Some(pa::time::MicroSeconds(ms * 1000))).map_err(f)?;
        ml.poll().map_err(f)?;
        ml.dispatch().map_err(f)?;
        Ok(())
    }

    fn conectar() -> Result<(Mainloop, Context), String> {
        let mut ml = Mainloop::new().ok_or("sem PulseAudio")?;
        let mut ctx = Context::new(&ml, "Pitaya Editor").ok_or("sem PulseAudio")?;
        ctx.connect(None, CtxFlags::NOAUTOSPAWN, None).map_err(|e| format!("sem servidor de som: {e}"))?;
        let fim = Instant::now() + Duration::from_secs(3);
        loop {
            girar(&mut ml, 20)?;
            match ctx.get_state() {
                CtxState::Ready => return Ok((ml, ctx)),
                CtxState::Failed | CtxState::Terminated => return Err("sem servidor de som".into()),
                _ if Instant::now() > fim => return Err("o servidor de som não respondeu".into()),
                _ => {}
            }
        }
    }

    /// Saídas do sistema e o nome interno da padrão.
    pub fn saidas() -> Result<(Vec<Sink>, Option<String>), String> {
        let (mut ml, ctx) = conectar()?;
        let lista: Rc<RefCell<Option<Vec<Sink>>>> = Rc::default();
        let padrao: Rc<RefCell<Option<Option<String>>>> = Rc::default();
        let (l, juntando) = (Rc::clone(&lista), RefCell::new(Vec::new()));
        ctx.introspect().get_sink_info_list(move |r| match r {
            ListResult::Item(s) => juntando.borrow_mut().push(Sink {
                nome: s.name.as_deref().unwrap_or("").to_string(),
                descricao: s.description.as_deref().unwrap_or("Saída de som").to_string(),
                canais: s.sample_spec.channels as usize,
                taxa: s.sample_spec.rate as f64,
            }),
            ListResult::End | ListResult::Error => *l.borrow_mut() = Some(juntando.take()),
        });
        let p = Rc::clone(&padrao);
        ctx.introspect().get_server_info(move |i| {
            *p.borrow_mut() = Some(i.default_sink_name.as_deref().map(str::to_string));
        });
        let fim = Instant::now() + Duration::from_secs(3);
        while lista.borrow().is_none() || padrao.borrow().is_none() {
            if Instant::now() > fim {
                return Err("o servidor de som não respondeu".into());
            }
            girar(&mut ml, 20)?;
        }
        let mut v = lista.take().unwrap_or_default();
        // duas saídas com o mesmo nome na tela: acrescenta o nome interno para diferenciar
        let nomes: Vec<String> = v.iter().map(|s| s.descricao.clone()).collect();
        for s in &mut v {
            if nomes.iter().filter(|n| **n == s.descricao).count() > 1 {
                s.descricao = format!("{} ({})", s.descricao, s.nome);
            }
        }
        Ok((v, padrao.take().flatten()))
    }

    /// Saída tocando numa thread própria. Ao ser solta, para.
    pub struct Som {
        parar: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl Drop for Som {
        fn drop(&mut self) {
            self.parar.store(true, Ordering::Relaxed);
            if let Some(t) = self.thread.take() {
                let _ = t.join();
            }
        }
    }

    /// `sink` None = a padrão do sistema (acompanha se ela mudar). Com nome, a saída nunca é
    /// desviada: se o aparelho sumir, o som dele para e `erro` avisa.
    pub fn tocar(
        sink: Option<String>,
        canais: usize,
        taxa: u32,
        mut gerar: impl FnMut(&mut [f32]) + Send + 'static,
        mut erro: impl FnMut(String) + Send + 'static,
    ) -> Result<Som, String> {
        let parar = Arc::new(AtomicBool::new(false));
        let (pronto_tx, pronto_rx) = channel::<Result<(), String>>();
        let p = Arc::clone(&parar);
        let thread = std::thread::Builder::new()
            .name("pitaya-saida".into())
            .spawn(move || {
                let (mut ml, mut ctx, mut stream) = match abrir(sink.as_deref(), canais, taxa) {
                    Ok(x) => x,
                    Err(e) => {
                        let _ = pronto_tx.send(Err(e));
                        return;
                    }
                };
                let _ = pronto_tx.send(Ok(()));
                let mut bloco: Vec<f32> = Vec::with_capacity(16384);
                let mut bytes: Vec<u8> = Vec::with_capacity(65536);
                while !p.load(Ordering::Relaxed) {
                    if let Err(e) = girar(&mut ml, 5) {
                        erro(e);
                        break;
                    }
                    if !ctx.get_state().is_good() {
                        erro("o servidor de som parou".into());
                        break;
                    }
                    match stream.get_state() {
                        State::Ready => {}
                        State::Failed | State::Terminated => {
                            erro("a saída foi desconectada".into());
                            break;
                        }
                        _ => continue,
                    }
                    let n = stream.writable_size().unwrap_or(0) / (4 * canais);
                    if n == 0 {
                        continue;
                    }
                    bloco.clear();
                    bloco.resize(n * canais, 0.0);
                    gerar(&mut bloco);
                    bytes.clear();
                    bytes.extend(bloco.iter().flat_map(|v| v.to_ne_bytes()));
                    if stream.write_copy(&bytes, 0, SeekMode::Relative).is_err() {
                        erro("não consegui tocar".into());
                        break;
                    }
                }
                let _ = stream.disconnect();
                ctx.disconnect();
            })
            .map_err(|e| format!("Não consegui iniciar a saída de som: {e}"))?;
        match pronto_rx.recv() {
            Ok(Ok(())) => Ok(Som { parar, thread: Some(thread) }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(format!("Não consegui abrir a saída de som: {e}"))
            }
            Err(_) => Err("A saída de som parou ao abrir.".into()),
        }
    }

    fn abrir(sink: Option<&str>, canais: usize, taxa: u32) -> Result<(Mainloop, Context, Stream), String> {
        let (mut ml, mut ctx) = conectar()?;
        let spec = Spec { format: Format::FLOAT32NE, channels: canais as u8, rate: taxa };
        if !spec.is_valid() {
            return Err(format!("formato inválido ({canais} canais, {taxa} Hz)"));
        }
        let mut mapa = pa::channelmap::Map::default();
        // placas com mais de 2 canais: canais numerados, sem o sistema misturar nada
        let mapa = if canais > 2 {
            mapa.init_auto(canais as u8, pa::channelmap::MapDef::Aux);
            Some(&mapa)
        } else {
            None
        };
        let mut s = Stream::new(&mut ctx, "Ensaio", &spec, mapa).ok_or("não consegui criar a saída")?;
        let q = (4 * canais) as u32;
        let attr = BufferAttr {
            maxlength: u32::MAX,
            tlength: taxa / 25 * q, // 40 ms: Play e Pausa respondem na hora
            prebuf: 0,
            minreq: taxa / 200 * q,
            fragsize: u32::MAX,
        };
        let mut flags = FlagSet::ADJUST_LATENCY;
        if sink.is_some() {
            flags |= FlagSet::DONT_MOVE;
        }
        if canais > 2 {
            flags |= FlagSet::NO_REMAP_CHANNELS | FlagSet::NO_REMIX_CHANNELS;
        }
        s.connect_playback(sink, Some(&attr), flags, None, None)
            .map_err(|e| format!("não consegui abrir a saída: {e}"))?;
        let fim = Instant::now() + Duration::from_secs(3);
        loop {
            girar(&mut ml, 10)?;
            match s.get_state() {
                State::Ready => return Ok((ml, ctx, s)),
                State::Failed | State::Terminated => return Err("a saída recusou o som".into()),
                _ if Instant::now() > fim => return Err("a saída não respondeu".into()),
                _ => {}
            }
        }
    }
}

// ---------------------------------------------------------------- streams
/// Monta o stream (cpal) no formato nativo da placa; `gerar` recebe o bloco em f32 já com todos os canais.
fn abrir_stream(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    gerar: impl FnMut(&mut [f32]) + Send + 'static,
    erro: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<cpal::Stream, String> {
    fn montar<T>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mut gerar: impl FnMut(&mut [f32]) + Send + 'static,
        erro: impl FnMut(cpal::StreamError) + Send + 'static,
    ) -> Result<cpal::Stream, cpal::BuildStreamError>
    where
        T: cpal::SizedSample + cpal::FromSample<f32> + Send + 'static,
    {
        let mut bloco: Vec<f32> = Vec::with_capacity(32768);
        device.build_output_stream(
            config,
            move |dados: &mut [T], _: &cpal::OutputCallbackInfo| {
                bloco.resize(dados.len(), 0.0);
                gerar(&mut bloco);
                converter(&bloco, dados);
            },
            erro,
            None,
        )
    }
    let c = config.config();
    let stream = match config.sample_format() {
        cpal::SampleFormat::F32 => montar::<f32>(device, &c, gerar, erro),
        cpal::SampleFormat::I16 => montar::<i16>(device, &c, gerar, erro),
        cpal::SampleFormat::U16 => montar::<u16>(device, &c, gerar, erro),
        cpal::SampleFormat::I32 => montar::<i32>(device, &c, gerar, erro),
        outro => return Err(format!("Formato de áudio não suportado: {outro:?}")),
    }
    .map_err(|e| format!("Não consegui abrir a saída de áudio: {e}"))?;
    stream.play().map_err(|e| format!("Não consegui iniciar a saída de áudio: {e}"))?;
    Ok(stream)
}

fn converter<T: cpal::Sample + cpal::FromSample<f32>>(bloco: &[f32], dados: &mut [T]) {
    for (d, v) in dados.iter_mut().zip(bloco) {
        *d = T::from_sample(*v);
    }
}

fn abrir_principal(
    rx: Receiver<Cmd>,
    cfg: Receiver<Config>,
    shared: Arc<Shared>,
) -> Result<(placa::Som, Principal), String> {
    let aparelho = placa::padrao()?;
    let principal = Principal { nome: aparelho.nome.clone(), canais: aparelho.canais, taxa: aparelho.taxa };
    let mut renderer = Renderer::new(rx, shared, principal.taxa);
    let tudo = Destino { aparelho: 0, canal: 0, mono: false };
    let mut roteador = Roteador::novo(principal.canais, vec![], &[Some(tudo)], &[0]);
    let canais = principal.canais;
    let mut som: Vec<f32> = Vec::with_capacity(65536);
    let gerar = move |bloco: &mut [f32]| {
        while let Ok(c) = cfg.try_recv() {
            roteador = c.roteador;
            renderer.definir_barras(c.barras);
        }
        som.resize(bloco.len() / canais * 2 * roteador.barras(), 0.0);
        renderer.render_barras(&mut som, roteador.barras());
        bloco.copy_from_slice(roteador.processar(&som));
    };
    let stream = placa::tocar(&aparelho, false, gerar, |e| eprintln!("[Pitaya] erro de áudio: {e}"))?;
    Ok((stream, principal))
}

fn abrir_secundaria(nome: &str, taxa_principal: f64, shared: &Arc<Shared>) -> Result<Secundaria, String> {
    let aparelho = placa::achar(nome)?;
    let anel = Arc::new(Anel::novo(aparelho.canais, taxa_principal as usize));
    let mut leitor = Leitor::novo(Arc::clone(&anel), taxa_principal, aparelho.taxa);
    let viva = Arc::new(AtomicBool::new(true));
    let (v, sh) = (Arc::clone(&viva), Arc::clone(shared));
    let erro = move |e: String| {
        eprintln!("[Pitaya] uma saída parou: {e}");
        v.store(false, Ordering::Relaxed);
        sh.avisar_saida_caiu();
    };
    let _stream = placa::tocar(&aparelho, true, move |b| leitor.ler(b), erro)
        .map_err(|e| format!("Saída \"{nome}\": {e}."))?;
    Ok(Secundaria { _stream, anel, viva })
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn converte_para_inteiros() {
        let bloco = [1.0, -1.0, 0.0, 0.0];
        let mut i16s = [0i16; 4];
        converter(&bloco, &mut i16s);
        assert_eq!(i16s[0], i16::MAX);
        assert!(i16s[1] <= -i16::MAX);
        assert_eq!(i16s[2], 0);

        let mut u16s = [0u16; 4];
        converter(&bloco, &mut u16s);
        assert_eq!(u16s[2], 32768, "silêncio em U16 é o meio da escala");
        assert!(u16s[0] > 65000 && u16s[1] < 100);

        let mut i32s = [0i32; 4];
        converter(&bloco, &mut i32s);
        assert!(i32s[0] > i32::MAX / 2 && i32s[1] < i32::MIN / 2);
    }

    fn para(nome: Option<&str>, canal: usize, mono: bool) -> DestinoPedido {
        DestinoPedido { dispositivo: nome.map(Into::into), canal, mono }
    }

    #[test]
    fn aplicar_junta_destinos_iguais_e_silencia_o_que_nao_existe() {
        let p = Principal { nome: "Caixa".into(), canais: 2, taxa: 48000.0 };
        let (tx, rx) = channel();
        let pedido = Pedido {
            faixas: vec![para(None, 0, false), para(Some("Caixa"), 0, false), para(None, 2, false)],
            metronomo: para(None, 0, true),
            guia: para(Some("saída que não existe"), 0, false),
            atrasos: vec![],
        };
        let avisos = aplicar(&pedido, &p, &mut HashMap::new(), &tx, &Arc::new(Shared::new()));
        let c = rx.try_recv().unwrap();
        assert_eq!(c.barras.faixas, [0, 0, 1], "a principal pelo nome é a mesma barra");
        assert_eq!((c.barras.metronomo, c.barras.guia), (2, 1), "canal 3 e saída ausente: barra muda");
        assert_eq!(avisos.len(), 2, "{avisos:?}");
        assert!(avisos[0].contains("não está conectada"));
    }

    /// Precisa de placa de som: rode no PC com `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn motor_abre_a_saida_real() {
        let motor = Engine::start().expect("sem saída de áudio");
        motor.send(Cmd::Pause).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!motor.shared.playing());
    }

    /// Troca as saídas com a música (muda) tocando: o tempo não pode parar nem pular.
    #[test]
    #[ignore]
    fn trocar_saidas_tocando() {
        use crate::mixer::{Song, Track};
        let motor = Engine::start().expect("sem saída de áudio");
        let muda = Track { id: "a".into(), name: "a".into(), data: vec![0.0; 44100 * 2 * 20] };
        motor.send(Cmd::Load(Arc::new(Song::new(vec![muda], vec![], 0.0, 0)))).unwrap();
        motor.send(Cmd::Play { count_in: 0 }).unwrap();
        let ini = std::time::Instant::now();
        let outras: Vec<String> =
            motor.saidas().into_iter().filter(|s| !s.principal).map(|s| s.nome).collect();
        for k in 0..6 {
            let nome = outras.get(k % (outras.len() + 1)).map(String::as_str);
            let pedido = Pedido {
                faixas: vec![para(None, k % 2, true)],
                metronomo: para(nome, 0, false),
                atrasos: vec![AtrasoPedido { dispositivo: None, ms: 80.0 }],
                ..Default::default()
            };
            assert!(motor.definir_saidas(pedido).unwrap().is_empty());
            std::thread::sleep(std::time::Duration::from_millis(700));
            let dif = ini.elapsed().as_secs_f64() - motor.shared.position_s();
            println!("troca {k} para {nome:?}: diferença {:.0} ms", dif * 1000.0);
            assert!(motor.shared.playing() && dif.abs() < 0.3);
        }
        assert!(!motor.shared.saida_caiu());
    }

    /// Abre todas as saídas do PC juntas, em silêncio, e mede se a sincronia se mantém.
    #[test]
    #[ignore]
    fn todas_as_saidas_reais_em_sincronia() {
        let motor = Engine::start().expect("sem saída de áudio");
        for s in motor.saidas() {
            println!("{s:?}");
        }
        let p = motor.principal.clone();
        let mut abertas = HashMap::new();
        let mut faixas = Vec::new();
        let (tx, rx) = channel();
        for s in motor.saidas().iter().filter(|s| !s.principal) {
            faixas.push(para(Some(&s.nome), 0, false));
        }
        let pedido = Pedido { faixas, ..Default::default() };
        println!("avisos: {:?}", aplicar(&pedido, &p, &mut abertas, &tx, &motor.shared));
        // o próprio teste faz o papel do principal, no ritmo do relógio do PC
        let mut r = rx.recv().unwrap().roteador;
        let som = vec![0.0; 480 * 2 * r.barras()];
        let ini = std::time::Instant::now();
        let mut n = 0u32;
        while ini.elapsed().as_secs() < 30 {
            while ini.elapsed().as_secs_f64() > n as f64 * 480.0 / p.taxa {
                r.processar(&som);
                n += 1;
            }
            if n % 500 == 0 {
                for (nome, s) in &abertas {
                    println!("{:>3}s fila {:>5.1} ms  viva {}  {nome}", ini.elapsed().as_secs(),
                        s.anel.fila() as f64 / p.taxa * 1000.0, s.viva.load(Ordering::Relaxed));
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(abertas.values().all(|s| s.viva.load(Ordering::Relaxed)));
    }
}
