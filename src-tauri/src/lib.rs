// Pitaya - etapa 4: motor de áudio + vozes guia + editor de partes + "Preparar música".

mod decode;
mod extras;
mod library;
mod mixer;
mod output;
mod pacote;
mod preparar;
mod rotas;
mod sistema;

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

use mixer::Cmd;
use output::Engine;

struct AppState {
    engine: Result<Engine, String>,
}

impl AppState {
    fn engine(&self) -> Result<&Engine, String> {
        self.engine.as_ref().map_err(|e| e.clone())
    }
}

#[derive(Serialize)]
struct Estado {
    tocando: bool,
    contando: bool,
    posicao_s: f64,
    duracao_s: f64,
    /// uma saída de som acabou de parar
    saida_caiu: bool,
}

#[tauri::command]
fn listar_biblioteca(base: String) -> Result<Vec<library::ItemBiblioteca>, String> {
    library::listar(Path::new(&base))
}

/// Tira a música da biblioteca. Com `apagar_arquivos`, a pasta inteira vai para a Lixeira
/// (dá para restaurar de lá); sem isso, os arquivos ficam no disco.
#[tauri::command]
async fn excluir_musica(pasta: String, base: String, apagar_arquivos: bool) -> Result<(), String> {
    let alvo = library::pasta_para_excluir(Path::new(&base), Path::new(&pasta))?;
    if !apagar_arquivos {
        return library::tirar_da_lista(&alvo);
    }
    tauri::async_runtime::spawn_blocking(move || mandar_para_lixeira(&alvo))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn carregar_musica(
    state: State<'_, AppState>,
    pasta: String,
) -> Result<library::InfoMusica, String> {
    let tx = state.engine()?.sender();
    // decodificar os stems leva alguns segundos: roda fora da thread da interface
    let c = tauri::async_runtime::spawn_blocking(move || library::carregar(Path::new(&pasta)))
        .await
        .map_err(|e| e.to_string())??;
    let parada = || "O motor de áudio parou.".to_string();
    tx.send(Cmd::Load(Arc::new(c.song))).map_err(|_| parada())?;
    tx.send(Cmd::Cues(c.cues)).map_err(|_| parada())?;
    tx.send(Cmd::Contagem(c.contagem)).map_err(|_| parada())?;
    Ok(c.info)
}

#[tauri::command]
fn tocar(state: State<'_, AppState>, contagem: u32) -> Result<(), String> {
    state.engine()?.send(Cmd::Play { count_in: contagem })
}

#[tauri::command]
fn pausar(state: State<'_, AppState>) -> Result<(), String> {
    state.engine()?.send(Cmd::Pause)
}

#[tauri::command]
fn ir_para(state: State<'_, AppState>, segundos: f64) -> Result<(), String> {
    state.engine()?.send(Cmd::Seek(segundos))
}

#[tauri::command]
fn definir_faixa(
    state: State<'_, AppState>,
    indice: usize,
    volume: f32,
    mudo: bool,
    solo: bool,
) -> Result<(), String> {
    state.engine()?.send(Cmd::Track { index: indice, gain: volume, mute: mudo, solo })
}

/// Volume geral das faixas (não mexe no metrônomo nem na voz guia).
#[tauri::command]
fn definir_master(state: State<'_, AppState>, volume: f32) -> Result<(), String> {
    state.engine()?.send(Cmd::Master(volume))
}

/// Saídas de som do computador; a primeira é a principal.
#[tauri::command(async)]
fn listar_saidas(state: State<'_, AppState>) -> Result<Vec<output::Saida>, String> {
    Ok(state.engine()?.saidas())
}

/// Escolhe por onde sai cada som. Devolve avisos (ex.: saída desconectada).
#[tauri::command(async)]
fn definir_saidas(state: State<'_, AppState>, pedido: output::Pedido) -> Result<Vec<String>, String> {
    state.engine()?.definir_saidas(pedido)
}

#[tauri::command]
fn definir_metronomo(
    state: State<'_, AppState>,
    ativo: bool,
    volume: f32,
) -> Result<(), String> {
    state.engine()?.send(Cmd::Metronome { on: ativo, gain: volume })
}

#[tauri::command]
fn definir_acento(state: State<'_, AppState>, ativo: bool) -> Result<(), String> {
    state.engine()?.send(Cmd::Accent(ativo))
}

/// Corrige qual batida é o tempo 1 desta música e atualiza o motor e os avisos de voz.
#[tauri::command]
fn mover_tempo_1(
    state: State<'_, AppState>,
    pasta: String,
    delta: i32,
) -> Result<library::NovoTempo1, String> {
    let p = Path::new(&pasta);
    let novo = library::mover_tempo_1(p, delta)?;
    let cues = library::cues_da_pasta(p, &novo.partes)?;
    let motor = state.engine()?;
    motor.send(Cmd::FirstBeat(novo.primeiro_tempo_idx))?;
    motor.send(Cmd::Cues(cues))?;
    Ok(novo)
}

#[tauri::command]
fn definir_guia(state: State<'_, AppState>, ativo: bool, volume: f32) -> Result<(), String> {
    state.engine()?.send(Cmd::Guide { on: ativo, gain: volume })
}

#[tauri::command]
fn salvar_partes(
    state: State<'_, AppState>,
    pasta: String,
    partes: Vec<library::Parte>,
) -> Result<(), String> {
    let p = Path::new(&pasta);
    library::salvar_partes(p, &partes)?;
    let cues = library::cues_da_pasta(p, &partes)?;
    state.engine()?.send(Cmd::Cues(cues))
}

#[tauri::command]
fn estado(state: State<'_, AppState>) -> Result<Estado, String> {
    let s = &state.engine()?.shared;
    Ok(Estado {
        tocando: s.playing(),
        contando: s.counting(),
        posicao_s: s.position_s(),
        duracao_s: s.duration_s(),
        saida_caiu: s.saida_caiu(),
    })
}

// ------------------------------------------------------------ faixas extras
/// Janela "Procurar" para uma ou mais faixas prontas (sax, metais, cordas...).
#[tauri::command]
async fn escolher_faixas(app: AppHandle, janela: tauri::WebviewWindow) -> Vec<extras::Sugestao> {
    use tauri_plugin_dialog::DialogExt;
    let dialogo = app
        .dialog()
        .file()
        .set_title("Escolha as faixas para adicionar")
        .add_filter("Áudio", &["flac", "mp3", "wav", "ogg"]);
    #[cfg(desktop)]
    let dialogo = dialogo.set_parent(&janela);
    #[cfg(not(desktop))]
    let _ = janela;
    let arquivos = dialogo.blocking_pick_files().unwrap_or_default();
    sugerir_faixas(arquivos.into_iter().filter_map(|a| a.into_path().ok()).map(|p| p.to_string_lossy().into_owned()).collect())
}

/// Nome provável de cada arquivo (também usado ao arrastar para a janela).
#[tauri::command]
fn sugerir_faixas(arquivos: Vec<String>) -> Vec<extras::Sugestao> {
    arquivos.iter().map(|a| extras::sugerir(a)).collect()
}

#[tauri::command]
async fn adicionar_faixas(pasta: String, novas: Vec<extras::Nova>, descontar: bool) -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || extras::adicionar(Path::new(&pasta), &novas, descontar))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn remover_faixa(pasta: String, id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || extras::remover(Path::new(&pasta), &id, &mandar_para_lixeira))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
fn renomear_faixa(pasta: String, id: String, nome: String) -> Result<(), String> {
    extras::renomear(Path::new(&pasta), &id, &nome)
}

// ------------------------------------------------------------ preparar música
#[tauri::command]
fn config_preparo(app: AppHandle, base: String, python: String, script: String) -> preparar::Config {
    let salvos = preparar::Config { python, script };
    preparar::detectar(&base, app.path().resource_dir().ok().as_deref(), salvos)
}

/// Pasta da biblioteca escolhida na instalação. None = app não instalado (ou Android).
#[tauri::command]
fn biblioteca_do_instalador() -> Option<String> {
    #[cfg(windows)]
    {
        // a chave é gravada pelo instalador (nsis/pitaya.nsh)
        let chave = winreg::HKCU.open_subkey("Software\\Pitaya Editor").ok()?;
        let pasta: String = chave.get_value("Biblioteca").ok()?;
        Some(pasta).filter(|p| !p.trim().is_empty())
    }
    #[cfg(not(windows))]
    None
}

/// Abre a janela "Procurar" do sistema. None = a pessoa cancelou.
#[tauri::command]
async fn escolher_musica(app: AppHandle, janela: tauri::WebviewWindow) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let dialogo = app
        .dialog()
        .file()
        .set_title("Escolha a música")
        .add_filter("Áudio", &["mp3", "wav", "flac", "ogg"]);
    #[cfg(desktop)]
    let dialogo = dialogo.set_parent(&janela);
    #[cfg(not(desktop))]
    let _ = janela;
    let arquivo = dialogo.blocking_pick_file()?;
    arquivo.into_path().ok().map(|p| p.to_string_lossy().into_owned())
}

#[tauri::command]
fn verificar_preparo(musica: String, base: String) -> Result<preparar::Verificacao, String> {
    preparar::verificar(&musica, &base)
}

#[tauri::command]
fn preparar_musica(
    app: AppHandle,
    prep: State<'_, preparar::Preparo>,
    opcoes: preparar::Opcoes,
) -> Result<(), String> {
    prep.iniciar(app, opcoes)
}

#[tauri::command]
fn cancelar_preparo(prep: State<'_, preparar::Preparo>) {
    prep.cancelar();
}

// ------------------------------------------------------------ pastas
/// Caminho pronto para o gerenciador de arquivos: só pastas que existem e, no Windows, com "\".
/// (com "/" o Explorer ignora o caminho e abre Documentos)
fn pasta_existente(caminho: &str) -> Result<String, String> {
    let c = caminho.trim();
    let c = if cfg!(windows) { c.replace('/', "\\") } else { c.to_string() };
    if c.is_empty() || !Path::new(&c).is_dir() {
        return Err(format!("Esta pasta não existe: {caminho}"));
    }
    Ok(c)
}

/// Abre a pasta no gerenciador de arquivos (no Windows, o Explorer).
#[tauri::command]
fn abrir_pasta(caminho: String) -> Result<(), String> {
    sistema::abrir_pasta(&pasta_existente(&caminho)?)
}

/// Abre no navegador um link da janela "Sobre".
#[tauri::command(async)]
fn abrir_link(url: String) -> Result<(), String> {
    sistema::abrir_link(&url)
}

/// Abre o site oficial no navegador. O endereço é fixo aqui, nunca vem da tela.
#[tauri::command(async)]
fn abrir_site() -> Result<(), String> {
    sistema::abrir_link("https://github.com/rpjuniordev/pitaya-editor")
}

#[derive(Serialize)]
struct Ambiente {
    versao: String,
    /// biblioteca sugerida enquanto nenhuma foi escolhida
    biblioteca_padrao: String,
    /// aberto por um AppImage: dá para criar o atalho no menu
    appimage: bool,
}

#[tauri::command]
fn ambiente(app: AppHandle) -> Ambiente {
    Ambiente {
        versao: app.package_info().version.to_string(),
        biblioteca_padrao: sistema::biblioteca_padrao(app.path().audio_dir().ok()).to_string_lossy().into_owned(),
        appimage: sistema::appimage().is_some(),
    }
}

/// Primeira abertura sem instalador (Linux): cria a biblioteca e, se pedido, o atalho no menu.
#[tauri::command(async)]
fn comecar(app: AppHandle, base: String, atalho: bool) -> Result<(), String> {
    std::fs::create_dir_all(&base).map_err(|e| format!("Não consegui criar a pasta {base}: {e}"))?;
    if let (true, Some(programa)) = (atalho, sistema::appimage()) {
        let dados = app.path().data_dir().map_err(|e| e.to_string())?;
        sistema::criar_atalho(&programa, &dados)?;
    }
    Ok(())
}

/// Janela do sistema para escolher a pasta da biblioteca. None = cancelou.
#[cfg(desktop)]
#[tauri::command]
async fn escolher_biblioteca(app: AppHandle, janela: tauri::WebviewWindow, atual: String) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialogo = app.dialog().file().set_title("Pasta da biblioteca").set_parent(&janela);
    if let Ok(c) = pasta_existente(&atual) {
        dialogo = dialogo.set_directory(c);
    }
    let pasta = dialogo.blocking_pick_folder()?;
    pasta.into_path().ok().map(|p| p.to_string_lossy().into_owned())
}
#[cfg(not(desktop))]
#[tauri::command]
async fn escolher_biblioteca() -> Option<String> {
    None
}

// ------------------------------------------------------------ arquivo .pitaya
fn mandar_para_lixeira(pasta: &Path) -> Result<(), String> {
    #[cfg(desktop)]
    return trash::delete(pasta).map_err(|e| format!("Não consegui mandar para a Lixeira: {e}"));
    #[cfg(not(desktop))]
    return std::fs::remove_dir_all(pasta).map_err(|e| format!("Não consegui apagar a versão antiga: {e}"));
}

/// Acha um .pitaya nos argumentos do programa (dois cliques no arquivo).
fn pitaya_nos_argumentos(args: &[String], pasta_atual: &Path) -> Option<String> {
    args.iter()
        .skip(1)
        .map(|a| pasta_atual.join(a))
        .find(|p| {
            p.extension().is_some_and(|e| e.eq_ignore_ascii_case(pacote::EXTENSAO)) && p.is_file()
        })
        .map(|p| p.to_string_lossy().into_owned())
}

/// Arquivo com que o programa foi aberto, se houver. Só responde uma vez.
#[tauri::command]
fn arquivo_inicial() -> Option<String> {
    static JA: AtomicBool = AtomicBool::new(false);
    if JA.swap(true, Ordering::SeqCst) {
        return None;
    }
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
    pitaya_nos_argumentos(&args, &std::env::current_dir().unwrap_or_default())
}

#[tauri::command]
async fn escolher_pitaya(app: AppHandle, janela: tauri::WebviewWindow) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let dialogo = app
        .dialog()
        .file()
        .set_title("Abrir música do Pitaya")
        .add_filter("Música do Pitaya", &[pacote::EXTENSAO]);
    #[cfg(desktop)]
    let dialogo = dialogo.set_parent(&janela);
    #[cfg(not(desktop))]
    let _ = janela;
    let arquivo = dialogo.blocking_pick_file()?;
    arquivo.into_path().ok().map(|p| p.to_string_lossy().into_owned())
}

/// Pergunta onde salvar e grava a música num arquivo só. None = a pessoa cancelou.
#[tauri::command]
async fn exportar_pitaya(
    app: AppHandle,
    janela: tauri::WebviewWindow,
    pasta: String,
    titulo: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let dialogo = app
        .dialog()
        .file()
        .set_title("Salvar música do Pitaya")
        .set_file_name(pacote::nome_sugerido(&titulo))
        .add_filter("Música do Pitaya", &[pacote::EXTENSAO]);
    #[cfg(desktop)]
    let dialogo = dialogo.set_parent(&janela);
    #[cfg(not(desktop))]
    let _ = janela;
    let Some(destino) = dialogo.blocking_save_file() else { return Ok(None) };
    let destino = destino.into_path().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || gravar_pitaya(Path::new(&pasta), &destino))
        .await
        .map_err(|e| e.to_string())?
        .map(Some)
}

fn gravar_pitaya(pasta: &Path, destino: &Path) -> Result<String, String> {
    pacote::exportar(pasta, &library::dirs_vozes(pasta), destino)?;
    Ok(destino.to_string_lossy().into_owned())
}

#[tauri::command]
async fn verificar_pitaya(arquivo: String, base: String) -> Result<pacote::Conteudo, String> {
    pacote::verificar(Path::new(&arquivo), Path::new(&base), preparar::slug)
}

/// Põe o .pitaya na biblioteca e devolve a pasta da música.
#[tauri::command]
async fn importar_pitaya(arquivo: String, base: String, substituir: bool) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let base = Path::new(&base);
        std::fs::create_dir_all(base).map_err(|e| format!("Não consegui criar a biblioteca: {e}"))?;
        let remover: Option<&dyn Fn(&Path) -> Result<(), String>> =
            if substituir { Some(&mandar_para_lixeira) } else { None };
        pacote::importar(Path::new(&arquivo), base, preparar::slug, remover)
            .map(|p| p.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| e.to_string())?
}

// ------------------------------------------------------------ tela de abertura
static SPLASH_CARREGOU: AtomicBool = AtomicBool::new(false);
static INTERFACE_PRONTA: AtomicBool = AtomicBool::new(false);

/// A interface chama quando terminou de montar a tela principal.
#[tauri::command]
fn interface_pronta() {
    INTERFACE_PRONTA.store(true, Ordering::SeqCst);
}

/// Troca a abertura pela janela principal: a imagem fica no mínimo `VISIVEL` na tela e só sai
/// com a interface pronta. Se algo falhar, a janela principal aparece de qualquer jeito.
#[cfg(desktop)]
fn trocar_splash(app: AppHandle) {
    use std::time::{Duration, Instant};
    const VISIVEL: Duration = Duration::from_millis(3000);
    const LIMITE: Duration = Duration::from_secs(15);
    std::thread::spawn(move || {
        let inicio = Instant::now();
        let mut apareceu: Option<Instant> = None;
        while inicio.elapsed() < LIMITE {
            if apareceu.is_none() && SPLASH_CARREGOU.load(Ordering::SeqCst) {
                apareceu = Some(Instant::now());
            }
            let vista = apareceu.is_some_and(|t| t.elapsed() >= VISIVEL);
            if vista && INTERFACE_PRONTA.load(Ordering::SeqCst) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.show();
            let _ = w.set_focus();
        }
        if let Some(w) = app.get_webview_window("splash") {
            let _ = w.close();
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let engine = Engine::start();
    if let Err(e) = &engine {
        eprintln!("[Pitaya] {e}");
    }
    let construtor = tauri::Builder::default();
    // dois cliques num .pitaya com o Pitaya já aberto: usa a janela que existe.
    // (este plugin precisa ser o primeiro)
    #[cfg(desktop)]
    let construtor = construtor.plugin(tauri_plugin_single_instance::init(|app, args, pasta| {
        if let Some(w) = app.get_webview_window("main") {
            // durante a abertura a janela principal ainda está escondida: não antecipa
            if w.is_visible().unwrap_or(false) {
                let _ = w.unminimize();
                let _ = w.set_focus();
            }
        }
        if let Some(arq) = pitaya_nos_argumentos(&args, Path::new(&pasta)) {
            let _ = app.emit("abrir-pitaya", arq);
        }
    }));
    construtor
        .plugin(tauri_plugin_dialog::init())
        .setup(|_app| {
            if let Ok(dir) = _app.path().resource_dir() {
                library::definir_vozes_do_programa(dir.join("vozes"));
            }
            if let (Some(programa), Ok(dados)) = (sistema::appimage(), _app.path().data_dir()) {
                sistema::atualizar_atalho(&programa, &dados);
            }
            #[cfg(desktop)]
            trocar_splash(_app.handle().clone());
            Ok(())
        })
        .on_page_load(|w, carga| {
            if w.label() == "splash" && carga.event() == tauri::webview::PageLoadEvent::Finished {
                SPLASH_CARREGOU.store(true, Ordering::SeqCst);
            }
        })
        .manage(AppState { engine })
        .manage(preparar::Preparo::default())
        .invoke_handler(tauri::generate_handler![
            interface_pronta,
            biblioteca_do_instalador,
            ambiente,
            comecar,
            abrir_link,
            abrir_site,
            abrir_pasta,
            escolher_biblioteca,
            arquivo_inicial,
            escolher_pitaya,
            exportar_pitaya,
            verificar_pitaya,
            importar_pitaya,
            listar_biblioteca,
            carregar_musica,
            excluir_musica,
            tocar,
            pausar,
            ir_para,
            definir_faixa,
            definir_master,
            listar_saidas,
            definir_saidas,
            definir_metronomo,
            definir_acento,
            mover_tempo_1,
            definir_guia,
            salvar_partes,
            escolher_faixas,
            sugerir_faixas,
            adicionar_faixas,
            remover_faixa,
            renomear_faixa,
            estado,
            config_preparo,
            escolher_musica,
            verificar_preparo,
            preparar_musica,
            cancelar_preparo
        ])
        .build(tauri::generate_context!())
        .expect("erro ao iniciar o Pitaya")
        .run(|app, ev| {
            // fechar o app no meio de uma preparação não deixa o Python rodando escondido
            if let RunEvent::Exit = ev {
                app.state::<preparar::Preparo>().cancelar();
            }
        });
}

#[cfg(all(test, desktop))]
mod testes {
    #[test]
    fn so_abre_pasta_que_existe() {
        let dir = std::env::temp_dir().to_string_lossy().into_owned();
        assert_eq!(super::pasta_existente(&dir.replace('\\', "/")), Ok(dir.clone()));
        assert!(super::pasta_existente("").is_err());
        assert!(super::pasta_existente("C:\\nao existe, mesmo").is_err());
        let exe = std::env::current_exe().unwrap();
        assert!(super::pasta_existente(&exe.to_string_lossy()).is_err(), "arquivo não é pasta");
    }

    #[test]
    fn acha_o_pitaya_nos_argumentos() {
        let dir = std::env::temp_dir();
        let nome = format!("teste args {}.PITAYA", std::process::id());
        std::fs::write(dir.join(&nome), "x").unwrap();
        let a = |v: &[&str]| super::pitaya_nos_argumentos(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>(), &dir);
        let cheio = dir.join(&nome).to_string_lossy().into_owned();
        assert_eq!(a(&["app.exe", &cheio]), Some(cheio.clone()));
        assert_eq!(a(&["app.exe", "--x", &nome]), Some(cheio.clone()));
        assert_eq!(a(&[&cheio]), None, "o próprio executável não conta");
        assert_eq!(a(&["app.exe", "nao-existe.pitaya"]), None);
        std::fs::remove_file(&cheio).unwrap();
    }

    /// Usa a Lixeira de verdade (e apaga de lá só o próprio item de teste):
    /// cargo test --lib -- --ignored lixeira
    #[test]
    #[ignore]
    fn pasta_vai_para_a_lixeira() {
        let nome = format!("pitaya-teste-lixeira-{}", std::process::id());
        let base = std::env::temp_dir().join(format!("{nome}-base"));
        let musica = base.join(&nome);
        std::fs::create_dir_all(musica.join("stems")).unwrap();
        std::fs::write(musica.join("template.json"), "{}").unwrap();
        let alvo = crate::library::pasta_para_excluir(&base, &musica).unwrap();
        trash::delete(&alvo).unwrap();
        assert!(!musica.exists());
        let meus: Vec<_> = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .filter(|i| i.name.to_string_lossy() == nome)
            .collect();
        assert_eq!(meus.len(), 1, "o item tem de estar na Lixeira");
        trash::os_limited::purge_all(&meus).unwrap();
        let _ = std::fs::remove_dir(&base);
    }
}
