// FST — aplicativo de PC (Tauri v2)
//
// Janela própria carregando a interface do servidor FST (local ou link
// HTTPS), com atalhos GLOBAIS de teclado e botão do mouse (funcionam com
// o jogo em foco): apertar-para-falar (segurar), mutar e ensurdecer. O
// app injeta CustomEvents na página — 'fst-global-ptt' {pressed},
// 'fst-global-mute', 'fst-global-deafen' — e o cliente web (web/app.js)
// age igual ao atalho local, inclusive o atraso ao soltar o PTT. A
// configuração de atalhos é única: a página sincroniza as teclas/botão
// escolhidos nas configurações de voz (set_global_shortcuts) e a
// janelinha do app só ajusta manualmente o que o usuário mexer nela —
// salvar nela nunca reverte o que a página sincronizou (ver save_config).
//
// Bandeja do sistema: fechar esconde na bandeja (configurável), menu com
// abrir/configurações/mutar/ensurdecer/atualizar/sair, início com o
// Windows opcional já minimizado na bandeja (plugin oficial de
// autostart com argumento --minimized). Instância única: abrir o app de
// novo traz a janela existente para a frente. Menção com a janela
// escondida/sem foco: comando avisar_bandeja (notificação do sistema +
// tooltip da bandeja + piscar na barra de tarefas).
//
// Atualização automática (GitHub Releases) ao abrir e a cada 30 min,
// com opção de adiar enquanto estiver em voz (a página avisa pelo
// comando set_voice_state) ou com a janela escondida na bandeja: o
// aviso espera sair da voz/abrir a janela, nunca reinicia no meio da
// call. Ver executar_verificacao_atualizacao.
//
// Limite honesto: o plugin oficial de atalho global é só de TECLADO —
// o botão do mouse global usa hook próprio do Windows (WH_MOUSE_LL),
// cujo callback só enfileira o evento (sem I/O) para uma thread
// processar; se o hook morrer, o PTT é solto preventivamente e o hook
// é reinstalado com espera crescente (ver iniciar_hook_mouse).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::Mutex;
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, RunEvent, State, UserAttentionType, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri::webview::{DownloadEvent, NewWindowResponse, PageLoadEvent};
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
    /// Iniciar com o Windows já escondido na bandeja (sem janela visível
    /// ao ligar o PC). Só vale junto com autostart; ligado por padrão.
    #[serde(default = "padrao_true")]
    autostart_minimized: bool,
    minimize_to_tray: bool,
    /// Adiar o aviso/reinício de atualização enquanto estiver em voz
    /// (e com a janela escondida na bandeja): o aviso aparece ao sair
    /// da voz ou abrir a janela. Ligado por padrão — nunca reinicia
    /// no meio da call. Verificação manual sempre mostra na hora.
    #[serde(default = "padrao_true")]
    update_defer_voice: bool,
    /// Presença de jogo: mostrar "jogando X" p/ o grupo (desligado por
    /// padrão; a página sincroniza a preferência das configurações).
    #[serde(default)]
    game_presence: bool,
    /// Jogos extras além dos da turma (Nome + processo .exe).
    #[serde(default)]
    game_extra: Vec<GameDef>,
    /// Tamanho/posicao da janela principal (item 46): restaurado na
    /// abertura, conferido contra os monitores atuais (monitor que
    /// saiu nao deixa a janela fora da tela). None = padrao.
    /// Posicao em coordenadas LOGICAS (pos-2.23.0 item 5), igual ao
    /// tamanho: salvar o fisico e restaurar como logico fazia a
    /// janela derivar a cada abertura com escala != 100%.
    /// Config antiga (inteiro fisico) le como f64 e e corrigida no
    /// primeiro salvamento.
    #[serde(default)]
    window_width: Option<f64>,
    #[serde(default)]
    window_height: Option<f64>,
    #[serde(default)]
    window_x: Option<f64>,
    #[serde(default)]
    window_y: Option<f64>,
    #[serde(default)]
    window_maximized: bool,
    /// Posicao/tamanho FISICOS (pos-2.29.0 item 27, DPI misto):
    /// converter fisico->logico pela escala do monitor atual e
    /// restaurar como logico deriva quando os monitores tem
    /// escalas diferentes (a origem logica muda de monitor p/
    /// monitor). O fisico e a verdade do Windows: restaurado
    /// com set_position/set_size fisicos, conferido contra a
    /// work area fisica. Os logicos acima ficam de reserva
    /// (config antiga / plataforma sem fisico salvo).
    #[serde(default)]
    window_phys_x: Option<i32>,
    #[serde(default)]
    window_phys_y: Option<i32>,
    #[serde(default)]
    window_phys_w: Option<u32>,
    #[serde(default)]
    window_phys_h: Option<u32>,
}

/// Um jogo detectável pelo nome do processo.
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
struct GameDef {
    name: String,
    process: String,
}

fn padrao_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            // Item 5: primeira abertura SEM servidor salvo busca o
            // link atual publicado (tela local); padrao localhost
            // navegava direto p/ pagina morta e nunca buscava.
            server_url: String::new(),
            ptt_shortcut: String::new(),
            ptt_mouse: String::new(),
            mute_shortcut: String::new(),
            deafen_shortcut: String::new(),
            autostart: false,
            autostart_minimized: true,
            minimize_to_tray: true,
            update_defer_voice: true,
            game_presence: false,
            game_extra: Vec::new(),
            window_width: None,
            window_height: None,
            window_x: None,
            window_y: None,
            window_maximized: false,
            window_phys_x: None,
            window_phys_y: None,
            window_phys_w: None,
            window_phys_h: None,
        }
    }
}

/// O que a janelinha de configuração do app pode salvar. Campo ausente
/// (None) = "não mexi nisto, mantém o que está valendo": assim salvar na
/// janelinha nunca reverte atalhos/presença de jogo que a página
/// sincronizou depois que a janelinha abriu (ela manda só os campos que
/// o usuário realmente alterou nela; presença de jogo nem vem daqui).
/// Campos desconhecidos são ignorados (compatível com tela antiga que
/// mandava a configuração inteira, inclusive game_presence/game_extra).
#[derive(Clone, Default, Deserialize)]
#[serde(default)]
struct ConfigJanela {
    server_url: Option<String>,
    ptt_shortcut: Option<String>,
    ptt_mouse: Option<String>,
    mute_shortcut: Option<String>,
    deafen_shortcut: Option<String>,
    autostart: Option<bool>,
    autostart_minimized: Option<bool>,
    minimize_to_tray: Option<bool>,
    update_defer_voice: Option<bool>,
}

/// Mescla o salvamento da janelinha sobre a configuração atual (em
/// memória, que é onde página/comandos mantêm o estado valendo): só os
/// campos presentes sobrescrevem; atalhos não mexidos e presença de
/// jogo (game_presence/game_extra) ficam como estão.
fn mesclar_config_janela(atual: &Config, janela: &ConfigJanela) -> Config {
    let mut cfg = atual.clone();
    if let Some(v) = &janela.server_url {
        cfg.server_url = v.clone();
    }
    if let Some(v) = &janela.ptt_shortcut {
        cfg.ptt_shortcut = v.clone();
    }
    if let Some(v) = &janela.ptt_mouse {
        cfg.ptt_mouse = v.clone();
    }
    if let Some(v) = &janela.mute_shortcut {
        cfg.mute_shortcut = v.clone();
    }
    if let Some(v) = &janela.deafen_shortcut {
        cfg.deafen_shortcut = v.clone();
    }
    if let Some(v) = janela.autostart {
        cfg.autostart = v;
    }
    if let Some(v) = janela.autostart_minimized {
        cfg.autostart_minimized = v;
    }
    if let Some(v) = janela.minimize_to_tray {
        cfg.minimize_to_tray = v;
    }
    if let Some(v) = janela.update_defer_voice {
        cfg.update_defer_voice = v;
    }
    cfg
}

/// Serializa quem escreve a configuração (janelinha, sincronização da
/// página, presença de jogo, conectar): sem isto, dois salvamentos
/// simultâneos poderiam se atropelar e um reverter o outro no arquivo
/// e no estado. Quem pega esta trava não chama outro comando que a pegue.
static CONFIG_ESCRITA_TRAVA: Mutex<()> = Mutex::new(());

fn travar_escrita_config() -> std::sync::MutexGuard<'static, ()> {
    CONFIG_ESCRITA_TRAVA
        .lock()
        .unwrap_or_else(|e| e.into_inner())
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
        // Symlink plantado no lugar do config nao e seguido:
        // symlink_metadata ve o link, nao o destino. O salvamento
        // atomico (rename) substitui o link pelo arquivo de verdade.
        let eh_link = std::fs::symlink_metadata(&path)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false);
        // Teto de tamanho (item 39): config de verdade tem poucos
        // KB; arquivo gigante/adulterado nao e lido p/ memoria.
        let grande_demais = std::fs::metadata(&path)
            .map(|m| m.len() > 256 * 1024)
            .unwrap_or(false);
        if eh_link {
            log_diag(app, "config.json e um link simbolico; ignorado");
        } else if grande_demais {
            log_diag(app, "config.json grande demais (>256 KB); ignorado");
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            match serde_json::from_str::<Config>(&text) {
                Ok(mut cfg) => {
                    // Item 75: config gravada/adulterada nao entra
                    // crua — endereco invalido volta ao padrao local,
                    // atalho/botao desconhecido e limpo (com log).
                    match validar_server_url(&cfg.server_url) {
                        Ok(v) => cfg.server_url = v,
                        Err(e) => {
                            log_diag(app, &format!(
                                "server_url salvo inválido ({e}); buscando o link atual"));
                            cfg.server_url = String::new();
                        }
                    }
                    for (nome, campo) in [
                        ("ptt_shortcut", &mut cfg.ptt_shortcut),
                        ("mute_shortcut", &mut cfg.mute_shortcut),
                        ("deafen_shortcut", &mut cfg.deafen_shortcut),
                    ] {
                        if !atalho_acelerador_valido(campo) {
                            log_diag(app, &format!(
                                "{nome} salvo inválido ({campo:?}); limpo"));
                            campo.clear();
                        }
                    }
                    if !ptt_mouse_valido(&cfg.ptt_mouse) {
                        log_diag(app, &format!(
                            "ptt_mouse salvo inválido ({:?}); limpo", cfg.ptt_mouse));
                        cfg.ptt_mouse.clear();
                    }
                    cfg.game_extra = sanitizar_jogos_extra(cfg.game_extra);
                    return cfg;
                }
                Err(e) => {
                    // Arquivo corrompido (ex.: queda de energia numa
                    // versão antiga sem escrita atômica): guarda uma
                    // cópia antes de cair no padrão, para o próximo
                    // salvamento não apagar o que ainda dá p/ recuperar
                    // na mão (endereço do servidor, atalhos).
                    let secs = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let copia = path.with_file_name(format!("config.json.corrompido-{secs}"));
                    // Limpeza (29): so a copia corrompida mais nova
                    // fica; as antigas nao acumulam na pasta.
                    if let Some(dir) = path.parent() {
                        if let Ok(entradas) = std::fs::read_dir(dir) {
                            for entrada in entradas.flatten() {
                                let nome = entrada.file_name();
                                if nome.to_string_lossy()
                                    .starts_with("config.json.corrompido-")
                                {
                                    let _ = std::fs::remove_file(entrada.path());
                                }
                            }
                        }
                    }
                    let _ = std::fs::rename(&path, &copia);
                    log_diag(
                        app,
                        &format!(
                            "config.json ilegível ({e}); guardado em {} e usando o padrão",
                            copia.display()
                        ),
                    );
                }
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
/// Log com teto por categoria (item 45): pagina/hostil repetindo a
/// mesma recusa nao enche o log nem faz I/O em rajada; o resumo diz
/// quantas foram suprimidas.
static LOG_LIMITADO: Mutex<Vec<(&'static str, std::time::Instant, u32)>> =
    Mutex::new(Vec::new());
fn log_diag_limitado(app: &AppHandle, categoria: &'static str, msg: &str) {
    let agora = std::time::Instant::now();
    let mut lista = LOG_LIMITADO.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, ultimo, suprimidas)) =
        lista.iter_mut().find(|(c, _, _)| *c == categoria)
    {
        if agora.duration_since(*ultimo) < std::time::Duration::from_secs(60) {
            *suprimidas += 1;
            return;
        }
        let extra = if *suprimidas > 0 {
            format!(" (+{} repetida(s) suprimida(s))", suprimidas)
        } else { String::new() };
        *ultimo = agora;
        *suprimidas = 0;
        drop(lista);
        log_diag(app, &format!("{msg}{extra}"));
        return;
    }
    lista.push((categoria, agora, 0));
    drop(lista);
    log_diag(app, msg);
}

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
            // Titulo/URL vindos da pagina nao forjam linha nova no log.
            let msg = msg.replace(['\r', '\n'], " ");
            // Teto por linha (pos-2.28.0 item 21): defesa em
            // profundidade — nenhuma mensagem (URL data: que
            // escapou de algum caminho, titulo gigante) grava
            // MBs numa linha so do log.
            let msg = if msg.chars().count() > 2000 {
                let curto: String = msg.chars().take(2000).collect();
                format!("{curto}... [truncado]")
            } else {
                msg
            };
            // Timestamp em cada linha (item 39): sem ele nao da p/
            // correlacionar o log com o que aconteceu na tela.
            // Segundos desde a epoch (UTC), sem dependencia nova.
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let _ = writeln!(f, "[{secs}] {msg}");
        }
    }
}

/// Escrita atômica: grava num arquivo temporário na mesma pasta,
/// força a descarga p/ o disco (sync_all) e renomeia por cima do
/// destino. Queda de energia/fechar o app no meio nunca deixa o
/// config.json pela metade — ou vale o antigo inteiro, ou o novo
/// inteiro. O temporário leva o pid no nome p/ dois processos nunca
/// escreverem no mesmo temporário; em erro ele é apagado.
fn escrever_atomico(path: &std::path::Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("não consegui criar a pasta de configuração: {e}"))?;
    }
    let nome = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "config.json".into());
    // Temporario imprevisivel + create_new (86): nome previsivel
    // permitia plantar symlink/arquivo no caminho do salvamento.
    static CONTADOR_TMP: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!(
        "{nome}.{}.{}.{}.tmp",
        std::process::id(),
        nanos,
        CONTADOR_TMP.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    ));
    let resultado = (|| -> Result<(), String> {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|e| format!("não consegui salvar a configuração: {e}"))?;
        f.write_all(text.as_bytes())
            .map_err(|e| format!("não consegui salvar a configuração: {e}"))?;
        f.sync_all()
            .map_err(|e| format!("não consegui salvar a configuração: {e}"))?;
        drop(f);
        // No Windows o rename do Rust substitui o destino existente
        // (MoveFileEx com REPLACE_EXISTING); mesma pasta = mesmo volume.
        std::fs::rename(&tmp, path)
            .map_err(|e| format!("não consegui salvar a configuração: {e}"))?;
        // Fsync do DIRETORIO (item 39): sem ele, queda de energia
        // logo apos o rename pode perder a entrada nova mesmo com
        // o arquivo sincronizado. Melhor esforco: o rename ja
        // valeu, falha aqui nao desfaz o salvamento.
        if let Some(parent) = path.parent() {
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                // FILE_FLAG_BACKUP_SEMANTICS: abrir diretorio.
                if let Ok(dir) = std::fs::OpenOptions::new()
                    .read(true)
                    .custom_flags(0x0200_0000)
                    .open(parent)
                {
                    let _ = dir.sync_all();
                }
            }
            #[cfg(not(windows))]
            if let Ok(dir) = std::fs::File::open(parent) {
                let _ = dir.sync_all();
            }
        }
        Ok(())
    })();
    if resultado.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    resultado
}

fn save_config_file(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let path = config_path(app)?;
    let text = serde_json::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    escrever_atomico(&path, &text)
}

/// Atalhos que NÓS registramos e estão valendo agora (textos acelerador).
/// Serve para registrar os novos ANTES de soltar os antigos e para não
/// tentar registrar de novo uma tecla que já é nossa (o plugin recusa
/// registro duplicado, o que pareceria "tecla ocupada" sem ser).
static ATALHOS_REGISTRADOS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// 2.18.0 (item 37): atalho novo que falha (ocupado/inválido/repetido)
/// mantém o ANTIGO da mesma função valendo, se ele estava registrado
/// e nenhuma outra função já pegou aquela tecla. Antes o antigo era
/// desregistrado junto e a função ficava sem atalho nenhum.
fn fallback_atalho(
    antigo_texto: &str,
    antigo_id: Option<u32>,
    registrados_ids: &[u32],
    valendo_ids: &[u32],
) -> Option<String> {
    let texto = antigo_texto.trim();
    let id = antigo_id?;
    if texto.is_empty()
        || !registrados_ids.contains(&id)
        || valendo_ids.contains(&id)
    {
        return None;
    }
    Some(texto.to_string())
}

/// Registra os atalhos globais da configuração de forma robusta:
/// - os novos são registrados ANTES de soltar os antigos que saíram;
/// - se um falhar (tecla ocupada por outro programa, inválida ou repetida
///   entre duas funções), os demais continuam valendo — nada de perder
///   todos por causa de um;
/// - 2.18.0 (item 37): a função cujo atalho novo falhou MANTÉM o
///   antigo registrado (config efetiva volta p/ ele e quem chama
///   grava a efetiva), em vez de ficar sem atalho;
/// - devolve (config efetiva, Err com mensagem legível do que falhou).
/// Atenção: mesmo com Err, os atalhos que funcionaram JÁ estão valendo.
/// Na abertura `antigo` é None: nada estava registrado, a config fica
/// como está e a próxima abertura tenta de novo.
fn register_shortcuts(
    app: &AppHandle,
    cfg: &Config,
    antigo: Option<&Config>,
) -> (Config, Result<(), String>) {
    let gs = app.global_shortcut();
    let desejados: [(&str, &str, &str); 3] = [
        ("apertar para falar", cfg.ptt_shortcut.trim(),
         antigo.map(|c| c.ptt_shortcut.trim()).unwrap_or("")),
        ("mutar", cfg.mute_shortcut.trim(),
         antigo.map(|c| c.mute_shortcut.trim()).unwrap_or("")),
        ("ensurdecer", cfg.deafen_shortcut.trim(),
         antigo.map(|c| c.deafen_shortcut.trim()).unwrap_or("")),
    ];
    let antigos = ATALHOS_REGISTRADOS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    let antigos_ids: Vec<u32> = antigos
        .iter()
        .filter_map(|t| Shortcut::from_str(t).ok().map(|s| s.id()))
        .collect();

    let mut efetiva = cfg.clone();
    let mut falhas: Vec<String> = Vec::new();
    let mut valendo: Vec<String> = Vec::new();
    let mut valendo_ids: Vec<u32> = Vec::new();
    // Duas passadas (item 44): primeiro TODOS os desejados; so
    // depois o fallback do antigo. Numa passada so, o fallback de
    // uma funcao podia ficar com a tecla que outra funcao pediu
    // (duplicando/conflitando) e a outra perdia sem necessidade.
    let mut pendentes_fallback: Vec<(usize, String)> = Vec::new();
    for (i, (nome, texto, _texto_antigo)) in desejados.iter().enumerate() {
        if texto.is_empty() {
            continue; // limpar o atalho é escolha: antigo sai mesmo
        }
        let resultado: Result<Shortcut, String> = match Shortcut::from_str(texto) {
            Err(_) => Err(format!("{nome} (\"{texto}\") é um atalho inválido")),
            Ok(shortcut) if valendo_ids.contains(&shortcut.id()) => Err(format!(
                "{nome} (\"{texto}\") usa a mesma tecla de outra função"
            )),
            // So pula o registro se estiver registrado DE VERDADE
            // (21): a lista interna podia dizer que sim apos um
            // unregister que liberou no sistema mas falhou aqui —
            // atalho morto em silencio, "ocupado" p/ os outros.
            Ok(shortcut) if antigos_ids.contains(&shortcut.id())
                && gs.is_registered(shortcut) => {
                Ok(shortcut)
            }
            Ok(shortcut) => match gs.register(shortcut) {
                Ok(()) => {
                    log_diag(app, &format!("atalho registrado: {nome} = {texto}"));
                    Ok(shortcut)
                }
                Err(e) => {
                    log_diag(app, &format!("FALHA ao registrar {nome} = {texto}: {e}"));
                    Err(format!(
                        "{nome} (\"{texto}\") — tecla provavelmente ocupada por outro programa"
                    ))
                }
            },
        };
        match resultado {
            Ok(shortcut) => {
                valendo.push(texto.to_string());
                valendo_ids.push(shortcut.id());
            }
            Err(falha) => pendentes_fallback.push((i, falha)),
        }
    }
    for (i, falha) in pendentes_fallback {
        let (nome, _texto, texto_antigo) = desejados[i];
        let antigo_id = Shortcut::from_str(texto_antigo)
            .ok().map(|s| s.id());
        match fallback_atalho(
            texto_antigo, antigo_id, &antigos_ids, &valendo_ids,
        ) {
            Some(mantido) => {
                // Antigo da lista mas fora do sistema (21): registra
                // de novo; se nem isso der, nao finge que manteve.
                let antigo_shortcut = Shortcut::from_str(&mantido).ok();
                let registrado = antigo_shortcut
                    .map(|s| gs.is_registered(s)
                        || gs.register(s).is_ok())
                    .unwrap_or(false);
                if !registrado {
                    falhas.push(format!(
                        "{falha}; o atalho antigo \"{mantido}\" tambem nao registrou"));
                    continue;
                }
                log_diag(app, &format!(
                    "atalho novo de {nome} falhou; mantido o antigo {mantido}"));
                valendo_ids.push(antigo_id.unwrap());
                valendo.push(mantido.clone());
                match i {
                    0 => efetiva.ptt_shortcut = mantido.clone(),
                    1 => efetiva.mute_shortcut = mantido.clone(),
                    _ => efetiva.deafen_shortcut = mantido.clone(),
                }
                falhas.push(format!(
                    "{falha}; mantido o atalho antigo \"{mantido}\""));
            }
            None => falhas.push(falha),
        }
    }

    // Só agora solta os antigos que não estão mais valendo (os novos
    // e os mantidos já valem; sem janela sem atalho nenhum).
    // Pos-2.21.2 item 30: antigo que NAO liberou continua na lista
    // de registrados — antes ele sumia da lista mas seguia
    // registrado no sistema (tecla presa p/ outros programas) e
    // registrar de novo falhava como "ocupada" sem retry possivel.
    let mut nao_liberados: Vec<String> = Vec::new();
    for texto in &antigos {
        match Shortcut::from_str(texto) {
            Ok(shortcut) => {
                if valendo_ids.contains(&shortcut.id()) {
                    continue;
                }
                // Ja fora do sistema = liberado (21), mesmo que a
                // lista interna ainda o tivesse.
                if !gs.is_registered(shortcut) {
                    continue;
                }
                match gs.unregister(shortcut) {
                    Ok(()) => log_diag(app, &format!("atalho antigo liberado: {texto}")),
                    Err(e) => {
                        if gs.is_registered(shortcut) {
                            // Segue capturando a tecla no sistema:
                            // mantem na lista p/ tentar de novo E
                            // avisa quem chamou (21) — antes o
                            // sucesso era anunciado com a tecla
                            // antiga ainda presa.
                            log_diag(app, &format!(
                                "não consegui liberar {texto}: {e} (tento de novo no próximo registro)"));
                            nao_liberados.push(texto.clone());
                            falhas.push(format!(
                                "nao consegui liberar o atalho antigo \"{texto}\" (ele segue capturando a tecla; tento de novo no proximo salvamento)"));
                        } else {
                            log_diag(app, &format!(
                                "atalho antigo liberado apesar do erro: {texto} ({e})"));
                        }
                    }
                }
            }
            Err(_) => {
                nao_liberados.push(texto.clone());
                falhas.push(format!(
                    "atalho antigo \"{texto}\" ilegivel; nao consegui liberar"));
            }
        }
    }
    for texto in nao_liberados {
        if !valendo.contains(&texto) {
            valendo.push(texto);
        }
    }
    *ATALHOS_REGISTRADOS
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = valendo;

    atualizar_ids_atalhos(&efetiva);
    let resultado = if falhas.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "atalho(s) não registrado(s): {}. Os demais atalhos foram mantidos.",
            falhas.join("; ")
        ))
    };
    (efetiva, resultado)
}

/// IDs dos atalhos valendo (ptt/mutar/ensurdecer), p/ o handler
/// global comparar sem clonar a config inteira nem reparsear os
/// tres aceleradores a CADA evento — inclusive auto-repeat com a
/// tecla segurada (item 41). Atualizado em register_shortcuts,
/// unico caminho que muda o que esta registrado.
static ATALHO_IDS: Mutex<(Option<u32>, Option<u32>, Option<u32>)> =
    Mutex::new((None, None, None));

fn atualizar_ids_atalhos(cfg: &Config) {
    let id = |texto: &str| {
        let t = texto.trim();
        if t.is_empty() { None }
        else { Shortcut::from_str(t).ok().map(|s| s.id()) }
    };
    *ATALHO_IDS.lock().unwrap_or_else(|e| e.into_inner()) =
        (id(&cfg.ptt_shortcut), id(&cfg.mute_shortcut),
         id(&cfg.deafen_shortcut));
}

/// Atalhos da config efetiva diferem dos pedidos? (fallback do item 37)
fn atalhos_diferem(a: &Config, b: &Config) -> bool {
    a.ptt_shortcut != b.ptt_shortcut
        || a.mute_shortcut != b.mute_shortcut
        || a.deafen_shortcut != b.deafen_shortcut
}

/// Injeta um evento na página do FST (janela principal).
fn dispatch_to_page(app: &AppHandle, js: &str) {
    // Item 75: sem log por evento (PTT apertar/soltar enchia o log e
    // fazia I/O no caminho do atalho); so falha fica registrada.
    match app.get_webview_window("main") {
        Some(window) => {
            if let Err(e) = window.eval(js) {
                log_diag(app, &format!("dispatch para a página falhou: {e}"));
            }
        }
        None => log_diag(app, "dispatch: janela principal não encontrada"),
    }
}

/// Solta o PTT na página preventivamente. Ao trocar a tecla/botão do
/// apertar-para-falar com ele ainda apertado, o "soltou" da tecla/botão
/// antigo nunca chega (atalho desregistrado / hook já olhando outro
/// botão) e a página ficaria falando para sempre. O mesmo vale se o
/// hook do mouse morrer/for removido pelo Windows, ao sair da voz e ao
/// encerrar o app. pressed:false com o PTT já solto é inofensivo
/// (idempotente na página).
///
/// A trava de dispatch + a geração garantem a ordem contra a thread que
/// processa os eventos do mouse: um "apertou" já enfileirado antes do
/// soltar preventivo carrega a geração antiga e é descartado ao sair da
/// fila, nunca re-aperta depois do soltar.
/// PTT de teclado apertado (dedupe de auto-repeat, item 86).
static PTT_TECLA_APERTADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Ultimo estado de PTT enviado p/ a pagina (item 20): teclado e
/// mouse sao DUAS fontes do mesmo apertar-para-falar — segurar os
/// dois e soltar um NAO fecha o microfone se o outro continua
/// segurado. Quem vai p/ a pagina e o OU das duas fontes, so na
/// transicao do combinado.
static PTT_PAGINA_APERTADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn ptt_combinado(tecla: bool, mouse: bool) -> bool {
    tecla || mouse
}

/// Envia o PTT combinado se ele mudou. Exige a
/// PTT_DISPATCH_TRAVA ja segurada por quem chama (teclado, thread
/// do mouse e soltar preventivo serializam nela; Mutex nao e
/// reentrante).
fn sincronizar_ptt_pagina_com_trava(app: &AppHandle) {
    let combinado = ptt_combinado(
        PTT_TECLA_APERTADO.load(std::sync::atomic::Ordering::SeqCst),
        ptt_mouse_apertado(),
    );
    if PTT_PAGINA_APERTADO.swap(
        combinado, std::sync::atomic::Ordering::SeqCst) != combinado
    {
        dispatch_to_page(
            app,
            &format!(
                "window.dispatchEvent(new CustomEvent('fst-global-ptt', {{ detail: {{ pressed: {combinado} }} }}))"
            ),
        );
    }
}

fn soltar_ptt_preventivo(app: &AppHandle, motivo: &str) {
    PTT_TECLA_APERTADO.store(false, std::sync::atomic::Ordering::SeqCst);
    let _trava = PTT_DISPATCH_TRAVA
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    ptt_mouse_soltar_geracao();
    *PTT_MOUSE_APERTADO_DESDE
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    PTT_PAGINA_APERTADO.store(false, std::sync::atomic::Ordering::SeqCst);
    log_diag(app, &format!("PTT solto preventivamente ({motivo})"));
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
//
// Regra de ouro do WH_MOUSE_LL: o callback precisa voltar rápido — se
// demorar (o Windows tem um teto, LowLevelHooksTimeout), o sistema
// REMOVE o hook em silêncio e o PTT de mouse morre sem aviso, podendo
// ficar preso apertado. Por isso o callback abaixo NÃO faz I/O nenhum
// (nem arquivo/log, nem injetar na página, nem alocar texto): ele só
// confere o botão, deduplica a transição e enfileira um evento pequeno
// num canal; uma thread separada (processar_eventos_mouse) injeta na
// página e loga. Se mesmo assim o hook morrer (fila de mensagens
// encerrada/erro, ou falha ao instalar), a thread do hook solta o PTT
// preventivamente e reinstala o hook com espera crescente — nunca em
// loop apertado. Limite honesto: remoção silenciosa pelo Windows com a
// thread viva não tem como ser detectada por API; a defesa é o
// callback instantâneo (não há mais o que estourar o teto) + o vigia
// de "apertado há tempo demais" na thread processadora.
#[cfg(windows)]
static APP_GLOBAL: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
/// Botão configurado no padrão do navegador: 1=meio, 2=direito, 3=voltar,
/// 4=avançar, 0=nenhum.
static PTT_MOUSE_BTN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Estado do PTT de mouse EMPACOTADO num atomico so:
/// (geracao << 1) | apertado. Geracao e apertado separados tinham
/// corrida estreita: o hook marcava apertado, o soltar preventivo
/// zerava e subia a geracao, e o hook lia a geracao NOVA e
/// enfileirava "apertou" dela — o soltar fisico depois nao era
/// transicao e o microfone ficava aberto ate o teto de 10 min.
/// Com um atomico so, transicao+geracao sao o MESMO CAS: ou o
/// apertou nasce na geracao velha (descartado na fila pelo
/// preventivo que veio depois), ou nasce depois do preventivo com
/// o estado apertado coerente (o soltar fisico e transicao e
/// fecha). Soltar preventivo incrementa a geracao e zera o
/// apertado no mesmo passo; evento de geracao antiga e descartado
/// na fila (ver soltar_ptt_preventivo).
static PTT_MOUSE_ESTADO: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn ptt_mouse_apertado() -> bool {
    PTT_MOUSE_ESTADO.load(std::sync::atomic::Ordering::SeqCst) & 1 == 1
}
fn ptt_mouse_geracao() -> u64 {
    PTT_MOUSE_ESTADO.load(std::sync::atomic::Ordering::SeqCst) >> 1
}
/// Soltar preventivo: geracao nova + apertado zerado, atomico.
fn ptt_mouse_soltar_geracao() {
    let _ = PTT_MOUSE_ESTADO.fetch_update(
        std::sync::atomic::Ordering::SeqCst,
        std::sync::atomic::Ordering::SeqCst,
        |estado| Some(((estado >> 1).wrapping_add(1)) << 1),
    );
}
/// Serializa injetar PTT do mouse na página vs. soltar preventivo.
static PTT_DISPATCH_TRAVA: Mutex<()> = Mutex::new(());
/// Desde quando o PTT do mouse está apertado (vigia anti-preso).
static PTT_MOUSE_APERTADO_DESDE: Mutex<Option<std::time::Instant>> = Mutex::new(None);
/// Teto de apertado contínuo: ninguém segura o PTT por 10 min falando;
/// passando disso é "soltou" perdido (hook removido em silêncio etc.) e
/// o vigia solta preventivamente p/ o microfone não ficar aberto.
const PTT_MOUSE_TETO_APERTADO: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// Nome do botão ("Mouse3" etc.) -> número interno; 0 = sem mouse.
fn botao_mouse_numero(texto: &str) -> u32 {
    match texto.trim() {
        "Mouse3" => 1,
        "Mouse2" => 2,
        "Mouse4" => 3,
        "Mouse5" => 4,
        _ => 0,
    }
}

fn aplicar_ptt_mouse(texto: &str) {
    let btn = botao_mouse_numero(texto);
    let antigo = PTT_MOUSE_BTN.swap(btn, std::sync::atomic::Ordering::SeqCst);
    // Trocou o botão com o antigo apertado (ou apertado bem na janela
    // entre o soltar preventivo de quem chamou e esta troca): o
    // "soltou" do botão antigo não casa mais com o novo e nunca
    // chegaria — solta agora p/ não ficar preso falando.
    if antigo != btn && ptt_mouse_apertado() {
        #[cfg(windows)]
        if let Some(app) = APP_GLOBAL.get() {
            soltar_ptt_preventivo(app, "troca do botão do mouse com ele apertado");
            return;
        }
        // Sem app/hook ainda (início): só zera o estado e invalida a fila.
        ptt_mouse_soltar_geracao();
        *PTT_MOUSE_APERTADO_DESDE
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }
}

/// Evento do mouse já filtrado/deduplicado pelo callback do hook.
#[cfg(windows)]
#[derive(Clone, Copy)]
struct EventoMouse {
    pressed: bool,
    geracao: u64,
}

/// Canal callback -> thread processadora. Limitado: se encher (thread
/// travada), o callback descarta sem bloquear — e marca o soltar
/// pendente abaixo se o descartado era um "soltou".
#[cfg(windows)]
static MOUSE_TX: std::sync::OnceLock<std::sync::mpsc::SyncSender<EventoMouse>> =
    std::sync::OnceLock::new();
/// Um "soltou" foi descartado por fila cheia nesta geração: a thread
/// processadora solta preventivamente ao drenar (se nenhum apertar novo
/// tiver vindo depois — aí o pendente é de um apertar já encerrado).
#[cfg(windows)]
static MOUSE_SOLTAR_PENDENTE: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static MOUSE_SOLTAR_PENDENTE_GERACAO: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
/// Eventos descartados por fila cheia (a processadora loga a diferença;
/// o callback nunca loga).
/// Espelho atomico do EM_VOZ p/ o callback do hook (item 27):
/// callback nao pode pegar Mutex (espera = hook removido).
static EM_VOZ_ATOMICO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// HWNDs das nossas janelas (0 = ainda nao existe): Mouse2
/// suprimido nao vale dentro do proprio FST (menu de contexto
/// da pagina continua funcionando).
#[cfg(windows)]
static JANELA_MAIN_HWND: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
#[cfg(windows)]
static JANELA_CONFIG_HWND: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
/// O apertar do Mouse2 foi suprimido: o soltar correspondente
/// tambem e (senao o menu abre no soltar — item 27).
#[cfg(windows)]
static MOUSE2_SUPRIMIDO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static MOUSE_DESCARTADOS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(windows)]
unsafe extern "system" fn mouse_hook_proc(
    code: i32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if code >= 0 {
        let btn_alvo = PTT_MOUSE_BTN.load(Ordering::Relaxed);
        if btn_alvo != 0 {
            let (btn, pressed) = match wparam as u32 {
                WM_MBUTTONDOWN => (1, true),
                WM_MBUTTONUP => (1, false),
                WM_RBUTTONDOWN | WM_NCRBUTTONDOWN => (2, true),
                WM_RBUTTONUP | WM_NCRBUTTONUP => (2, false),
                WM_XBUTTONDOWN | WM_XBUTTONUP => {
                    // O botão lateral vem na palavra alta do mouseData
                    // da MSLLHOOKSTRUCT (lParam): 1 = voltar (Mouse4),
                    // 2 = avançar (Mouse5). NÃO é o wParam — ler de lá
                    // fazia os dois laterais virarem Mouse5.
                    let info = &*(lparam as *const MSLLHOOKSTRUCT);
                    let x = (info.mouseData >> 16) & 0xffff;
                    // XBUTTON desconhecido nao vira Mouse5 (44).
                    (match x { 1 => 3, 2 => 4, _ => 0 },
                     wparam as u32 == WM_XBUTTONDOWN)
                }
                _ => (0, false),
            };
            // Evento INJETADO nao vale (item 14): LLMHF_INJECTED
            // (0x1) / LLMHF_LOWER_IL_INJECTED (0x2) na MSLLHOOKSTRUCT
            // = clique sintetico (SendInput, macro, outro programa).
            // PTT so com o botao fisico; injetado nem mexe no estado
            // (soltar injetado nao solta apertar fisico e vice-versa).
            // Injetado conferido p/ QUALQUER botao, nao so o alvo:
            // o soltar injetado do Mouse2 (macro/SendInput) com
            // outro botao configurado consumia a supressao do
            // apertar fisico suprimido, e o soltar fisico depois
            // abria o menu de contexto que a supressao existe p/
            // evitar.
            let injetado = btn != 0 && {
                let info = &*(lparam as *const MSLLHOOKSTRUCT);
                info.flags & 0x3 != 0
            };
            // Só transições: apertar repetido/soltar sem apertar não
            // enfileira nada (clique duplo rápido vira apertou/soltou/
            // apertou/soltou, na ordem, sem duplicar estado).
            // Mouse2 em voz (pos-2.29.0 item 27): sem suprimir,
            // soltar o PTT abria o menu de contexto do jogo/app
            // (captura terminava em menu). Em voz e fora das
            // nossas janelas, o clique direito e SO o PTT:
            // apertar e soltar nao chegam ao programa da frente.
            // Fora de voz ou dentro do FST, clique normal.
            let suprimir_mouse2 = btn == 2 && btn_alvo == 2
                && !injetado
                && EM_VOZ_ATOMICO.load(Ordering::Relaxed)
                && {
                    // Item 18: HWND guardado pode ficar VELHO
                    // (config fechada/recriada) e o Windows
                    // REUTILIZA o numero p/ janela de outro
                    // programa — comparar so o numero deixava de
                    // suprimir no programa alheio (menu abria) ou
                    // suprimia na nossa janela nova. Quem decide
                    // e o DONO da janela da frente: processo nosso
                    // = clique normal; outro processo = suprime.
                    // Os HWNDs guardados ficam como atalho e sao
                    // limpos no Destroyed/registrar_hwnds.
                    let frente = GetForegroundWindow();
                    if frente.is_null() {
                        false
                    } else {
                        let frente_n = frente as usize;
                        if frente_n
                            == JANELA_MAIN_HWND.load(Ordering::Relaxed)
                            || frente_n
                                == JANELA_CONFIG_HWND
                                    .load(Ordering::Relaxed)
                        {
                            false
                        } else {
                            let mut pid_frente: u32 = 0;
                            GetWindowThreadProcessId(
                                frente, &mut pid_frente);
                            pid_frente != 0
                                && pid_frente != std::process::id()
                        }
                    }
                };
            if suprimir_mouse2 && pressed {
                MOUSE2_SUPRIMIDO.store(true, Ordering::SeqCst);
            }
            // So o soltar FISICO do Mouse2 consome a supressao:
            // injetado nao consome nem suprime.
            let suprimir = suprimir_mouse2
                || (btn == 2 && !pressed && !injetado
                    && MOUSE2_SUPRIMIDO.swap(false, Ordering::SeqCst));
            // Transicao no estado empacotado (geracao+apertado num
            // CAS so): a geracao do evento e a do instante da
            // transicao, nunca uma lida depois de um soltar
            // preventivo no meio. CAS que perde p/ o preventivo
            // rele: apertar que comecou antes dele e so processou
            // depois nasce na geracao nova COM o estado apertado
            // (o soltar fisico fecha); soltar sem transicao nao
            // enfileira nada.
            let mut transicao: Option<u64> = None;
            if !injetado && btn == btn_alvo {
                let alvo_bit = u64::from(pressed);
                let mut estado = PTT_MOUSE_ESTADO.load(Ordering::SeqCst);
                loop {
                    if estado & 1 == alvo_bit {
                        break;
                    }
                    match PTT_MOUSE_ESTADO.compare_exchange_weak(
                        estado,
                        (estado & !1) | alvo_bit,
                        Ordering::SeqCst,
                        Ordering::SeqCst,
                    ) {
                        Ok(_) => {
                            transicao = Some(estado >> 1);
                            break;
                        }
                        Err(atual) => {
                            estado = atual;
                            std::hint::spin_loop();
                        }
                    }
                }
            }
            if let Some(geracao) = transicao {
                // Corrida (44): o botao trocou entre ler o alvo e o
                // CAS — desfaz (so se ninguem mexeu no estado desde
                // entao) e nao enfileira apertar do botao antigo (o
                // soltar dele nunca casaria com o novo). A supressao
                // do Mouse2 continua valendo neste retorno.
                if PTT_MOUSE_BTN.load(Ordering::SeqCst) != btn_alvo {
                    if pressed {
                        let _ = PTT_MOUSE_ESTADO.compare_exchange(
                            (geracao << 1) | 1,
                            geracao << 1,
                            Ordering::SeqCst,
                            Ordering::SeqCst,
                        );
                    }
                    if suprimir {
                        return 1;
                    }
                    return CallNextHookEx(
                        std::ptr::null_mut(), code, wparam, lparam);
                }
                if let Some(tx) = MOUSE_TX.get() {
                    if tx.try_send(EventoMouse { pressed, geracao }).is_err() {
                        MOUSE_DESCARTADOS.fetch_add(1, Ordering::Relaxed);
                        if !pressed {
                            MOUSE_SOLTAR_PENDENTE_GERACAO.store(geracao, Ordering::SeqCst);
                            MOUSE_SOLTAR_PENDENTE.store(true, Ordering::SeqCst);
                        }
                    }
                }
            }
            if suprimir {
                return 1;
            }
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// Thread que injeta os eventos do mouse na página e loga — todo o I/O
/// fica aqui, nunca no callback do hook. Também é o vigia anti-preso:
/// apertado além do teto, ou "soltou" descartado por fila cheia, solta
/// preventivamente.
#[cfg(windows)]
fn processar_eventos_mouse(rx: std::sync::mpsc::Receiver<EventoMouse>) {
    use std::sync::atomic::Ordering;
    let mut descartados_logados = 0u32;
    loop {
        // Espera adaptativa (item 39): parado sem PTT apertado,
        // acorda so a cada 5 min (antes 10s p/ sempre); apertado,
        // acorda no teto anti-preso; soltar pendente, logo.
        let espera = if MOUSE_SOLTAR_PENDENTE.load(Ordering::SeqCst) {
            std::time::Duration::from_secs(1)
        } else if let Some(desde) = *PTT_MOUSE_APERTADO_DESDE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
        {
            PTT_MOUSE_TETO_APERTADO
                .saturating_sub(desde.elapsed())
                .min(std::time::Duration::from_secs(60))
                .max(std::time::Duration::from_millis(100))
        } else {
            std::time::Duration::from_secs(300)
        };
        match rx.recv_timeout(espera) {
            Ok(evento) => {
                if let Some(app) = APP_GLOBAL.get() {
                    let _trava = PTT_DISPATCH_TRAVA
                        .lock()
                        .unwrap_or_else(|e| e.into_inner());
                    if evento.geracao == ptt_mouse_geracao() {
                        *PTT_MOUSE_APERTADO_DESDE
                            .lock()
                            .unwrap_or_else(|e| e.into_inner()) = if evento.pressed {
                            Some(std::time::Instant::now())
                        } else {
                            None
                        };
                        // Item 20: combinado teclado+mouse —
                        // soltar o mouse com a tecla segurada
                        // nao fecha o microfone (e vice-versa).
                        sincronizar_ptt_pagina_com_trava(app);
                    }
                    // Geração antiga: um soltar preventivo já passou por
                    // cima deste evento; descartar é o comportamento certo.
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return,
        }
        let Some(app) = APP_GLOBAL.get() else { continue };
        let descartados = MOUSE_DESCARTADOS.load(Ordering::Relaxed);
        if descartados != descartados_logados {
            log_diag(
                app,
                &format!(
                    "hook do mouse: {} evento(s) descartado(s) por fila cheia",
                    descartados - descartados_logados
                ),
            );
            descartados_logados = descartados;
        }
        if MOUSE_SOLTAR_PENDENTE.swap(false, Ordering::SeqCst)
            && MOUSE_SOLTAR_PENDENTE_GERACAO.load(Ordering::SeqCst)
                == ptt_mouse_geracao()
            && !ptt_mouse_apertado()
        {
            soltar_ptt_preventivo(app, "\"soltou\" do mouse descartado por fila cheia");
        }
        let apertado_ha = PTT_MOUSE_APERTADO_DESDE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map(|desde| desde.elapsed());
        if apertado_ha.map(|d| d > PTT_MOUSE_TETO_APERTADO).unwrap_or(false) {
            soltar_ptt_preventivo(app, "botão do mouse apertado além do teto (preso?)");
        }
    }
}

#[cfg(windows)]
fn iniciar_hook_mouse(app: &AppHandle) {
    let _ = APP_GLOBAL.set(app.clone());
    // Fila + thread processadora, uma única vez: uma segunda chamada
    // não pode trocar a fila (a processadora antiga morreria e o
    // callback passaria a descartar tudo).
    let (tx, rx) = std::sync::mpsc::sync_channel::<EventoMouse>(64);
    if MOUSE_TX.set(tx).is_err() {
        return;
    }
    std::thread::spawn(move || processar_eventos_mouse(rx));
    std::thread::spawn(|| unsafe {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        // Reinstala se morrer, com espera crescente (1s, 2s, 5s, 15s,
        // 60s, teto 5 min): sem loop apertado nem log a cada instante,
        // e volta sozinho quando o Windows deixar. Rodou bem por mais
        // de 1 min antes de morrer: a espera volta ao começo.
        let esperas = [1u64, 2, 5, 15, 60, 300];
        let mut tentativa = 0usize;
        loop {
            let hook = SetWindowsHookExW(
                WH_MOUSE_LL,
                Some(mouse_hook_proc),
                GetModuleHandleW(std::ptr::null()),
                0,
            );
            if hook.is_null() {
                let erro = GetLastError();
                if let Some(app) = APP_GLOBAL.get() {
                    log_diag(
                        app,
                        &format!("FALHA ao instalar o hook global do mouse (erro {erro})"),
                    );
                    soltar_ptt_preventivo(app, "hook do mouse não instalou");
                }
            } else {
                if let Some(app) = APP_GLOBAL.get() {
                    log_diag(app, "hook global do mouse instalado");
                }
                let instalado_em = std::time::Instant::now();
                // O hook só recebe eventos com uma fila de mensagens ativa.
                let mut msg: MSG = std::mem::zeroed();
                let mut retorno;
                loop {
                    retorno = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
                    if retorno <= 0 {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                UnhookWindowsHookEx(hook);
                if instalado_em.elapsed() > std::time::Duration::from_secs(60) {
                    tentativa = 0;
                }
                if let Some(app) = APP_GLOBAL.get() {
                    // retorno 0 = WM_QUIT, -1 = erro. Nos dois casos o
                    // hook acabou: solta o PTT p/ não ficar preso e
                    // tenta reinstalar abaixo.
                    log_diag(
                        app,
                        &format!(
                            "hook global do mouse encerrou (GetMessageW={retorno}); vou reinstalar"
                        ),
                    );
                    soltar_ptt_preventivo(app, "hook do mouse encerrou");
                }
            }
            let espera = esperas[tentativa.min(esperas.len() - 1)];
            tentativa = tentativa.saturating_add(1);
            std::thread::sleep(std::time::Duration::from_secs(espera));
        }
    });
}

/// Guarda os HWNDs das nossas janelas p/ o hook do Mouse2
/// (item 27) e religa a bandeja se o Explorer reiniciar.
#[cfg(windows)]
fn registrar_hwnds(app: &AppHandle) {
    // Item 18: janela ausente/ilegivel LIMPA o HWND guardado —
    // antes o numero velho ficava e, reutilizado pelo Windows
    // p/ outro programa, desligava a supressao do Mouse2 nele.
    let hwnd_de = |rotulo: &str| -> usize {
        app.get_webview_window(rotulo)
            .and_then(|janela| janela.hwnd().ok())
            .map(|h| h.0 as usize)
            .unwrap_or(0)
    };
    JANELA_MAIN_HWND.store(
        hwnd_de("main"), std::sync::atomic::Ordering::SeqCst);
    JANELA_CONFIG_HWND.store(
        hwnd_de("config"), std::sync::atomic::Ordering::SeqCst);
}

/// Janela destruida: o HWND dela nao vale mais (item 18).
#[cfg(windows)]
fn limpar_hwnd_janela(rotulo: &str) {
    use std::sync::atomic::Ordering;
    match rotulo {
        "main" => JANELA_MAIN_HWND.store(0, Ordering::SeqCst),
        "config" => JANELA_CONFIG_HWND.store(0, Ordering::SeqCst),
        _ => {}
    }
}

/// Bandeja apos o Explorer reiniciar (pos-2.29.0 item 27):
/// quando o explorer.exe cai e volta, ele manda a mensagem
/// registrada "TaskbarCreated" em BROADCAST p/ as janelas de
/// TOPO e os icones de bandeja somem ate o dono readicionar.
/// A janela vigia tem que ser top-level (oculta, toolwindow,
/// sem ativar, tamanho zero, nunca mostrada): janela
/// message-only NAO recebe broadcast — a versao anterior
/// escutava numa message-only e o icone nao voltava apos o
/// restart do Explorer, com o app escondido na bandeja sem
/// jeito de reabrir. Ao receber, forca o icone a voltar
/// (esconde+mostra, tooltip restaurado).
#[cfg(windows)]
fn vigiar_bandeja_explorer(app: AppHandle) {
    static INICIADO: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if INICIADO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || unsafe {
        use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        let nome_classe: Vec<u16> = "FstTaskbarWatcher\0"
            .encode_utf16().collect();
        let nome_msg: Vec<u16> = "TaskbarCreated\0"
            .encode_utf16().collect();
        let msg_taskbar = RegisterWindowMessageW(nome_msg.as_ptr());
        if msg_taskbar == 0 {
            return;
        }
        // O AppHandle vai pelo GWLP_USERDATA da janela.
        unsafe extern "system" fn proc_bandeja(
            hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM,
        ) -> LRESULT {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DefWindowProcW, GetWindowLongPtrW, GWLP_USERDATA,
            };
            let bruto = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if bruto != 0 {
                let dados = &*(bruto as *const (AppHandle, u32));
                if msg == dados.1 {
                    if let Some(tray) = dados.0.tray_by_id("fst-tray") {
                        let _ = tray.set_visible(false);
                        let _ = tray.set_visible(true);
                        let _ = tray.set_tooltip(Some(TOOLTIP_BANDEJA));
                    }
                    log_diag(&dados.0,
                        "Explorer reiniciou (TaskbarCreated): icone da bandeja readicionado");
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        let classe = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(proc_bandeja),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: GetModuleHandleW(std::ptr::null()),
            hIcon: std::ptr::null_mut(),
            hCursor: std::ptr::null_mut(),
            hbrBackground: std::ptr::null_mut(),
            lpszMenuName: std::ptr::null(),
            lpszClassName: nome_classe.as_ptr(),
        };
        if RegisterClassW(&classe) == 0 {
            return;
        }
        // Top-level OCULTA (sem WS_VISIBLE, nunca ShowWindow):
        // WS_POPUP + TOOLWINDOW/NOACTIVATE = fora da barra de
        // tarefas e do Alt-Tab, sem roubar foco; pai nulo e o
        // que a coloca na lista de broadcast do TaskbarCreated.
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            nome_classe.as_ptr(), std::ptr::null(),
            WS_POPUP, 0, 0, 0, 0,
            std::ptr::null_mut(), std::ptr::null_mut(),
            classe.hInstance, std::ptr::null(),
        );
        if hwnd.is_null() {
            return;
        }
        // App elevado x Explorer nao: sem liberar a mensagem no
        // filtro UIPI, o broadcast do Explorer (integridade
        // menor) nao atravessa p/ esta janela.
        ChangeWindowMessageFilterEx(
            hwnd, msg_taskbar, MSGFLT_ALLOW, std::ptr::null_mut());
        // Vive enquanto o processo viver (nunca liberado).
        let dados = Box::leak(Box::new((app, msg_taskbar)));
        SetWindowLongPtrW(
            hwnd, GWLP_USERDATA, dados as *mut _ as isize);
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

/// Abertura pelo autostart minimizado ainda não foi "aberta" pelo
/// usuário: conectar sozinho no servidor não deve pipocar a janela ao
/// ligar o PC. Qualquer abertura explícita (bandeja, segunda abertura,
/// conectar pela janelinha) limpa isto via show_main.
static ABERTURA_MINIMIZADA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn show_main(app: &AppHandle) {
    ABERTURA_MINIMIZADA.store(false, std::sync::atomic::Ordering::SeqCst);
    // Item 27: capability que falhou no setup tenta de novo ao
    // abrir a janela (sem isto, so salvar/conectar de novo
    // re-registrava e os comandos da pagina seguiam mortos).
    if let Ok(url) = server_url_do_app(app).trim().parse::<tauri::Url>() {
        registrar_capability_servidor(app, &url);
    }
    // Item 12: principal destruida (ex.: fechada com configuracoes
    // aberta numa versao antiga) nao deixa Abrir/Mutar da bandeja
    // mortos — recria a janela e navega p/ o servidor salvo.
    if app.get_webview_window("main").is_none() {
        match criar_janela_principal(app) {
            Ok(window) => {
                let salvo = server_url_do_app(app);
                if let Ok(url) = salvo.trim().parse::<tauri::Url>() {
                    if !url_eh_tunel(&salvo) {
                        let _ = window.navigate(url);
                    }
                }
            }
            Err(e) => log_diag(app, &format!("não consegui recriar a janela principal: {e}")),
        }
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    limpar_aviso_bandeja(app);
    // Abriu a janela: se havia atualização adiada (em voz/bandeja), é
    // agora que o aviso pode aparecer (se ainda estiver em voz com o
    // adiamento ligado, a verificação adia de novo sozinha).
    disparar_atualizacao_pendente(app);
}


// ---------------------------------------------------------------------------
// Etapa D (6/29/75): quem pode chamar comando do app, navegacao e limites
// ---------------------------------------------------------------------------
// Capability remota SO da origem EXATA do servidor salvo,
// registrada em tempo de execucao (pos-2.34.1 item 10): a lista
// estatica antiga liberava QUALQUER subdominio de tunel
// (trycloudflare/ngrok/duckdns) e um iframe de outro tunel
// embutido na pagina passava na capability, enquanto o Rust
// conferia so a URL da janela principal (o servidor salvo).
// Alem da capability exata, o Rust confere a cada comando a URL
// ATUAL da janela principal E a origem do frame chamador
// quando o IPC a traz (header Origin do caminho fetch; o
// fallback postMessage, caminho normal da pagina remota cuja
// CSP bloqueia o fetch p/ ipc.localhost, nao traz header e
// segue valendo a conferencia da janela + capability exata).
// Um FST alheio (ou site qualquer num tunel) aberto na janela
// nao registra atalho global, nao mexe em presenca/voz/bandeja
// nem pede atualizacao. Comando local (get/save/connect) so da
// tela local do app (tauri:// ou janela de configuracoes).

/// Origem comparavel (esquema, host minusculo, porta efetiva).
fn origem_de(url: &tauri::Url) -> Option<(String, String, u16)> {
    let scheme = url.scheme().to_lowercase();
    if scheme != "http" && scheme != "https" {
        return None;
    }
    // IPv6 literal (pos-2.21.2 item 5): host_str() devolve "[::1]"
    // COM colchetes. Sem tirar, mesma_origem nunca casava ::1 com
    // localhost e capability/probe montavam "[[::1]]" (invalido).
    let bruto = url.host_str()?.to_lowercase();
    let host = bruto
        .strip_prefix('[')
        .and_then(|h| h.strip_suffix(']'))
        .unwrap_or(&bruto)
        .trim_end_matches('.')
        .to_string();
    if host.is_empty() || !url.username().is_empty() || url.password().is_some() {
        return None;
    }
    let porta = url.port().unwrap_or(if scheme == "https" { 443 } else { 80 });
    Some((scheme, host, porta))
}

/// Duas origens sao o mesmo servidor? localhost e 127.0.0.1 (e ::1)
/// na mesma porta/esquema contam como o mesmo (o usuario pode ter
/// salvo um e a pagina estar no outro).
fn mesma_origem(a: &tauri::Url, b: &tauri::Url) -> bool {
    let (Some((sa, ha, pa)), Some((sb, hb, pb))) = (origem_de(a), origem_de(b)) else {
        return false;
    };
    if sa != sb || pa != pb {
        return false;
    }
    let loopback = |h: &str| matches!(h, "localhost" | "127.0.0.1" | "::1");
    ha == hb || (loopback(&ha) && loopback(&hb))
}

/// URL da tela local CONFIÁVEL do app (configuracoes embutida)?
/// Item 37: blob:/data:/about: NÃO são tela local — página remota
/// navegando p/ um blob/data não pode herdar os comandos locais
/// (get/save/connect). Só o protocolo do app e tauri.localhost.
fn url_local_do_app(url: &tauri::Url) -> bool {
    // Item 29: tauri.localhost SO na forma que o Tauri serve a tela
    // embutida (http, sem porta customizada, sem usuario/senha).
    // http://tauri.localhost:3000 e um servico local qualquer se
    // passando pela tela do app — nao herda comando local. Idem
    // https (o Tauri nao serve a tela em https) e tauri:// outro host.
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost") && url.port().is_none(),
        "http" => {
            url.host_str() == Some("tauri.localhost")
                && matches!(url.port(), None | Some(80))
        }
        _ => false,
    }
}

/// Tipo de midia de um data: URL (antes da virgula, sem parametros).
fn data_mediatype(url: &tauri::Url) -> String {
    let resto = url.as_str().strip_prefix("data:").unwrap_or("");
    let cabeca = resto.split(',').next().unwrap_or("");
    cabeca.split(';').next().unwrap_or("").trim().to_lowercase()
}

/// Navegação interna que não é tela confiável (item 28): so
/// about:blank, blob da origem do servidor salvo (ou da tela local)
/// e data: de midia inerte (imagem/pdf/texto). data:text/html e
/// blob de origem alheia NAO navegam dentro do app (pagina falsa
/// com a cara do FST); e nada disso chama comando local/da pagina
/// (url_local_do_app/pagina_do_servidor_salvo recusam).
fn url_navegacao_interna(url: &tauri::Url, salvo: Option<&tauri::Url>) -> bool {
    if url_local_do_app(url) {
        return true;
    }
    match url.scheme() {
        "about" => url.path() == "blank",
        "blob" => {
            let interno = url.as_str().trim_start_matches("blob:");
            match interno.parse::<tauri::Url>() {
                Ok(interno_url) => {
                    url_local_do_app(&interno_url)
                        || salvo
                            .map(|s| mesma_origem(&interno_url, s))
                            .unwrap_or(false)
                }
                Err(_) => false,
            }
        }
        "data" => matches!(
            data_mediatype(url).as_str(),
            "" | "text/plain" | "application/pdf" | "image/png"
                | "image/jpeg" | "image/gif" | "image/webp" | "image/avif"
        ),
        _ => false,
    }
}

/// Host de túnel que muda a cada ligação? Sufixo EXATO do host
/// (item 40): substring sequestrava servidor customizado com
/// "trycloudflare.com" no caminho/subdomínio alheio.
fn eh_host_tunel(url: &tauri::Url) -> bool {
    let Some(host) = url.host_str() else { return false };
    let host = host.trim_end_matches('.').to_lowercase();
    [".trycloudflare.com", ".ngrok-free.app", ".ngrok.app", ".ngrok.io"]
        .iter()
        .any(|sufixo| host.ends_with(sufixo))
}
fn url_eh_tunel(texto: &str) -> bool {
    texto.trim().parse::<tauri::Url>()
        .map(|u| eh_host_tunel(&u)).unwrap_or(false)
}

/// Origens já liberadas na capability dinâmica desta sessão.
static CAPABILITY_ORIGENS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Serializa o registro inteiro (pos-2.35.0 item 28): a origem
/// entrava na lista ANTES do add_capability e a trava era solta
/// no meio — uma segunda chamada concorrente (conectar + abrir
/// a janela) via a origem "já registrada", retornava e navegava
/// antes de a capability existir (comandos da pagina recusados
/// na abertura); e se o primeiro registro falhasse e tirasse a
/// origem da lista, o segundo ja tinha desistido. Com o registro
/// serializado, quem chega depois espera e so ve o resultado
/// final (registrada de verdade ou fora da lista p/ tentar).
static CAPABILITY_REGISTRO: Mutex<()> = Mutex::new(());
/// Contador monotônico de ids de capability (pos-2.21.2 item 27):
/// id derivado do tamanho da lista repetia após uma falha/remocao e
/// o add_capability passava a falhar p/ sempre com id duplicado.
static CAPABILITY_CONTADOR: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
/// Origens cujo registro ja falhou/panicou nesta sessao
/// (2.35.2): nao tenta de novo a cada abrir/conectar.
static CAPABILITY_RECUSADAS: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Origem textual p/ a capability: IPv6 sempre entre colchetes,
/// porta padrao omitida.
fn origem_capability(scheme: &str, host: &str, porta: u16) -> String {
    let padrao = if scheme == "https" { 443 } else { 80 };
    let host_fmt = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_string()
    };
    if porta == padrao {
        format!("{scheme}://{host_fmt}")
    } else {
        format!("{scheme}://{host_fmt}:{porta}")
    }
}

/// Padrao remote da capability (2.35.2, app nao abria):
/// o Tauri resolve o padrao com UrlPattern e PANICA em
/// padrao invalido (resolve_command: panic!("invalid URL
/// pattern...")), com a trava do ACL segurada — um padrao
/// ruim no setup matava o processo antes de janela/bandeja
/// e envenenava o IPC. IPv6 literal cru ("http://[::1]:3000/*")
/// e invalido no UrlPattern (reproduzido com a crate
/// urlpattern 0.6: "invalid name"); a forma escapada
/// ("http://\\[\\:\\:1\\]:3000/*") parseia. Host fora do
/// alfabeto esperado nao vira padrao: devolve None e o
/// registro pula (log), nunca entrega lixo ao add_capability.
fn padrao_remote_capability(scheme: &str, host: &str, porta: u16) -> Option<String> {
    if !matches!(scheme, "http" | "https") || host.is_empty() {
        return None;
    }
    let padrao = if scheme == "https" { 443 } else { 80 };
    let porta_txt = if porta == padrao {
        String::new()
    } else {
        format!(":{porta}")
    };
    if host.contains(':') {
        // IPv6 literal: so hex, dois-pontos e ponto (v4 embutido).
        if !host.chars().all(|c| c.is_ascii_hexdigit() || matches!(c, ':' | '.')) {
            return None;
        }
        let escapado = host.replace(':', "\\:");
        return Some(format!("{scheme}://\\[{escapado}\\]{porta_txt}/*"));
    }
    if !host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_')) {
        return None;
    }
    Some(format!("{scheme}://{host}{porta_txt}/*"))
}

/// Item 6 + pos-2.34.1 item 10: capability remota p/ a origem
/// EXATA do servidor salvo (tunel, dominio proprio, LAN, porta
/// customizada), registrada em tempo de execucao ANTES de
/// navegar (conectar/salvar/setup/abrir chamam isto). Nao ha
/// mais capability estatica de sufixo de tunel: iframe de outro
/// subdominio de tunel nao passa na capability. Origem antiga
/// continua na capability da sessao (a API do Tauri nao remove
/// capability dinamica; cada link novo de tunel soma uma, custo
/// pequeno e limitado as reconexoes da sessao), mas
/// pagina_do_servidor_salvo recusa comando se a janela/origem
/// do chamador nao for o servidor salvo atual. Loopback
/// registra as grafias que mesma_origem trata como o mesmo
/// servidor, e nome ganha tambem a forma com ponto final
/// (hosts_capability, item 28).
/// Grafias do host que a capability precisa cobrir (item 28):
/// loopback nas tres formas que mesma_origem iguala, mais a
/// forma com ponto final do nome (localhost. / exemplo.com.):
/// origem_de apara o ponto p/ comparar, mas a URL da pagina
/// navegada (config manual/antiga com ponto final) mantem o
/// ponto e o padrao da capability sem ponto nao casava com
/// ela — mesma_origem aprovava e a capability barrava todo
/// comando. Ponto final e o MESMO host no DNS, nao alarga a
/// origem. IP literal nao ganha ponto (127.0.0.1. ja cai no
/// loopback apos aparar; IPv6 nao tem essa grafia).
fn hosts_capability(host: &str) -> Vec<String> {
    if matches!(host, "localhost" | "127.0.0.1" | "::1") {
        return vec![
            "localhost".into(),
            "localhost.".into(),
            "127.0.0.1".into(),
            "::1".into(),
        ];
    }
    let mut hosts = vec![host.to_string()];
    let ip_literal = host.contains(':')
        || host.chars().all(|c| c.is_ascii_digit() || c == '.');
    if !ip_literal {
        hosts.push(format!("{host}."));
    }
    hosts
}

fn registrar_capability_servidor(app: &AppHandle, url: &tauri::Url) {
    let Some((scheme, host, porta)) = origem_de(url) else { return };
    // Item 28: registro serializado do comeco ao fim (ver
    // CAPABILITY_REGISTRO). add_capability so registra no
    // gerenciador de ACL do Tauri, sem chamar de volta p/ ca.
    let _registro = CAPABILITY_REGISTRO
        .lock().unwrap_or_else(|e| e.into_inner());
    for host in hosts_capability(&host) {
        let origem = origem_capability(&scheme, &host, porta);
        // 2.35.2: padrao validado ANTES (IPv6 escapado; host
        // estranho nao vira padrao) — padrao invalido faz o
        // Tauri panicar dentro do add_capability, nao devolver
        // Err, e no setup isso matava o app sem janela/bandeja.
        let Some(padrao) = padrao_remote_capability(&scheme, &host, porta)
        else {
            log_diag(app, &format!(
                "capability nao registrada p/ {origem}: host fora do padrao aceito"));
            continue;
        };
        {
            let recusadas = CAPABILITY_RECUSADAS
                .lock().unwrap_or_else(|e| e.into_inner());
            if recusadas.contains(&origem) { continue; }
        }
        {
            let mut lista = CAPABILITY_ORIGENS
                .lock().unwrap_or_else(|e| e.into_inner());
            if lista.contains(&origem) { continue; }
            lista.push(origem.clone());
        }
        let id = format!("remote-salvo-{}", CAPABILITY_CONTADOR
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1);
        let capability = tauri::ipc::CapabilityBuilder::new(id)
            .local(false)
            .window("main")
            .remote(padrao)
            .permission("allow-set-global-shortcuts")
            .permission("allow-avisar-bandeja")
            .permission("allow-verificar-atualizacao-agora")
            .permission("allow-set-game-presence")
            .permission("allow-set-voice-state")
            .permission("core:app:allow-version");
        // Ultima defesa (2.35.2): mesmo validado, panic do
        // Tauri aqui nao derruba o app; a origem entra na
        // lista de recusadas e nao tenta de novo nesta sessao.
        let resultado = std::panic::catch_unwind(
            std::panic::AssertUnwindSafe(|| app.add_capability(capability)));
        match resultado {
            Ok(Ok(())) => log_diag(app, &format!(
                "capability remota registrada p/ o servidor salvo {origem}")),
            Ok(Err(e)) => {
                // Item 27: falha NAO marca a origem como liberada — tira
                // da lista p/ a proxima chamada (conectar/salvar/abrir)
                // tentar de novo, em vez de nunca mais registrar nesta
                // sessao e os comandos da pagina morrerem em silencio.
                CAPABILITY_ORIGENS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .retain(|o| o != &origem);
                log_diag(app, &format!(
                    "não consegui registrar capability p/ {origem}: {e} (tento de novo na próxima)"));
            }
            Err(_) => {
                CAPABILITY_ORIGENS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .retain(|o| o != &origem);
                CAPABILITY_RECUSADAS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .push(origem.clone());
                log_diag(app, &format!(
                    "capability p/ {origem} panicou no Tauri e foi recusada nesta sessao; app segue aberto"));
            }
        }
    }
}

/// So o endereco salvo, sem clonar a config inteira (item 33:
/// navegacao/download/comando chamam isto a cada evento).
fn server_url_do_app(app: &AppHandle) -> String {
    match app.try_state::<AppState>() {
        Some(state) => state.config.lock()
            .unwrap_or_else(|e| e.into_inner()).server_url.clone(),
        None => String::new(),
    }
}

/// Configuracao valendo, a partir do AppHandle (handlers/comandos).
fn config_do_app(app: &AppHandle) -> Config {
    // try_state: handler pode disparar antes do setup registrar o
    // estado (segunda abertura muito cedo) — padrao, nunca panic.
    match app.try_state::<AppState>() {
        Some(state) => state
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone(),
        None => Config::default(),
    }
}

/// Origem do frame chamador, quando o IPC a traz (pos-2.34.1
/// item 10): no caminho fetch o WebView manda o header Origin
/// do frame que chamou (iframe incluido; JS nao forja header
/// Origin). Sem header = fallback postMessage (caminho normal
/// da pagina remota, cuja CSP bloqueia o fetch p/
/// ipc.localhost): devolve None e quem chama decide pelo resto
/// (janela + capability exata). Origin "null" (iframe sandbox
/// de origem opaca) ou ilegivel = Err, nunca passa.
fn origem_do_chamador(
    request: &tauri::ipc::Request<'_>,
) -> Option<Result<tauri::Url, String>> {
    let valor = request.headers().get("origin")?;
    let texto = match valor.to_str() {
        Ok(t) => t.trim(),
        Err(_) => return Some(Err(
            "origem do chamador ilegivel".to_string())),
    };
    if texto.is_empty() || texto == "null" {
        return Some(Err(
            "origem do chamador opaca/ausente".to_string()));
    }
    Some(texto.parse::<tauri::Url>()
        .map_err(|_| "origem do chamador invalida".to_string()))
}

/// A janela chamadora pode usar comando da PAGINA do servidor?
/// Janela de configuracoes (local) nao; janela principal so se a URL
/// atual for a do servidor salvo e, quando o IPC traz a origem do
/// frame chamador, ela tambem for o servidor salvo (iframe de
/// outro tunel embutido na pagina nao chama comando). Tela local
/// na principal (busca do link) nao chama esses comandos —
/// recusar e o comportamento certo.
fn pagina_do_servidor_salvo(
    app: &AppHandle,
    window: &WebviewWindow,
    request: &tauri::ipc::Request<'_>,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("comando só da janela principal".into());
    }
    let atual = window
        .url()
        .map_err(|_| "não consegui ler o endereço atual da janela".to_string())?;
    if url_local_do_app(&atual) {
        return Err("comando só da página do servidor conectado".into());
    }
    let salvo = server_url_do_app(app);
    let salvo_url: tauri::Url = salvo
        .trim()
        .parse()
        .map_err(|_| "nenhum servidor salvo para conferir a origem".to_string())?;
    if let Some(origem) = origem_do_chamador(request) {
        let origem = origem?;
        if !mesma_origem(&origem, &salvo_url) {
            log_diag_limitado(
                app,
                "comando-recusado-origem",
                &format!(
                    "comando recusado: origem do chamador ({}) nao e o servidor salvo ({})",
                    origem.origin().ascii_serialization(),
                    salvo_url.origin().ascii_serialization()
                ),
            );
            return Err(
                "origem do chamador nao e o servidor salvo".into());
        }
    }
    if mesma_origem(&atual, &salvo_url) {
        Ok(())
    } else {
        log_diag_limitado(
            app,
            "comando-recusado",
            &format!(
                "comando recusado: página atual ({}) não é o servidor salvo ({})",
                atual.origin().ascii_serialization(),
                salvo_url.origin().ascii_serialization()
            ),
        );
        Err("esta página não é o servidor salvo no aplicativo".into())
    }
}

/// Comando LOCAL (configuracao/conectar): so da tela embutida do app
/// (janela de configuracoes ou principal ainda na tela local). Pagina
/// remota nunca le/grava configuracao nem troca o servidor.
fn somente_tela_local(
    window: &WebviewWindow,
    request: &tauri::ipc::Request<'_>,
) -> Result<(), String> {
    let atual = window
        .url()
        .map_err(|_| "não consegui ler o endereço atual da janela".to_string())?;
    // Origem do chamador quando o IPC a traz (item 10): iframe
    // embutido na tela local nao herda comando local.
    if let Some(origem) = origem_do_chamador(request) {
        let origem = origem?;
        if !url_local_do_app(&origem) {
            return Err(
                "comando só da tela de configurações do aplicativo".into());
        }
    }
    // Item 78: nem a janela de configuracoes herda comando local so
    // pelo rotulo — a URL atual tem que ser a tela embutida.
    if matches!(window.label(), "main" | "config") && url_local_do_app(&atual) {
        Ok(())
    } else {
        Err("comando só da tela de configurações do aplicativo".into())
    }
}

/// Rate limit simples por comando da pagina (item 6): devolve true se
/// pode executar agora (e marca). Chamadas identicas/idempotentes sao
/// tratadas antes, sem consumir o limite.
static COMANDO_ULTIMA: Mutex<Vec<(&'static str, std::time::Instant)>> =
    Mutex::new(Vec::new());
fn comando_rate_ok(nome: &'static str, minimo_ms: u64) -> bool {
    let agora = std::time::Instant::now();
    let mut lista = COMANDO_ULTIMA.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, ultimo)) = lista.iter_mut().find(|(n, _)| *n == nome) {
        if agora.duration_since(*ultimo)
            < std::time::Duration::from_millis(minimo_ms)
        {
            return false;
        }
        *ultimo = agora;
        return true;
    }
    lista.push((nome, agora));
    true
}

/// Valida/normaliza o endereco do servidor (item 75): http/https com
/// host, sem usuario/senha embutidos, sem espaco/controle, tamanho
/// limitado. Vazio e permitido (busca automatica do link). Devolve o
/// texto normalizado (sem barra final).
fn validar_server_url(bruto: &str) -> Result<String, String> {
    let url = bruto.trim();
    if url.is_empty() {
        return Ok(String::new());
    }
    if url.len() > 2048 || url.chars().any(|c| c.is_control() || c == ' ') {
        return Err("Endereço do servidor inválido (muito longo ou com espaços).".into());
    }
    // Sem ecoar o texto (item 29): endereco colado pode trazer
    // userinfo/token, e este erro vai p/ tela e p/ o log.
    let parsed: tauri::Url = url
        .parse()
        .map_err(|_| "Endereço inválido.".to_string())?;
    if origem_de(&parsed).is_none() {
        return Err(
            "O endereço precisa ser http:// ou https:// com um host, sem usuário/senha embutidos."
                .into(),
        );
    }
    // Item 29: tauri.localhost e a tela embutida do app, nunca um
    // servidor — salvar isso confundia pagina remota com tela local.
    // Pos-2.28.0 item 33: com ponto final (tauri.localhost.) tambem:
    // origem_de apara o ponto e o endereco salvo virava exatamente
    // o host da tela local, escapando da recusa.
    if parsed.host_str()
        .map(|h| h.trim_end_matches('.').eq_ignore_ascii_case("tauri.localhost"))
        .unwrap_or(false)
    {
        return Err("Esse endereço é a tela interna do aplicativo, não um servidor FST.".into());
    }
    // So a ORIGEM fica salva (item 27): caminho/query/fragmento
    // colados junto (ex.: /login?token=...) nao vao p/ o
    // config.json nem p/ o log, e a navegacao nasce na raiz.
    let (scheme, host, porta) = origem_de(&parsed).unwrap();
    Ok(origem_capability(&scheme, &host, porta))
}

/// Atalho da janelinha (formato acelerador) valido? Tecla unica
/// conhecida ou combinacao com modificadores conhecidos; texto
/// limitado. Letra comum SOZINHA continua valendo quando e o proprio
/// usuario que escolhe na tela local/pagina do servidor salvo (o
/// padrao do PTT e a tecla V) — o que o item 6 fecha e pagina
/// alheia registrando, nao a escolha do dono.
fn atalho_acelerador_valido(texto: &str) -> bool {
    let texto = texto.trim();
    if texto.is_empty() {
        return true;
    }
    if texto.len() > 40 {
        return false;
    }
    let partes: Vec<&str> = texto.split('+').collect();
    let (tecla, mods) = partes.split_last().unwrap();
    if tecla.is_empty()
        || !mods
            .iter()
            .all(|m| matches!(*m, "Ctrl" | "Alt" | "Shift" | "Super" | "Command"))
    {
        return false;
    }
    // mesma lista de teclas que a pagina sabe mandar, no formato
    // acelerador (letra, digito, F1-F24, nomeadas, pontuacao)
    let tecla_ok = (tecla.len() == 1
        && tecla.chars().all(|c| c.is_ascii_alphanumeric()
            || "-=[];',./\\`".contains(c)))
        || (tecla.starts_with('F')
            && tecla[1..].parse::<u32>().map(|n| (1..=24).contains(&n)).unwrap_or(false))
        || (tecla.starts_with("Num")
            && tecla[3..].len() == 1
            && tecla[3..].chars().all(|c| c.is_ascii_digit()))
        || matches!(
            *tecla,
            "Space" | "Enter" | "Tab" | "CapsLock" | "Home" | "End"
                | "PageUp" | "PageDown" | "Insert" | "Pause" | "ScrollLock"
                | "Up" | "Down" | "Left" | "Right" | "Delete" | "Backspace"
                | "Escape" | "NumLock" | "PrintScreen" | "NumpadAdd"
                | "NumpadSubtract" | "NumpadMultiply" | "NumpadDivide"
                | "NumpadDecimal" | "NumpadEnter" | "NumpadEqual"
        );
    tecla_ok && Shortcut::from_str(texto).is_ok()
}

/// Botao do mouse do PTT: so os conhecidos (ou vazio).
fn ptt_mouse_valido(texto: &str) -> bool {
    matches!(texto.trim(), "" | "Mouse2" | "Mouse3" | "Mouse4" | "Mouse5")
}

/// Abre link externo no navegador do sistema (item 29): so
/// http/https/mailto/tel, sem shell (argumento unico; no Windows,
/// ShellExecute). Link da pagina nunca navega a janela do FST p/ fora.
/// Janela de aberturas externas (item 39): página em rajada não
/// abre dezenas de abas/programas no sistema.
static EXTERNOS_RECENTES: Mutex<Vec<std::time::Instant>> = Mutex::new(Vec::new());
fn externo_rate_ok() -> bool {
    let agora = std::time::Instant::now();
    let mut lista = EXTERNOS_RECENTES.lock().unwrap_or_else(|e| e.into_inner());
    lista.retain(|t| agora.duration_since(*t) < std::time::Duration::from_secs(10));
    if lista.len() >= 5 {
        return false;
    }
    lista.push(agora);
    true
}

fn abrir_externo(app: &AppHandle, url: &tauri::Url) {
    if !matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
        log_diag_limitado(app, "externo-recusado",
            &format!("link externo recusado (esquema {}): {}", url.scheme(), url_sem_token(url)));
        return;
    }
    if !externo_rate_ok() {
        log_diag_limitado(app, "externo-rate",
            "abertura externa em rajada recusada (rate limit)");
        return;
    }
    let alvo = url.to_string();
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let verbo: Vec<u16> = "open\0".encode_utf16().collect();
        let arquivo: Vec<u16> = alvo.encode_utf16().chain(std::iter::once(0)).collect();
        let r = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                verbo.as_ptr(),
                arquivo.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            )
        };
        if (r as isize) <= 32 {
            log_diag(app, &format!("não consegui abrir o link externo {} (ShellExecute={})", url_sem_token(url), r as isize));
        }
    }
    #[cfg(not(windows))]
    {
        let programa = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        if let Err(e) = std::process::Command::new(programa).arg(&alvo).spawn() {
            log_diag(app, &format!("não consegui abrir o link externo {}: {e}", url_sem_token(url)));
        }
    }
}

/// Nome de arquivo seguro p/ download (item 29): sem caminho, sem
/// caracteres proibidos no Windows, sem nome reservado, limitado.
fn nome_download_seguro(bruto: &str) -> String {
    let base = bruto
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('.')
        .trim()
        .to_string();
    let limpo: String = base
        .chars()
        // Bidi/isolates (item 41): U+202E e cia. invertem a ordem
        // visual do nome ("foto\u{202e}gnp.exe" le como .png) —
        // fora do nome final, igual a controle.
        .filter(|c| !matches!(c,
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
            | '\u{200e}' | '\u{200f}' | '\u{feff}'))
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    // Trunca preservando a extensao (cortar no meio dela mudava o
    // tipo do arquivo e escondia o que ele e).
    let limpo = if limpo.chars().count() > 120 {
        let (tronco, ext) = match limpo.rsplit_once('.') {
            Some((t, e)) if !t.is_empty() && e.len() <= 10 => {
                (t.to_string(), format!(".{e}"))
            }
            _ => (limpo.clone(), String::new()),
        };
        let manter = 120usize.saturating_sub(ext.chars().count());
        format!("{}{}", tronco.chars().take(manter).collect::<String>(), ext)
    } else {
        limpo
    };
    let limpo = limpo.trim().trim_matches('.').trim().to_string();
    if limpo.is_empty() {
        return "download".into();
    }
    let tronco = limpo.split('.').next().unwrap_or("").to_uppercase();
    // CONIN$/CONOUT$ tambem sao dispositivos (item 13), e COM¹/
    // LPT² (digito sobrescrito U+00B9/B2/B3) o Windows trata
    // como COM1/LPT2.
    let tronco_norm: String = tronco.chars().map(|c| match c {
        '\u{00b9}' => '1',
        '\u{00b2}' => '2',
        '\u{00b3}' => '3',
        outro => outro,
    }).collect();
    if matches!(tronco_norm.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (tronco_norm.len() == 4
            && (tronco_norm.starts_with("COM")
                || tronco_norm.starts_with("LPT"))
            && tronco_norm[3..].chars().all(|c| c.is_ascii_digit()))
    {
        return format!("_{limpo}");
    }
    limpo
}

/// Destino unico na pasta de downloads (nao sobrescreve arquivo).
/// Reserva o nome com create_new (item 28): conferir-e-depois-usar
/// tinha corrida — symlink plantado entre a conferencia e a
/// escrita do WebView fazia o download cair no alvo do link. O
/// arquivo vazio reservado e o destino; o WebView escreve nele.
fn destino_download_unico(pasta: &std::path::Path, nome: &str)
    -> Option<PathBuf>
{
    let nome = nome_download_seguro(nome);
    let (tronco, ext) = match nome.rsplit_once('.') {
        Some((t, e)) if !t.is_empty() && e.len() <= 10 => (t.to_string(), format!(".{e}")),
        _ => (nome.clone(), String::new()),
    };
    for i in 0..1000 {
        let candidato = if i == 0 {
            pasta.join(&nome)
        } else {
            pasta.join(format!("{tronco} ({i}){ext}"))
        };
        match std::fs::OpenOptions::new()
            .write(true).create_new(true).open(&candidato)
        {
            Ok(_) => return Some(candidato),
            // Ja existe OU erro qualquer (item 13): tenta o
            // proximo nome. Devolver destino SEM reserva era a
            // corrida que o create_new existe p/ fechar (symlink
            // plantado / sobrescrever arquivo alheio).
            Err(_) => continue,
        }
    }
    None
}

/// URL sem query/fragmento p/ log (item 28): link de anexo pode
/// carregar token na query e o log nao e lugar de token.
fn url_sem_token(url: &tauri::Url) -> String {
    // Pos-2.28.0 item 21: data: carrega o CONTEUDO inteiro na URL
    // (backup/anexo de MBs) e nao tem query p/ aparar — ia inteiro
    // p/ o log. Mascara: so o tipo de midia e o tamanho.
    if url.scheme() == "data" {
        return format!(
            "data:{};<{} bytes omitidos>",
            data_mediatype(url),
            url.as_str().len()
        );
    }
    let mut limpa = url.clone();
    // Caminho gigante tambem nao enche a linha do log.
    if limpa.path().len() > 512 {
        let curto: String = limpa.path().chars().take(512).collect();
        limpa.set_path(&format!("{curto}..."));
    }
    limpa.set_query(None);
    limpa.set_fragment(None);
    // Userinfo tambem fora (item 29): https://user:senha@host
    // negado nao pode gravar a senha no log.
    let _ = limpa.set_username("");
    let _ = limpa.set_password(None);
    limpa.to_string()
}

/// Downloads simultaneos/rajada (item 28): pagina nao enche o
/// disco com dezenas de downloads ao mesmo tempo.
static DOWNLOADS_ATIVOS: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
const DOWNLOADS_TETO_SIMULTANEOS: u32 = 4;
/// Item 20 (pos-2.27.0): destinos dos downloads reservados. O
/// Finished so libera a vaga se o caminho e um dos reservados —
/// Finished de download recusado/estranho nao rouba a vaga de
/// outro que esta baixando.
/// Pos-2.28.0 item 20: destino guardado COM o hash da URL, e
/// recusa registrada a parte. Antes, Finished sem caminho (o do
/// download RECUSADO no Requested) liberava vaga de outro e ainda
/// notificava "download falhou" de um download que nunca comecou.
/// (destino, hash da URL, inicio, vaga ainda ocupada).
/// Item 19: Finished que nunca vem (WebView morto no meio)
/// vazava a vaga p/ sempre — 4 vazamentos e nenhum download
/// novo ate reiniciar o app. A vaga expira por timeout
/// (DOWNLOAD_VAGA_TIMEOUT): o registro fica p/ um Finished
/// tardio casar/notificar sem liberar a vaga de novo, e o
/// vigia de teto continua truncando ate o Finished/12h.
static DOWNLOADS_DESTINOS: Mutex<Vec<(
    PathBuf, u64, std::time::Instant, bool)>> =
    Mutex::new(Vec::new());
const DOWNLOAD_VAGA_TIMEOUT: std::time::Duration =
    std::time::Duration::from_secs(30 * 60);

fn vaga_download_expirada(
    inicio: std::time::Instant, agora: std::time::Instant,
) -> bool {
    agora.duration_since(inicio) >= DOWNLOAD_VAGA_TIMEOUT
}

/// Libera a vaga de download sem Finished alem do timeout.
/// Chamado no Requested (antes de reservar) e pelo vigia de
/// cada download — vaga vencida nao espera download novo p/
/// voltar. Registro com mais de 12h (prazo do vigia) sai de
/// vez, junto do marcador de estourado dele.
fn expirar_vagas_download() {
    let agora = std::time::Instant::now();
    let mut destinos = DOWNLOADS_DESTINOS
        .lock().unwrap_or_else(|e| e.into_inner());
    let mut expiradas = 0u32;
    for (_, _, inicio, vaga) in destinos.iter_mut() {
        if *vaga && vaga_download_expirada(*inicio, agora) {
            *vaga = false;
            expiradas += 1;
        }
    }
    let antes = destinos.len();
    destinos.retain(|(_, _, inicio, _)| {
        agora.duration_since(*inicio)
            < std::time::Duration::from_secs(12 * 60 * 60)
    });
    let removidos = antes - destinos.len();
    drop(destinos);
    for _ in 0..expiradas {
        liberar_download(&DOWNLOADS_ATIVOS);
    }
    if removidos > 0 {
        // Marcador de estourado de registro expurgado nao fica.
        let vivos: Vec<PathBuf> = DOWNLOADS_DESTINOS
            .lock().unwrap_or_else(|e| e.into_inner())
            .iter().map(|(d, _, _, _)| d.clone()).collect();
        DOWNLOADS_ESTOURADOS
            .lock().unwrap_or_else(|e| e.into_inner())
            .retain(|d| vivos.contains(d));
    }
}
static DOWNLOADS_RECUSADOS: Mutex<Vec<(u64, std::time::Instant)>> =
    Mutex::new(Vec::new());
/// Teto de tamanho por download (http/blob; data: ja tinha o
/// mesmo teto na URL): anexo do servidor tem no maximo 10 MB e
/// backup e JSON de metadados — 64 MiB e folga larga. Sem teto,
/// servidor salvo comprometido (ou blob gigante da pagina dele)
/// enchia o disco ate acabar, 4 downloads de cada vez. O
/// Tauri/wry nao expoe progresso nem cancelamento de download
/// (so Requested/Finished), entao quem impoe o teto DURANTE e
/// um vigia por download: passou do teto, marca estourado e
/// trunca o arquivo a cada conferencia (o disco fica limitado
/// ao que chega entre conferencias); no Finished o arquivo
/// estourado e apagado e vira falha avisada, nunca "concluido".
/// Download rapido que pula o vigia cai na conferencia final
/// de tamanho. Limite honesto: se o WebView travar o
/// compartilhamento e o truncar falhar, o arquivo so sai no
/// Finished — o teto final continua valendo.
const DOWNLOAD_TETO_BYTES: u64 = 64 * 1024 * 1024;
static DOWNLOADS_ESTOURADOS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn vigiar_teto_download(destino: PathBuf) {
    std::thread::spawn(move || {
        let prazo = std::time::Instant::now()
            + std::time::Duration::from_secs(12 * 60 * 60);
        loop {
            std::thread::sleep(std::time::Duration::from_millis(200));
            expirar_vagas_download();
            let reservado = DOWNLOADS_DESTINOS
                .lock().unwrap_or_else(|e| e.into_inner())
                .iter().any(|(d, _, _, _)| *d == destino);
            if !reservado || std::time::Instant::now() > prazo {
                return;
            }
            let tamanho = std::fs::metadata(&destino)
                .map(|m| m.len()).unwrap_or(0);
            if tamanho > DOWNLOAD_TETO_BYTES {
                {
                    let mut lista = DOWNLOADS_ESTOURADOS
                        .lock().unwrap_or_else(|e| e.into_inner());
                    if !lista.contains(&destino) {
                        lista.push(destino.clone());
                    }
                }
                if let Ok(arquivo) = std::fs::OpenOptions::new()
                    .write(true).open(&destino)
                {
                    let _ = arquivo.set_len(0);
                }
            }
        }
    });
}

/// Hash curto da URL p/ casar Requested x Finished sem guardar a
/// URL (data: tem MBs): tamanho + comeco + fim.
fn hash_url_download(url: &tauri::Url) -> u64 {
    use std::hash::{Hash, Hasher};
    let texto = url.as_str();
    let bytes = texto.as_bytes();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    bytes.len().hash(&mut h);
    bytes[..bytes.len().min(4096)].hash(&mut h);
    if bytes.len() > 4096 {
        bytes[bytes.len() - 4096..].hash(&mut h);
    }
    h.finish()
}

/// Registra recusa no Requested: o Finished que vier dela e
/// reconhecido e ignorado (sem liberar vaga nem notificar).
/// Entrada velha (>60s, Finished que nunca veio) expira.
fn registrar_recusa_download(url: &tauri::Url) {
    let agora = std::time::Instant::now();
    let mut lista = DOWNLOADS_RECUSADOS
        .lock().unwrap_or_else(|e| e.into_inner());
    lista.retain(|(_, t)| agora.duration_since(*t)
        < std::time::Duration::from_secs(60));
    if lista.len() < 64 {
        lista.push((hash_url_download(url), agora));
    }
}

/// Reserva uma vaga de download atomicamente (item 20): conferir
/// o teto e ocupar a vaga e UM passo — antes era load() p/
/// conferir e fetch_add() so depois das validacoes, e rajada de
/// Requested em paralelo passava toda pelo teto de 4.
fn reservar_download(
    contador: &std::sync::atomic::AtomicU32,
) -> bool {
    contador.fetch_update(
        std::sync::atomic::Ordering::SeqCst,
        std::sync::atomic::Ordering::SeqCst,
        |n| {
            if n >= DOWNLOADS_TETO_SIMULTANEOS {
                None
            } else {
                Some(n + 1)
            }
        },
    ).is_ok()
}
fn liberar_download(contador: &std::sync::atomic::AtomicU32) {
    contador.fetch_update(
        std::sync::atomic::Ordering::SeqCst,
        std::sync::atomic::Ordering::SeqCst,
        |n| Some(n.saturating_sub(1)),
    ).ok();
}

/// Navegacao da janela principal pode ir p/ esta URL? (item 29)
/// Tela local, blob/data/about e o servidor SALVO: sim. Qualquer
/// outro http/https: abre no navegador do sistema e a janela fica
/// no FST (link de mensagem nao sequestra o app). Esquema estranho:
/// recusado. O conectar grava o servidor salvo ANTES de navegar,
/// entao trocar de servidor continua funcionando.
fn navegacao_permitida(app: &AppHandle, url: &tauri::Url) -> bool {
    let salvo = server_url_do_app(app);
    let salvo_url = salvo.trim().parse::<tauri::Url>().ok();
    if url_navegacao_interna(url, salvo_url.as_ref()) {
        return true;
    }
    if matches!(url.scheme(), "http" | "https") {
        if let Some(salvo_url) = &salvo_url {
            if mesma_origem(url, salvo_url) {
                return true;
            }
        }
        abrir_externo(app, url);
        return false;
    }
    if matches!(url.scheme(), "mailto" | "tel") {
        abrir_externo(app, url);
    } else {
        log_diag_limitado(app, "navegacao-recusada",
            &format!("navegação recusada (esquema {}): {}", url.scheme(), url_sem_token(url)));
    }
    false
}

/// Download pode comecar? (item 29) Anexo/backup saem como blob da
/// propria pagina ou link do servidor salvo; download de origem
/// alheia nao comeca em silencio dentro do app.
fn download_permitido(
    app: &AppHandle,
    url: &tauri::Url,
    pagina_atual: Option<&tauri::Url>,
) -> bool {
    if url.scheme() == "data" {
        // Origem do data: (pos-2.29.0 item 27): a URL nao diz
        // quem gerou — quem diz e a pagina atual. Data gerado
        // fora do servidor salvo/tela local (iframe alheio,
        // pagina trocada no meio) nao baixa. Sem pagina legivel
        // = recusa (backup legitimo sai da pagina do servidor).
        let origem_ok = pagina_atual
            .map(|atual| {
                if url_local_do_app(atual) {
                    return true;
                }
                let salvo = server_url_do_app(app);
                salvo.trim().parse::<tauri::Url>()
                    .map(|salvo_url| mesma_origem(atual, &salvo_url))
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        if !origem_ok {
            return false;
        }
        // Teto do data: (28): backup/anexo legitimo cabe folgado;
        // data: de centenas de MB so enche memoria/disco.
        if url.as_str().len() > 64 * 1024 * 1024 { return false; }
        // Item 28: data: de backup/texto/imagem/pdf/json; data de
        // HTML/script nao baixa (nem com nome inocente — o nome
        // final tambem passa pela extensao perigosa, item 27).
        return matches!(
            data_mediatype(url).as_str(),
            "" | "text/plain" | "application/json" | "application/pdf"
                | "image/png" | "image/jpeg" | "image/gif"
                | "image/webp" | "image/avif"
        );
    }
    if url.scheme() == "blob" {
        // blob:https://host/id — só o da origem do servidor salvo
        // (ou da tela local, ex.: backup gerado nela).
        let interno = url.as_str().trim_start_matches("blob:");
        if let Ok(interno_url) = interno.parse::<tauri::Url>() {
            if url_local_do_app(&interno_url) {
                return true;
            }
            let salvo = server_url_do_app(app);
            if let Ok(salvo_url) = salvo.trim().parse::<tauri::Url>() {
                return mesma_origem(&interno_url, &salvo_url);
            }
        }
        return false;
    }
    if matches!(url.scheme(), "http" | "https") {
        let salvo = server_url_do_app(app);
        if let Ok(salvo_url) = salvo.trim().parse::<tauri::Url>() {
            return mesma_origem(url, &salvo_url);
        }
    }
    false
}


/// Extensão executável/script (item 38): download assim não cai
/// em Downloads em silêncio — é bloqueado com aviso; quem confia
/// baixa pelo navegador. Anexo comum (foto/pdf/zip) segue normal.
fn extensao_perigosa_download(nome: &str) -> bool {
    // Item 27: contornos que o Windows/o navegador normalizam nao
    // podem esconder a extensao — %2eexe, "jogo.exe.", "jogo.exe ",
    // "jogo.exe::$DATA" (ADS), caminho e maiusculas.
    let mut decodificado = nome.to_string();
    for _ in 0..3 {
        let mut saida = String::with_capacity(decodificado.len());
        let bytes = decodificado.as_bytes();
        let mut i = 0;
        let mut mudou = false;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && i + 2 < bytes.len()
                && (bytes[i + 1] as char).is_ascii_hexdigit()
                && (bytes[i + 2] as char).is_ascii_hexdigit()
            {
                let hex = &decodificado[i + 1..i + 3];
                if let Ok(v) = u8::from_str_radix(hex, 16) {
                    if v.is_ascii() && !v.is_ascii_control() {
                        saida.push(v as char);
                        i += 3;
                        mudou = true;
                        continue;
                    }
                }
            }
            // Copia um char UTF-8 inteiro.
            let resto = &decodificado[i..];
            let ch = resto.chars().next().unwrap_or(' ');
            saida.push(ch);
            i += ch.len_utf8();
        }
        decodificado = saida;
        if !mudou {
            break;
        }
    }
    let base = decodificado
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .trim()
        .trim_end_matches(['.', ' ', '\t'])
        .to_lowercase();
    // Nome com ADS no meio ("foto.txt:evil.exe") vira foto.txt_evil.exe
    // no nome seguro: conferir tambem a forma sanitizada.
    let sanitizado = nome_download_seguro(nome).to_lowercase();
    let extensao = |n: &str| {
        n.trim_end_matches(['.', ' ', '\t'])
            .rsplit('.')
            .next()
            .unwrap_or("")
            .trim_end_matches(['.', ' ', '\t', '"', '\'', ')', ']', '}'])
            .to_string()
    };
    let ext = extensao(&base);
    let ext_sanitizada = extensao(&sanitizado);
    let perigosa = |e: &str| {
        matches!(e,
            "exe" | "msi" | "msu" | "msp" | "mst" | "appref-ms" | "msix" | "msixbundle" | "appx" | "appxbundle"
            | "appinstaller" | "bat" | "cmd" | "ps1" | "psm1" | "psd1"
            | "psc1" | "scr" | "com" | "jar" | "hta" | "vbs" | "vbe"
            | "js" | "jse" | "mjs" | "wsf" | "wsh" | "reg" | "lnk"
            | "url" | "website" | "searchconnector-ms" | "library-ms"
            | "settingcontent-ms" | "diagcab" | "diagcfg" | "diagpack"
            | "appimage" | "sh" | "bash" | "zsh" | "fish" | "dll"
            | "sys" | "ocx" | "drv" | "vxd" | "efi" | "cpl" | "msc"
            | "gadget" | "application" | "xbap" | "xap" | "scf"
            | "inf" | "chm" | "hlp" | "jnlp" | "air" | "apk" | "dmg"
            | "pkg" | "deb" | "rpm" | "run" | "command" | "workflow"
            | "scpt" | "scptd" | "py" | "pyw" | "rb" | "pl" | "php"
            | "phar" | "cgi" | "asp" | "aspx" | "jsp" | "svg" | "html"
            | "htm" | "xhtml" | "mht" | "mhtml" | "docm" | "xlsm"
            | "pptm" | "dotm" | "xltm" | "potm" | "ppam" | "xlam"
            | "sldm" | "vsdm" | "xps" | "oxps" | "pif" | "shb" | "shs"
            | "sct" | "wsc" | "ins" | "isp" | "iso" | "img" | "vhd"
            | "vhdx" | "crx" | "xpi" | "desktop" | "flatpakref"
            | "themepack" | "deskthemepack" | "msstyles" | "xaml"
            | "deploy" | "sfx" | "torrent" | "dmg" | "mpkg"
            // Pos-2.29.0 item 27: faltavam macros Office novas,
            // Access/OneNote, extensao de editor, app mobile e
            // script de automacao — todos executam codigo ou
            // embutem arquivo executavel ao abrir.
            | "xll" | "xla" | "wll" | "accde" | "accdr" | "ade"
            | "adp" | "mde" | "one" | "onetoc2" | "iqy" | "slk"
            | "vsix" | "ipa" | "xapk" | "apks" | "mobileconfig"
            | "provisionprofile" | "ahk" | "au3" | "ps2" | "psc2"
            | "vba" | "class" | "dex" | "swf" | "shtml" | "xht"
            | "svgz" | "xsl" | "xslt" | "elf" | "ko" | "so"
            | "dylib" | "ax" | "nupkg" | "mof" | "pol")
    };
    // Sem ponto nao ha extensao (o rsplit devolve o nome inteiro).
    (base.contains('.') && perigosa(&ext))
        || (sanitizado.contains('.') && perigosa(&ext_sanitizada))
}

/// Janela principal criada em codigo (nao no tauri.conf) p/ ter os
/// handlers que o Tauri so expoe no builder (item 29):
/// - on_navigation: link externo abre no navegador do sistema, a
///   janela fica no servidor salvo (navegacao_permitida);
/// - on_new_window: target=_blank/window.open nunca cria janela do
///   app sem guarda — externo vai p/ o navegador, resto e negado;
/// - on_download: anexo/backup (blob ou servidor salvo) baixa p/ a
///   pasta de downloads com nome seguro e sem sobrescrever, com
///   aviso ao terminar; origem alheia nao baixa em silencio.
/// confirm()/alert() nativos: o Tauri/wry nao expoe handler de
/// dialogo JS — quem mostra e o WebView2 (comportamento padrao).
/// Shim minimo do __TAURI__ (item 46): withGlobalTauri desligado,
/// a pagina (local e remota) so ve core.invoke + app.getVersion +
/// window.getCurrentWindow().label — o que o cliente usa. A API
/// inteira do Tauri (window/webview/path/event...) nao fica
/// exposta p/ pagina remota; quem barra comando e a capability +
/// a conferencia de origem no Rust, como antes.
const SHIM_TAURI: &str = r#"
// Pos-2.29.0 item 19: SO no frame principal. O script de
// inicializacao roda em TODO frame (inclusive iframe que a
// pagina do servidor um dia embuta — YouTube, previa de link):
// sem esta guarda, um iframe de outra origem herdava o invoke
// e os comandos da pagina, porque a conferencia de origem no
// Rust olha a URL da JANELA (o servidor salvo), nao a do
// frame chamador. Iframe nao ganha __TAURI__ nenhum; comando
// continua exigindo capability da origem EXATA salva +
// pagina/origem do servidor salvo no Rust (item 10).
if (window.top === window.self) {
Object.defineProperty(window, '__TAURI__', { value: Object.freeze({
  core: Object.freeze({
    invoke: (cmd, args) => window.__TAURI_INTERNALS__.invoke(cmd, args),
  }),
  app: Object.freeze({
    getVersion: () => window.__TAURI_INTERNALS__.invoke('plugin:app|version'),
  }),
  window: Object.freeze({
    getCurrentWindow: () => ({
      label: window.__TAURI_INTERNALS__.metadata.currentWindow.label,
    }),
  }),
}) });
}
"#;

/// Posicao salva dentro da area VISIVEL (19): work area dos
/// monitores (sem barra de tarefas/dock), nao o monitor inteiro,
/// e a janela INTEIRA (largura/altura), nao so o canto superior
/// esquerdo — antes x/y perto da borda direita/inferior nascia
/// quase toda fora da tela, atras da barra de tarefas inclusive.
/// Devolve a posicao ajustada (clamp) p/ caber na area de maior
/// intersecao; intersecao pequena demais (<160x80 visiveis, ex.:
/// monitor que saiu) = None e a janela nasce na posicao padrao.
/// Areas em coordenadas logicas: (x, y, largura, altura).
fn posicao_janela_visivel(
    x: f64, y: f64, largura: f64, altura: f64,
    areas: &[(f64, f64, f64, f64)],
) -> Option<(f64, f64)> {
    if !x.is_finite() || !y.is_finite()
        || !largura.is_finite() || !altura.is_finite()
    {
        return None;
    }
    let mut melhor: Option<((f64, f64, f64, f64), f64, f64)> = None;
    for &(ax, ay, aw, ah) in areas {
        if !(aw > 0.0 && ah > 0.0) { continue; }
        let vis_w = (x + largura).min(ax + aw) - x.max(ax);
        let vis_h = (y + altura).min(ay + ah) - y.max(ay);
        if vis_w < 160.0 || vis_h < 80.0 { continue; }
        let area_vis = vis_w * vis_h;
        if melhor.map(|(_, _, a)| area_vis > a).unwrap_or(true) {
            melhor = Some(((ax, ay, aw, ah), vis_w, area_vis));
        }
    }
    let ((ax, ay, aw, ah), _, _) = melhor?;
    let novo_x = if largura >= aw { ax }
        else { x.clamp(ax, ax + aw - largura) };
    let novo_y = if altura >= ah { ay }
        else { y.clamp(ay, ay + ah - altura) };
    Some((novo_x, novo_y))
}

fn criar_janela_principal(app: &AppHandle) -> Result<WebviewWindow, String> {
    let handle_nav = app.clone();
    let handle_new = app.clone();
    let handle_dl = app.clone();
    // Tamanho/posicao salvos (46), conferidos contra os monitores:
    // posicao fora de qualquer monitor atual e ignorada (janela
    // nunca nasce fora da tela porque um monitor saiu).
    let cfg = config_do_app(app);
    let largura = cfg.window_width.filter(|v| (800.0..=7680.0).contains(v))
        .unwrap_or(1280.0);
    let altura = cfg.window_height.filter(|v| (560.0..=4320.0).contains(v))
        .unwrap_or(800.0);
    // Posicao logica x area visivel dos monitores (fisica):
    // converte a work area de cada monitor pela escala DELE
    // antes de comparar (item 5) e ajusta p/ a janela caber
    // inteira nela (19).
    let posicao_ajustada = match (cfg.window_x, cfg.window_y) {
        (Some(x), Some(y)) => app.available_monitors()
            .map(|monitores| {
                let areas: Vec<(f64, f64, f64, f64)> = monitores
                    .iter()
                    .map(|m| {
                        let escala = m.scale_factor();
                        let area = m.work_area();
                        (area.position.x as f64 / escala,
                         area.position.y as f64 / escala,
                         area.size.width as f64 / escala,
                         area.size.height as f64 / escala)
                    })
                    .collect();
                posicao_janela_visivel(x, y, largura, altura, &areas)
            })
            .unwrap_or(None),
        _ => None,
    };
    let mut builder = WebviewWindowBuilder::new(
        app, "main", WebviewUrl::App("index.html".into()))
        .title("FST - Discord caseiro")
        .initialization_script(SHIM_TAURI)
        .inner_size(largura, altura)
        .min_inner_size(800.0, 560.0)
        .visible(false);
    if let Some((pos_x, pos_y)) = posicao_ajustada {
        builder = builder.position(pos_x, pos_y);
    }
    if cfg.window_maximized {
        builder = builder.maximized(true);
    }
    let janela = builder
        .on_navigation(move |url| navegacao_permitida(&handle_nav, url))
        .on_new_window(move |url, _features| {
            // Item 39: _blank da MESMA origem nao fica morto — navega
            // na janela principal (anexo /uploads abre no navegador
            // p/ nao trocar a tela do chat pela foto). Externo vai
            // p/ o navegador com rate limit; resto e negado.
            let salvo = server_url_do_app(&handle_new);
            let mesma = salvo.trim().parse::<tauri::Url>()
                .map(|salvo_url| mesma_origem(&url, &salvo_url))
                .unwrap_or(false);
            if mesma && !url.path().starts_with("/uploads/") {
                if let Some(main) = handle_new.get_webview_window("main") {
                    let _ = main.navigate(url);
                }
            } else if matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
                abrir_externo(&handle_new, &url);
            } else {
                log_diag_limitado(
                    &handle_new,
                    "nova-janela-negada",
                    &format!("nova janela negada: {}", url_sem_token(&url)),
                );
            }
            NewWindowResponse::Deny
        })
        .on_download(move |webview, event| match event {
            DownloadEvent::Requested { url, destination } => {
                // Item 19: vaga vencida sem Finished volta
                // antes de conferir o teto.
                expirar_vagas_download();
                // item 20: vaga reservada atomicamente ja na
                // entrada; toda recusa abaixo devolve a vaga
                if !reservar_download(&DOWNLOADS_ATIVOS) {
                    registrar_recusa_download(&url);
                    log_diag_limitado(&handle_dl, "download-rajada",
                        "download recusado: teto de simultaneos");
                    return false;
                }
                if !download_permitido(
                    &handle_dl, &url, webview.url().ok().as_ref()) {
                    registrar_recusa_download(&url);
                    liberar_download(&DOWNLOADS_ATIVOS);
                    log_diag_limitado(&handle_dl, "download-recusado",
                        &format!("download recusado (origem alheia): {}", url_sem_token(&url)));
                    return false;
                }
                // Item 27/38: executavel/script nao baixa em
                // silencio — e a conferencia e no nome FINAL
                // (destino sugerido OU ultimo trecho da URL quando
                // o destino vem vazio; antes esse caminho nao era
                // conferido e um .exe da URL baixava).
                let nome_pedido = destination
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .filter(|n| !n.trim().is_empty())
                    .or_else(|| {
                        url.path_segments()
                            .and_then(|mut seg| {
                                seg.next_back().map(|v| v.to_string())
                            })
                            .filter(|n| !n.trim().is_empty())
                    })
                    .unwrap_or_else(|| "download".into());
                if extensao_perigosa_download(&nome_pedido)
                    || extensao_perigosa_download(
                        &nome_download_seguro(&nome_pedido))
                {
                    registrar_recusa_download(&url);
                    liberar_download(&DOWNLOADS_ATIVOS);
                    log_diag_limitado(&handle_dl, "download-executavel",
                        &format!("download de executavel bloqueado: {nome_pedido}"));
                    use tauri_plugin_notification::NotificationExt;
                    let _ = handle_dl.notification().builder()
                        .title("FST — download bloqueado")
                        .body(format!(
                            "{nome_pedido} e executavel/script e nao foi baixado. Se voce confia, baixe pelo navegador."))
                        .show();
                    return false;
                }
                let pasta = handle_dl
                    .path()
                    .download_dir()
                    .unwrap_or_else(|_| {
                        handle_dl
                            .path()
                            .app_config_dir()
                            .unwrap_or_else(|_| PathBuf::from("."))
                    });
                let _ = std::fs::create_dir_all(&pasta);
                match destino_download_unico(&pasta, &nome_pedido) {
                    Some(destino) => *destination = destino,
                    None => {
                        registrar_recusa_download(&url);
                        liberar_download(&DOWNLOADS_ATIVOS);
                        log_diag_limitado(&handle_dl, "download-sem-destino",
                            "download recusado: nao consegui reservar destino seguro");
                        return false;
                    }
                }
                // Trava envenenada recupera (item 27): pular o
                // registro vazava a vaga e o Finished virava
                // "estranho" p/ sempre.
                DOWNLOADS_DESTINOS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .push((destination.clone(),
                        hash_url_download(&url),
                        std::time::Instant::now(), true));
                vigiar_teto_download(destination.clone());
                log_diag(&handle_dl, &format!("download iniciado: {}", destination.display()));
                true
            }
            DownloadEvent::Finished { url, path, success } => {
                // Pos-2.28.0 item 20: so libera/notifica quem
                // reservou de verdade. Finished de download
                // RECUSADO no Requested (registrado na recusa) ou
                // estranho nao libera vaga de outro nem notifica
                // falha de download que nunca comecou. Casamento:
                // destino exato; ou mesmo hash de URL + mesmo nome
                // de arquivo (caminho normalizado diferente); ou
                // sem caminho mas hash de um reservado (falha antes
                // de gravar) — recusa registrada tem prioridade
                // sobre o casamento sem caminho.
                let hash = hash_url_download(&url);
                let destino_reservado = DOWNLOADS_DESTINOS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .iter()
                    .find(|(d, h, _, _)| match &path {
                        Some(caminho) => d == caminho
                            || (*h == hash
                                && d.file_name() == caminho.file_name()),
                        None => *h == hash,
                    })
                    .map(|(d, _, _, _)| d.clone());
                // Item 19: Some(vaga) — vaga ja expirada pelo
                // timeout nao e liberada de novo no Finished
                // tardio (liberar de novo roubava vaga alheia).
                let reservado = {
                    let mut achou: Option<bool> = None;
                    {
                        let mut destinos = DOWNLOADS_DESTINOS
                            .lock().unwrap_or_else(|e| e.into_inner());
                        let pos = destinos.iter().position(|(d, h, _, _)| {
                            match &path {
                                Some(caminho) => d == caminho
                                    || (*h == hash
                                        && d.file_name()
                                            == caminho.file_name()),
                                None => false,
                            }
                        });
                        if let Some(pos) = pos {
                            achou = Some(destinos.remove(pos).3);
                        }
                    }
                    if achou.is_none() && path.is_none() {
                        let recusado = {
                            let agora = std::time::Instant::now();
                            let mut lista = DOWNLOADS_RECUSADOS
                                .lock().unwrap_or_else(|e| e.into_inner());
                            lista.retain(|(_, t)| {
                                agora.duration_since(*t)
                                    < std::time::Duration::from_secs(60)
                            });
                            match lista.iter().position(|(h, _)| *h == hash) {
                                Some(pos) => { lista.remove(pos); true }
                                None => false,
                            }
                        };
                        if !recusado {
                            {
                                let mut destinos = DOWNLOADS_DESTINOS
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner());
                                if let Some(pos) = destinos.iter()
                                    .position(|(_, h, _, _)| *h == hash)
                                {
                                    achou = Some(destinos.remove(pos).3);
                                }
                            }
                        }
                    }
                    achou
                };
                let Some(vaga_ocupada) = reservado else {
                    log_diag_limitado(&handle_dl, "download-finished-estranho",
                        "finished de download recusado/estranho ignorado (sem liberar vaga nem notificar)");
                    return true;
                };
                if vaga_ocupada {
                    liberar_download(&DOWNLOADS_ATIVOS);
                }
                // Teto estourado (vigia durante, ou tamanho final):
                // apaga e conta como falha, mesmo com success do
                // WebView — arquivo truncado/gigante nao fica em
                // Downloads como se fosse o anexo.
                let estourou = {
                    let mut lista = DOWNLOADS_ESTOURADOS
                        .lock().unwrap_or_else(|e| e.into_inner());
                    let antes = lista.len();
                    lista.retain(|d| {
                        Some(d) != path.as_ref()
                            && Some(d) != destino_reservado.as_ref()
                    });
                    lista.len() != antes
                } || path.as_ref()
                    .and_then(|c| std::fs::metadata(c).ok())
                    .map(|m| m.len() > DOWNLOAD_TETO_BYTES)
                    .unwrap_or(false);
                if estourou {
                    if let Some(caminho) = &path {
                        let _ = std::fs::remove_file(caminho);
                    }
                    if let Some(destino) = &destino_reservado {
                        let _ = std::fs::remove_file(destino);
                    }
                }
                let sucesso = success && !estourou;
                // Falha sem path (pos-2.34.1 item 29): o Finished
                // pode vir sem caminho e o arquivo vazio/parcial
                // reservado ficava em Downloads, enquanto a
                // notificacao dizia que nenhum arquivo vazio
                // ficou. Limpa destino reservado E path reportado
                // (qualquer tamanho: parcial de download falho
                // nao e o anexo) e a notificacao conta a verdade
                // conforme a limpeza.
                let mut falhou_apagar = false;
                if !sucesso {
                    let mut alvos: Vec<PathBuf> = Vec::new();
                    if let Some(caminho) = &path {
                        alvos.push(caminho.clone());
                    }
                    if let Some(destino) = &destino_reservado {
                        if !alvos.contains(destino) {
                            alvos.push(destino.clone());
                        }
                    }
                    for alvo in alvos {
                        if alvo.exists()
                            && std::fs::remove_file(&alvo).is_err()
                            && alvo.exists()
                        {
                            falhou_apagar = true;
                        }
                    }
                }
                log_diag(
                    &handle_dl,
                    &format!("download {}: {} -> {path:?}",
                        if sucesso { "concluído" }
                        else if estourou { "recusado (teto de tamanho)" }
                        else { "falhou" },
                        url_sem_token(&url)),
                );
                {
                    use tauri_plugin_notification::NotificationExt;
                    let nome = path
                        .as_ref()
                        .and_then(|p| p.file_name())
                        .or_else(|| destino_reservado
                            .as_ref()
                            .and_then(|p| p.file_name()))
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| "arquivo".into());
                    if sucesso {
                        let _ = handle_dl
                            .notification()
                            .builder()
                            .title("FST — download concluído")
                            .body(format!("{nome} salvo na pasta de downloads."))
                            .show();
                    } else {
                        // Item 17 + pos-2.34.1 item 29: falha
                        // avisada e parcial/vazio apagado acima
                        // (com ou sem path no Finished); a
                        // notificacao so afirma a limpeza se ela
                        // aconteceu de verdade.
                        let _ = handle_dl
                            .notification()
                            .builder()
                            .title("FST — download falhou")
                            .body(if falhou_apagar {
                                format!(
                                    "{nome} nao foi baixado e nao consegui apagar o arquivo parcial da pasta de downloads; apague {nome} na mao antes de tentar de novo.")
                            } else if estourou {
                                format!(
                                    "{nome} passou do teto de 64 MiB e foi apagado (anexo do FST tem no maximo 10 MB).")
                            } else {
                                format!(
                                    "{nome} nao foi baixado. Tente de novo; nenhum arquivo vazio/parcial ficou na pasta de downloads.")
                            })
                            .show();
                    }
                }
                true
            }
            _ => true,
        })
        .build()
        .map_err(|e| format!("não consegui criar a janela principal: {e}"))?;
    // DPI misto (pos-2.29.0 item 27): fisico salvo manda sobre
    // o logico do builder, conferido contra a work area FISICA
    // dos monitores (monitor que saiu nao deixa a janela fora
    // da tela). Maximizada nao mexe (o builder ja maximizou).
    if !cfg.window_maximized {
        if let (Some(px), Some(py), Some(pw), Some(ph)) = (
            cfg.window_phys_x, cfg.window_phys_y,
            cfg.window_phys_w, cfg.window_phys_h,
        ) {
            if (400..=15360).contains(&pw) && (300..=8640).contains(&ph) {
                let areas: Vec<(f64, f64, f64, f64)> = app
                    .available_monitors()
                    .map(|monitores| monitores.iter().map(|m| {
                        let area = m.work_area();
                        (area.position.x as f64,
                         area.position.y as f64,
                         area.size.width as f64,
                         area.size.height as f64)
                    }).collect())
                    .unwrap_or_default();
                if let Some((ax, ay)) = posicao_janela_visivel(
                    px as f64, py as f64, pw as f64, ph as f64, &areas)
                {
                    let _ = janela.set_size(
                        tauri::PhysicalSize::new(pw, ph));
                    let _ = janela.set_position(
                        tauri::PhysicalPosition::new(
                            ax.round() as i32, ay.round() as i32));
                }
            }
        }
    }
    Ok(janela)
}

fn open_config_window(app: &AppHandle) -> Result<(), String> {
    // Instância única: clicar de novo só traz a mesma janela para a
    // frente (mostra, desminimiza e foca) — nunca abre outra.
    if let Some(window) = app.get_webview_window("config") {
        #[cfg(windows)]
        registrar_hwnds(app);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    let handle_nav = app.clone();
    let handle_dl_cfg = app.clone();
    WebviewWindowBuilder::new(app, "config", WebviewUrl::App("index.html".into()))
        .title("FST — Configurações do aplicativo")
        .initialization_script(SHIM_TAURI)
        // Configuracoes e tela local: link externo abre no navegador,
        // a janela nunca navega p/ fora (item 29, irmao da principal)
        .on_navigation(move |url| {
            if url_local_do_app(url)
                || (url.scheme() == "about" && url.path() == "blank")
            {
                true
            } else if matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
                abrir_externo(&handle_nav, url);
                false
            } else {
                log_diag_limitado(&handle_nav, "config-navegacao",
                    &format!("navegacao recusada nas configuracoes: {}", url_sem_token(url)));
                false
            }
        })
        .on_new_window(|_url, _features| NewWindowResponse::Deny)
        // Download na janela de configuracoes (pos-2.29.0 item
        // 27): sem handler, valia o comportamento padrao do
        // WebView (baixar p/ Downloads sem as guardas da janela
        // principal). Tela local nao baixa nada: recusa e loga.
        .on_download(move |_webview, event| {
            if let DownloadEvent::Requested { url, .. } = event {
                log_diag_limitado(&handle_dl_cfg, "config-download",
                    &format!("download recusado nas configuracoes: {}",
                        url_sem_token(&url)));
            }
            false
        })
        .inner_size(560.0, 760.0)
        .min_inner_size(420.0, 520.0)
        .resizable(true)
        .center()
        .build()
        .map_err(|e| format!("não consegui abrir as configurações: {e}"))?;
    #[cfg(windows)]
    registrar_hwnds(app);
    Ok(())
}

/// Configuração valendo agora (cópia), sem envenenar em trava quebrada.
fn config_atual(state: &State<'_, AppState>) -> Config {
    state
        .config
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

fn guardar_config(state: &State<'_, AppState>, cfg: Config) {
    *state.config.lock().unwrap_or_else(|e| e.into_inner()) = cfg;
}
fn guardar_config_app(app: &AppHandle, cfg: Config) {
    if let Some(state) = app.try_state::<AppState>() {
        *state.config.lock().unwrap_or_else(|e| e.into_inner()) = cfg;
    }
}

/// Aplica "iniciar com o Windows" no plugin oficial. A entrada de
/// autostart sempre leva o argumento --minimized (registrado na
/// inicialização do plugin); se a janela abre escondida ou não quem
/// decide é cfg.autostart_minimized na abertura — assim ligar/desligar
/// "minimizado" não precisa re-registrar nada. Erro aqui não bloqueia
/// salvar, mas VOLTA como aviso p/ a tela mostrar (item 28: so no
/// log, o usuario achava que tinha ligado e o app nao abria no boot).
fn aplicar_autostart(app: &AppHandle, cfg: &Config) -> Option<String> {
    // Item 75 + pos-2.21.2 item 9: ligado RE-REGISTRA sempre
    // (enable sobrescreve a entrada): entrada antiga sem o
    // argumento --minimized, ou apontando p/ caminho velho do exe,
    // nunca era corrigida porque is_enabled ja era true e a funcao
    // nao mexia — o proximo boot abria a janela mesmo com
    // "minimizado" ligado. Desligado remove entrada orfa se sobrou.
    let autolaunch = app.autolaunch();
    if cfg.autostart {
        if let Err(e) = autolaunch.enable() {
            log_diag(app, &format!("autostart não aplicado: {e}"));
            return Some(format!(
                "iniciar com o Windows não foi aplicado ({e}); a opção ficou salva, mas o app pode não abrir sozinho no próximo boot"));
        }
        return None;
    }
    match autolaunch.is_enabled() {
        Ok(true) => {
            if let Err(e) = autolaunch.disable() {
                log_diag(app, &format!("autostart não aplicado: {e}"));
                return Some(format!(
                    "não consegui desligar o iniciar com o Windows ({e}); ele pode continuar abrindo no boot"));
            }
        }
        Ok(false) => {}
        Err(e) => {
            log_diag(app, &format!("autostart não conferido: {e}"));
            return Some(format!(
                "não consegui conferir o iniciar com o Windows ({e})"));
        }
    }
    None
}

#[tauri::command]
fn get_config(
    state: State<'_, AppState>,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
) -> Result<Config, String> {
    somente_tela_local(&window, &request)?;
    Ok(config_atual(&state))
}

/// Salva a configuração vinda da janelinha do app, MESCLANDO sobre a
/// atual: a tela manda só os campos que o usuário mexeu nela (ver
/// ConfigJanela), então atalhos/presença de jogo sincronizados pela
/// página depois que a janelinha abriu nunca são revertidos por um
/// salvar nela. A escrita no disco é atômica (escrever_atomico) e a
/// trava de escrita serializa com a sincronização da página.
/// Devolve Ok("") se tudo valeu, ou Ok(aviso) se algum atalho global
/// falhou (tecla ocupada): nesse caso a configuração FOI salva e os
/// demais atalhos valem — a tela mostra o aviso sem travar o "Salvar e
/// conectar". Err só quando não conseguiu salvar mesmo (nada aplicado).
#[tauri::command]
async fn save_config(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    config: ConfigJanela,
) -> Result<String, String> {
    // Async + spawn_blocking (46): comando sincrono roda na thread
    // principal e salvar (disco+registro de atalho+autostart)
    // congelava a janela. O registro de atalho ja despacha p/ a
    // thread principal por dentro do plugin.
    somente_tela_local(&window, &request)?;
    tauri::async_runtime::spawn_blocking(move || {
        save_config_blocking(app, config)
    }).await.map_err(|e| format!("salvar configuracao falhou: {e}"))?
}

fn save_config_blocking(
    app: AppHandle,
    config: ConfigJanela,
) -> Result<String, String> {
    let _escrita = travar_escrita_config();
    // Item 8: atalho mexido na janelinha e a mudanca mais nova;
    // pendente antigo da pagina nao sobrescreve ao acordar.
    if config.ptt_shortcut.is_some() || config.ptt_mouse.is_some()
        || config.mute_shortcut.is_some()
        || config.deafen_shortcut.is_some()
    {
        invalidar_atalhos_pendentes();
    }
    let antigo = config_do_app(&app);
    let mut config = mesclar_config_janela(&antigo, &config);
    // Item 75/6: endereco e atalhos validados antes de gravar/aplicar
    config.server_url = validar_server_url(&config.server_url)?;
    for (nome, campo) in [
        ("apertar para falar", &config.ptt_shortcut),
        ("mutar", &config.mute_shortcut),
        ("ensurdecer", &config.deafen_shortcut),
    ] {
        if !atalho_acelerador_valido(campo) {
            return Err(format!("Atalho de {nome} inválido: \"{campo}\""));
        }
    }
    if !ptt_mouse_valido(&config.ptt_mouse) {
        return Err(format!("Botão do mouse inválido: \"{}\"", config.ptt_mouse));
    }
    // Trocou a tecla/botão do PTT: solta antes de aplicar, para não
    // ficar preso falando se o antigo estava apertado (ver
    // soltar_ptt_preventivo). Salvar sem trocar o PTT não mexe em nada.
    if antigo.ptt_shortcut.trim() != config.ptt_shortcut.trim()
        || antigo.ptt_mouse.trim() != config.ptt_mouse.trim()
    {
        soltar_ptt_preventivo(&app, "troca de tecla/botão do PTT na janelinha");
    }
    // Salva primeiro: se o disco falhar, nada foi aplicado e o estado
    // continua o antigo (antes os atalhos mudavam e o arquivo não).
    save_config_file(&app, &config)?;
    guardar_config_app(&app, config.clone());
    let (efetiva, resultado) = register_shortcuts(&app, &config, Some(&antigo));
    let aviso_atalhos = resultado.err().unwrap_or_default();
    // item 37: atalho novo ocupado manteve o antigo — a config que
    // vale (e fica gravada) e a efetiva, nao a pedida
    let mut aviso_efetiva = String::new();
    let config = if atalhos_diferem(&efetiva, &config) {
        if let Err(e) = save_config_file(&app, &efetiva) {
            // Item 25: so no log, o atalho antigo valia nesta
            // sessao e se perdia ao reabrir (o arquivo tinha o
            // pedido que nao registrou) sem o usuario saber.
            log_diag(&app, &format!("config efetiva nao gravada: {e}"));
            aviso_efetiva = format!(
                "o atalho antigo foi mantido nesta sessão, mas não \
                 consegui gravar isso no disco ({e}); ao reabrir o \
                 app ele pode voltar ao atalho pedido, que não \
                 registrou");
        }
        guardar_config_app(&app, efetiva.clone());
        efetiva
    } else {
        config
    };
    let aviso_autostart = aplicar_autostart(&app, &config);
    aplicar_ptt_mouse(&config.ptt_mouse);
    if let Ok(url) = config.server_url.trim().parse::<tauri::Url>() {
        registrar_capability_servidor(&app, &url);
    }
    log_diag(
        &app,
        &format!("configuração salva (mesclada); PTT mouse = {:?}", config.ptt_mouse),
    );
    Ok([aviso_atalhos, aviso_efetiva,
        aviso_autostart.unwrap_or_default()]
        .into_iter().filter(|a| !a.is_empty())
        .collect::<Vec<_>>().join("; "))
}

/// Resposta HTTP e o /api/health do FST? Status 200 EXATO (linha
/// de status inteira, nao prefixo "2000"/"200XYZ") e corpo exato
/// sem espacos — 200 de qualquer servico nao basta (27/11).
fn resposta_health_ok(texto: &str) -> bool {
    let Some((cabecalho, corpo)) = texto.split_once("\r\n\r\n") else {
        return false;
    };
    let status_ok = cabecalho.lines().next().is_some_and(|linha| {
        let mut partes = linha.split_whitespace();
        matches!(partes.next(), Some("HTTP/1.0") | Some("HTTP/1.1"))
            && partes.next() == Some("200")
    });
    let corpo_limpo: String = corpo.chars()
        .filter(|c| !c.is_whitespace()).collect();
    status_ok && corpo_limpo == "{\"status\":\"ok\"}"
}

/// O servidor responde neste endereço? (item 43: endereço morto não
/// é salvo nem navegado.) http: GET /api/health com corpo exato.
/// https: aqui prova SO a conexao TCP com host:porta (TLS nao da
/// p/ conferir com std) — quem prova que e o FST e a tela local
/// ANTES do connect (servidorResponde: health exato legivel OU
/// no-cors + os 3 icones com dimensao exata; nao os dois sempre).
/// Por isso a abertura NAO navega direto p/ https salvo (23):
/// TCP aberto nao prova que e o FST.
fn servidor_responde_probe(url: &tauri::Url) -> bool {
    use std::io::{Read, Write};
    use std::net::ToSocketAddrs;
    // Prazo TOTAL (item 6): timeout por leitura nao basta —
    // resposta gotejando 1 byte a cada 2,9s segurava a prova por
    // horas. DNS continua sem prazo proprio do std; quem chama
    // poem teto na thread inteira (connect/setup).
    let prazo = std::time::Instant::now()
        + std::time::Duration::from_secs(6);
    let resta = move || prazo.saturating_duration_since(std::time::Instant::now());
    let Some((scheme, host, porta)) = origem_de(url) else {
        return false;
    };
    let destino = if host.contains(':') {
        format!("[{host}]:{porta}")
    } else {
        format!("{host}:{porta}")
    };
    let Ok(enderecos) = destino.to_socket_addrs() else {
        return false;
    };
    // Item 78: tenta TODOS os enderecos resolvidos (IPv6 morto na
    // frente nao condena um servidor que responde no IPv4).
    for endereco in enderecos.take(8) {
        if resta().is_zero() { return false; }
        let Ok(mut fluxo) = std::net::TcpStream::connect_timeout(
            &endereco,
            resta().min(std::time::Duration::from_secs(3))) else {
            continue;
        };
        if scheme == "https" {
            return true;
        }
        // Timeout zero nunca vai p/ o socket (18): no Windows
        // SO_RCVTIMEO=0 e espera infinita.
        let timeout = resta();
        if timeout.is_zero() { return false; }
        let _ = fluxo.set_read_timeout(Some(timeout));
        let _ = fluxo.set_write_timeout(Some(timeout));
        let host_header = if host.contains(':') {
            format!("[{host}]:{porta}")
        } else {
            format!("{host}:{porta}")
        };
        let pedido = format!(
            "GET /api/health HTTP/1.0\r\nHost: {host_header}\r\nConnection: close\r\n\r\n");
        if fluxo.write_all(pedido.as_bytes()).is_err() {
            continue;
        }
        // Le ate o fim da linha de status (pode vir em pedacos).
        let mut resposta = Vec::new();
        let mut buf = [0u8; 256];
        loop {
            let timeout = resta();
            if timeout.is_zero() { return false; }
            let _ = fluxo.set_read_timeout(Some(timeout));
            match fluxo.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    resposta.extend_from_slice(&buf[..n]);
                    if resposta.len() > 4096 {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        if resposta_health_ok(&String::from_utf8_lossy(&resposta)) {
            return true;
        }
    }
    false
}

/// Guarda single-flight (18): um probe por vez no app inteiro.
/// Sem ela, cada connect/reprova com DNS morto spawnava outra
/// thread presa no to_socket_addrs (sem prazo no std) e as
/// threads acumulavam; dois connect simultaneos tambem
/// disputavam salvar/navegar. A guarda do probe so solta quando
/// a thread do probe termina (mesmo se quem chamou desistiu pelo
/// teto) — e isso que impede o acumulo.
static PROBE_EM_ANDAMENTO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static CONNECT_EM_ANDAMENTO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

struct GuardaAtomica(&'static std::sync::atomic::AtomicBool);
impl Drop for GuardaAtomica {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// Probe com teto total (DNS incluso) e serializado pela guarda:
/// espera a vez dentro do mesmo teto; teto estourado = false.
fn servidor_responde_com_guarda(url: &tauri::Url, teto_secs: u64) -> bool {
    let prazo = std::time::Instant::now()
        + std::time::Duration::from_secs(teto_secs);
    loop {
        if !PROBE_EM_ANDAMENTO.swap(true, std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        if std::time::Instant::now() >= prazo {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let (tx, rx) = std::sync::mpsc::channel();
    let url_probe = url.clone();
    // Guarda criada ANTES do spawn e movida p/ a thread: se o
    // spawn falhar, o Drop aqui solta em vez de travar p/ sempre.
    let guarda = GuardaAtomica(&PROBE_EM_ANDAMENTO);
    std::thread::spawn(move || {
        let _guarda = guarda;
        let _ = tx.send(servidor_responde_probe(&url_probe));
    });
    let resta = prazo.saturating_duration_since(std::time::Instant::now());
    rx.recv_timeout(resta).unwrap_or(false)
}

#[tauri::command]
async fn connect(
    app: AppHandle,
    state: State<'_, AppState>,
    window: WebviewWindow,
    url: String,
    request: tauri::ipc::Request<'_>,
) -> Result<(), String> {
    somente_tela_local(&window, &request)?;
    // Um connect por vez (18): busca automatica + clique manual
    // simultaneos nao disputam probe/salvar/navegar.
    if CONNECT_EM_ANDAMENTO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return Err("Já estou conferindo/conectando em um endereço; aguarde um instante.".into());
    }
    let _guarda_connect = GuardaAtomica(&CONNECT_EM_ANDAMENTO);
    let url = validar_server_url(&url)?;
    if url.is_empty() {
        return Err("Digite o endereço do servidor.".into());
    }
    let parsed: tauri::Url = url
        .parse()
        .map_err(|_| format!("Endereço inválido: \"{url}\""))?;
    // Item 43: so salva/navega depois de provar que responde.
    // Teto total com DNS incluso (6) + guarda single-flight (18):
    // a thread pode ficar presa no DNS, mas o comando responde e
    // nenhum outro probe empilha atras dela.
    let parsed_probe = parsed.clone();
    let responde = tauri::async_runtime::spawn_blocking(move || {
        servidor_responde_com_guarda(&parsed_probe, 8)
    }).await.unwrap_or(false);
    if !responde {
        return Err(format!(
            "O servidor não respondeu em {url}. Confira se ele está ligado e se o endereço está certo — nada foi salvo."));
    }
    // Guarda o endereço para a próxima abertura já conectar direto —
    // só o endereço muda; o resto da configuração fica como está
    // (mesma trava de escrita dos outros salvamentos).
    // Pos-2.28.0 item 22: salvar falhou = NAO navega. Antes navegava
    // com o servidor salvo ANTIGO valendo: a pagina nova abria mas
    // todo comando dela (atalho/presenca/bandeja) era recusado por
    // nao ser o servidor salvo, sem explicacao na tela. Erro claro
    // aqui, antes de navegar, e nada muda de estado.
    {
        let _escrita = travar_escrita_config();
        let mut cfg = config_atual(&state);
        cfg.server_url = url.clone();
        save_config_file(&app, &cfg).map_err(|e| {
            log_diag(&app, &format!("conectar: endereço não salvo: {e}"));
            format!(
                "O servidor respondeu, mas não consegui salvar o endereço ({e}). Não conectei: confira a pasta de configuração do app e tente de novo.")
        })?;
        guardar_config(&state, cfg);
    }
    registrar_capability_servidor(&app, &parsed);
    // Item 12: principal destruida e recriada, nao erro morto
    let main = match app.get_webview_window("main") {
        Some(w) => w,
        None => criar_janela_principal(&app)?,
    };
    zerar_estado_voz("conectar em outro endereço");
    main.navigate(parsed)
        .map_err(|e| format!("não consegui abrir o endereço: {e}"))?;
    // Conexão automática na abertura minimizada (autostart na bandeja)
    // não pipoca a janela ao ligar o PC; conectar pela janelinha ou já
    // com a janela aberta mostra/foca como sempre.
    if window.label() == "config"
        || !ABERTURA_MINIMIZADA.load(std::sync::atomic::Ordering::SeqCst)
    {
        show_main(&app);
    } else {
        log_diag(&app, "conectado na abertura minimizada; janela segue na bandeja");
    }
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
        "PageDown", "Insert", "Pause", "ScrollLock", "Delete",
        "Backspace", "Escape", "NumLock", "PrintScreen",
        "NumpadAdd", "NumpadSubtract", "NumpadMultiply",
        "NumpadDivide", "NumpadDecimal", "NumpadEnter", "NumpadEqual",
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
/// Última sincronização de atalhos aguardando o rate limit (45).
static ATALHOS_PENDENTES: Mutex<Option<(String, String, String)>> =
    Mutex::new(None);
/// Uma thread de espera por vez (item 7): rajada de chamadas no
/// rate limit so troca o pendente, nao spawna mil threads dormindo.
static ATALHOS_THREAD_ATIVA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static ATALHOS_GERACAO: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// Invalida sincronizacao de atalhos aguardando o rate limit
/// (pos-2.21.2 item 8): mudanca mais nova (direta da pagina ou
/// manual na janelinha) nunca e sobrescrita pelo pendente antigo
/// quando a thread dele acordar.
fn invalidar_atalhos_pendentes() {
    ATALHOS_GERACAO.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    *ATALHOS_PENDENTES.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[tauri::command]
async fn set_global_shortcuts(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    ptt: String,
    mute: String,
    deafen: String,
) -> Result<(), String> {
    // Item 6: so a pagina do servidor SALVO sincroniza atalho global
    pagina_do_servidor_salvo(&app, &window, &request)?;
    tauri::async_runtime::spawn_blocking(move || {
        set_global_shortcuts_blocking(&app, ptt, mute, deafen)
    }).await.map_err(|e| format!("sincronizar atalhos falhou: {e}"))?
}

fn set_global_shortcuts_blocking(
    app: &AppHandle,
    ptt: String,
    mute: String,
    deafen: String,
) -> Result<(), String> {
    if ptt.len() > 40 || mute.len() > 40 || deafen.len() > 40 {
        return Err("atalho longo demais".into());
    }
    // Rate limit: sincronizacao identica a valendo e no-op sem custo;
    // mudanca de verdade no maximo 1x/segundo (pagina legitima manda
    // na abertura e quando o usuario troca a tecla).
    {
        let atual = config_do_app(app);
        let mesmo_mouse = ptt.trim() == atual.ptt_mouse.trim();
        let mesma_tecla = acelerador_de_codigo(ptt.trim())
            .map(|a| a == atual.ptt_shortcut.trim())
            .unwrap_or(false);
        let mesmos = (mesmo_mouse || mesma_tecla
            || (ptt.trim().is_empty()
                && atual.ptt_mouse.is_empty() && atual.ptt_shortcut.is_empty()))
            && acelerador_de_codigo(mute.trim())
                .map(|a| a == atual.mute_shortcut.trim())
                .unwrap_or(mute.trim().is_empty() && atual.mute_shortcut.is_empty())
            && acelerador_de_codigo(deafen.trim())
                .map(|a| a == atual.deafen_shortcut.trim())
                .unwrap_or(deafen.trim().is_empty() && atual.deafen_shortcut.is_empty());
        if mesmos {
            // Estado mais novo ja e o valendo: pendente antigo
            // diferente nao pode aplicar depois (item 8).
            invalidar_atalhos_pendentes();
            return Ok(());
        }
    }
    if !comando_rate_ok("set_global_shortcuts", 1000) {
        // Estado final não é descartado (45): aplica em ~1s, se
        // nenhuma sincronização mais nova chegar antes.
        let geracao = ATALHOS_GERACAO
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        *ATALHOS_PENDENTES.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((ptt, mute, deafen));
        if !ATALHOS_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let app2 = app.clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(1100));
                    let geracao_atual = ATALHOS_GERACAO
                        .load(std::sync::atomic::Ordering::SeqCst);
                    let pendente = ATALHOS_PENDENTES
                        .lock().unwrap_or_else(|e| e.into_inner()).take();
                    match pendente {
                        Some((ptt, mute, deafen)) => {
                            if let Err(e) = aplicar_global_shortcuts(
                                &app2, ptt, mute, deafen, Some(geracao_atual)) {
                                log_diag(&app2,
                                    &format!("atalhos pendentes não aplicados: {e}"));
                            }
                        }
                        None => {
                            ATALHOS_THREAD_ATIVA.store(
                                false, std::sync::atomic::Ordering::SeqCst);
                            // Pendente que chegou entre o take e o
                            // store nao fica orfao: se houver, retoma.
                            if ATALHOS_PENDENTES.lock()
                                .unwrap_or_else(|e| e.into_inner()).is_none()
                                || ATALHOS_THREAD_ATIVA.swap(
                                    true, std::sync::atomic::Ordering::SeqCst)
                            {
                                return;
                            }
                        }
                    }
                }
            });
        }
        let _ = geracao;
        return Ok(());
    }
    invalidar_atalhos_pendentes();
    aplicar_global_shortcuts(app, ptt, mute, deafen, None)
}

fn aplicar_global_shortcuts(
    app: &AppHandle,
    ptt: String,
    mute: String,
    deafen: String,
    geracao_esperada: Option<u64>,
) -> Result<(), String> {
    // Mesma trava de escrita do salvar da janelinha: sincronização da
    // página e salvar manual nunca se atropelam/revertem.
    let _escrita = travar_escrita_config();
    // Item 8: pendente que acordou depois de uma mudanca mais nova
    // (geracao trocou) nao aplica por cima dela.
    if let Some(geracao) = geracao_esperada {
        if ATALHOS_GERACAO.load(std::sync::atomic::Ordering::SeqCst)
            != geracao
        {
            return Ok(());
        }
    }
    let antigo = config_do_app(app);
    let mut cfg = antigo.clone();
    // Item 73: código que não vira atalho global (modificador
    // sozinho, tecla exótica, mouse em mutar/ensurdecer) NÃO some em
    // silêncio: entra na lista de falhas devolvida p/ a página avisar.
    // Os demais atalhos valem normalmente.
    let mut invalidos: Vec<String> = Vec::new();
    // 2.18.0 (item 37, irmão): código que não vira global mantém o
    // atalho antigo da função valendo fora do app, em vez de apagar
    let mut converter = |nome: &str, code: &str, antigo_texto: &str| -> String {
        let code = code.trim();
        if code.is_empty() {
            return String::new();
        }
        match acelerador_de_codigo(code) {
            Some(a) => a,
            None => {
                let mantido = if antigo_texto.trim().is_empty() {
                    String::new()
                } else {
                    format!("; mantido o atalho antigo \"{}\" fora do aplicativo",
                        antigo_texto.trim())
                };
                invalidos.push(format!(
                    "{nome} (\"{code}\") não funciona fora do aplicativo — escolha uma tecla só{mantido}"
                ));
                antigo_texto.to_string()
            }
        }
    };
    if ptt.starts_with("Mouse") && ptt_mouse_valido(&ptt) {
        cfg.ptt_mouse = ptt.clone();
        cfg.ptt_shortcut = String::new();
    } else if ptt.trim().is_empty() {
        cfg.ptt_mouse = String::new();
        cfg.ptt_shortcut = String::new();
    } else if acelerador_de_codigo(ptt.trim()).is_some() {
        cfg.ptt_mouse = String::new();
        cfg.ptt_shortcut = converter("apertar para falar", &ptt, &antigo.ptt_shortcut);
    } else {
        // inválido: mantém tecla E botão antigos do PTT
        cfg.ptt_shortcut = converter("apertar para falar", &ptt, &antigo.ptt_shortcut);
        cfg.ptt_mouse = antigo.ptt_mouse.clone();
    }
    cfg.mute_shortcut = converter("mutar", &mute, &antigo.mute_shortcut);
    cfg.deafen_shortcut = converter("ensurdecer", &deafen, &antigo.deafen_shortcut);
    // Trocou a tecla/botão do PTT (talvez com ele apertado): solta na
    // página antes de aplicar, para não ficar preso falando.
    if antigo.ptt_shortcut.trim() != cfg.ptt_shortcut.trim()
        || antigo.ptt_mouse.trim() != cfg.ptt_mouse.trim()
    {
        soltar_ptt_preventivo(app, "troca de tecla/botão do PTT sincronizada da página");
    }
    // Salva (atômico) antes de aplicar: se o disco falhar, nada muda.
    // Depois registra mantendo os que funcionarem; se algum falhar
    // (tecla ocupada), aplica mesmo assim e só então devolve Err com a
    // lista do que falhou — o invoke rejeita e a página mostra o aviso.
    save_config_file(app, &cfg)?;
    guardar_config_app(app, cfg.clone());
    let (efetiva, resultado_atalhos) = register_shortcuts(app, &cfg, Some(&antigo));
    // item 37: grava a config efetiva (antigo mantido) se diferir
    let mut aviso_efetiva: Option<String> = None;
    let cfg = if atalhos_diferem(&efetiva, &cfg) {
        if let Err(e) = save_config_file(app, &efetiva) {
            // Item 25: aviso visivel na pagina (toast do Err),
            // nao so log — senao o atalho antigo se perde ao
            // reabrir sem ninguem saber.
            log_diag(app, &format!("config efetiva nao gravada: {e}"));
            aviso_efetiva = Some(format!(
                "o atalho antigo foi mantido nesta sessão, mas não \
                 consegui gravar isso no disco ({e}); ao reabrir o \
                 app ele pode voltar ao atalho pedido, que não \
                 registrou"));
        }
        guardar_config_app(app, efetiva.clone());
        efetiva
    } else {
        cfg
    };
    aplicar_ptt_mouse(&cfg.ptt_mouse);
    log_diag(
        &app,
        &format!(
            "atalhos sincronizados da pagina: ptt_tecla={:?} ptt_mouse={:?} mutar={:?} ensurdecer={:?}",
            cfg.ptt_shortcut, cfg.ptt_mouse, cfg.mute_shortcut, cfg.deafen_shortcut
        ),
    );
    let mut avisos: Vec<String> = Vec::new();
    if !invalidos.is_empty() {
        avisos.push(format!(
            "atalho(s) não registrado(s): {}. Os demais atalhos foram mantidos.",
            invalidos.join("; ")));
    }
    if let Err(e) = resultado_atalhos {
        avisos.push(e);
    }
    if let Some(aviso) = aviso_efetiva {
        avisos.push(aviso);
    }
    if avisos.is_empty() {
        Ok(())
    } else {
        Err(avisos.join("; "))
    }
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
/// Estado final de presença aguardando o rate limit (item 45):
/// rajada não descarta o último estado, ele é aplicado em seguida.
static PRESENCA_PENDENTE: Mutex<Option<(bool, Vec<GameDef>)>> =
    Mutex::new(None);
static PRESENCA_THREAD_ATIVA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static PRESENCA_GERACAO: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

/// Idem atalhos (item 8): estado de presenca mais novo invalida o
/// pendente antigo aguardando o rate limit.
fn invalidar_presenca_pendente() {
    PRESENCA_GERACAO.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    *PRESENCA_PENDENTE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Teto de payload IPC (item 28): a pagina remota mandava
/// titulo/texto/extra gigantes e o truncamento (chars().take /
/// sanitizar) so acontecia DEPOIS de clonar, guardar no pendente
/// e processar o payload inteiro. Recusa pelo tamanho em bytes
/// na entrada do comando, antes de qualquer truncamento/
/// armazenamento. Folga larga sobre o uso legitimo (titulo 80
/// chars, texto 200, ate 50 jogos com nome/processo curtos).
const IPC_TITULO_MAX_BYTES: usize = 512;
const IPC_TEXTO_MAX_BYTES: usize = 2048;
const IPC_EXTRA_MAX_ITENS: usize = 50;
const IPC_EXTRA_CAMPO_MAX_BYTES: usize = 256;
const IPC_EXTRA_TOTAL_MAX_BYTES: usize = 16 * 1024;

fn payload_extra_valido(extra: &[GameDef]) -> bool {
    if extra.len() > IPC_EXTRA_MAX_ITENS {
        return false;
    }
    let mut total = 0usize;
    for jogo in extra {
        if jogo.name.len() > IPC_EXTRA_CAMPO_MAX_BYTES
            || jogo.process.len() > IPC_EXTRA_CAMPO_MAX_BYTES
        {
            return false;
        }
        total += jogo.name.len() + jogo.process.len();
        if total > IPC_EXTRA_TOTAL_MAX_BYTES {
            return false;
        }
    }
    true
}

#[tauri::command]
async fn set_game_presence(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    enabled: bool,
    extra: Vec<GameDef>,
) -> Result<(), String> {
    pagina_do_servidor_salvo(&app, &window, &request)?;
    if !payload_extra_valido(&extra) {
        return Err("payload de presenca grande demais".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        set_game_presence_blocking(&app, enabled, extra)
    }).await.map_err(|e| format!("sincronizar presenca falhou: {e}"))?
}

fn set_game_presence_blocking(
    app: &AppHandle,
    enabled: bool,
    extra: Vec<GameDef>,
) -> Result<(), String> {
    if !payload_extra_valido(&extra) {
        return Err("payload de presenca grande demais".into());
    }
    if !comando_rate_ok("set_game_presence", 250) {
        let geracao = PRESENCA_GERACAO
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        *PRESENCA_PENDENTE.lock().unwrap_or_else(|e| e.into_inner()) =
            Some((enabled, extra));
        if !PRESENCA_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let app2 = app.clone();
            std::thread::spawn(move || {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(300));
                    let geracao_atual = PRESENCA_GERACAO
                        .load(std::sync::atomic::Ordering::SeqCst);
                    let pendente = PRESENCA_PENDENTE
                        .lock().unwrap_or_else(|e| e.into_inner()).take();
                    match pendente {
                        Some((enabled, extra)) => {
                            if let Err(e) = aplicar_game_presence(
                                &app2, enabled, extra, Some(geracao_atual)) {
                                log_diag(&app2,
                                    &format!("presença pendente não aplicada: {e}"));
                            }
                        }
                        None => {
                            PRESENCA_THREAD_ATIVA.store(
                                false, std::sync::atomic::Ordering::SeqCst);
                            if PRESENCA_PENDENTE.lock()
                                .unwrap_or_else(|e| e.into_inner()).is_none()
                                || PRESENCA_THREAD_ATIVA.swap(
                                    true, std::sync::atomic::Ordering::SeqCst)
                            {
                                return;
                            }
                        }
                    }
                }
            });
        }
        let _ = geracao;
        return Ok(());
    }
    invalidar_presenca_pendente();
    aplicar_game_presence(app, enabled, extra, None)
}

fn aplicar_game_presence(
    app: &AppHandle,
    enabled: bool,
    extra: Vec<GameDef>,
    geracao_esperada: Option<u64>,
) -> Result<(), String> {
    let extra = sanitizar_jogos_extra(extra);
    // Estado identico nao reescreve o config.json (a pagina
    // sincroniza na abertura e a cada reconexao).
    {
        let atual = config_do_app(app);
        let mesmos_extras = atual.game_extra.len() == extra.len()
            && atual.game_extra.iter().zip(extra.iter()).all(|(a, b)|
                a.name == b.name && a.process == b.process);
        if atual.game_presence == enabled && mesmos_extras
            && geracao_esperada.is_none()
        {
            pedir_rechecagem_presenca();
            return Ok(());
        }
    }
    // Sob a trava de escrita, relendo o estado atual: só presença de
    // jogo muda aqui, o resto (atalhos etc.) fica como está valendo.
    let _escrita = travar_escrita_config();
    if let Some(geracao) = geracao_esperada {
        if PRESENCA_GERACAO.load(std::sync::atomic::Ordering::SeqCst)
            != geracao
        {
            return Ok(());
        }
    }
    let mut cfg = config_do_app(app);
    cfg.game_presence = enabled;
    cfg.game_extra = extra;
    save_config_file(app, &cfg)?;
    guardar_config_app(app, cfg);
    if !enabled {
        dispatch_to_page(
            app,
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

/// Jogos extras validos: processo .exe simples, nome curto, teto 20.
/// Vale p/ pagina (set_game_presence) e p/ config carregada (75).
fn sanitizar_jogos_extra(extra: Vec<GameDef>) -> Vec<GameDef> {
    extra
        .into_iter()
        .filter(|g| {
            let p = g.process.trim().to_lowercase();
            // Pos-2.28.0 item 33: ".exe" sozinho passava e, sem
            // nome, o jogo detectado virava nome VAZIO na presenca.
            // Tronco de verdade: comeca alfanumerico e tem letra/
            // numero antes da extensao ("..exe"/" .exe" fora).
            let tronco = p.strip_suffix(".exe").unwrap_or("");
            p.ends_with(".exe")
                && p.len() <= 80
                && tronco.chars().next()
                    .map(|c| c.is_ascii_alphanumeric()).unwrap_or(false)
                && tronco.chars().any(|c| c.is_ascii_alphanumeric())
                && p.chars().all(|c| c.is_ascii_alphanumeric() || "._- ".contains(c))
        })
        .take(20)
        .map(|g| GameDef {
            name: g.name.trim().chars().take(40).collect(),
            process: g.process.trim().to_lowercase(),
        })
        .collect()
}

/// Nomes de processo abertos agora (minúsculos). Windows: tasklist do
/// sistema, sem janela. Fora do Windows: lista vazia (sem detecção).
fn processos_abertos() -> Vec<String> {
    #[cfg(windows)]
    {
        use std::io::Read;
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // Caminho absoluto do sistema (33 + pos-2.34.1 item 34):
        // "tasklist" solto segue a ordem de busca do Windows, que
        // inclui a pasta atual — um tasklist.exe plantado ali
        // rodaria no lugar do sistema. E montar de %SystemRoot%
        // tambem nao vale: variavel de ambiente pode ser forjada
        // por quem lancou o app. GetSystemDirectoryW devolve a
        // pasta de sistema de verdade; reserva so o caminho
        // absoluto conhecido se a API falhar.
        let exe = {
            use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
            let mut buf = vec![0u16; 260];
            let mut len = unsafe {
                GetSystemDirectoryW(buf.as_mut_ptr(), buf.len() as u32)
            };
            if len as usize > buf.len() {
                buf.resize(len as usize, 0);
                len = unsafe {
                    GetSystemDirectoryW(
                        buf.as_mut_ptr(), buf.len() as u32)
                };
            }
            if len == 0 || len as usize > buf.len() {
                "C:\\Windows\\System32\\tasklist.exe".to_string()
            } else {
                let pasta = String::from_utf16_lossy(
                    &buf[..len as usize]);
                format!("{}\\tasklist.exe",
                    pasta.trim_end_matches('\\'))
            }
        };
        let mut filho = match std::process::Command::new(&exe)
            .args(["/fo", "csv", "/nh"])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(f) => f,
            Err(_) => return Vec::new(),
        };
        // Teto de espera (33): tasklist travado nao congela a
        // thread de presenca p/ sempre; mata e tenta no proximo ciclo.
        let mut saida = filho.stdout.take();
        let leitor = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut stdout) = saida.take() {
                let _ = stdout.read_to_end(&mut buf);
            }
            buf
        });
        let limite = std::time::Instant::now()
            + std::time::Duration::from_secs(5);
        loop {
            match filho.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if std::time::Instant::now() < limite => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                _ => {
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return Vec::new();
                }
            }
        }
        let bytes = leitor.join().unwrap_or_default();
        return String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(|line| {
                // CSV: primeiro campo entre aspas (nome pode ter
                // virgula); sem aspas, ate a primeira virgula.
                let nome = if let Some(resto) = line.strip_prefix('"') {
                    resto.split('"').next()?
                } else {
                    line.split(',').next()?
                };
                Some(nome.trim().to_lowercase())
            })
            .filter(|p| p.ends_with(".exe"))
            .collect();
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
            let cfg = app
                .state::<AppState>()
                .config
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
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
async fn avisar_bandeja(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    titulo: String,
    texto: String,
) -> Result<(), String> {
    pagina_do_servidor_salvo(&app, &window, &request)?;
    if titulo.len() > IPC_TITULO_MAX_BYTES
        || texto.len() > IPC_TEXTO_MAX_BYTES
    {
        return Err("payload de aviso grande demais".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        avisar_bandeja_blocking(&app, titulo, texto)
    }).await.map_err(|e| format!("aviso de mencao falhou: {e}"))?
}

fn avisar_bandeja_blocking(
    app: &AppHandle,
    titulo: String,
    texto: String,
) -> Result<(), String> {
    if titulo.len() > IPC_TITULO_MAX_BYTES
        || texto.len() > IPC_TEXTO_MAX_BYTES
    {
        return Err("payload de aviso grande demais".into());
    }
    // Pos-2.28.0 item 24: foco conferido ANTES do rate limit.
    // Mencao com a janela em foco e no-op e nao pode consumir a
    // janela de 3s — consumindo, a mencao seguinte (ja sem foco,
    // a que importa) caia no resumo suprimido. Idem o contador
    // do tooltip: teto de 99, rajada nao infla "12345 mencoes".
    let window = app
        .get_webview_window("main")
        .ok_or("janela principal não encontrada")?;
    let visivel = window.is_visible().unwrap_or(false);
    let minimizada = window.is_minimized().unwrap_or(false);
    let em_foco = window.is_focused().unwrap_or(false);
    if visivel && !minimizada && em_foco {
        return Ok(()); // já está olhando: não avisa nem consome limite
    }
    let somar_com_teto = |contador: &std::sync::atomic::AtomicU32| {
        contador.fetch_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |n| Some((n + 1).min(99)),
        ).map(|antes| (antes + 1).min(99)).unwrap_or(99)
    };
    // Item 6/45: mencao em rajada nao vira spam, mas tambem nao
    // some: as suprimidas viram um resumo apos a janela do limite.
    if !comando_rate_ok("avisar_bandeja", 3000) {
        static SUPRIMIDAS: std::sync::atomic::AtomicU32 =
            std::sync::atomic::AtomicU32::new(0);
        static RESUMO_AGENDADO: std::sync::atomic::AtomicBool =
            std::sync::atomic::AtomicBool::new(false);
        somar_com_teto(&SUPRIMIDAS);
        somar_com_teto(&AVISOS_PENDENTES);
        if !RESUMO_AGENDADO.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let app2 = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(3));
                RESUMO_AGENDADO.store(false, std::sync::atomic::Ordering::SeqCst);
                let n = SUPRIMIDAS.swap(0, std::sync::atomic::Ordering::SeqCst);
                if n == 0 { return; }
                let focada = app2.get_webview_window("main")
                    .map(|w| w.is_visible().unwrap_or(false)
                        && !w.is_minimized().unwrap_or(false)
                        && w.is_focused().unwrap_or(false))
                    .unwrap_or(false);
                if focada {
                    // Viu a janela: pendente nao fica inflando o
                    // tooltip depois (item 24).
                    limpar_aviso_bandeja(&app2);
                    return;
                }
                use tauri_plugin_notification::NotificationExt;
                let _ = app2.notification().builder()
                    .title("FST — menções novas")
                    .body(format!("Você tem {n} menção(ões) nova(s) no FST."))
                    .show();
            });
        }
        return Ok(());
    }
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

    let pendentes = somar_com_teto(&AVISOS_PENDENTES);
    if let Some(tray) = app.tray_by_id("fst-tray") {
        let tooltip = if pendentes >= 99 {
            format!("{TOOLTIP_BANDEJA} — 99+ menções novas")
        } else if pendentes > 1 {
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
/// prompta normalmente; fechar e abrir o app limpa o adiamento. É o
/// adiamento por sessão que vale também quando a página não avisa o
/// estado de voz (ver EM_VOZ).
static ATUALIZACAO_ADIADA: Mutex<String> = Mutex::new(String::new());

/// Estado de voz avisado pela página (comando set_voice_state):
/// Some(true) = em voz, Some(false) = fora de voz, None = a página
/// ainda não avisou nesta sessão (página antiga/sem o aviso). Com
/// None não dá p/ saber se está em call: o adiamento automático cai
/// p/ as outras regras (janela escondida adia; visível mostra o aviso
/// com "Depois" adiando pela sessão) — documentado no README.
static EM_VOZ: Mutex<Option<bool>> = Mutex::new(None);

/// Versão cuja oferta foi adiada automaticamente (em voz ou janela
/// escondida na bandeja). Ao sair da voz ou abrir a janela, a
/// verificação roda de novo e o aviso aparece. Fica guardada até o
/// aviso ser mostrado/respondido ou não haver mais atualização.
static ATUALIZACAO_PENDENTE: Mutex<String> = Mutex::new(String::new());

/// Atualização já BAIXADA (assinatura conferida no download) cuja
/// INSTALAÇÃO foi adiada porque o usuário está em voz (item 2).
/// No Windows, install() encerra o app ao lançar o instalador —
/// adiar só o reinício depois de instalar cortava a call do mesmo
/// jeito. Por isso download e install são separados aqui: baixa
/// durante a call, instala só ao sair da voz. Se fechar o app
/// antes, os bytes se perdem e a próxima abertura verifica/baixa
/// de novo (nada fica meio-instalado).
static INSTALACAO_PENDENTE: Mutex<
    Option<(tauri_plugin_updater::Update, Vec<u8>)>,
> = Mutex::new(None);

/// Instala a atualização pendente (baixada em voz), se houver.
/// Windows: install() encerra o app e o instalador reabre na
/// versão nova. Fora do Windows: instala e reinicia aqui.
fn instalar_pendente(app: &AppHandle) -> bool {
    let pendente = INSTALACAO_PENDENTE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some((update, bytes)) = pendente else {
        return false;
    };
    log_diag(
        app,
        &format!("updater: instalando a {} agora (fora de voz)", update.version),
    );
    match update.install(&bytes) {
        Ok(()) => {
            #[cfg(not(windows))]
            app.restart();
            true
        }
        Err(e) => {
            log_diag(app, &format!("falha ao instalar atualização pendente: {e}"));
            // Item 10: falha nao e silenciosa (so log nao avisa
            // ninguem); a proxima verificacao oferece de novo.
            use tauri_plugin_notification::NotificationExt;
            let _ = app.notification().builder()
                .title("FST — atualização não instalou")
                .body("A atualização baixada não conseguiu instalar. Verifique de novo em Configurações ou na bandeja.")
                .show();
            // Volta p/ pendencia de aviso: proxima verificacao
            // oferece/baixa de novo em vez de sumir em silencio.
            *ATUALIZACAO_PENDENTE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = update.version.clone();
            false
        }
    }
}

fn em_voz() -> Option<bool> {
    *EM_VOZ.lock().unwrap_or_else(|e| e.into_inner())
}

/// Item 71: página principal navegou/recarregou — o estado "em voz"
/// da página antiga não vale mais. Volta p/ None (desconhecido) até a
/// página nova avisar; sem isto, recarregar durante a call adiava a
/// atualização para sempre. Não dispara nada aqui: quem decide é o
/// próximo set_voice_state da página nova (ou a regra da janela).
fn zerar_estado_voz(motivo: &str) {
    EM_VOZ_ATOMICO.store(false, std::sync::atomic::Ordering::SeqCst);
    let anterior = {
        let mut estado = EM_VOZ.lock().unwrap_or_else(|e| e.into_inner());
        let anterior = *estado;
        *estado = None;
        anterior
    };
    if anterior.is_some() {
        eprintln!("FST desktop: estado de voz zerado ({motivo})");
    }
}

/// Alguma janela do app visível (principal ou configurações)? Janela
/// minimizada conta como não visível p/ o aviso de atualização: o
/// diálogo não deve pipocar por cima do jogo/call sem ser chamado.
/// Janela nossa em primeiro plano? (86: dialogo atras de jogo em
/// tela cheia nao e "visivel" p/ o aviso automatico.)
#[cfg(windows)]
fn janela_nossa_na_frente(app: &AppHandle) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let frente = unsafe { GetForegroundWindow() };
    if frente.is_null() { return false; }
    ["main", "config"].iter().any(|label| {
        app.get_webview_window(label)
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as *mut std::ffi::c_void == frente as *mut std::ffi::c_void)
            .unwrap_or(false)
    })
}
#[cfg(not(windows))]
fn janela_nossa_na_frente(_app: &AppHandle) -> bool { true }

fn alguma_janela_visivel(app: &AppHandle) -> bool {
    ["main", "config"].iter().any(|label| {
        app.get_webview_window(label)
            .map(|w| {
                w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false)
            })
            .unwrap_or(false)
    })
}

/// Se há atualização adiada esperando, verifica de novo (a trava de
/// verificação ignora se já houver uma aberta; a pendência só é limpa
/// quando o aviso é mostrado/respondido ou some a atualização).
/// Ultima verificacao automatica disparada (item 75: focar a janela
/// nao checa a rede toda vez; pendencia espera o intervalo minimo).
static ULTIMA_VERIFICACAO_AUTO: Mutex<Option<std::time::Instant>> = Mutex::new(None);
fn disparar_atualizacao_pendente(app: &AppHandle) {
    // Item 36: throttle de 5 min nao prende a pendencia — se cair
    // nele, agenda a tentativa p/ quando a janela abrir, em vez de
    // esperar um foco que talvez nunca venha.
    static RETRY_AGENDADO: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    {
        let mut ultima = ULTIMA_VERIFICACAO_AUTO
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let agora = std::time::Instant::now();
        if let Some(t) = *ultima {
            let decorrido = agora.duration_since(t);
            let janela = std::time::Duration::from_secs(5 * 60);
            if decorrido < janela {
                let pendente = !ATUALIZACAO_PENDENTE
                    .lock().unwrap_or_else(|e| e.into_inner()).is_empty();
                if pendente
                    && !RETRY_AGENDADO.swap(true,
                        std::sync::atomic::Ordering::SeqCst)
                {
                    let app2 = app.clone();
                    let espera = janela - decorrido
                        + std::time::Duration::from_secs(1);
                    std::thread::spawn(move || {
                        std::thread::sleep(espera);
                        RETRY_AGENDADO.store(false,
                            std::sync::atomic::Ordering::SeqCst);
                        disparar_atualizacao_pendente(&app2);
                    });
                }
                return;
            }
        }
        *ultima = Some(agora);
    }
    let pendente = ATUALIZACAO_PENDENTE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    if !pendente.is_empty() {
        log_diag(
            app,
            &format!("updater: atualização {pendente} estava adiada; verificando de novo"),
        );
        verificar_atualizacao(app.clone(), false);
    }
}

/// A página do FST avisa se o usuário está em voz, p/ a atualização
/// não interromper a call: invoke("set_voice_state", { inVoice: true })
/// ao entrar numa sala de voz e { inVoice: false } ao sair/desconectar.
/// Ao sair da voz: solta o PTT preventivamente (apertado na saída não
/// fica preso), instala se havia instalação adiada e mostra o aviso de
/// atualização adiada, se houver. Chamadas repetidas com o mesmo valor
/// são no-op (só a transição p/ fora de voz age, inclusive vindo do
/// estado zerado por navegação/recarregamento — item 71).
#[tauri::command]
fn set_voice_state(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    in_voice: bool,
) {
    // Item 6: pagina alheia nao adia atualizacao nem solta PTT
    if pagina_do_servidor_salvo(&app, &window, &request).is_err() {
        return;
    }
    // Pos-2.34.1 (33): aviso repetido com o MESMO estado em rajada
    // nao reprocessa nem loga de novo; transicao de verdade sempre
    // passa (o estado guardado so muda nela).
    {
        static ULTIMO_AVISO: Mutex<Option<(bool, std::time::Instant)>> =
            Mutex::new(None);
        let mut ultimo = ULTIMO_AVISO.lock()
            .unwrap_or_else(|e| e.into_inner());
        if let Some((estado, quando)) = *ultimo {
            if estado == in_voice
                && quando.elapsed() < std::time::Duration::from_secs(1) {
                return;
            }
        }
        *ultimo = Some((in_voice, std::time::Instant::now()));
    }
    EM_VOZ_ATOMICO.store(in_voice, std::sync::atomic::Ordering::SeqCst);
    let anterior = {
        let mut estado = EM_VOZ.lock().unwrap_or_else(|e| e.into_inner());
        let anterior = *estado;
        *estado = Some(in_voice);
        anterior
    };
    // Age na transição p/ fora de voz vindo de "em voz" OU de
    // desconhecido (página recarregou/navegou e avisou fora de voz —
    // item 71: pendência/reinício adiado não ficam presos). Repetido
    // com o mesmo "fora" é no-op.
    if in_voice || anterior == Some(false) {
        return;
    }
    log_diag(&app, "página avisou: fora de voz");
    soltar_ptt_preventivo(&app, "saiu da voz");
    // Item 2: instalacao adiada durante a call acontece agora.
    if instalar_pendente(&app) {
        return;
    }
    disparar_atualizacao_pendente(&app);
}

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
///
/// Adiamento (opção update_defer_voice, ligada por padrão): a
/// verificação AUTOMÁTICA não mostra o diálogo com o usuário em voz
/// (página avisou via set_voice_state) nem com as janelas escondidas
/// na bandeja/minimizadas — guarda a versão como pendente e o aviso
/// aparece ao sair da voz ou abrir a janela. Se a página nunca avisou
/// o estado de voz, vale a regra da janela + o "Depois" por sessão.
/// Verificação MANUAL sempre mostra na hora (foi o usuário que pediu).
/// Aceitou mas está em voz ao terminar de baixar: a INSTALAÇÃO
/// espera sair da voz (INSTALACAO_PENDENTE), nunca corta a call.
/// Teto do download do updater estourado? (pos-2.30.1 item 22)
/// Total anunciado (Content-Length) acima do teto ja condena no
/// primeiro chunk; sem total, os bytes baixados mandam.
fn updater_teto_estourado(baixado: u64, total_anunciado: u64, teto: u64) -> bool {
    baixado > teto || (total_anunciado != u64::MAX && total_anunciado > teto)
}

/// Espera assincrona sem tokio::time (nao e dependencia direta):
/// thread curta acorda o waker. NUNCA std::thread::sleep na
/// supervisao do download — bloquearia um worker do runtime e,
/// em maquina de 1 nucleo, a tarefa do download nunca rodaria.
async fn dormir_async(ms: u64) {
    let acordou = std::sync::Arc::new(
        std::sync::atomic::AtomicBool::new(false));
    let mut agendado = false;
    std::future::poll_fn(move |cx| {
        if acordou.load(std::sync::atomic::Ordering::SeqCst) {
            return std::task::Poll::Ready(());
        }
        if !agendado {
            agendado = true;
            let acordou2 = acordou.clone();
            let waker = cx.waker().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                acordou2.store(true, std::sync::atomic::Ordering::SeqCst);
                waker.wake();
            });
        }
        std::task::Poll::Pending
    }).await;
}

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
    // Ja baixada esperando sair da voz: nao verifica/baixa de
    // novo; fora de voz, instala a pendente direto.
    if INSTALACAO_PENDENTE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
    {
        if em_voz() == Some(true) {
            log_diag(&app, "updater: instalação pendente aguardando sair da voz");
            // Item 10: verificacao MANUAL em voz nao some sem
            // dialogo — quem clicou merece a resposta.
            if manual {
                use tauri_plugin_dialog::DialogExt;
                app.dialog()
                    .message("A atualização já foi baixada e instala sozinha quando você sair da voz (instalar agora fecharia o app no meio da call).")
                    .title("FST — atualização")
                    .blocking_show();
            }
            return true;
        }
        return instalar_pendente(&app);
    }
    // Timeout explicito (item 12): sem ele, check/download
    // pendurados seguravam a trava de verificacao p/ sempre e
    // nenhuma verificacao nova (nem manual) rodava. 600s (item
    // 31: 180s falhava o download do instalador em conexao
    // lenta, ~1 Mbps); estourado, libera a trava e a proxima
    // verificacao tenta de novo.
    let updater = match app.updater_builder()
        .timeout(std::time::Duration::from_secs(600))
        // 2.35.2: marca a relancada pos-atualizacao p/ nao
        // herdar --minimized da sessao antiga (ver main).
        .installer_arg("--atualizado")
        .build()
    {
        Ok(u) => u,
        Err(e) => {
            log_diag(&app, &format!("updater indisponível: {e}"));
            if manual {
                app.dialog()
                    .message("Não consegui verificar a atualização agora. Tente de novo daqui a pouco.")
                    .title("FST — atualização")
                    .blocking_show();
            }
            return true;
        }
    };
    match updater.check().await {
        Ok(Some(update)) => {
            log_diag(&app, &format!("atualização disponível: {}", update.version));
            let cfg = app
                .state::<AppState>()
                .config
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            // Já clicou "Depois" nesta versão e a checagem é a
            // automática: não reprompta. Manual sempre oferece de novo.
            if !manual
                && *ATUALIZACAO_ADIADA.lock().unwrap_or_else(|e| e.into_inner())
                    == update.version
            {
                // Sem pendencia presa re-disparando a verificacao
                // a cada foco (36).
                *ATUALIZACAO_PENDENTE
                    .lock().unwrap_or_else(|e| e.into_inner()) = String::new();
                log_diag(
                    &app,
                    "updater: versão adiada nesta sessão; sem novo aviso automático",
                );
                return true;
            }
            // Adiamento automático: em voz ou sem janela visível, o
            // diálogo espera (pendente) em vez de pipocar na call/no
            // jogo ou por cima da bandeja ao ligar o PC.
            if !manual && cfg.update_defer_voice {
                let motivo = if em_voz() == Some(true) {
                    Some("em voz")
                } else if !alguma_janela_visivel(&app)
                    || !janela_nossa_na_frente(&app)
                {
                    Some("janela escondida/minimizada ou jogo na frente")
                } else {
                    None
                };
                if let Some(motivo) = motivo {
                    *ATUALIZACAO_PENDENTE
                        .lock()
                        .unwrap_or_else(|e| e.into_inner()) = update.version.clone();
                    log_diag(
                        &app,
                        &format!(
                            "updater: aviso da {} adiado ({motivo}); aparece ao sair da voz/abrir a janela",
                            update.version
                        ),
                    );
                    return true;
                }
            }
            // Vai mostrar o aviso: a pendência desta versão se resolve
            // aqui (aceitar ou "Depois" decidem o resto).
            *ATUALIZACAO_PENDENTE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = String::new();
            let texto = if cfg.update_defer_voice {
                format!(
                    "Nova versão do FST disponível: {}.\nAtualizar agora? O app reinicia sozinho — se você estiver em voz, baixa agora e só instala quando você sair da voz.",
                    update.version
                )
            } else {
                format!(
                    "Nova versão do FST disponível: {}.\nAtualizar agora? O app reinicia sozinho.",
                    update.version
                )
            };
            if manual {
                show_main(&app);
            }
            let mut dialogo = app
                .dialog()
                .message(texto)
                .title("FST — atualização")
                .buttons(MessageDialogButtons::OkCancelCustom(
                    "Atualizar agora".into(),
                    "Depois".into(),
                ));
            if let Some(main) = app.get_webview_window("main") {
                dialogo = dialogo.parent(&main);
            }
            let aceitou = dialogo.blocking_show();
            if aceitou {
                // Item 2: baixa (e confere a assinatura) SEM
                // instalar. Install no Windows encerra o app na
                // hora; em voz, ele espera a saida da call.
                // Progresso + teto DURANTE o download
                // (pos-2.29.0 item 27, pos-2.30.1 item 22): o
                // callback do plugin nao aborta (devolve ()) e
                // nao ha preflight de Content-Length na API —
                // antes o teto de 512 MB so era conferido com
                // tudo ja baixado p/ memoria. Agora o download
                // roda em tarefa propria e esta supervisao
                // aborta a tarefa assim que o total anunciado
                // (Content-Length, visto no 1o chunk) ou os
                // bytes baixados passam do teto: o buffer do
                // plugin e liberado no abort, sem baixar o
                // resto. Residuo: entre conferencias (100 ms)
                // pode entrar um burst acima do teto, e sem
                // Content-Length so os bytes contam — o teto
                // final abaixo continua como ultima trava.
                // Instalador de verdade tem dezenas de MB.
                const UPDATER_TETO_BYTES: u64 = 512 * 1024 * 1024;
                let progresso_app = app.clone();
                let ultimo_pct = std::sync::Arc::new(
                    std::sync::atomic::AtomicU64::new(u64::MAX));
                let baixado = std::sync::Arc::new(
                    std::sync::atomic::AtomicU64::new(0));
                let total_anunciado = std::sync::Arc::new(
                    std::sync::atomic::AtomicU64::new(u64::MAX));
                let baixado_cb = baixado.clone();
                let total_cb = total_anunciado.clone();
                let update_download = update.clone();
                let tarefa_download = tauri::async_runtime::spawn(async move {
                    update_download.download(
                        move |chunk, total| {
                            let soma = baixado_cb.fetch_add(
                                chunk as u64,
                                std::sync::atomic::Ordering::SeqCst)
                                + chunk as u64;
                            if let Some(total) = total {
                                total_cb.store(
                                    total,
                                    std::sync::atomic::Ordering::SeqCst);
                                if total > UPDATER_TETO_BYTES {
                                    log_diag_limitado(&progresso_app,
                                        "updater-teto",
                                        &format!("updater: total anunciado {total} bytes acima do teto; abortando o download"));
                                }
                                if total > 0 {
                                    let pct = soma.saturating_mul(100)
                                        / total;
                                    let anterior = ultimo_pct.swap(
                                        pct / 10,
                                        std::sync::atomic::Ordering::SeqCst);
                                    if anterior != pct / 10 {
                                        log_diag(&progresso_app,
                                            &format!("updater: baixando {pct}% ({soma}/{total} bytes)"));
                                    }
                                }
                            }
                        },
                        || {},
                    ).await
                });
                let mut estourou_teto = false;
                let resultado_download = loop {
                    if updater_teto_estourado(
                        baixado.load(std::sync::atomic::Ordering::SeqCst),
                        total_anunciado.load(std::sync::atomic::Ordering::SeqCst),
                        UPDATER_TETO_BYTES,
                    ) {
                        estourou_teto = true;
                        tarefa_download.abort();
                        let _ = tarefa_download.await;
                        break Err("teto".to_string());
                    }
                    if tarefa_download.inner().is_finished() {
                        break match tarefa_download.await {
                            Ok(resultado) => resultado.map_err(|e| e.to_string()),
                            Err(e) => Err(e.to_string()),
                        };
                    }
                    dormir_async(100).await;
                };
                match resultado_download {
                    Ok(bytes) => {
                        if bytes.len() as u64 > UPDATER_TETO_BYTES {
                            log_diag(&app, &format!(
                                "updater: {} bytes acima do teto de {UPDATER_TETO_BYTES}; nao instala",
                                bytes.len()));
                            app.dialog()
                                .message("A atualização baixada é grande demais para ser o instalador do FST e não foi instalada. Baixe o instalador na página de releases do GitHub.")
                                .title("FST — atualização")
                                .blocking_show();
                            return true;
                        }
                        log_diag(&app, &format!(
                            "updater: download concluido ({} bytes)",
                            bytes.len()));
                        // Pos-2.28.0 item 23: rele a preferencia
                        // AGORA, nao a foto de antes do dialogo/
                        // download — desligar o adiamento durante
                        // o download instala ja; ligar durante
                        // adia. A foto velha decidia o contrario
                        // do que o usuario acabou de escolher.
                        let adiar_agora =
                            config_do_app(&app).update_defer_voice;
                        if adiar_agora
                            && em_voz() == Some(true)
                        {
                            *INSTALACAO_PENDENTE
                                .lock()
                                .unwrap_or_else(|e| e.into_inner()) =
                                Some((update.clone(), bytes));
                            log_diag(
                                &app,
                                "updater: baixada; instalação adiada até sair da voz",
                            );
                            use tauri_plugin_notification::NotificationExt;
                            let _ = app.notification().builder()
                                .title("FST — atualização baixada")
                                .body(format!(
                                    "A versão {} instala sozinha quando você sair da voz.",
                                    update.version))
                                .show();
                            if manual {
                                app.dialog()
                                    .message(format!(
                                        "A versão {} foi baixada e instala sozinha quando você sair da voz.",
                                        update.version))
                                    .title("FST — atualização")
                                    .blocking_show();
                            }
                        } else {
                            match update.install(&bytes) {
                                Ok(()) => {
                                    #[cfg(not(windows))]
                                    app.restart();
                                }
                                Err(e) => {
                                    // Item 10: aceitou atualizar e
                                    // falhou — dialogo, nao so log.
                                    log_diag(
                                        &app,
                                        &format!("falha ao instalar atualização: {e}"),
                                    );
                                    app.dialog()
                                        .message("A atualização baixou, mas não conseguiu instalar. Feche e abra o app e verifique de novo; se repetir, baixe o instalador na página de releases do GitHub.")
                                        .title("FST — atualização")
                                        .blocking_show();
                                }
                            }
                        }
                    }
                    Err(e) => {
                        if estourou_teto {
                            log_diag(&app, &format!(
                                "updater: download abortado pelo teto de {UPDATER_TETO_BYTES} bytes (baixado {}, total anunciado {}); nao instala",
                                baixado.load(
                                    std::sync::atomic::Ordering::SeqCst),
                                total_anunciado.load(
                                    std::sync::atomic::Ordering::SeqCst)));
                            app.dialog()
                                .message("A atualização anunciada é grande demais para ser o instalador do FST e o download foi interrompido. Baixe o instalador na página de releases do GitHub.")
                                .title("FST — atualização")
                                .blocking_show();
                        } else {
                            log_diag(&app, &format!("falha ao baixar atualização: {e}"));
                            app.dialog()
                                .message("Não consegui baixar a atualização (sem internet ou o GitHub não respondeu). Nada foi instalado; tente de novo daqui a pouco.")
                                .title("FST — atualização")
                                .blocking_show();
                        }
                    }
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
            *ATUALIZACAO_PENDENTE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = String::new();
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
/// Ok(false) = já havia uma verificação aberta (nada foi empilhado)
/// ou chamador recusado/rate limit. O retorno e Result porque a
/// macro do Tauri exige Result de comando async com referencia na
/// entrada (request: Request<'_>): devolver bool puro virava
/// compile_error e derrubou o cargo test do CI na v2.35.0. P/ o
/// JS nada muda: a promessa resolve com o bool do Ok.
#[tauri::command]
async fn verificar_atualizacao_agora(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
) -> Result<bool, String> {
    // Item 6: tela local (configuracoes) ou pagina do servidor salvo;
    // pagina alheia nao dispara dialogo de atualizacao. Rate limit
    // alem da trava de verificacao aberta.
    if somente_tela_local(&window, &request).is_err()
        && pagina_do_servidor_salvo(&app, &window, &request).is_err()
    {
        return Ok(false);
    }
    if !comando_rate_ok("verificar_atualizacao_agora", 5000) {
        return Ok(false);
    }
    Ok(executar_verificacao_atualizacao(app, true).await)
}

static JANELA_SALVAR_AGENDADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static JANELA_ULTIMO_EVENTO: Mutex<Option<std::time::Instant>> =
    Mutex::new(None);

fn agendar_salvar_janela(app: &AppHandle) {
    *JANELA_ULTIMO_EVENTO.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(std::time::Instant::now());
    if JANELA_SALVAR_AGENDADO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_secs(1));
            let quieto = JANELA_ULTIMO_EVENTO.lock()
                .unwrap_or_else(|e| e.into_inner())
                .map(|t| t.elapsed() >= std::time::Duration::from_secs(1))
                .unwrap_or(true);
            if !quieto { continue; }
            JANELA_SALVAR_AGENDADO.store(
                false, std::sync::atomic::Ordering::SeqCst);
            let Some(main) = app.get_webview_window("main") else { return };
            // Minimizada (item 39): tamanho/posicao sao lixo
            // (0/-32000) e gravados apagavam o tamanho de
            // restauracao. Nao grava nada minimizada.
            if main.is_minimized().unwrap_or(false) { return; }
            let (Ok(tamanho), Ok(posicao)) =
                (main.inner_size(), main.outer_position()) else { return };
            let escala = main.scale_factor().unwrap_or(1.0);
            let maximizada = main.is_maximized().unwrap_or(false);
            let _escrita = travar_escrita_config();
            let mut cfg = config_do_app(&app);
            let (largura, altura) = (
                tamanho.width as f64 / escala,
                tamanho.height as f64 / escala,
            );
            // Posicao LOGICA (item 5): outer_position e fisico;
            // builder.position restaura logico. Sem dividir, escala
            // 125% empurrava a janela 25% a cada abertura.
            let (pos_x, pos_y) = (
                posicao.x as f64 / escala,
                posicao.y as f64 / escala,
            );
            // Maximizada: guarda so a marca; tamanho/posicao de
            // restauracao ficam os de antes de maximizar.
            let mudou = if maximizada {
                let m = !cfg.window_maximized;
                cfg.window_maximized = true;
                m
            } else {
                let m = cfg.window_maximized
                    || cfg.window_width != Some(largura)
                    || cfg.window_height != Some(altura)
                    || cfg.window_x != Some(pos_x)
                    || cfg.window_y != Some(pos_y)
                    || cfg.window_phys_x != Some(posicao.x)
                    || cfg.window_phys_y != Some(posicao.y)
                    || cfg.window_phys_w != Some(tamanho.width)
                    || cfg.window_phys_h != Some(tamanho.height);
                cfg.window_maximized = false;
                cfg.window_width = Some(largura);
                cfg.window_height = Some(altura);
                cfg.window_x = Some(pos_x);
                cfg.window_y = Some(pos_y);
                cfg.window_phys_x = Some(posicao.x);
                cfg.window_phys_y = Some(posicao.y);
                cfg.window_phys_w = Some(tamanho.width);
                cfg.window_phys_h = Some(tamanho.height);
                m
            };
            if mudou {
                if save_config_file(&app, &cfg).is_ok() {
                    guardar_config_app(&app, cfg);
                }
            }
            return;
        }
    });
}

/// Panic nao some no escuro (pos-2.29.0 item 27): app de
/// bandeja sem console (windows_subsystem) morria sem deixar
/// rastro nenhum. O hook grava payload+local no mesmo
/// fst-desktop.log da pasta de configuracao (caminho montado
/// na mao: panic pode vir antes do AppHandle existir) e
/// mantem o comportamento padrao depois.
fn instalar_hook_panic() {
    let padrao = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs()).unwrap_or(0);
        let local = info.location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_else(|| "local desconhecido".into());
        let payload = info.payload();
        let msg = if let Some(t) = payload.downcast_ref::<&str>() {
            t.to_string()
        } else if let Some(t) = payload.downcast_ref::<String>() {
            t.clone()
        } else {
            "panic sem mensagem".into()
        };
        let msg: String = msg.replace(['\r', '\n'], " ")
            .chars().take(1000).collect();
        eprintln!("FST desktop: PANIC em {local}: {msg}");
        if let Some(dir) = pasta_config_sem_app() {
            let _ = std::fs::create_dir_all(&dir);
            use std::io::Write;
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true).append(true)
                .open(dir.join("fst-desktop.log"))
            {
                let _ = writeln!(f, "[{secs}] PANIC em {local}: {msg}");
            }
        }
        padrao(info);
    }));
}
fn pasta_config_sem_app() -> Option<PathBuf> {
    // Mesmo identifier do tauri.conf (com.fst.discordcaseiro).
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .map(|d| PathBuf::from(d).join("com.fst.discordcaseiro"))
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME").map(|d| PathBuf::from(d)
            .join("Library/Application Support/com.fst.discordcaseiro"))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME")
                .map(|d| PathBuf::from(d).join(".config")))
            .map(|d| d.join("com.fst.discordcaseiro"))
    }
}

/// Bandeja do sistema (2.35.2: extraida do setup p/ nascer
/// cedo e erro aqui nao matar o app — quem chama loga e
/// mantem a janela visivel).
fn criar_bandeja(app: &AppHandle) -> Result<(), String> {
    let erro = |e: tauri::Error| e.to_string();
    let abrir = MenuItem::with_id(app, "abrir", "Abrir FST", true, None::<&str>).map_err(erro)?;
    let config_item =
        MenuItem::with_id(app, "config", "Configurações…", true, None::<&str>).map_err(erro)?;
    let mutar = MenuItem::with_id(app, "mutar", "Mutar / desmutar", true, None::<&str>).map_err(erro)?;
    let ensurdecer = MenuItem::with_id(
        app,
        "ensurdecer",
        "Ensurdecer / desensurdecer",
        true,
        None::<&str>,
    ).map_err(erro)?;
    let atualizar =
        MenuItem::with_id(app, "atualizar", "Verificar atualização", true, None::<&str>).map_err(erro)?;
    let sair = MenuItem::with_id(app, "sair", "Sair", true, None::<&str>).map_err(erro)?;
    let menu = Menu::with_items(
        app,
        &[
            &abrir,
            &config_item,
            &PredefinedMenuItem::separator(app).map_err(erro)?,
            &mutar,
            &ensurdecer,
            &atualizar,
            &PredefinedMenuItem::separator(app).map_err(erro)?,
            &sair,
        ],
    ).map_err(erro)?;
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
    tray.build(app).map_err(erro)?;
    Ok(())
}

fn main() {
    instalar_hook_panic();
    // Veio do autostart (--minimized na entrada de início com o
    // Windows): marca já, antes de qualquer conexão automática poder
    // pipocar a janela. O setup confirma com a configuração
    // (autostart_minimized) se a janela nasce escondida ou não.
    // 2.35.2: o updater repassa os args atuais ao relancar
    // (/ARGS) — sessao vinda do autostart (--minimized)
    // reabria escondida apos atualizar e parecia que nao
    // abriu. O instalador ganha --atualizado (installer_arg
    // no updater_builder) e ele vence o --minimized herdado.
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--minimized")
        && !args.iter().any(|a| a == "--atualizado")
    {
        ABERTURA_MINIMIZADA.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    tauri::Builder::default()
        // Item 71: qualquer navegação/recarregamento da janela
        // principal zera o "em voz" da página antiga (a nova avisa o
        // estado real ao carregar/no welcome). Janela de
        // configurações não mexe no estado de voz.
        .on_page_load(|webview, payload| {
            if webview.label() == "main"
                && payload.event() == PageLoadEvent::Started
            {
                zerar_estado_voz("página principal navegou/recarregou");
            }
        })
        // Instância única PRIMEIRO (exigência do plugin no Tauri v2):
        // abrir o app de novo não abre outra janela — traz a existente
        // para a frente, inclusive se estiver escondida na bandeja
        // (show_main mostra, desminimiza, foca e limpa o aviso).
        // Exceção: segunda abertura vinda do autostart (--minimized)
        // não traz nada p/ frente — ligar o PC não pipoca janela.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--minimized")
                && !args.iter().any(|a| a == "--atualizado")
            {
                log_diag(app, "abertura do autostart com o app já aberto; segue na bandeja");
                return;
            }
            log_diag(app, "segunda abertura detectada; trazendo a janela p/ frente");
            show_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        // A entrada de autostart sempre leva --minimized; quem decide
        // esconder a janela na abertura é a configuração
        // (autostart_minimized), então alternar a opção não exige
        // re-registrar a entrada.
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    // Item 75: sem log por evento de atalho (I/O a
                    // cada apertar/soltar); registro/falha ja logam.
                    // Item 41: so compara IDs cacheados — nada de
                    // clonar config/reparsear por evento/auto-repeat.
                    let (id_ptt, id_mutar, id_ensurdecer) = *ATALHO_IDS
                        .lock().unwrap_or_else(|e| e.into_inner());
                    if id_ptt == Some(shortcut.id()) {
                        let pressed = event.state() == ShortcutState::Pressed;
                        // Item 20: sob a mesma trava do mouse, p/
                        // o combinado nao intercalar com evento
                        // do mouse no meio da transicao.
                        let _trava = PTT_DISPATCH_TRAVA
                            .lock()
                            .unwrap_or_else(|e| e.into_inner());
                        // Auto-repeat do sistema nao redispara (86):
                        // so transicoes apertou/soltou vao p/ a pagina.
                        if PTT_TECLA_APERTADO.swap(
                            pressed, std::sync::atomic::Ordering::SeqCst)
                            == pressed
                        {
                            return;
                        }
                        sincronizar_ptt_pagina_com_trava(app);
                    } else if id_mutar == Some(shortcut.id()) {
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
                    } else if id_ensurdecer == Some(shortcut.id()) {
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
            // 2.35.2 (app nao abria): log de abertura separa
            // "exe nem executou" de "morreu no setup", e
            // janela+bandeja nascem ANTES de qualquer passo
            // que pode falhar/panicar (atalhos, hook, autostart,
            // capability, updater). Erro neles vira log/dialogo,
            // nunca processo morto sem janela nem bandeja.
            log_diag(&handle, &format!(
                "abrindo FST desktop v{} (args: {})",
                env!("CARGO_PKG_VERSION"),
                std::env::args().skip(1).collect::<Vec<_>>().join(" ")));
            let minimizado = ABERTURA_MINIMIZADA
                .load(std::sync::atomic::Ordering::SeqCst)
                && cfg.autostart_minimized;
            if handle.get_webview_window("main").is_some() {
                log_diag(&handle, "janela principal veio do tauri.conf antigo (sem handlers de download/navegacao); publique/compile de novo p/ migrar o conf");
            } else if let Err(e) = criar_janela_principal(&handle) {
                log_diag(&handle, &format!(
                    "nao consegui criar a janela principal: {e}; tentando janela simples"));
                // Reserva simples: sem posicao/tamanho salvos nem
                // handlers, visivel de cara. Se nem ela nascer,
                // a bandeja (abaixo) mantem o app alcancavel e
                // Abrir tenta de novo (show_main recria).
                let reserva = WebviewWindowBuilder::new(
                    &handle, "main", WebviewUrl::App("index.html".into()))
                    .title("FST - Discord caseiro")
                    .initialization_script(SHIM_TAURI)
                    .inner_size(1280.0, 800.0)
                    .visible(!minimizado)
                    .build();
                if let Err(e2) = reserva {
                    log_diag(&handle, &format!(
                        "janela simples tambem falhou: {e2}"));
                    let handle_aviso = handle.clone();
                    std::thread::spawn(move || {
                        use tauri_plugin_dialog::DialogExt;
                        handle_aviso.dialog()
                            .message(format!(
                                "O FST nao conseguiu abrir a janela ({e2}). Confira o Microsoft Edge WebView2 Runtime (Configuracoes do Windows > Aplicativos > reparar) e abra de novo pelo icone da bandeja."))
                            .title("FST — janela nao abriu")
                            .blocking_show();
                    });
                }
            }
            if minimizado {
                log_diag(&handle, "abertura do autostart: janela escondida na bandeja");
            } else {
                ABERTURA_MINIMIZADA.store(false, std::sync::atomic::Ordering::SeqCst);
                if let Some(main) = handle.get_webview_window("main") {
                    let _ = main.show();
                    let _ = main.set_focus();
                }
            }
            if let Err(e) = criar_bandeja(&handle) {
                log_diag(&handle, &format!(
                    "nao consegui criar a bandeja: {e}; janela fica visivel"));
                if let Some(main) = handle.get_webview_window("main") {
                    let _ = main.show();
                    let _ = main.set_focus();
                }
            }
            #[cfg(windows)]
            {
                registrar_hwnds(&handle);
                vigiar_bandeja_explorer(handle.clone());
            }
            if let Err(e) = register_shortcuts(&handle, &cfg, None).1 {
                log_diag(&handle, &format!("registro de atalhos no início falhou: {e}"));
                eprintln!("FST desktop: {e}");
            }
            aplicar_ptt_mouse(&cfg.ptt_mouse);
            iniciar_presenca_jogo(handle.clone());
            #[cfg(windows)]
            iniciar_hook_mouse(&handle);
            if let Some(aviso) = aplicar_autostart(&handle, &cfg) {
                let handle_aviso = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(
                        std::time::Duration::from_millis(1500));
                    use tauri_plugin_dialog::DialogExt;
                    handle_aviso.dialog()
                        .message(format!(
                            "Aviso: {aviso}. Confira em Configurações \
                             (iniciar com o Windows) ou abra o app \
                             manualmente no próximo boot."))
                        .title("FST — iniciar com o Windows")
                        .blocking_show();
                });
            }
            // Já tem servidor salvo: conecta direto na abertura — exceto
            // link de túnel (trycloudflare/ngrok), que muda a cada
            // ligação: nesse caso a página local detecta o link atual
            // publicado e conecta sozinha (ver desktop/src/main.js).
            // Item 11/40: tunel salvo (host exato) nao navega direto p/
            // pagina de erro sem busca (antes so trycloudflare).
            // Capability da origem salva (dominio proprio/LAN/porta
            // customizada) antes de navegar (item 6).
            if let Ok(url) = cfg.server_url.trim().parse::<tauri::Url>() {
                registrar_capability_servidor(&handle, &url);
            }
            if !cfg.server_url.trim().is_empty()
                && !url_eh_tunel(&cfg.server_url)
            {
                if let Ok(url) = cfg.server_url.trim().parse::<tauri::Url>() {
                    // HTTPS salvo NAO navega daqui (item 23): a prova
                    // do Rust em https e so TCP aberto (sem TLS no
                    // std) — qualquer servico na 443 passava e a
                    // janela caia nele com a capability da origem
                    // salva registrada. Quem prova https de verdade
                    // e a tela local (servidorResponde: /api/health
                    // exato ou os 3 icones com dimensao exata) e so
                    // entao chama connect; a reprova dela ja roda na
                    // abertura p/ servidor fixo. HTTP (LAN/localhost)
                    // continua daqui: a prova le o corpo exato do
                    // /api/health, que e prova de verdade.
                    if url.scheme() == "https" {
                        log_diag(&handle,
                            "servidor salvo https: tela local prova health/icones antes de navegar");
                    } else {
                        // Servidor salvo morto (27): prova antes de
                        // navegar. Morto = fica na tela local, que
                        // avisa e procura de novo; antes caia na pagina
                        // de erro do navegador e nunca mais procurava.
                        // Prova em thread (item 39): o setup nao bloqueia
                        // ate 3s esperando DNS/servidor morto — a janela
                        // abre na tela local e navega quando provar.
                        let handle_probe = handle.clone();
                        std::thread::spawn(move || {
                            let responde =
                                servidor_responde_com_guarda(&url, 3);
                            if responde {
                                if let Some(main) =
                                    handle_probe.get_webview_window("main")
                                {
                                    // Corrida (item 39): se o usuario ja
                                    // conectou na mao nesses ~3s (pagina
                                    // fora da tela local ou servidor
                                    // salvo trocado), a prova velha nao
                                    // navega por cima da escolha dele.
                                    // Pos-2.28.0 item 19: no Windows a
                                    // tela local e http://tauri.localhost
                                    // (nao tauri://) — conferir so o
                                    // esquema fazia esta prova NUNCA
                                    // navegar e quem salvava era a
                                    // reprova do JS. url_local_do_app
                                    // conhece as duas formas estritas.
                                    let ainda_local = main.url()
                                        .map(|u| {
                                            url_local_do_app(&u)
                                                || u.as_str() == "about:blank"
                                        })
                                        .unwrap_or(false);
                                    let salvo_igual =
                                        server_url_do_app(&handle_probe)
                                            .trim()
                                            .parse::<tauri::Url>()
                                            .map(|u| u.as_str() == url.as_str())
                                            .unwrap_or(false);
                                    if ainda_local && salvo_igual {
                                        let _ = main.navigate(url);
                                    }
                                }
                            } else {
                                log_diag(&handle_probe,
                                    "servidor salvo nao respondeu na abertura; tela local procura");
                            }
                        });
                    }
                }
            }

            verificar_atualizacao(handle.clone(), false);
            {
                let handle_periodico = handle.clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(30 * 60));
                    verificar_atualizacao(handle_periodico.clone(), false);
                });
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Item 18: HWND de janela destruida sai do registro
            // na hora (config fecha e reabre com outro HWND; o
            // numero velho pode ser reutilizado por outro app).
            #[cfg(windows)]
            if let WindowEvent::Destroyed = event {
                limpar_hwnd_janela(window.label());
            }
            // Persistencia da janela principal (46): resize/move em
            // rajada so agenda; uma thread grava 1s depois do
            // ultimo evento, e so se mudou de verdade.
            if window.label() == "main"
                && matches!(event, WindowEvent::Resized(_)
                    | WindowEvent::Moved(_)
                    // DPI misto (item 27): arrastar p/ monitor de
                    // outra escala muda a escala sem resize/move
                    // as vezes; o fisico salvo tem que acompanhar.
                    | WindowEvent::ScaleFactorChanged { .. })
            {
                agendar_salvar_janela(window.app_handle());
            }
            // Fechar a janela principal esconde na bandeja (se configurado);
            // sair de verdade é pelo menu da bandeja.
            if window.label() == "main" {
                // Voltou para a janela: some o aviso de menção (tooltip
                // da bandeja e piscar da barra de tarefas).
                if let WindowEvent::Focused(true) = event {
                    limpar_aviso_bandeja(window.app_handle());
                    // Voltou p/ a janela (inclusive restaurar da barra
                    // de tarefas, sem passar pelo show_main): aviso de
                    // atualização adiado pode aparecer agora — se
                    // ainda estiver em voz, adia de novo sozinho (71).
                    disparar_atualizacao_pendente(window.app_handle());
                }
                if let WindowEvent::CloseRequested { api, .. } = event {
                    let para_bandeja = window
                        .app_handle()
                        .state::<AppState>()
                        .config
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .minimize_to_tray;
                    if para_bandeja {
                        api.prevent_close();
                        let _ = window.hide();
                    } else {
                        // Item 12: fechar a principal SEM bandeja
                        // encerra o app de verdade, mesmo com a
                        // janela de configuracoes aberta (antes ela
                        // segurava o processo vivo com Abrir/Mutar
                        // mortos). PTT solto antes de sair.
                        api.prevent_close();
                        soltar_ptt_preventivo(
                            window.app_handle(),
                            "janela principal fechando",
                        );
                        if let Some(config) =
                            window.app_handle().get_webview_window("config")
                        {
                            let _ = config.close();
                        }
                        window.app_handle().exit(0);
                    }
                }
                if let WindowEvent::Destroyed = event {
                    soltar_ptt_preventivo(
                        window.app_handle(),
                        "janela principal destruída",
                    );
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            save_config,
            connect,
            set_global_shortcuts,
            set_game_presence,
            set_voice_state,
            verificar_atualizacao_agora,
            avisar_bandeja
        ])
        .build(tauri::generate_context!())
        .unwrap_or_else(|e| {
            // 2.35.2: montar o app falhando nao some em
            // silencio (sem console, expect era morte muda):
            // log em arquivo + caixa visivel com o erro.
            eprintln!("FST desktop: erro ao montar o aplicativo: {e}");
            if let Some(dir) = pasta_config_sem_app() {
                let _ = std::fs::create_dir_all(&dir);
                use std::io::Write;
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true).append(true)
                    .open(dir.join("fst-desktop.log"))
                {
                    let _ = writeln!(f,
                        "ERRO ao montar o aplicativo FST: {e}");
                }
            }
            #[cfg(windows)]
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    MessageBoxW, MB_ICONERROR, MB_OK,
                };
                let titulo: Vec<u16> = "FST — nao abriu\0"
                    .encode_utf16().collect();
                let texto: Vec<u16> = format!(
                    "O FST nao conseguiu abrir: {e}\n\nConfira o Microsoft Edge WebView2 Runtime (reparar em Configuracoes > Aplicativos) e tente de novo. O log esta em %APPDATA%\\com.fst.discordcaseiro\\fst-desktop.log\0")
                    .encode_utf16().collect();
                MessageBoxW(
                    std::ptr::null_mut(), texto.as_ptr(),
                    titulo.as_ptr(), MB_OK | MB_ICONERROR);
            }
            std::process::exit(1);
        })
        .run(|app, event| {
            // Encerrando (Sair da bandeja, fechar sem bandeja, reinício
            // p/ atualizar): solta o PTT antes de sair, p/ nunca deixar
            // o estado apertado preso na página.
            if let RunEvent::ExitRequested { .. } = event {
                soltar_ptt_preventivo(app, "app encerrando");
            }
        });
}

#[cfg(test)]
mod testes {
    use super::*;

    fn config_base() -> Config {
        Config {
            server_url: "http://localhost:3000".into(),
            ptt_shortcut: String::new(),
            ptt_mouse: "Mouse4".into(),
            mute_shortcut: "F10".into(),
            deafen_shortcut: "F11".into(),
            autostart: true,
            autostart_minimized: true,
            minimize_to_tray: true,
            update_defer_voice: true,
            game_presence: true,
            game_extra: vec![GameDef {
                name: "Jogo X".into(),
                process: "jogox.exe".into(),
            }],
            window_width: None,
            window_height: None,
            window_x: None,
            window_y: None,
            window_maximized: false,
            window_phys_x: None,
            window_phys_y: None,
            window_phys_w: None,
            window_phys_h: None,
        }
    }

    #[test]
    fn salvar_na_janelinha_nao_reverte_sincronizado_da_pagina() {
        // Janelinha só mexeu no endereço e no autostart: atalhos e
        // presença de jogo sincronizados pela página ficam intactos.
        let janela = ConfigJanela {
            server_url: Some("https://exemplo.trycloudflare.com".into()),
            autostart: Some(false),
            ..Default::default()
        };
        let cfg = mesclar_config_janela(&config_base(), &janela);
        assert_eq!(cfg.server_url, "https://exemplo.trycloudflare.com");
        assert!(!cfg.autostart);
        assert_eq!(cfg.ptt_mouse, "Mouse4");
        assert_eq!(cfg.mute_shortcut, "F10");
        assert!(cfg.game_presence);
        assert_eq!(cfg.game_extra.len(), 1);
    }

    #[test]
    fn campo_medido_na_janelinha_sobrescreve() {
        let janela = ConfigJanela {
            ptt_mouse: Some(String::new()),
            ptt_shortcut: Some("F9".into()),
            update_defer_voice: Some(false),
            ..Default::default()
        };
        let cfg = mesclar_config_janela(&config_base(), &janela);
        assert_eq!(cfg.ptt_mouse, "");
        assert_eq!(cfg.ptt_shortcut, "F9");
        assert!(!cfg.update_defer_voice);
        assert_eq!(cfg.deafen_shortcut, "F11");
    }

    #[test]
    fn escrita_atomica_substitui_e_nao_deixa_temporario() {
        let dir = std::env::temp_dir().join(format!(
            "fst-desktop-teste-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let path = dir.join("config.json");
        escrever_atomico(&path, "{\"a\":1}").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"a\":1}");
        escrever_atomico(&path, "{\"a\":2}").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{\"a\":2}");
        let restantes: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(restantes, vec!["config.json".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn botao_mouse_numero_mapeia_e_ignora_desconhecido() {
        assert_eq!(botao_mouse_numero("Mouse3"), 1);
        assert_eq!(botao_mouse_numero("Mouse2"), 2);
        assert_eq!(botao_mouse_numero("Mouse4"), 3);
        assert_eq!(botao_mouse_numero("Mouse5"), 4);
        assert_eq!(botao_mouse_numero(""), 0);
        assert_eq!(botao_mouse_numero("Mouse9"), 0);
    }

    #[test]
    fn acelerador_de_codigo_converte_e_recusa_modificador() {
        assert_eq!(acelerador_de_codigo("KeyV").as_deref(), Some("V"));
        assert_eq!(acelerador_de_codigo("F9").as_deref(), Some("F9"));
        assert_eq!(acelerador_de_codigo("Numpad1").as_deref(), Some("Num1"));
        assert_eq!(acelerador_de_codigo("ControlLeft"), None);
        assert_eq!(acelerador_de_codigo(""), None);
        // item 73: mouse em mutar/ensurdecer e tecla exótica também
        // não viram global (set_global_shortcuts avisa, não silencia)
        assert_eq!(acelerador_de_codigo("Mouse4"), None);
        assert_eq!(acelerador_de_codigo("Delete").as_deref(), Some("Delete"));
        assert_eq!(acelerador_de_codigo("NumpadAdd").as_deref(),
            Some("NumpadAdd"));
        assert_eq!(acelerador_de_codigo("ShiftLeft"), None);
    }

    #[test]
    fn padroes_novos_ligados_e_config_antiga_sem_campos() {
        // config.json de versão antiga (sem os campos novos) carrega
        // com autostart minimizado e adiamento de atualização ligados.
        let cfg: Config = serde_json::from_str(
            "{\"server_url\":\"http://localhost:3000\",\"autostart\":true}",
        )
        .unwrap();
        assert!(cfg.autostart);
        assert!(cfg.autostart_minimized);
        assert!(cfg.update_defer_voice);
        assert!(!cfg.game_presence);
    }

    #[test]
    fn atalho_ocupado_mantem_antigo_2180() {
        // antigo registrado e livre: mantem
        assert_eq!(
            fallback_atalho("F9", Some(9), &[9, 10], &[10]).as_deref(),
            Some("F9"));
        // antigo nao estava registrado: nada a manter
        assert_eq!(fallback_atalho("F9", Some(9), &[10], &[10]), None);
        // outra funcao ja pegou a tecla antiga: nao duplica
        assert_eq!(fallback_atalho("F9", Some(9), &[9], &[9]), None);
        // sem antigo / texto vazio / id invalido
        assert_eq!(fallback_atalho("", None, &[9], &[]), None);
        assert_eq!(fallback_atalho("  ", Some(9), &[9], &[]), None);
        assert_eq!(fallback_atalho("lixo", None, &[9], &[]), None);
        // config efetiva difere so nos atalhos
        let a = Config { ptt_shortcut: "F9".into(), ..Default::default() };
        let b = Config { ptt_shortcut: "F10".into(), ..Default::default() };
        assert!(atalhos_diferem(&a, &b));
        assert!(!atalhos_diferem(&a, &a.clone()));
    }

    #[test]
    fn janela_posicao_cabe_na_area_visivel_19() {
        // area visivel 1920x1040 (monitor 1920x1080 sem barra)
        let areas = [(0.0, 0.0, 1920.0, 1040.0)];
        // dentro: nao mexe
        assert_eq!(
            posicao_janela_visivel(100.0, 50.0, 1280.0, 800.0, &areas),
            Some((100.0, 50.0)));
        // canto dentro mas janela vazando direita/baixo: clamp
        assert_eq!(
            posicao_janela_visivel(1700.0, 900.0, 1280.0, 800.0, &areas),
            Some((640.0, 240.0)));
        // vazando esquerda/cima: clamp p/ a borda da area
        assert_eq!(
            posicao_janela_visivel(-900.0, -600.0, 1280.0, 800.0, &areas),
            Some((0.0, 0.0)));
        // monitor que saiu: intersecao pequena = posicao padrao
        assert_eq!(
            posicao_janela_visivel(3000.0, 100.0, 1280.0, 800.0, &areas),
            None);
        assert_eq!(
            posicao_janela_visivel(1900.0, 100.0, 1280.0, 800.0, &areas),
            None);
        // janela maior que a area: ancora no canto da area
        assert_eq!(
            posicao_janela_visivel(10.0, 10.0, 2560.0, 1200.0, &areas),
            Some((0.0, 0.0)));
        // segundo monitor a esquerda (coordenada negativa)
        let duas = [(-1920.0, 0.0, 1920.0, 1040.0),
                    (0.0, 0.0, 1920.0, 1040.0)];
        assert_eq!(
            posicao_janela_visivel(-1800.0, 20.0, 1280.0, 800.0, &duas),
            Some((-1800.0, 20.0)));
        // lixo nao vira posicao
        assert_eq!(
            posicao_janela_visivel(f64::NAN, 0.0, 1280.0, 800.0, &areas),
            None);
        assert_eq!(
            posicao_janela_visivel(0.0, 0.0, 1280.0, 800.0, &[]),
            None);
    }

    #[test]
    fn probe_health_exato_18() {
        assert!(resposta_health_ok(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"status\":\"ok\"}"));
        assert!(resposta_health_ok(
            "HTTP/1.0 200 OK\r\n\r\n{ \"status\" : \"ok\" }\n"));
        // status parecido nao e 200
        assert!(!resposta_health_ok(
            "HTTP/1.1 2000 OK\r\n\r\n{\"status\":\"ok\"}"));
        assert!(!resposta_health_ok(
            "HTTP/1.1 404 Not Found\r\n\r\n{\"status\":\"ok\"}"));
        // corpo de outro servico / substring nao prova
        assert!(!resposta_health_ok(
            "HTTP/1.1 200 OK\r\n\r\n{\"status\":\"ok\",\"x\":1}"));
        assert!(!resposta_health_ok(
            "HTTP/1.1 200 OK\r\nX-Status: ok\r\n\r\n<html>status ok</html>"));
        assert!(!resposta_health_ok(""));
        assert!(!resposta_health_ok(
            "HTTP/1.1 200 OK\r\n{\"status\":\"ok\"}"));
    }

    #[test]
    fn etapa_d_origem_url_e_download() {
        // mesma origem: exata, loopback equivalente, porta/esquema nao
        let a: tauri::Url = "https://abc-def-ghi.trycloudflare.com".parse().unwrap();
        let b: tauri::Url = "https://abc-def-ghi.trycloudflare.com/chat".parse().unwrap();
        let c: tauri::Url = "https://outro.trycloudflare.com".parse().unwrap();
        assert!(mesma_origem(&a, &b));
        assert!(!mesma_origem(&a, &c));
        let l1: tauri::Url = "http://localhost:3000".parse().unwrap();
        let l2: tauri::Url = "http://127.0.0.1:3000".parse().unwrap();
        let l3: tauri::Url = "http://127.0.0.1:3001".parse().unwrap();
        assert!(mesma_origem(&l1, &l2));
        assert!(!mesma_origem(&l1, &l3));
        // pos-2.21.2 (5): IPv6 literal sem colchetes na origem,
        // ::1 == localhost, capability com colchetes simples.
        let v6: tauri::Url = "http://[::1]:3000".parse().unwrap();
        assert_eq!(origem_de(&v6),
            Some(("http".to_string(), "::1".to_string(), 3000)));
        assert!(mesma_origem(&v6, &l1));
        assert_eq!(origem_capability("http", "::1", 3000),
            "http://[::1]:3000");
        assert_eq!(origem_capability("https", "2001:db8::1", 443),
            "https://[2001:db8::1]");
        assert_eq!(origem_capability("https", "exemplo.com", 443),
            "https://exemplo.com");
        assert_eq!(origem_capability("http", "192.168.0.10", 3000),
            "http://192.168.0.10:3000");
        // pos-2.35.0 (28): ponto final e o mesmo host — a
        // capability cobre as duas grafias do nome (e do
        // localhost), IP literal nao ganha grafia com ponto.
        let com_ponto: tauri::Url =
            "https://exemplo.com./chat".parse().unwrap();
        assert!(mesma_origem(&com_ponto,
            &"https://exemplo.com".parse::<tauri::Url>().unwrap()));
        assert_eq!(hosts_capability("exemplo.com"),
            vec!["exemplo.com".to_string(),
                 "exemplo.com.".to_string()]);
        assert!(hosts_capability("localhost")
            .contains(&"localhost.".to_string()));
        assert_eq!(hosts_capability("192.168.0.10"),
            vec!["192.168.0.10".to_string()]);
        assert_eq!(hosts_capability("2001:db8::1"),
            vec!["2001:db8::1".to_string()]);
        // 2.35.2 (app nao abria): padrao remote IPv6 cru e
        // invalido no UrlPattern do Tauri e o add_capability
        // PANICA (nao devolve Err) — no setup, com servidor
        // salvo em loopback, matava o processo antes de
        // janela/bandeja. Padrao sai escapado e host estranho
        // nao vira padrao nenhum.
        assert_eq!(
            padrao_remote_capability("http", "::1", 3000).as_deref(),
            Some("http://\\[\\:\\:1\\]:3000/*"));
        assert_eq!(
            padrao_remote_capability("https", "2001:db8::1", 443).as_deref(),
            Some("https://\\[2001\\:db8\\:\\:1\\]/*"));
        assert_eq!(
            padrao_remote_capability("https", "abc.trycloudflare.com", 443).as_deref(),
            Some("https://abc.trycloudflare.com/*"));
        assert_eq!(
            padrao_remote_capability("https", "abc.trycloudflare.com.", 443).as_deref(),
            Some("https://abc.trycloudflare.com./*"));
        assert_eq!(padrao_remote_capability("http", "host com espaco", 3000), None);
        assert_eq!(padrao_remote_capability("http", "host/*", 3000), None);
        assert_eq!(padrao_remote_capability("ftp", "exemplo.com", 21), None);
        // server_url validado (75)
        assert_eq!(validar_server_url(" https://x.ngrok-free.app/ ").unwrap(),
                   "https://x.ngrok-free.app");
        assert_eq!(validar_server_url("").unwrap(), "");
        assert!(validar_server_url("javascript:alert(1)").is_err());
        assert!(validar_server_url("https://user:pass@x.example").is_err());
        assert!(validar_server_url("http://").is_err());
        assert!(validar_server_url("https://x.example/com espaco").is_err());
        // atalho validado (6): formato conhecido, lixo nao
        assert!(atalho_acelerador_valido("F9"));
        assert!(atalho_acelerador_valido("Ctrl+Shift+M"));
        assert!(atalho_acelerador_valido("V"));
        assert!(!atalho_acelerador_valido("Ctrl+"));
        assert!(!atalho_acelerador_valido("Win+V"));
        assert!(!atalho_acelerador_valido("TeclaInventada"));
        assert!(ptt_mouse_valido("Mouse4") && !ptt_mouse_valido("Mouse9"));
        // item 37/40/38: local estrito, tunel por host, executavel
        let blob: tauri::Url = "blob:https://x.trycloudflare.com/1".parse().unwrap();
        assert!(!url_local_do_app(&blob));
        // item 28: blob so da origem salva; data html nao navega
        let salvo_tunel: tauri::Url =
            "https://x.trycloudflare.com".parse().unwrap();
        assert!(url_navegacao_interna(&blob, Some(&salvo_tunel)));
        assert!(!url_navegacao_interna(&blob, None));
        let data_html: tauri::Url =
            "data:text/html,<h1>oi</h1>".parse().unwrap();
        assert!(!url_navegacao_interna(&data_html, Some(&salvo_tunel)));
        let data_img: tauri::Url =
            "data:image/png;base64,iVBORw==".parse().unwrap();
        assert!(url_navegacao_interna(&data_img, None));
        let about: tauri::Url = "about:blank".parse().unwrap();
        assert!(url_navegacao_interna(&about, None));
        let about_cfg: tauri::Url = "about:config".parse().unwrap();
        assert!(!url_navegacao_interna(&about_cfg, None));
        // item 29: tauri.localhost so na forma da tela embutida
        let local: tauri::Url = "http://tauri.localhost/index.html".parse().unwrap();
        assert!(url_local_do_app(&local));
        for falsa in [
            "http://tauri.localhost:3000/index.html",
            "https://tauri.localhost/index.html",
            "http://user@tauri.localhost/index.html",
            "tauri://outro/index.html",
        ] {
            let u: tauri::Url = falsa.parse().unwrap();
            assert!(!url_local_do_app(&u), "{falsa}");
        }
        assert!(validar_server_url("http://tauri.localhost:3000").is_err());
        // pos-2.28.0 item 33: ponto final nao escapa da recusa
        assert!(validar_server_url("http://tauri.localhost.:3000").is_err());
        assert!(validar_server_url("https://TAURI.LOCALHOST./").is_err());
        // pos-2.28.0 item 21: data: mascarado no log, sem conteudo
        let data_grande: tauri::Url = format!(
            "data:application/json;base64,{}", "QUJD".repeat(1000))
            .parse().unwrap();
        let mascarado = url_sem_token(&data_grande);
        assert!(mascarado.starts_with("data:application/json;<"));
        assert!(mascarado.len() < 80, "{mascarado}");
        // pos-2.28.0 item 33: ".exe" sozinho nao e jogo (nome vazio)
        let extras = sanitizar_jogos_extra(vec![
            GameDef { name: "".into(), process: ".exe".into() },
            GameDef { name: "".into(), process: "..exe".into() },
            GameDef { name: "Jogo".into(), process: "jogo.exe".into() },
        ]);
        assert_eq!(extras.len(), 1);
        assert_eq!(extras[0].process, "jogo.exe");
        // item 5: padrao sem servidor = busca o link, nao localhost
        assert_eq!(Config::default().server_url, "");
        assert!(url_eh_tunel("https://abc-def-ghi.trycloudflare.com"));
        assert!(!url_eh_tunel("https://meu-servidor.example.com/trycloudflare.com"));
        assert!(!url_eh_tunel("https://trycloudflare.com.evil.example"));
        assert!(!url_eh_tunel("https://192.168.0.10:3000"));
        assert!(extensao_perigosa_download("jogo.exe"));
        assert!(extensao_perigosa_download("foto.pdf.exe"));
        assert!(!extensao_perigosa_download("foto.png"));
        assert!(!extensao_perigosa_download("backup.zip"));
        // item 27: contornos de extensao
        for nome in [
            "jogo.exe.", "jogo.exe ", "jogo%2eexe", "jogo.EXE",
            "jogo.exe::$DATA", "foto.txt:evil.exe", "atalho.lnk",
            "pagina.html", "desenho.svg", "planilha.xlsm",
            "instalador.msix", "script.ps1", "pasta/jogo.scr",
        ] {
            assert!(extensao_perigosa_download(nome), "{nome}");
        }
        for nome in ["foto.png", "backup.json", "musica.mp3", "sem-extensao"] {
            assert!(!extensao_perigosa_download(nome), "{nome}");
        }
        // download nome seguro (29)
        assert_eq!(nome_download_seguro("../../etc/passwd.txt"), "passwd.txt");
        assert_eq!(nome_download_seguro("a<b>c:d?.png"), "a_b_c_d_.png");
        assert_eq!(nome_download_seguro("CON.txt"), "_CON.txt");
        assert_eq!(nome_download_seguro("CONIN$.txt"), "_CONIN$.txt");
        assert_eq!(nome_download_seguro("COM\u{00b9}.txt"),
            "_COM\u{00b9}.txt");
        for nome in ["update.msu", "patch.msp", "app.appref-ms"] {
            assert!(extensao_perigosa_download(nome), "{nome}");
        }
        assert_eq!(nome_download_seguro(""), "download");
        assert_eq!(nome_download_seguro("fst-backup-2026-12-22.json"),
                   "fst-backup-2026-12-22.json");
        // pos-2.22 (27/28): servidor salvo so origem; extensoes novas
        assert_eq!(validar_server_url(
            "https://fst.exemplo.com/login?token=abc#x").unwrap(),
            "https://fst.exemplo.com");
        assert_eq!(validar_server_url(
            "http://localhost:3000/").unwrap(), "http://localhost:3000");
        for nome in ["disco.iso", "atalho.pif", "ext.crx", "app.desktop"] {
            assert!(extensao_perigosa_download(nome), "{nome}");
        }
        let com_token: tauri::Url =
            "https://exemplo.com/uploads/a.png?token=segredo".parse().unwrap();
        assert_eq!(url_sem_token(&com_token),
                   "https://exemplo.com/uploads/a.png");
        // pos-2.23.0 (29): userinfo tambem nao vai p/ o log
        let com_senha: tauri::Url =
            "https://user:segredo@exemplo.com/x?y=1".parse().unwrap();
        assert_eq!(url_sem_token(&com_senha), "https://exemplo.com/x");
        // pos-2.23.0 (41): bidi nao disfarca extensao no download
        assert_eq!(nome_download_seguro("foto\u{202e}gnp.exe"),
                   "fotognp.exe");
        assert!(extensao_perigosa_download("foto\u{202e}gnp.exe"));
    }
    #[test]
    fn updater_teto_durante_download() {
        // Item 22: total anunciado condena ja no 1o chunk;
        // sem total (MAX), so os bytes baixados.
        assert!(updater_teto_estourado(1, 513, 512));
        assert!(updater_teto_estourado(513, u64::MAX, 512));
        assert!(!updater_teto_estourado(512, 512, 512));
        assert!(!updater_teto_estourado(0, u64::MAX, 512));
    }

    #[test]
    fn contador_downloads_reserva_atomica() {
        // item 20 (pos-2.27.0): teto conferido e vaga ocupada no
        // mesmo passo; liberar devolve uma vaga, sem ficar negativo
        let contador = std::sync::atomic::AtomicU32::new(0);
        for _ in 0..DOWNLOADS_TETO_SIMULTANEOS {
            assert!(reservar_download(&contador));
        }
        assert!(!reservar_download(&contador));
        liberar_download(&contador);
        assert!(reservar_download(&contador));
        assert!(!reservar_download(&contador));
        for _ in 0..DOWNLOADS_TETO_SIMULTANEOS + 2 {
            liberar_download(&contador);
        }
        assert_eq!(contador.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn ptt_combinado_teclado_mouse() {
        // item 20: soltar um com o outro segurado nao fecha
        assert!(!ptt_combinado(false, false));
        assert!(ptt_combinado(true, false));
        assert!(ptt_combinado(false, true));
        assert!(ptt_combinado(true, true));
    }

    #[test]
    fn vaga_download_expira_por_timeout() {
        // item 19: sem Finished, a vaga vence no timeout
        let inicio = std::time::Instant::now();
        assert!(!vaga_download_expirada(inicio, inicio));
        assert!(!vaga_download_expirada(
            inicio, inicio + DOWNLOAD_VAGA_TIMEOUT
                - std::time::Duration::from_secs(1)));
        assert!(vaga_download_expirada(
            inicio, inicio + DOWNLOAD_VAGA_TIMEOUT));
    }

    #[test]
    fn payload_ipc_teto_antes_de_truncar() {
        // item 28: campo/item/total gigantes recusados na entrada
        let jogo = |nome: usize, processo: usize| GameDef {
            name: "x".repeat(nome),
            process: "y".repeat(processo),
        };
        assert!(payload_extra_valido(&[jogo(40, 80)]));
        assert!(!payload_extra_valido(
            &[jogo(IPC_EXTRA_CAMPO_MAX_BYTES + 1, 10)]));
        assert!(!payload_extra_valido(
            &vec![jogo(10, 10); IPC_EXTRA_MAX_ITENS + 1]));
        assert!(!payload_extra_valido(&vec![
            jogo(IPC_EXTRA_CAMPO_MAX_BYTES,
                 IPC_EXTRA_CAMPO_MAX_BYTES);
            IPC_EXTRA_MAX_ITENS]));
    }

}
