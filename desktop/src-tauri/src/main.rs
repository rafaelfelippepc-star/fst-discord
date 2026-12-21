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
// Windows opcional (plugin oficial de autostart). Instância única:
// abrir o app de novo traz a janela existente para a frente. Menção com
// a janela escondida/sem foco: comando avisar_bandeja (notificação do
// sistema + tooltip da bandeja + piscar na barra de tarefas).
//
// Limite honesto: o plugin oficial de atalho global é só de TECLADO —
// o botão do mouse global usa hook próprio do Windows (WH_MOUSE_LL).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, State, UserAttentionType, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, WindowEvent,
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
    /// Presença de jogo: mostrar "jogando X" p/ o grupo (desligado por
    /// padrão; a página sincroniza a preferência das configurações).
    #[serde(default)]
    game_presence: bool,
    /// Jogos extras além dos da turma (Nome + processo .exe).
    #[serde(default)]
    game_extra: Vec<GameDef>,
}

/// Um jogo detectável pelo nome do processo.
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct GameDef {
    name: String,
    process: String,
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
            game_presence: false,
            game_extra: Vec::new(),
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

/// Serializa o log: vários fios escrevem (atalho global, hook do mouse,
/// presença de jogo) e a rotação abaixo não pode correr com outra escrita.
static LOG_TRAVA: Mutex<()> = Mutex::new(());

/// Teto do log de diagnóstico: passando disso, o arquivo atual vira
/// "fst-desktop.log.1" (substituindo o anterior) e um novo começa —
/// o log nunca cresce para sempre (no máximo ~2x este tamanho).
const LOG_TETO_BYTES: u64 = 1024 * 1024;

/// Log simples em arquivo (pasta de configuração do app), para diagnosticar
/// atalho global que não dispara: registro, disparo e injeção na página.
fn log_diag(app: &AppHandle, msg: &str) {
    // Trava envenenada não pode derrubar quem chamou (hook do mouse etc.):
    // segue com o conteúdo mesmo assim, é só um log.
    let _trava = LOG_TRAVA.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(dir) = app.path().app_config_dir() {
        let _ = std::fs::create_dir_all(&dir);
        use std::io::Write;
        let caminho = dir.join("fst-desktop.log");
        if let Ok(meta) = std::fs::metadata(&caminho) {
            if meta.len() > LOG_TETO_BYTES {
                let antigo = dir.join("fst-desktop.log.1");
                // No Windows, renomear por cima de arquivo existente falha:
                // apaga o .1 anterior antes de girar.
                let _ = std::fs::remove_file(&antigo);
                let _ = std::fs::rename(&caminho, &antigo);
            }
        }
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&caminho)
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

/// Atalhos que NÓS registramos e estão valendo agora (textos acelerador).
/// Serve para registrar os novos ANTES de soltar os antigos e para não
/// tentar registrar de novo uma tecla que já é nossa (o plugin recusa
/// registro duplicado, o que pareceria "tecla ocupada" sem ser).
static ATALHOS_REGISTRADOS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Registra os atalhos globais da configuração de forma robusta:
/// - os novos são registrados ANTES de soltar os antigos que saíram;
/// - se um falhar (tecla ocupada por outro programa, inválida ou repetida
///   entre duas funções), os demais continuam valendo — nada de perder
///   todos por causa de um;
/// - devolve Err com mensagem legível listando o que falhou (quem chama
///   decide como avisar; a página recebe a rejeição do invoke e mostra).
/// Atenção: mesmo com Err, os atalhos que funcionaram JÁ estão valendo.
fn register_shortcuts(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let gs = app.global_shortcut();
    let desejados: [(&str, &str); 3] = [
        ("apertar para falar", cfg.ptt_shortcut.trim()),
        ("mutar", cfg.mute_shortcut.trim()),
        ("ensurdecer", cfg.deafen_shortcut.trim()),
    ];
    let antigos = ATALHOS_REGISTRADOS.lock().unwrap().clone();
    let antigos_ids: Vec<u32> = antigos
        .iter()
        .filter_map(|t| Shortcut::from_str(t).ok().map(|s| s.id()))
        .collect();

    let mut falhas: Vec<String> = Vec::new();
    let mut valendo: Vec<String> = Vec::new();
    let mut valendo_ids: Vec<u32> = Vec::new();
    for (nome, texto) in desejados {
        if texto.is_empty() {
            continue;
        }
        let shortcut = match Shortcut::from_str(texto) {
            Ok(s) => s,
            Err(_) => {
                log_diag(app, &format!("FALHA: atalho de {nome} inválido: {texto:?}"));
                falhas.push(format!("{nome} (\"{texto}\") é um atalho inválido"));
                continue;
            }
        };
        if valendo_ids.contains(&shortcut.id()) {
            log_diag(
                app,
                &format!("FALHA: {nome} = {texto} repete a tecla de outra função"),
            );
            falhas.push(format!(
                "{nome} (\"{texto}\") usa a mesma tecla de outra função"
            ));
            continue;
        }
        if antigos_ids.contains(&shortcut.id()) {
            // Já registrado por nós e continua desejado: mantém como está.
            valendo.push(texto.to_string());
            valendo_ids.push(shortcut.id());
            continue;
        }
        match gs.register(shortcut) {
            Ok(()) => {
                log_diag(app, &format!("atalho registrado: {nome} = {texto}"));
                valendo.push(texto.to_string());
                valendo_ids.push(shortcut.id());
            }
            Err(e) => {
                log_diag(app, &format!("FALHA ao registrar {nome} = {texto}: {e}"));
                falhas.push(format!(
                    "{nome} (\"{texto}\") — tecla provavelmente ocupada por outro programa"
                ));
            }
        }
    }

    // Só agora solta os antigos que não estão mais na configuração (os
    // novos já valem; sem janela sem atalho nenhum). Atalho antigo cuja
    // função mudou de tecla não fica preso: o handler só age nas teclas
    // da configuração atual, então mantê-lo só bloquearia a tecla.
    for texto in &antigos {
        if let Ok(shortcut) = Shortcut::from_str(texto) {
            if !valendo_ids.contains(&shortcut.id()) {
                match gs.unregister(shortcut) {
                    Ok(()) => log_diag(app, &format!("atalho antigo liberado: {texto}")),
                    Err(e) => {
                        log_diag(app, &format!("não consegui liberar {texto}: {e}"))
                    }
                }
            }
        }
    }
    *ATALHOS_REGISTRADOS.lock().unwrap() = valendo;

    if falhas.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "atalho(s) não registrado(s): {}. Os demais atalhos foram mantidos.",
            falhas.join("; ")
        ))
    }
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

/// Solta o PTT na página preventivamente. Ao trocar a tecla/botão do
/// apertar-para-falar com ele ainda apertado, o "soltou" da tecla/botão
/// antigo nunca chega (atalho desregistrado / hook já olhando outro
/// botão) e a página ficaria falando para sempre. pressed:false com o
/// PTT já solto é inofensivo (idempotente na página).
fn soltar_ptt_preventivo(app: &AppHandle) {
    dispatch_to_page(
        app,
        "window.dispatchEvent(new CustomEvent('fst-global-ptt', { detail: { pressed: false } }))",
    );
}

/// Estado anti auto-repeat de um atalho de alternância (mutar/ensurdecer).
struct ToggleGlobal {
    /// Tecla considerada apertada (Pressed sem Released desde então).
    apertado: bool,
    /// Último Pressed visto, aceito ou não.
    ultimo_pressed: Option<std::time::Instant>,
}

static TOGGLE_MUTAR: Mutex<ToggleGlobal> = Mutex::new(ToggleGlobal {
    apertado: false,
    ultimo_pressed: None,
});
static TOGGLE_ENSURDECER: Mutex<ToggleGlobal> = Mutex::new(ToggleGlobal {
    apertado: false,
    ultimo_pressed: None,
});

/// Decide se um evento do atalho global de alternância deve agir.
/// Se o sistema repetir Pressed com a tecla segurada (auto-repeat),
/// mutar/ensurdecer alternariam em rajada; aqui só o primeiro Pressed
/// de cada apertada vale: Pressed com a tecla já apertada é ignorado,
/// e um Pressed a menos de 200ms do anterior também (debounce curto —
/// cada repetição renova a janela, então segurar a tecla nunca volta a
/// alternar). Released só rearmeia. Se um Released se perder (troca de
/// atalho com a tecla apertada), 1s sem nenhum Pressed significa que a
/// tecla não está mais segurada — as repetições viriam a cada ~33ms —
/// e o próximo apertar volta a valer, sem toque morto. O PTT não passa
/// por aqui: pressed repetido já é idempotente na página.
fn toggle_global_aceito(estado: &Mutex<ToggleGlobal>, pressed: bool) -> bool {
    let mut estado = estado.lock().unwrap_or_else(|e| e.into_inner());
    if !pressed {
        estado.apertado = false;
        return false;
    }
    let agora = std::time::Instant::now();
    let silencio_minimo = if estado.apertado { 1000 } else { 200 };
    let aceito = estado
        .ultimo_pressed
        .map(|t| {
            agora.duration_since(t)
                >= std::time::Duration::from_millis(silencio_minimo)
        })
        .unwrap_or(true);
    estado.apertado = true;
    estado.ultimo_pressed = Some(agora);
    aceito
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

/// Tooltip normal da bandeja (sem aviso pendente).
const TOOLTIP_BANDEJA: &str = "FST — Discord caseiro";
/// Menções aguardando o usuário abrir/focar a janela (p/ o tooltip).
static AVISOS_PENDENTES: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

/// Limpa o aviso de menção: tooltip volta ao normal e a barra de tarefas
/// para de piscar. Chamado ao mostrar/focar a janela principal.
fn limpar_aviso_bandeja(app: &AppHandle) {
    AVISOS_PENDENTES.store(0, std::sync::atomic::Ordering::Relaxed);
    if let Some(tray) = app.tray_by_id("fst-tray") {
        let _ = tray.set_tooltip(Some(TOOLTIP_BANDEJA));
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.request_user_attention(None);
    }
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    limpar_aviso_bandeja(app);
}

fn open_config_window(app: &AppHandle) -> Result<(), String> {
    // Instância única: clicar de novo só traz a mesma janela para a
    // frente (mostra, desminimiza e foca) — nunca abre outra.
    if let Some(window) = app.get_webview_window("config") {
        let _ = window.show();
        let _ = window.unminimize();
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

/// Salva a configuração. Devolve Ok("") se tudo valeu, ou Ok(aviso) se
/// algum atalho global falhou (tecla ocupada): nesse caso a configuração
/// FOI salva e os demais atalhos valem — a tela mostra o aviso sem travar
/// o "Salvar e conectar". Err só quando não conseguiu salvar mesmo.
#[tauri::command]
fn save_config(
    app: AppHandle,
    state: State<'_, AppState>,
    config: Config,
) -> Result<String, String> {
    // Trocou a tecla/botão do PTT: solta antes de aplicar, para não
    // ficar preso falando se o antigo estava apertado (ver
    // soltar_ptt_preventivo). Salvar sem trocar o PTT não mexe em nada.
    {
        let antigo = state.config.lock().unwrap();
        if antigo.ptt_shortcut.trim() != config.ptt_shortcut.trim()
            || antigo.ptt_mouse.trim() != config.ptt_mouse.trim()
        {
            drop(antigo);
            soltar_ptt_preventivo(&app);
        }
    }
    let aviso_atalhos = register_shortcuts(&app, &config).err().unwrap_or_default();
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
    Ok(aviso_atalhos)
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
/// Se alguma tecla estiver ocupada, as outras valem e o comando rejeita
/// com mensagem listando o que falhou (p/ a pagina avisar o usuario).
#[tauri::command]
fn set_global_shortcuts(
    app: AppHandle,
    state: State<'_, AppState>,
    ptt: String,
    mute: String,
    deafen: String,
) -> Result<(), String> {
    let antigo = state.config.lock().unwrap().clone();
    let mut cfg = antigo.clone();
    if ptt.starts_with("Mouse") {
        cfg.ptt_mouse = ptt.clone();
        cfg.ptt_shortcut = String::new();
    } else {
        cfg.ptt_mouse = String::new();
        cfg.ptt_shortcut = acelerador_de_codigo(&ptt).unwrap_or_default();
    }
    cfg.mute_shortcut = acelerador_de_codigo(&mute).unwrap_or_default();
    cfg.deafen_shortcut = acelerador_de_codigo(&deafen).unwrap_or_default();
    // Trocou a tecla/botão do PTT (talvez com ele apertado): solta na
    // página antes de aplicar, para não ficar preso falando.
    if antigo.ptt_shortcut.trim() != cfg.ptt_shortcut.trim()
        || antigo.ptt_mouse.trim() != cfg.ptt_mouse.trim()
    {
        soltar_ptt_preventivo(&app);
    }
    // Registra mantendo os que funcionarem; se algum falhar (tecla
    // ocupada), aplica/salva mesmo assim e só então devolve Err com a
    // lista do que falhou — o invoke rejeita e a página mostra o aviso.
    let resultado_atalhos = register_shortcuts(&app, &cfg);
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
    resultado_atalhos
}

/// Jogos da turma detectados pelo nome do processo (Windows).
const JOGOS_DA_TURMA: [(&str, &str); 4] = [
    ("Lost Ark", "lostark.exe"),
    ("Rust", "rustclient.exe"),
    ("Dota 2", "dota2.exe"),
    ("CS2", "cs2.exe"),
];

/// Pedido de rechecagem imediata da presença de jogo + sinal para
/// acordar a thread dela. Sem isso, religar a presença logo depois de
/// desligar caía num buraco: desligar limpa o jogo na página na hora,
/// mas a thread (dormindo até 60s) ainda guardava o último jogo — ao
/// acordar com a presença religada e o mesmo jogo aberto, ela via
/// "nada mudou" e nunca reenviava, e o "jogando X" sumia de vez.
/// Com o pedido, a thread acorda na hora e reenvia o jogo atual mesmo
/// se for igual ao último (força o reenvio, como se tivesse mudado).
static PRESENCA_RECHECAR: Mutex<bool> = Mutex::new(false);
static PRESENCA_ACORDAR: std::sync::Condvar = std::sync::Condvar::new();

fn pedir_rechecagem_presenca() {
    *PRESENCA_RECHECAR.lock().unwrap_or_else(|e| e.into_inner()) = true;
    PRESENCA_ACORDAR.notify_all();
}

/// A página sincroniza a preferência de presença de jogo (desligada por
/// padrão nas configurações do FST). Guarda e acorda a thread para ela
/// rechecar/reenviar já, sem esperar o próximo ciclo dela.
#[tauri::command]
fn set_game_presence(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
    extra: Vec<GameDef>,
) -> Result<(), String> {
    let extra: Vec<GameDef> = extra
        .into_iter()
        .filter(|g| {
            let p = g.process.trim().to_lowercase();
            p.ends_with(".exe")
                && p.len() <= 80
                && p.chars().all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c))
        })
        .take(20)
        .map(|g| GameDef {
            name: g.name.trim().chars().take(40).collect(),
            process: g.process.trim().to_lowercase(),
        })
        .collect();
    let mut cfg = state.config.lock().unwrap().clone();
    cfg.game_presence = enabled;
    cfg.game_extra = extra;
    save_config_file(&app, &cfg)?;
    *state.config.lock().unwrap() = cfg;
    if !enabled {
        dispatch_to_page(
            &app,
            "window.dispatchEvent(new CustomEvent('fst-game-presence', { detail: { game: '' } }))",
        );
    }
    // Acorda a thread: religar mostra o jogo em seguida (não só no
    // próximo ciclo, até 60s depois) e o reenvio é forçado mesmo se o
    // jogo for o mesmo de antes de desligar. Desligar também acorda,
    // para a thread limpar o último jogo guardado na hora.
    pedir_rechecagem_presenca();
    Ok(())
}

/// Nomes de processo abertos agora (minúsculos). Windows: tasklist do
/// sistema, sem janela. Fora do Windows: lista vazia (sem detecção).
fn processos_abertos() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let out = std::process::Command::new("tasklist")
            .args(["/fo", "csv", "/nh"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if let Ok(out) = out {
            return String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter_map(|line| {
                    let first = line.split(',').next()?;
                    Some(first.trim_matches('"').trim().to_lowercase())
                })
                .filter(|p| p.ends_with(".exe"))
                .collect();
        }
        Vec::new()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Thread da presença de jogo (leveza L7): procura os jogos da turma
/// (+ extras) nos processos abertos e avisa a página quando muda
/// (fst-game-presence). O intervalo se adapta para o app parado
/// acordar menos: desligado confere a configuração a cada 60s (sem
/// rodar tasklist nenhum), ligado sem jogo a cada 30s e com jogo
/// estável a cada 45s — abrir/fechar jogo aparece em até ~30-45s,
/// sem custo parado. Ligar/desligar nas configurações acorda a thread
/// na hora (pedir_rechecagem_presenca) e força o reenvio do jogo atual,
/// então religar rápido volta a mostrar sem esperar o ciclo. A
/// checagem de atualização segue a cada 30 min num único sleep (sem
/// acordar no meio).
fn iniciar_presenca_jogo(app: AppHandle) {
    std::thread::spawn(move || {
        let mut ultimo = String::new();
        let mut avisou_desligado = true;
        let mut espera_secs = 15u64;
        loop {
            // Dorme até o próximo ciclo OU até pedirem rechecagem.
            // O pedido é conferido com a trava na mão antes de dormir
            // (wait_timeout solta a trava atomicamente), então um
            // pedido que chega bem nessa hora não se perde.
            let forcar_reenvio = {
                let mut pedido =
                    PRESENCA_RECHECAR.lock().unwrap_or_else(|e| e.into_inner());
                if !*pedido {
                    let (pedido2, _) = PRESENCA_ACORDAR
                        .wait_timeout(
                            pedido,
                            std::time::Duration::from_secs(espera_secs),
                        )
                        .unwrap_or_else(|e| e.into_inner());
                    pedido = pedido2;
                }
                let forcar = *pedido;
                *pedido = false;
                forcar
            };
            let cfg = app.state::<AppState>().config.lock().unwrap().clone();
            if !cfg.game_presence {
                espera_secs = 60;
                if !avisou_desligado || !ultimo.is_empty() {
                    ultimo = String::new();
                    avisou_desligado = true;
                    dispatch_to_page(
                        &app,
                        "window.dispatchEvent(new CustomEvent('fst-game-presence', { detail: { game: '' } }))",
                    );
                }
                continue;
            }
            avisou_desligado = false;
            let abertos = processos_abertos();
            let mut achado = String::new();
            for (nome, processo) in JOGOS_DA_TURMA {
                if abertos.iter().any(|p| p == processo) {
                    achado = nome.to_string();
                    break;
                }
            }
            if achado.is_empty() {
                for g in &cfg.game_extra {
                    if abertos.iter().any(|p| p == &g.process) {
                        achado = if g.name.is_empty() {
                            g.process.trim_end_matches(".exe").to_string()
                        } else {
                            g.name.clone()
                        };
                        break;
                    }
                }
            }
            // Nada mudou: espaça. Mudou — ou pediram rechecagem (religou
            // a presença / página recarregou): reenvia mesmo se o jogo
            // for igual ao último, senão o "jogando X" limpo ao desligar
            // nunca voltaria.
            let mudou = forcar_reenvio || achado != ultimo;
            espera_secs = if mudou {
                15
            } else if achado.is_empty() {
                30
            } else {
                45
            };
            if mudou {
                ultimo = achado.clone();
                let detail = serde_json::json!({ "game": achado }).to_string();
                dispatch_to_page(
                    &app,
                    &format!(
                        "window.dispatchEvent(new CustomEvent('fst-game-presence', {{ detail: {detail} }}))"
                    ),
                );
            }
        }
    });
}

#[tauri::command]
fn open_config(app: AppHandle) -> Result<(), String> {
    open_config_window(&app)
}

/// Aviso de menção vindo da página do FST: se a janela principal estiver
/// oculta na bandeja, minimizada ou sem foco, avisa o usuário; com a
/// janela em foco é no-op (ele já está vendo).
///
/// Escolha dos canais (Windows): janela escondida na bandeja não tem
/// botão na barra de tarefas, então request_user_attention sozinho não
/// aparece — por isso a notificação do sistema
/// (tauri-plugin-notification) é o aviso principal nesse caso. Com a
/// janela minimizada/visível sem foco, soma o piscar da barra de tarefas
/// (UserAttentionType::Critical = pisca até o usuário voltar à janela,
/// igual ao Discord; Informational piscaria só algumas vezes). O tooltip
/// da bandeja marca a menção pendente até abrir/focar a janela
/// (limpar_aviso_bandeja). Nenhuma permissão notification:* é exposta à
/// página: ela só chama este comando (capability allow-avisar-bandeja).
#[tauri::command]
fn avisar_bandeja(app: AppHandle, titulo: String, texto: String) -> Result<(), String> {
    use tauri_plugin_notification::NotificationExt;
    // Título/texto vêm da página remota: limita o tamanho por segurança.
    let titulo: String = titulo.trim().chars().take(80).collect();
    let titulo = if titulo.is_empty() { "FST".to_string() } else { titulo };
    let texto: String = texto.trim().chars().take(200).collect();
    let texto = if texto.is_empty() {
        "Você foi mencionado no FST.".to_string()
    } else {
        texto
    };

    let window = app
        .get_webview_window("main")
        .ok_or("janela principal não encontrada")?;
    let visivel = window.is_visible().unwrap_or(false);
    let minimizada = window.is_minimized().unwrap_or(false);
    let em_foco = window.is_focused().unwrap_or(false);
    if visivel && !minimizada && em_foco {
        return Ok(()); // já está olhando: não avisa nada
    }

    let pendentes = AVISOS_PENDENTES.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if let Some(tray) = app.tray_by_id("fst-tray") {
        let tooltip = if pendentes > 1 {
            format!("{TOOLTIP_BANDEJA} — {pendentes} menções novas")
        } else {
            format!("{TOOLTIP_BANDEJA} — menção nova")
        };
        let _ = tray.set_tooltip(Some(tooltip.as_str()));
    }
    // Piscar na barra de tarefas só faz sentido com botão lá (janela
    // visível ou minimizada); escondida na bandeja, quem avisa é a
    // notificação abaixo.
    if visivel || minimizada {
        let _ = window.request_user_attention(Some(UserAttentionType::Critical));
    }
    match app
        .notification()
        .builder()
        .title(titulo.as_str())
        .body(texto.as_str())
        .show()
    {
        Ok(()) => log_diag(&app, &format!("aviso de menção exibido: {titulo:?}")),
        Err(e) => log_diag(&app, &format!("FALHA na notificação de menção: {e}")),
    }
    Ok(())
}

/// Trava única da verificação de atualização: bandeja, botão do Sobre,
/// janela de configurações, abertura e checagem periódica passam todos
/// por aqui. Enquanto uma verificação (ou o diálogo dela) estiver
/// aberta, cliques repetidos são ignorados — nunca empilha janelas.
static VERIFICANDO_ATUALIZACAO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Libera a trava ao sair do escopo, em qualquer caminho (erro, diálogo
/// fechado, instalação). Se o app reiniciar para atualizar, a trava
/// morre junto com o processo — sem estado preso.
struct TravaAtualizacao;
impl Drop for TravaAtualizacao {
    fn drop(&mut self) {
        VERIFICANDO_ATUALIZACAO.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Versão que o usuário adiou clicando "Depois" nesta sessão. A
/// checagem periódica (30 min) não reprompta a mesma versão — só uma
/// verificação manual volta a oferecer. Versão mais nova que a adiada
/// prompta normalmente; fechar e abrir o app limpa o adiamento.
static ATUALIZACAO_ADIADA: Mutex<String> = Mutex::new(String::new());

/// Tenta pegar a trava; None = já tem verificação/diálogo aberto.
fn tentar_trava_atualizacao() -> Option<TravaAtualizacao> {
    if VERIFICANDO_ATUALIZACAO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        None
    } else {
        Some(TravaAtualizacao)
    }
}

/// Atualização automática (GitHub Releases): pergunta ao GitHub se há
/// versão nova assinada; se houver, oferece instalar e reiniciar. Sem
/// internet/sem release, só registra no log e segue. Devolve false sem
/// fazer nada se já houver uma verificação aberta.
async fn executar_verificacao_atualizacao(app: AppHandle, manual: bool) -> bool {
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons};
    use tauri_plugin_updater::UpdaterExt;
    let _trava = match tentar_trava_atualizacao() {
        Some(t) => t,
        None => {
            log_diag(&app, "updater: verificação já aberta; clique ignorado");
            return false;
        }
    };
    let updater = match app.updater() {
        Ok(u) => u,
        Err(e) => {
            log_diag(&app, &format!("updater indisponível: {e}"));
            return true;
        }
    };
    match updater.check().await {
        Ok(Some(update)) => {
            log_diag(&app, &format!("atualização disponível: {}", update.version));
            // Já clicou "Depois" nesta versão e a checagem é a
            // automática: não reprompta. Manual sempre oferece de novo.
            if !manual
                && *ATUALIZACAO_ADIADA.lock().unwrap_or_else(|e| e.into_inner())
                    == update.version
            {
                log_diag(
                    &app,
                    "updater: versão adiada nesta sessão; sem novo aviso automático",
                );
                return true;
            }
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
            } else {
                // "Depois": guarda a versão para a checagem automática
                // não repromptar a cada 30 min nesta sessão.
                *ATUALIZACAO_ADIADA.lock().unwrap_or_else(|e| e.into_inner()) =
                    update.version.clone();
                log_diag(
                    &app,
                    &format!("updater: atualização {} adiada pelo usuário", update.version),
                );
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
    true
}

fn verificar_atualizacao(app: AppHandle, manual: bool) {
    tauri::async_runtime::spawn(async move {
        executar_verificacao_atualizacao(app, manual).await;
    });
}

/// Botão "Verificar atualização" (Sobre/configurações): assíncrono de
/// propósito — a promessa no cliente só resolve quando a verificação e
/// o diálogo terminam, então o botão fica desabilitado o tempo todo.
/// false = já havia uma verificação aberta (nada foi empilhado).
#[tauri::command]
async fn verificar_atualizacao_agora(app: AppHandle) -> bool {
    executar_verificacao_atualizacao(app, true).await
}

fn main() {
    tauri::Builder::default()
        // Instância única PRIMEIRO (exigência do plugin no Tauri v2):
        // abrir o app de novo não abre outra janela — traz a existente
        // para a frente, inclusive se estiver escondida na bandeja
        // (show_main mostra, desminimiza, foca e limpa o aviso).
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            log_diag(app, "segunda abertura detectada; trazendo a janela p/ frente");
            show_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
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
                    } else if mesmo(&cfg.mute_shortcut) {
                        // Alternância com anti auto-repeat: Pressed
                        // repetido com a tecla segurada não alterna em
                        // rajada (ver toggle_global_aceito).
                        if toggle_global_aceito(
                            &TOGGLE_MUTAR,
                            event.state() == ShortcutState::Pressed,
                        ) {
                            dispatch_to_page(
                                app,
                                "window.dispatchEvent(new CustomEvent('fst-global-mute'))",
                            );
                        }
                    } else if mesmo(&cfg.deafen_shortcut) {
                        if toggle_global_aceito(
                            &TOGGLE_ENSURDECER,
                            event.state() == ShortcutState::Pressed,
                        ) {
                            dispatch_to_page(
                                app,
                                "window.dispatchEvent(new CustomEvent('fst-global-deafen'))",
                            );
                        }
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
            iniciar_presenca_jogo(handle.clone());
            #[cfg(windows)]
            iniciar_hook_mouse(&handle);
            // Titulo da janela definido em codigo, so com caracteres
            // simples: nunca embaralha por codificacao de arquivo.
            if let Some(main) = handle.get_webview_window("main") {
                let _ = main.set_title("FST - Discord caseiro");
            }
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
                .tooltip(TOOLTIP_BANDEJA)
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
                // Voltou para a janela: some o aviso de menção (tooltip
                // da bandeja e piscar da barra de tarefas).
                if let WindowEvent::Focused(true) = event {
                    limpar_aviso_bandeja(window.app_handle());
                }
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
            set_game_presence,
            verificar_atualizacao_agora,
            avisar_bandeja
        ])
        .run(tauri::generate_context!())
        .expect("erro ao rodar o aplicativo FST");
}
