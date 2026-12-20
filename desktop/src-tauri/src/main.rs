// FST — aplicativo de PC (Tauri v2)
//
// Janela própria carregando a interface do servidor FST (local ou link
// HTTPS), com atalhos GLOBAIS de teclado (funcionam com o jogo em foco):
// apertar-para-falar (segurar), mutar e ensurdecer. O app injeta
// CustomEvents na página — 'fst-global-ptt' {pressed}, 'fst-global-mute',
// 'fst-global-deafen' — e o cliente web (web/app.js) age igual ao atalho
// local, inclusive o atraso ao soltar o PTT.
//
// Bandeja do sistema: fechar/minimizar esconde na bandeja (configurável),
// menu com abrir/configurações/mutar/ensurdecer/sair, início com o
// Windows opcional (plugin oficial de autostart).
//
// Limite honesto: o plugin oficial de atalho global é só de TECLADO —
// botão do mouse global não é suportado por ele (ver desktop/README.md).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Config {
    /// Endereço do servidor FST (ex.: http://localhost:3000 ou o link HTTPS).
    server_url: String,
    /// Atalhos globais de teclado (formato acelerador: "F9", "Ctrl+Shift+M").
    /// Vazio = sem atalho.
    ptt_shortcut: String,
    /// Botão do mouse global p/ PTT: "Mouse3" (meio), "Mouse4"/"Mouse5"
    /// (laterais), "Mouse2" (direito). Vazio = sem mouse global.
    #[serde(default)]
    ptt_mouse: String,
    mute_shortcut: String,
    deafen_shortcut: String,
    autostart: bool,
    minimize_to_tray: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server_url: "http://localhost:3000".into(),
            ptt_shortcut: String::new(),
            ptt_mouse: String::new(),
            mute_shortcut: String::new(),
            deafen_shortcut: String::new(),
            autostart: false,
            minimize_to_tray: true,
        }
    }
}

struct AppState {
    config: Mutex<Config>,
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("pasta de configuração indisponível: {e}"))?;
    Ok(dir.join("config.json"))
}

fn load_config(app: &AppHandle) -> Config {
    if let Ok(path) = config_path(app) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<Config>(&text) {
                return cfg;
            }
        }
    }
    Config::default()
}

/// Log simples em arquivo (pasta de configuração do app), para diagnosticar
/// atalho global que não dispara: registro, disparo e injeção na página.
fn log_diag(app: &AppHandle, msg: &str) {
    if let Ok(dir) = app.path().app_config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("fst-desktop.log"))
        {
            let _ = writeln!(f, "{msg}");
        }
    }
}

fn save_config_file(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let path = config_path(app)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("não consegui criar a pasta de configuração: {e}"))?;
    }
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    std::fs::write(&path, text).map_err(|e| format!("não consegui salvar a configuração: {e}"))
}

/// Registra os atalhos globais da configuração (desregistra os antigos).
fn register_shortcuts(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let gs = app.global_shortcut();
    gs.unregister_all()
        .map_err(|e| format!("não consegui limpar os atalhos antigos: {e}"))?;
    for (nome, texto) in [
        ("apertar para falar", &cfg.ptt_shortcut),
        ("mutar", &cfg.mute_shortcut),
        ("ensurdecer", &cfg.deafen_shortcut),
    ] {
        let texto = texto.trim();
        if texto.is_empty() {
            continue;
        }
        let shortcut = Shortcut::from_str(texto)
            .map_err(|_| format!("atalho de {nome} inválido: \"{texto}\""))?;
        match gs.register(shortcut) {
            Ok(()) => log_diag(app, &format!("atalho registrado: {nome} = {texto}")),
            Err(e) => {
                log_diag(app, &format!("FALHA ao registrar {nome} = {texto}: {e}"));
                return Err(format!(
                    "não consegui registrar o atalho de {nome} (\"{texto}\") — outra tecla/atalho já usa? {e}"
                ));
            }
        }
    }
    Ok(())
}

/// Injeta um evento na página do FST (janela principal).
fn dispatch_to_page(app: &AppHandle, js: &str) {
    match app.get_webview_window("main") {
        Some(window) => {
            let r = window.eval(js);
            log_diag(app, &format!("dispatch para a página: {js} -> {r:?}"));
        }
        None => log_diag(app, "dispatch: janela principal não encontrada"),
    }
}

// --- PTT global por botão do mouse (Windows) ---
// O plugin oficial de atalhos só aceita teclado; para o mouse usamos um
// hook global de baixo nível (WH_MOUSE_LL) do próprio Windows, que enxerga
// os botões mesmo com o jogo em foco, sem bloquear o clique.
#[cfg(windows)]
static APP_GLOBAL: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
/// Botão configurado no padrão do navegador: 1=meio, 2=direito, 3=voltar,
/// 4=avançar, 0=nenhum.
static PTT_MOUSE_BTN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn aplicar_ptt_mouse(texto: &str) {
    let btn = match texto.trim() {
        "Mouse3" => 1,
        "Mouse2" => 2,
        "Mouse4" => 3,
        "Mouse5" => 4,
        _ => 0,
    };
    PTT_MOUSE_BTN.store(btn, std::sync::atomic::Ordering::Relaxed);
}

#[cfg(windows)]
unsafe extern "system" fn mouse_hook_proc(
    code: i32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if code >= 0 {
        let btn_alvo = PTT_MOUSE_BTN.load(std::sync::atomic::Ordering::Relaxed);
        if btn_alvo != 0 {
            let (btn, pressed) = match wparam as u32 {
                WM_MBUTTONDOWN => (1, true),
                WM_MBUTTONUP => (1, false),
                WM_RBUTTONDOWN => (2, true),
                WM_RBUTTONUP => (2, false),
                WM_XBUTTONDOWN | WM_XBUTTONUP => {
                    // palavra alta do wParam: 1 = lateral voltar, 2 = avançar
                    let x = ((wparam >> 16) & 0xffff) as u32;
                    (if x == 1 { 3 } else { 4 }, wparam as u32 == WM_XBUTTONDOWN)
                }
                _ => (0, false),
            };
            if btn == btn_alvo {
                if let Some(app) = APP_GLOBAL.get() {
                    dispatch_to_page(
                        app,
                        &format!(
                            "window.dispatchEvent(new CustomEvent('fst-global-ptt', {{ detail: {{ pressed: {pressed} }} }}))"
                        ),
                    );
                }
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

#[cfg(windows)]
fn iniciar_hook_mouse(app: &AppHandle) {
    let _ = APP_GLOBAL.set(app.clone());
    std::thread::spawn(|| unsafe {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let hook = SetWindowsHookExW(
            WH_MOUSE_LL,
            Some(mouse_hook_proc),
            GetModuleHandleW(std::ptr::null()),
            0,
        );
        if hook.is_null() {
            if let Some(app) = APP_GLOBAL.get() {
                log_diag(app, "FALHA ao instalar o hook global do mouse");
            }
            return;
        }
        if let Some(app) = APP_GLOBAL.get() {
            log_diag(app, "hook global do mouse instalado");
        }
        // O hook só recebe eventos com uma fila de mensagens ativa.
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    });
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn open_config_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("config") {
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    WebviewWindowBuilder::new(app, "config", WebviewUrl::App("index.html".into()))
        .title("FST — Configurações do aplicativo")
        .inner_size(560.0, 760.0)
        .resizable(false)
        .build()
        .map_err(|e| format!("não consegui abrir as configurações: {e}"))?;
    Ok(())
}

#[tauri::command]
fn get_config(state: State<'_, AppState>) -> Config {
    state.config.lock().unwrap().clone()
}

#[tauri::command]
fn save_config(app: AppHandle, state: State<'_, AppState>, config: Config) -> Result<(), String> {
    // Atalhos primeiro: se algum for inválido/ocupado, nada é salvo e a
    // tela mostra o erro (os atalhos antigos voltam a valer).
    let anterior = state.config.lock().unwrap().clone();
    if let Err(e) = register_shortcuts(&app, &config) {
        let _ = register_shortcuts(&app, &anterior);
        return Err(e);
    }
    // Iniciar com o Windows (plugin oficial; erro aqui não bloqueia salvar).
    let autolaunch = app.autolaunch();
    let resultado_autostart = if config.autostart {
        autolaunch.enable()
    } else {
        autolaunch.disable()
    };
    if let Err(e) = resultado_autostart {
        eprintln!("FST desktop: autostart não aplicado: {e}");
    }
    save_config_file(&app, &config)?;
    aplicar_ptt_mouse(&config.ptt_mouse);
    log_diag(&app, &format!("configuração salva; PTT mouse = {:?}", config.ptt_mouse));
    *state.config.lock().unwrap() = config;
    Ok(())
}

#[tauri::command]
fn connect(
    app: AppHandle,
    state: State<'_, AppState>,
    window: WebviewWindow,
    url: String,
) -> Result<(), String> {
    let url = url.trim().to_string();
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return Err("O endereço precisa começar com http:// ou https://".into());
    }
    let parsed: tauri::Url = url
        .parse()
        .map_err(|_| format!("Endereço inválido: \"{url}\""))?;
    // Guarda o endereço para a próxima abertura já conectar direto.
    {
        let mut cfg = state.config.lock().unwrap();
        cfg.server_url = url.clone();
        let _ = save_config_file(&app, &cfg);
    }
    let main = app
        .get_webview_window("main")
        .ok_or("janela principal não encontrada")?;
    main.navigate(parsed)
        .map_err(|e| format!("não consegui abrir o endereço: {e}"))?;
    show_main(&app);
    // Se quem chamou foi a janelinha de configurações, ela fecha.
    if window.label() == "config" {
        let _ = window.close();
    }
    Ok(())
}

/// Converte o e.code do navegador ("KeyV", "Digit1", "F9", "Space") no
/// formato acelerador do Tauri ("V", "1", "F9", "Space"). None = nao vira
/// atalho global (modificador sozinho, tecla exotica).
fn acelerador_de_codigo(code: &str) -> Option<String> {
    let code = code.trim();
    if let Some(letra) = code.strip_prefix("Key") {
        if letra.len() == 1 {
            return Some(letra.to_string());
        }
    }
    if let Some(num) = code.strip_prefix("Digit") {
        if num.len() == 1 {
            return Some(num.to_string());
        }
    }
    if let Some(num) = code.strip_prefix("Numpad") {
        if num.len() == 1 {
            return Some(format!("Num{num}"));
        }
    }
    let simples = [
        "Space", "Enter", "Tab", "CapsLock", "Home", "End", "PageUp",
        "PageDown", "Insert", "Pause", "ScrollLock",
    ];
    if simples.contains(&code)
        || (code.starts_with('F')
            && code[1..].parse::<u32>().map(|n| (1..=24).contains(&n)).unwrap_or(false))
    {
        return Some(code.to_string());
    }
    match code {
        "ArrowUp" => Some("Up".into()),
        "ArrowDown" => Some("Down".into()),
        "ArrowLeft" => Some("Left".into()),
        "ArrowRight" => Some("Right".into()),
        "Minus" => Some("-".into()),
        "Equal" => Some("=".into()),
        "BracketLeft" => Some("[".into()),
        "BracketRight" => Some("]".into()),
        "Semicolon" => Some(";".into()),
        "Quote" => Some("'".into()),
        "Comma" => Some(",".into()),
        "Period" => Some(".".into()),
        "Slash" => Some("/".into()),
        "Backslash" => Some("\\".into()),
        "Backquote" => Some("`".into()),
        _ => None,
    }
}

/// A pagina do FST manda os atalhos escolhidos nas configuracoes de voz
/// (tecla ou botao do mouse) e eles passam a valer GLOBALMENTE, com o
/// jogo em foco. E a unica configuracao: nao ha tecla separada do app.
#[tauri::command]
fn set_global_shortcuts(
    app: AppHandle,
    state: State<'_, AppState>,
    ptt: String,
    mute: String,
    deafen: String,
) -> Result<(), String> {
    let mut cfg = state.config.lock().unwrap().clone();
    if ptt.starts_with("Mouse") {
        cfg.ptt_mouse = ptt.clone();
        cfg.ptt_shortcut = String::new();
    } else {
        cfg.ptt_mouse = String::new();
        cfg.ptt_shortcut = acelerador_de_codigo(&ptt).unwrap_or_default();
    }
    cfg.mute_shortcut = acelerador_de_codigo(&mute).unwrap_or_default();
    cfg.deafen_shortcut = acelerador_de_codigo(&deafen).unwrap_or_default();
    register_shortcuts(&app, &cfg)?;
    aplicar_ptt_mouse(&cfg.ptt_mouse);
    save_config_file(&app, &cfg)?;
    log_diag(
        &app,
        &format!(
            "atalhos sincronizados da pagina: ptt_tecla={:?} ptt_mouse={:?} mutar={:?} ensurdecer={:?}",
            cfg.ptt_shortcut, cfg.ptt_mouse, cfg.mute_shortcut, cfg.deafen_shortcut
        ),
    );
    *state.config.lock().unwrap() = cfg;
    Ok(())
}

#[tauri::command]
fn open_config(app: AppHandle) -> Result<(), String> {
    open_config_window(&app)
}

/// Atualização automática (GitHub Releases): na abertura, pergunta ao
/// GitHub se há versão nova assinada; se houver, oferece instalar e
/// reiniciar. Sem internet/sem release, só registra no log e segue.
fn verificar_atualizacao(app: AppHandle, manual: bool) {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    use tauri_plugin_updater::UpdaterExt;
    tauri::async_runtime::spawn(async move {
        let updater = match app.updater() {
            Ok(u) => u,
            Err(e) => {
                log_diag(&app, &format!("updater indisponível: {e}"));
                return;
            }
        };
        match updater.check().await {
            Ok(Some(update)) => {
                log_diag(&app, &format!("atualização disponível: {}", update.version));
                let aceitou = app
                    .dialog()
                    .message(format!(
                        "Nova versão do FST disponível: {}.\nAtualizar agora? O app reinicia sozinho.",
                        update.version
                    ))
                    .title("FST — atualização")
                    .buttons(MessageDialogButtons::OkCancelCustom(
                        "Atualizar agora".into(),
                        "Depois".into(),
                    ))
                    .blocking_show();
                if aceitou {
                    match update.download_and_install(|_, _| {}, || {}).await {
                        Ok(()) => app.restart(),
                        Err(e) => log_diag(&app, &format!("falha ao atualizar: {e}")),
                    }
                }
            }
            Ok(None) => {
                log_diag(&app, "updater: já está na versão mais nova");
                if manual {
                    app.dialog()
                        .message("Você já está na versão mais nova do FST.")
                        .title("FST — atualização")
                        .blocking_show();
                }
            }
            Err(e) => {
                log_diag(&app, &format!("updater: não consegui checar: {e}"));
                if manual {
                    app.dialog()
                        .message("Não consegui verificar agora (sem internet?). Tente de novo daqui a pouco.")
                        .title("FST — atualização")
                        .blocking_show();
                }
            }
        }
    });
}

#[tauri::command]
fn verificar_atualizacao_agora(app: AppHandle) {
    verificar_atualizacao(app, true);
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    log_diag(
                        app,
                        &format!("atalho global disparou: id={} estado={:?}", shortcut.id(), event.state()),
                    );
                    let cfg = app.state::<AppState>().config.lock().unwrap().clone();
                    let mesmo = |texto: &str| {
                        !texto.trim().is_empty()
                            && Shortcut::from_str(texto.trim())
                                .map(|s| s.id() == shortcut.id())
                                .unwrap_or(false)
                    };
                    if mesmo(&cfg.ptt_shortcut) {
                        let pressed = event.state() == ShortcutState::Pressed;
                        dispatch_to_page(
                            app,
                            &format!(
                                "window.dispatchEvent(new CustomEvent('fst-global-ptt', {{ detail: {{ pressed: {pressed} }} }}))"
                            ),
                        );
                    } else if event.state() == ShortcutState::Pressed && mesmo(&cfg.mute_shortcut)
                    {
                        dispatch_to_page(
                            app,
                            "window.dispatchEvent(new CustomEvent('fst-global-mute'))",
                        );
                    } else if event.state() == ShortcutState::Pressed
                        && mesmo(&cfg.deafen_shortcut)
                    {
                        dispatch_to_page(
                            app,
                            "window.dispatchEvent(new CustomEvent('fst-global-deafen'))",
                        );
                    }
                })
                .build(),
        )
        .setup(|app| {
            let handle = app.handle().clone();
            let cfg = load_config(&handle);
            app.manage(AppState {
                config: Mutex::new(cfg.clone()),
            });
            if let Err(e) = register_shortcuts(&handle, &cfg) {
                log_diag(&handle, &format!("registro de atalhos no início falhou: {e}"));
                eprintln!("FST desktop: {e}");
            }
            aplicar_ptt_mouse(&cfg.ptt_mouse);
            #[cfg(windows)]
            iniciar_hook_mouse(&handle);
            verificar_atualizacao(handle.clone(), false);
            // Re-verifica a cada 30 minutos com o app aberto: se sair
            // versao nova, o aviso aparece sozinho, sem fechar o app.
            {
                let handle_periodico = handle.clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(30 * 60));
                    verificar_atualizacao(handle_periodico.clone(), false);
                });
            }

            // Já tem servidor salvo: conecta direto na abertura — exceto
            // link de túnel (trycloudflare), que muda a cada ligação:
            // nesse caso a página local detecta o link atual publicado
            // no repositório e conecta sozinha (ver desktop/src/main.js).
            if !cfg.server_url.trim().is_empty()
                && !cfg.server_url.contains("trycloudflare.com")
            {
                if let (Some(main), Ok(url)) = (
                    handle.get_webview_window("main"),
                    cfg.server_url.trim().parse::<tauri::Url>(),
                ) {
                    let _ = main.navigate(url);
                }
            }

            // Bandeja do sistema.
            let abrir = MenuItem::with_id(app, "abrir", "Abrir FST", true, None::<&str>)?;
            let config_item =
                MenuItem::with_id(app, "config", "Configurações…", true, None::<&str>)?;
            let mutar = MenuItem::with_id(app, "mutar", "Mutar / desmutar", true, None::<&str>)?;
            let ensurdecer = MenuItem::with_id(
                app,
                "ensurdecer",
                "Ensurdecer / desensurdecer",
                true,
                None::<&str>,
            )?;
            let atualizar =
                MenuItem::with_id(app, "atualizar", "Verificar atualização", true, None::<&str>)?;
            let sair = MenuItem::with_id(app, "sair", "Sair", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &abrir,
                    &config_item,
                    &PredefinedMenuItem::separator(app)?,
                    &mutar,
                    &ensurdecer,
                    &atualizar,
                    &PredefinedMenuItem::separator(app)?,
                    &sair,
                ],
            )?;
            let mut tray = TrayIconBuilder::with_id("fst-tray")
                .tooltip("FST — Discord caseiro")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "abrir" => show_main(app),
                    "config" => {
                        let _ = open_config_window(app);
                    }
                    "mutar" => dispatch_to_page(
                        app,
                        "window.dispatchEvent(new CustomEvent('fst-global-mute'))",
                    ),
                    "ensurdecer" => dispatch_to_page(
                        app,
                        "window.dispatchEvent(new CustomEvent('fst-global-deafen'))",
                    ),
                    "atualizar" => verificar_atualizacao(app.clone(), true),
                    "sair" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() {
                tray = tray.icon(icon.clone());
            }
            tray.build(app)?;
            Ok(())
        })
        .on_window_event(|window, event| {
            // Fechar a janela principal esconde na bandeja (se configurado);
            // sair de verdade é pelo menu da bandeja.
            if window.label() == "main" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let para_bandeja = window
                        .app_handle()
                        .state::<AppState>()
                        .config
                        .lock()
                        .unwrap()
                        .minimize_to_tray;
                    if para_bandeja {
                        api.prevent_close();
                        let _ = window.hide();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            connect,
            open_config,
            set_global_shortcuts,
            verificar_atualizacao_agora
        ])
        .run(tauri::generate_context!())
        .expect("erro ao rodar o aplicativo FST");
}
