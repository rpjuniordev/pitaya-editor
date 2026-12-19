//! O que muda de um sistema para o outro: abrir programas de fora, derrubar a preparação,
//! pasta padrão da biblioteca e atalho no menu. O resto do código é igual no Windows e no Linux.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

/// Programa de fora do app, sem janela de console no Windows e sem as variáveis do AppImage
/// no Linux (com elas, o Python e o navegador do sistema carregariam as bibliotecas erradas).
pub fn comando(programa: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(programa);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(not(windows))]
    if let Some(dir) = std::env::var_os("APPDIR") {
        limpar_appimage(&mut cmd, Path::new(&dir));
    }
    cmd
}

#[cfg(not(windows))]
fn limpar_appimage(cmd: &mut Command, appdir: &Path) {
    for v in [
        "LD_LIBRARY_PATH", "LD_PRELOAD", "PYTHONHOME", "PYTHONPATH", "PERLLIB", "QT_PLUGIN_PATH",
        "GTK_DATA_PREFIX", "GTK_EXE_PREFIX", "GTK_PATH", "GTK_IM_MODULE_FILE", "GTK_THEME",
        "GDK_BACKEND", "GDK_PIXBUF_MODULE_FILE", "GIO_EXTRA_MODULES", "GIO_MODULE_DIR",
        "GSETTINGS_SCHEMA_DIR", "GST_PLUGIN_PATH", "GST_PLUGIN_SYSTEM_PATH",
        "GST_PLUGIN_SYSTEM_PATH_1_0", "GST_PLUGIN_SCANNER",
    ] {
        cmd.env_remove(v);
    }
    // nas listas de pastas, tira só as que ficam dentro do AppImage
    for v in ["PATH", "XDG_DATA_DIRS"] {
        if let Some(lista) = std::env::var_os(v) {
            let fora = std::env::split_paths(&lista).filter(|p| !p.starts_with(appdir));
            if let Ok(nova) = std::env::join_paths(fora) {
                cmd.env(v, nova);
            }
        }
    }
}

/// Prepara o comando para `matar_tudo`: no Linux, ele e os filhos formam um grupo próprio.
pub fn em_grupo(cmd: &mut Command) -> &mut Command {
    #[cfg(not(windows))]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd
}

/// Derruba o processo e os filhos dele. (No Windows o python.exe do venv é um lançador
/// que abre outro python.exe; taskkill /T derruba a árvore toda.)
pub fn matar_tudo(c: &mut Child) {
    #[cfg(windows)]
    let _ = comando("taskkill").args(["/PID", &c.id().to_string(), "/T", "/F"]).status();
    #[cfg(not(windows))]
    if let Ok(pid) = i32::try_from(c.id()) {
        // SAFETY: só envia um sinal; pid negativo = o grupo criado em `em_grupo`
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
    let _ = c.kill();
}

/// Abre uma pasta que já existe no gerenciador de arquivos.
pub fn abrir_pasta(pasta: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // entre aspas: sem elas, uma vírgula no nome confunde o Explorer
        Command::new("explorer.exe")
            .raw_arg(format!("\"{pasta}\""))
            .spawn()
            .map(drop)
            .map_err(|e| format!("Não consegui abrir o Explorer: {e}"))
    }
    #[cfg(not(windows))]
    xdg_open(pasta)
}

/// Abre um endereço da internet no navegador. Só aceita https.
pub fn abrir_link(url: &str) -> Result<(), String> {
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!("Endereço inválido: {url}"));
    }
    #[cfg(windows)]
    return tauri_plugin_opener::open_url(url, None::<&str>)
        .map_err(|e| format!("Não consegui abrir o navegador: {e}"));
    #[cfg(not(windows))]
    return xdg_open(url);
}

#[cfg(not(windows))]
fn xdg_open(alvo: &str) -> Result<(), String> {
    let mut filho =
        comando("xdg-open").arg(alvo).spawn().map_err(|e| format!("Não consegui abrir: {e}"))?;
    std::thread::spawn(move || filho.wait()); // recolhe o processo quando terminar
    Ok(())
}

/// Biblioteca sugerida quando nenhuma foi escolhida ainda.
pub fn biblioteca_padrao(musicas: Option<PathBuf>) -> PathBuf {
    if cfg!(windows) {
        return PathBuf::from(r"C:\Pitaya\biblioteca");
    }
    musicas.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default())).join("Pitaya")
}

// ------------------------------------------------------- atalho (Linux)
/// Arquivo .AppImage em execução, se o app foi aberto por um.
pub fn appimage() -> Option<PathBuf> {
    if cfg!(target_os = "linux") { std::env::var_os("APPIMAGE").map(PathBuf::from) } else { None }
}

const DESKTOP: &str = "applications/pitaya-editor.desktop";

/// Conteúdo do atalho do menu. Na linha Exec, aspas e símbolos especiais levam barra.
/// A variável evita que o AppImageLauncher (BigLinux, Manjaro) pergunte a cada abertura.
fn texto_do_atalho(programa: &str, icone: &str) -> String {
    let mut exec = String::new();
    for c in programa.chars() {
        match c {
            // a barra vira 4: uma regra é da linha Exec, a outra é do arquivo .desktop
            '\\' => exec.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                exec.push_str("\\\\");
                exec.push(c);
            }
            '%' => exec.push_str("%%"),
            c => exec.push(c),
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=Pitaya Editor\n\
         Comment=Faixas separadas, metrônomo e voz guia\nExec=env APPIMAGELAUNCHER_DISABLE=1 \"{exec}\" %f\nIcon={icone}\n\
         Terminal=false\nCategories=AudioVideo;Audio;\nMimeType=application/x-pitaya;\n"
    )
}

const MIME: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<mime-info xmlns="http://www.freedesktop.org/standards/shared-mime-info">
  <mime-type type="application/x-pitaya">
    <comment>Música do Pitaya</comment>
    <glob pattern="*.pitaya"/>
  </mime-type>
</mime-info>
"#;

/// Cria (ou atualiza) o atalho do menu e liga os arquivos .pitaya ao app, só para este usuário.
/// `dados` é a pasta ~/.local/share.
pub fn criar_atalho(programa: &Path, dados: &Path) -> Result<(), String> {
    let gravar = |rel: &str, conteudo: &[u8]| -> Result<PathBuf, String> {
        let p = dados.join(rel);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| format!("Não consegui criar o atalho: {e}"))?;
        }
        std::fs::write(&p, conteudo).map_err(|e| format!("Não consegui criar o atalho: {e}"))?;
        Ok(p)
    };
    let icone = gravar("icons/hicolor/128x128/apps/pitaya-editor.png", include_bytes!("../icons/128x128.png"))?;
    gravar("mime/packages/pitaya-editor.xml", MIME.as_bytes())?;
    gravar(DESKTOP, texto_do_atalho(&programa.to_string_lossy(), &icone.to_string_lossy()).as_bytes())?;
    // sem estes dois programas o atalho funciona; só demora a aparecer
    #[cfg(not(windows))]
    {
        let _ = comando("update-mime-database").arg(dados.join("mime")).status();
        let _ = comando("update-desktop-database").arg(dados.join("applications")).status();
    }
    Ok(())
}

/// Se o atalho já existe e o AppImage mudou de nome ou de pasta, aponta para o novo.
pub fn atualizar_atalho(programa: &Path, dados: &Path) {
    let Ok(atual) = std::fs::read_to_string(dados.join(DESKTOP)) else { return };
    let icone = dados.join("icons/hicolor/128x128/apps/pitaya-editor.png");
    if atual != texto_do_atalho(&programa.to_string_lossy(), &icone.to_string_lossy()) {
        let _ = criar_atalho(programa, dados);
    }
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn so_abre_links_https() {
        for ruim in ["http://a.com", "file:///etc/passwd", "calc.exe", "https://a.com & calc", ""] {
            assert!(abrir_link(ruim).is_err(), "{ruim}");
        }
    }

    #[test]
    fn atalho_aponta_para_o_appimage_e_acompanha_a_mudanca() {
        let dados = std::env::temp_dir().join(format!("pitaya-atalho-{}", std::process::id()));
        let ler = || std::fs::read_to_string(dados.join(DESKTOP)).unwrap_or_default();
        atualizar_atalho(Path::new("/a/Pitaya.AppImage"), &dados);
        assert_eq!(ler(), "", "sem atalho, não cria sozinho");
        criar_atalho(Path::new("/home/a b/Pitaya-0.1.2.AppImage"), &dados).unwrap();
        assert!(ler().contains("Exec=env APPIMAGELAUNCHER_DISABLE=1 \"/home/a b/Pitaya-0.1.2.AppImage\" %f\n"), "{}", ler());
        assert!(dados.join("mime/packages/pitaya-editor.xml").is_file());
        atualizar_atalho(Path::new("/novo/P.AppImage"), &dados);
        assert!(ler().contains("Exec=env APPIMAGELAUNCHER_DISABLE=1 \"/novo/P.AppImage\" %f\n"));
        std::fs::remove_dir_all(&dados).unwrap();
        assert!(texto_do_atalho("/a$b%c", "i").contains("Exec=env APPIMAGELAUNCHER_DISABLE=1 \"/a\\\\$b%%c\" %f"));
    }

    /// Cancelar tem de derrubar também os processos abertos pelo processo principal.
    #[test]
    fn matar_derruba_os_filhos() {
        #[cfg(windows)]
        let (prog, args) = ("cmd", ["/c", "ping -n 30 127.0.0.1"]);
        #[cfg(not(windows))]
        let (prog, args) = ("sh", ["-c", "sleep 30; true"]);
        let mut cmd = comando(prog);
        cmd.args(args).stdout(std::process::Stdio::piped());
        let mut c = em_grupo(&mut cmd).spawn().unwrap();
        let mut saida = c.stdout.take().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));
        let ini = std::time::Instant::now();
        matar_tudo(&mut c);
        let _ = c.wait();
        // a saída só fecha quando o último filho morre
        let _ = std::io::Read::read_to_end(&mut saida, &mut Vec::new());
        assert!(ini.elapsed().as_secs() < 10, "um filho continuou rodando");
    }
}
