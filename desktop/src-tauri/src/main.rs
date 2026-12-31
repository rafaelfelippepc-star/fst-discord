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
use tauri::webview::{DownloadEvent, NewWindowResponse, PageLoadEvent, PermissionKind, PermissionResponse};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};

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
    /// Posicao FISICA da janela MAXIMIZADA (pos-2.36.0 item
    /// 32): sem ela, maximizar no monitor B e reabrir maximizava
    /// no monitor do retangulo de restauracao (A). So o ponto
    /// importa: ele escolhe o monitor; tamanho/posicao de
    /// restauracao seguem os campos acima.
    #[serde(default)]
    window_max_x: Option<i32>,
    #[serde(default)]
    window_max_y: Option<i32>,
    /// Geometria da janela de Configuracoes (pos-2.37.1
    /// frente B item 35): antes ela sempre nascia centrada no
    /// monitor principal, perdendo onde a pessoa a deixou.
    /// Logicos, restaurados com clamp na work area atual.
    #[serde(default)]
    config_width: Option<f64>,
    #[serde(default)]
    config_height: Option<f64>,
    #[serde(default)]
    config_x: Option<f64>,
    #[serde(default)]
    config_y: Option<f64>,
    /// Modo apertar-para-falar ligado na pagina (2.40.0
    /// item 1): sem isto o app registrava a tecla salva do
    /// PTT (padrao "V") mesmo em VAD e sequestrava a letra
    /// no Windows inteiro. Default false = migracao segura:
    /// config antiga abre sem PTT global ate a pagina
    /// sincronizar o modo de verdade.
    #[serde(default)]
    ptt_ativo: bool,
    /// Atalhos ajustados na mao na janelinha (2.40.0
    /// item 7): sincronizacao comum da pagina nao reverte;
    /// so captura explicita na pagina limpa a marca.
    #[serde(default)]
    atalhos_manuais: bool,
    /// Janela de configuracoes maximizada (2.40.0 item 30).
    #[serde(default)]
    config_maximized: bool,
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
            window_max_x: None,
            window_max_y: None,
            config_width: None,
            config_height: None,
            config_x: None,
            config_y: None,
            ptt_ativo: false,
            atalhos_manuais: false,
            config_maximized: false,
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

/// Resultado da leitura da config (pos-2.35.2 item 8):
/// `autostart_confiavel` diz se o campo autostart veio de uma
/// leitura valida (ou arquivo ausente = padrao legitimo). Com
/// config ilegivel, o padrao autostart=false NAO pode desligar
/// a entrada no registro — antes um BOM/tipo errado zerava a
/// config e ainda tirava o app do boot em silencio.
struct LeituraConfig {
    cfg: Config,
    autostart_confiavel: bool,
}

/// Parse campo a campo (item 8): um campo com tipo errado cai
/// no padrao SO ele; os demais sobrevivem. Antes o
/// serde_json::from_str::<Config> era tudo-ou-nada: um campo
/// adulterado/corrompido apagava endereco, atalhos e presenca.
/// Devolve (config, campos invalidos) p/ log + copia corrompida.
fn config_de_json(valor: &serde_json::Value) -> (Config, Vec<&'static str>) {
    let padrao = Config::default();
    let Some(obj) = valor.as_object() else {
        return (padrao, vec!["(raiz nao e objeto)"]);
    };
    let mut cfg = padrao.clone();
    let mut invalidos: Vec<&'static str> = Vec::new();
    macro_rules! campo_str {
        ($nome:literal, $campo:ident) => {
            if let Some(v) = obj.get($nome) {
                match v.as_str() {
                    Some(t) => cfg.$campo = t.to_string(),
                    None => invalidos.push($nome),
                }
            }
        };
    }
    macro_rules! campo_bool {
        ($nome:literal, $campo:ident) => {
            if let Some(v) = obj.get($nome) {
                match v.as_bool() {
                    Some(b) => cfg.$campo = b,
                    None => invalidos.push($nome),
                }
            }
        };
    }
    macro_rules! campo_f64 {
        ($nome:literal, $campo:ident) => {
            if let Some(v) = obj.get($nome) {
                if v.is_null() {
                    cfg.$campo = None;
                } else if let Some(n) = v.as_f64().filter(|n| n.is_finite()) {
                    cfg.$campo = Some(n);
                } else {
                    invalidos.push($nome);
                }
            }
        };
    }
    campo_str!("server_url", server_url);
    campo_str!("ptt_shortcut", ptt_shortcut);
    campo_str!("ptt_mouse", ptt_mouse);
    campo_str!("mute_shortcut", mute_shortcut);
    campo_str!("deafen_shortcut", deafen_shortcut);
    campo_bool!("autostart", autostart);
    campo_bool!("autostart_minimized", autostart_minimized);
    campo_bool!("minimize_to_tray", minimize_to_tray);
    campo_bool!("update_defer_voice", update_defer_voice);
    campo_bool!("game_presence", game_presence);
    campo_bool!("window_maximized", window_maximized);
    campo_f64!("window_width", window_width);
    campo_f64!("window_height", window_height);
    campo_f64!("window_x", window_x);
    campo_f64!("window_y", window_y);
    campo_f64!("config_width", config_width);
    campo_f64!("config_height", config_height);
    campo_f64!("config_x", config_x);
    campo_f64!("config_y", config_y);
    if let Some(v) = obj.get("window_phys_x") {
        if v.is_null() { cfg.window_phys_x = None; }
        else if let Some(n) = v.as_i64()
            .and_then(|n| i32::try_from(n).ok()) {
            cfg.window_phys_x = Some(n);
        } else { invalidos.push("window_phys_x"); }
    }
    if let Some(v) = obj.get("window_phys_y") {
        if v.is_null() { cfg.window_phys_y = None; }
        else if let Some(n) = v.as_i64()
            .and_then(|n| i32::try_from(n).ok()) {
            cfg.window_phys_y = Some(n);
        } else { invalidos.push("window_phys_y"); }
    }
    if let Some(v) = obj.get("window_max_x") {
        if v.is_null() { cfg.window_max_x = None; }
        else if let Some(n) = v.as_i64()
            .and_then(|n| i32::try_from(n).ok()) {
            cfg.window_max_x = Some(n);
        } else { invalidos.push("window_max_x"); }
    }
    if let Some(v) = obj.get("window_max_y") {
        if v.is_null() { cfg.window_max_y = None; }
        else if let Some(n) = v.as_i64()
            .and_then(|n| i32::try_from(n).ok()) {
            cfg.window_max_y = Some(n);
        } else { invalidos.push("window_max_y"); }
    }
    if let Some(v) = obj.get("window_phys_w") {
        if v.is_null() { cfg.window_phys_w = None; }
        else if let Some(n) = v.as_u64()
            .and_then(|n| u32::try_from(n).ok()) {
            cfg.window_phys_w = Some(n);
        } else { invalidos.push("window_phys_w"); }
    }
    if let Some(v) = obj.get("window_phys_h") {
        if v.is_null() { cfg.window_phys_h = None; }
        else if let Some(n) = v.as_u64()
            .and_then(|n| u32::try_from(n).ok()) {
            cfg.window_phys_h = Some(n);
        } else { invalidos.push("window_phys_h"); }
    }
    if let Some(v) = obj.get("game_extra") {
        match v.as_array() {
            Some(itens) => {
                let mut jogos = Vec::new();
                let mut item_ruim = false;
                for item in itens {
                    if !item.is_object() {
                        item_ruim = true;
                        continue;
                    }
                    // Campo ausente = padrao "" (como o serde
                    // fazia); presente com tipo errado = ruim.
                    let nome = match item.get("name") {
                        None => Some(""),
                        Some(x) => x.as_str(),
                    };
                    let processo = match item.get("process") {
                        None => Some(""),
                        Some(x) => x.as_str(),
                    };
                    match (nome, processo) {
                        (Some(n), Some(pr)) => jogos.push(GameDef {
                            name: n.to_string(),
                            process: pr.to_string(),
                        }),
                        _ => item_ruim = true,
                    }
                }
                if item_ruim {
                    invalidos.push("game_extra(item)");
                }
                cfg.game_extra = jogos;
            }
            None => invalidos.push("game_extra"),
        }
    }
    (cfg, invalidos)
}

/// Guarda copia .corrompido (so a mais nova fica) e devolve o
/// caminho dela — ou None se NAO conseguiu guardar (item 38:
/// antes devolvia o caminho mesmo com copy/rename falhando e o
/// log afirmava "guardado em ..." sem copia nenhuma). A copia
/// nova nasce ANTES de apagar as antigas: falha nela nao apaga
/// a prova anterior. Nome com pid+contador e create_new: nome
/// previsivel com symlink plantado fazia a copia truncar o alvo
/// do link. `mover=true` tira o original do lugar (leitura
/// totalmente ilegivel); `mover=false` so copia (parse parcial
/// salvou o resto; o original fica ate o proximo salvamento).
fn guardar_copia_corrompida(path: &std::path::Path, mover: bool) -> Option<std::path::PathBuf> {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut copia = None;
    for tentativa in 0..16u32 {
        let candidato = path.with_file_name(format!(
            "config.json.corrompido-{secs}-{}-{tentativa}",
            std::process::id()
        ));
        let ok = if mover {
            // rename substitui o destino (link plantado vira o
            // arquivo, nao e seguido); se o destino ja existe
            // como arquivo de verdade, nao sobrescreve a prova.
            if candidato.exists()
                && !std::fs::symlink_metadata(&candidato)
                    .map(|m| m.file_type().is_symlink())
                    .unwrap_or(false)
            {
                false
            } else {
                std::fs::rename(path, &candidato).is_ok()
            }
        } else {
            (|| -> std::io::Result<()> {
                use std::io::Write;
                let mut origem = std::fs::File::open(path)?;
                let mut destino = std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&candidato)?;
                std::io::copy(&mut origem, &mut destino)?;
                destino.sync_all()
            })()
            .is_ok()
        };
        if ok {
            copia = Some(candidato);
            break;
        }
        // mover com rename falhando nao melhora trocando o nome
        // (permissao/disco); so nome ocupado tenta outro.
        if mover && !candidato.exists() {
            break;
        }
    }
    let copia = copia?;
    if let Some(dir) = path.parent() {
        if let Ok(entradas) = std::fs::read_dir(dir) {
            for entrada in entradas.flatten() {
                let nome = entrada.file_name();
                if nome
                    .to_string_lossy()
                    .starts_with("config.json.corrompido-")
                    && entrada.path() != copia
                {
                    let _ = std::fs::remove_file(entrada.path());
                }
            }
        }
    }
    Some(copia)
}

/// Texto honesto p/ o log da copia corrompida (item 38).
fn texto_copia_corrompida(copia: &Option<PathBuf>) -> String {
    match copia {
        Some(c) => format!("guardado em {}", c.display()),
        None => "nao consegui guardar copia".to_string(),
    }
}

fn load_config(app: &AppHandle) -> LeituraConfig {
    let padrao_ilegivel = LeituraConfig {
        cfg: Config::default(),
        autostart_confiavel: false,
    };
    let Ok(path) = config_path(app) else {
        return padrao_ilegivel;
    };
    // Symlink plantado no lugar do config nao e seguido:
    // symlink_metadata ve o link, nao o destino. O salvamento
    // atomico (rename) substitui o link pelo arquivo de verdade.
    let eh_link = std::fs::symlink_metadata(&path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    if eh_link {
        log_diag(app, "config.json e um link simbolico; ignorado (autostart do registro nao e mexido)");
        return padrao_ilegivel;
    }
    // Teto de tamanho (item 39): config de verdade tem poucos
    // KB; arquivo gigante/adulterado nao e lido p/ memoria.
    let grande_demais = std::fs::metadata(&path)
        .map(|m| m.len() > 256 * 1024)
        .unwrap_or(false);
    if grande_demais {
        let copia = guardar_copia_corrompida(&path, true);
        log_diag(app, &format!(
            "config.json grande demais (>256 KB); {} e usando o padrao (autostart do registro nao e mexido)",
            texto_copia_corrompida(&copia)));
        return padrao_ilegivel;
    }
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Primeira abertura: padrao legitimo, autostart
            // pode sincronizar (limpar entrada orfa).
            return LeituraConfig {
                cfg: Config::default(),
                autostart_confiavel: true,
            };
        }
        Err(e) => {
            log_diag(app, &format!(
                "config.json nao lido ({e}); usando o padrao (autostart do registro nao e mexido)"));
            return padrao_ilegivel;
        }
    };
    // BOM tolerado (item 8): editor do Windows gravando UTF-8
    // com BOM nao zera mais a config inteira.
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(&bytes);
    let texto = match std::str::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            // UTF-8 invalido: antes caia no padrao sem log nem
            // copia e o proximo salvamento sobrescrevia o que
            // ainda dava p/ recuperar na mao.
            let copia = guardar_copia_corrompida(&path, true);
            log_diag(app, &format!(
                "config.json nao e UTF-8 valido ({e}); {} e usando o padrao (autostart do registro nao e mexido)",
                texto_copia_corrompida(&copia)));
            return padrao_ilegivel;
        }
    };
    let valor: serde_json::Value = match serde_json::from_str(texto) {
        Ok(v) => v,
        Err(e) => {
            // JSON quebrado (ex.: queda de energia numa versao
            // antiga sem escrita atomica): copia antes do padrao.
            let copia = guardar_copia_corrompida(&path, true);
            log_diag(app, &format!(
                "config.json ilegivel ({e}); {} e usando o padrao (autostart do registro nao e mexido)",
                texto_copia_corrompida(&copia)));
            return padrao_ilegivel;
        }
    };
    if !valor.is_object() {
        let copia = guardar_copia_corrompida(&path, true);
        log_diag(app, &format!(
            "config.json nao e um objeto JSON; {} e usando o padrao (autostart do registro nao e mexido)",
            texto_copia_corrompida(&copia)));
        return padrao_ilegivel;
    }
    let (mut cfg, invalidos) = config_de_json(&valor);
    let autostart_confiavel = !invalidos.contains(&"autostart");
    if !invalidos.is_empty() {
        let copia = guardar_copia_corrompida(&path, false);
        log_diag(app, &format!(
            "config.json com campo(s) de tipo errado ({}): so eles voltaram ao padrao, o resto foi mantido; {}",
            invalidos.join(", "), texto_copia_corrompida(&copia)));
    }
    // Item 75: config gravada/adulterada nao entra crua —
    // endereco invalido volta ao padrao, atalho/botao
    // desconhecido e limpo (com log).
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
    LeituraConfig { cfg, autostart_confiavel }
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

/// Sanitiza uma linha de log (item 31): titulo/URL/args vindos
/// de fora nao forjam linha nova, nao injetam escape ANSI no
/// terminal de quem le o log e nao invertem a leitura com
/// bidi/zero-width. Teto por linha (pos-2.28.0 item 21):
/// nenhuma mensagem grava MBs numa linha so. Pura p/ teste.
fn sanitizar_log(msg: &str) -> String {
    let limpo: String = msg
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(c, '\u{202a}'..='\u{202e}'
                | '\u{2066}'..='\u{2069}'
                | '\u{200b}'..='\u{200f}' | '\u{feff}'
                | '\u{00ad}' | '\u{061c}' | '\u{180e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{e0100}'..='\u{e01ef}')
            {
                ' '
            } else {
                c
            }
        })
        .collect();
    if limpo.chars().count() > 2000 {
        let curto: String = limpo.chars().take(2000).collect();
        format!("{curto}... [truncado]")
    } else {
        limpo
    }
}

/// Coalescencia/rate do log (pos-2.37.1 frente C item 37):
/// pagina em churn alternando voz/suspensao gerava linha a
/// cada transicao e girava o log em minutos, apagando o
/// historico util. Agora: mesma mensagem repetida em 60s e
/// suprimida (com contagem no resumo da proxima que passar)
/// e ha um balde global de linhas (rajada de abertura cabe;
/// sustentado fica em ~30/min). Linha suprimida nao e erro
/// escondido: o resumo diz quantas repetidas cairam.
struct EstadoLogCoalescido {
    recentes: Vec<(String, std::time::Instant, u32)>,
    fichas: f64,
    ultimo_refill: Option<std::time::Instant>,
    suprimidas_rate: u32,
}
static LOG_COALESCIDO: Mutex<EstadoLogCoalescido> =
    Mutex::new(EstadoLogCoalescido {
        recentes: Vec::new(),
        fichas: 120.0,
        ultimo_refill: None,
        suprimidas_rate: 0,
    });
const LOG_REPETIDA_JANELA_SECS: u64 = 60;
const LOG_LINHAS_CAPACIDADE: f64 = 120.0;
const LOG_LINHAS_REFILL_POR_SEG: f64 = 0.5;
/// Decide a linha (pura o bastante p/ teste via instantes):
/// Some(texto final) grava, None suprime. `agora` injetado.
fn decidir_linha_log(
    estado: &mut EstadoLogCoalescido,
    msg: &str,
    agora: std::time::Instant,
) -> Option<String> {
    // Poda das vencidas (item 46 irmao): lista nao cresce.
    estado.recentes.retain(|(_, ultimo, _)| {
        agora.duration_since(*ultimo)
            < std::time::Duration::from_secs(LOG_REPETIDA_JANELA_SECS)
    });
    if let Some((_, _, suprimidas)) =
        estado.recentes.iter_mut().find(|(m, _, _)| m == msg)
    {
        *suprimidas += 1;
        return None;
    }
    // Balde global de linhas distintas.
    let decorrido = estado.ultimo_refill
        .map(|u| agora.duration_since(u).as_millis() as u64)
        .unwrap_or(0);
    estado.fichas = (estado.fichas
        + decorrido as f64 / 1000.0 * LOG_LINHAS_REFILL_POR_SEG)
        .min(LOG_LINHAS_CAPACIDADE);
    estado.ultimo_refill = Some(agora);
    if estado.fichas < 1.0 {
        estado.suprimidas_rate += 1;
        return None;
    }
    estado.fichas -= 1.0;
    // Resumo das repetidas suprimidas de OUTRAS mensagens
    // vencidas nao existe (foram podadas); as desta mensagem
    // entram quando ela voltar depois da janela — guardadas
    // abaixo com a contagem herdada.
    let mut texto = msg.to_string();
    if estado.suprimidas_rate > 0 {
        texto = format!(
            "{texto} (+{} linha(s) de log suprimida(s) pelo limite)",
            estado.suprimidas_rate);
        estado.suprimidas_rate = 0;
    }
    if estado.recentes.len() >= 64 {
        estado.recentes.remove(0);
    }
    estado.recentes.push((msg.to_string(), agora, 0));
    Some(texto)
}
/// Aplica a coalescencia a uma mensagem ja sanitizada.
/// Repetida que volta depois da janela carrega o resumo:
/// a contagem fica na entrada vencida ate ela ser podada na
/// chamada seguinte — por isso a poda acima preserva a
/// contagem da propria mensagem antes de decidir.
fn coalescer_log(msg: &str) -> Option<String> {
    let agora = std::time::Instant::now();
    let mut estado = LOG_COALESCIDO
        .lock().unwrap_or_else(|e| e.into_inner());
    let herdadas = estado.recentes.iter()
        .find(|(m, ultimo, _)| m == msg
            && agora.duration_since(*ultimo)
                >= std::time::Duration::from_secs(
                    LOG_REPETIDA_JANELA_SECS))
        .map(|(_, _, n)| *n)
        .unwrap_or(0);
    let texto = decidir_linha_log(&mut estado, msg, agora)?;
    if herdadas > 0 {
        Some(format!(
            "{texto} (+{herdadas} repetida(s) suprimida(s))"))
    } else {
        Some(texto)
    }
}

/// Mascara credencial de tunel e caminho pessoal numa linha
/// de log (frente C item 38), defesa central: subdominio de
/// tunel e a credencial de acesso ao servidor (quem tem o
/// link entra na tela de login) e caminho completo de
/// download carrega o nome de usuario do Windows. Vale p/
/// qualquer linha, mesmo as que montam URL/caminho na mao.
/// Pura p/ teste.
fn mascarar_log(msg: &str) -> String {
    let mut saida = msg.to_string();
    for sufixo in [".trycloudflare.com", ".ngrok-free.app",
        ".ngrok.app", ".ngrok.io", ".pinggy.link", ".lhr.life", ".ts.net"]
    {
        loop {
            // Busca ASCII case-insensitive por bytes (2.40.0
            // item 10): to_lowercase() muda o tamanho de
            // Unicode (ex.: 'İ') e o indice na copia nao
            // valia na original — vazava o subdominio.
            let pos = {
                let bytes = saida.as_bytes();
                let alvo = sufixo.as_bytes();
                bytes.windows(alvo.len()).position(|janela| {
                    janela.eq_ignore_ascii_case(alvo)
                })
            };
            let Some(pos) = pos else { break };
            // Inicio do rotulo do subdominio: anda p/ tras
            // enquanto for caractere de host.
            let bytes = saida.as_bytes();
            let mut inicio = pos;
            while inicio > 0 {
                let c = bytes[inicio - 1] as char;
                // Rotulos compostos tambem somem (a.b.tunel).
                if c.is_ascii_alphanumeric() || c == '-' || c == '.' {
                    inicio -= 1;
                } else {
                    break;
                }
            }
            while inicio < pos && bytes[inicio] == b'.' {
                inicio += 1;
            }
            if inicio == pos {
                break; // sem rotulo: nada a mascarar
            }
            saida.replace_range(inicio..pos, "***");
        }
    }
    // C:\Users\<nome>\... e /home/<nome>/... viram ***.
    for marcador in ["\\Users\\", "/home/"] {
        loop {
            let Some(pos) = saida.find(marcador) else { break };
            let resto = &saida[pos + marcador.len()..];
            // Separador repetido (caminho escapado em log,
            // C:\\Users\\nome): pula as barras extras antes
            // do nome — sem isso o nome comecava vazio e a
            // mascara desistia (tag v2.38.0 #131).
            let pulo = resto.len()
                - resto.trim_start_matches(['\\', '/']).len();
            let resto = &resto[pulo..];
            // Nome pode ter espaco: so barra/aspas fecham;
            // sem barra depois, espaco fecha (fim do caminho).
            let fim = resto.find(['\\', '/', '"', '\''])
                .unwrap_or_else(|| resto.find(' ')
                    .unwrap_or(resto.len()));
            if fim == 0 {
                break;
            }
            let nome = &resto[..fim];
            if nome == "***" {
                break;
            }
            let (ini, fim_abs) = (pos + marcador.len() + pulo,
                pos + marcador.len() + pulo + fim);
            saida.replace_range(ini..fim_abs, "***");
        }
    }
    saida
}

/// Gira o log: atual vira .1 (substituindo o anterior).
/// Devolve se girou de verdade (item 31/38: rename falhando —
/// processo irmao segurando o arquivo — nao pode virar
/// tentativa a cada linha nem afirmacao falsa).
fn girar_log(dir: &std::path::Path) -> bool {
    let caminho = dir.join("fst-desktop.log");
    let antigo = dir.join("fst-desktop.log.1");
    // Symlink no lugar do log nao e seguido nem girado p/ .1:
    // sai o link e o proximo abrir cria arquivo de verdade.
    if std::fs::symlink_metadata(&caminho)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        return std::fs::remove_file(&caminho).is_ok();
    }
    // Frente C item 37: dois backups (.1 e .2) — girar nao
    // apaga o historico util de uma vez; teto total ~3 MiB.
    let mais_antigo = dir.join("fst-desktop.log.2");
    let _ = std::fs::remove_file(&mais_antigo);
    let _ = std::fs::rename(&antigo, &mais_antigo);
    // Rename pode falhar por lock transitorio (antivirus,
    // visualizador de log, smoke do CI lendo o arquivo sem
    // FileShare.Delete -- tag v2.38.2 #137: log de 1,36 MB
    // nao girou). Retenta por ~1s antes de desistir; quem
    // chama ja adia a proxima tentativa se mesmo assim falhar.
    // 2.40.0 item 19: retry curto (2x50ms) — segurar a
    // trava do log ~1s bloqueava quem chamava; quem chama
    // ja adia a proxima tentativa se falhar.
    for tentativa in 0..3 {
        if std::fs::rename(&caminho, &antigo).is_ok() {
            return true;
        }
        if tentativa < 2 {
            std::thread::sleep(
                std::time::Duration::from_millis(50));
        }
    }
    false
}

/// Abre o log p/ append conferindo tamanho/rotacao/symlink.
fn abrir_log(dir: &std::path::Path) -> Option<std::fs::File> {
    let _ = std::fs::create_dir_all(dir);
    let caminho = dir.join("fst-desktop.log");
    if std::fs::symlink_metadata(&caminho)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false)
    {
        let _ = std::fs::remove_file(&caminho);
    }
    let tamanho = std::fs::metadata(&caminho).map(|m| m.len()).unwrap_or(0);
    if tamanho > LOG_TETO_BYTES {
        girar_log(dir);
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&caminho)
        .ok()
}

/// Handle do log aberto uma vez (pos-2.35.2 item 23): antes
/// cada linha fazia create_dir_all + metadata + open/close.
/// Item 31: guarda o caminho e confere de tempos em tempos se
/// o arquivo ainda existe — usuario apagando o log com o app
/// aberto deixava o handle escrevendo no arquivo apagado e o
/// log sumia ate a rotacao. Rotacao que falha (irmao
/// segurando) adia a proxima tentativa em vez de tentar a
/// cada linha.
struct LogHandle {
    arquivo: std::fs::File,
    caminho: PathBuf,
    escritos: u64,
    proxima_conferencia: std::time::Instant,
}
static LOG_HANDLE: Mutex<Option<LogHandle>> = Mutex::new(None);

/// Nucleo da escrita do log (pos-2.37.0 item 37): UM handle e
/// UMA rotacao p/ log_diag e p/ o log sem AppHandle
/// (zerar_estado_voz a cada navegacao, segunda abertura).
/// Antes o caminho sem app fazia open/close por linha e
/// girava o arquivo por fora do handle aberto — no Windows o
/// rename falhava (handle aberto) ou o handle seguia
/// escrevendo no arquivo girado e as linhas sumiam do log
/// atual. Quem chama ja segura LOG_TRAVA (ou o try_lock do
/// caminho sem app).
fn escrever_log_dir(dir: &std::path::Path, linha: &str) {
    let mut handle = LOG_HANDLE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(h) = handle.as_mut() {
        // Handle de OUTRA pasta (caminho sem app divergindo do
        // app_config_dir): fecha e reabre na pasta pedida.
        if h.caminho.parent() != Some(dir) {
            *handle = None;
        } else if std::time::Instant::now() >= h.proxima_conferencia {
            h.proxima_conferencia = std::time::Instant::now() + std::time::Duration::from_secs(5);
            if !h.caminho.exists() {
                *handle = None; // apagado na mao: reabre abaixo
            }
        }
    }
    if handle.is_none() {
        match abrir_log(dir) {
            Some(f) => {
                let inicial = f.metadata().map(|m| m.len()).unwrap_or(0);
                *handle = Some(LogHandle {
                    arquivo: f,
                    caminho: dir.join("fst-desktop.log"),
                    escritos: inicial,
                    proxima_conferencia: std::time::Instant::now()
                        + std::time::Duration::from_secs(5),
                });
            }
            None => return,
        }
    }
    use std::io::Write;
    let Some(h) = handle.as_mut() else { return };
    if h.arquivo.write_all(linha.as_bytes()).is_err() {
        *handle = None;
        return;
    }
    h.escritos += linha.len() as u64;
    if h.escritos > LOG_TETO_BYTES {
        // Fecha antes de girar (Windows nao renomeia aberto).
        *handle = None;
        if !girar_log(dir) {
            // Irmao segurando o arquivo: reabre e so tenta
            // girar de novo depois de mais 16 KB, em vez de
            // remove/rename a cada linha de log.
            if let Some(f) = abrir_log(dir) {
                *handle = Some(LogHandle {
                    arquivo: f,
                    caminho: dir.join("fst-desktop.log"),
                    escritos: LOG_TETO_BYTES - 16 * 1024,
                    proxima_conferencia: std::time::Instant::now()
                        + std::time::Duration::from_secs(5),
                });
            }
        }
    }
}

/// Timestamp legivel UTC (2.40.0 item 28): epoch puro nao
/// correlaciona com a tela. Conversao civil pura, sem
/// dependencia nova.
fn timestamp_legivel(secs: u64) -> String {
    let dias = (secs / 86400) as i64;
    let resto = secs % 86400;
    let (h, mi, seg) = (resto / 3600, (resto % 3600) / 60, resto % 60);
    // Algoritmo civil-from-days (Howard Hinnant).
    let z = dias + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let ano = if m <= 2 { y + 1 } else { y };
    format!("{ano:04}-{m:02}-{d:02} {h:02}:{mi:02}:{seg:02} UTC")
}

fn log_diag(app: &AppHandle, msg: &str) {
    // Trava envenenada não pode derrubar quem chamou (hook do mouse etc.):
    // segue com o conteúdo mesmo assim, é só um log.
    let _trava = LOG_TRAVA.lock().unwrap_or_else(|e| e.into_inner());
    let msg = mascarar_log(&sanitizar_log(msg));
    let Some(msg) = coalescer_log(&msg) else { return };
    // Timestamp em cada linha (item 39): sem ele nao da p/
    // correlacionar o log com o que aconteceu na tela.
    // Segundos desde a epoch (UTC), sem dependencia nova.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let linha = format!("[{}] {msg}\n", timestamp_legivel(secs));
    let Ok(dir) = app.path().app_config_dir() else {
        return;
    };
    escrever_log_dir(&dir, &linha);
}

/// 2.40.12 item 7: cauda do log p/ o diagnostico de um
/// clique. Le no maximo os ultimos ~96 KB (completando com
/// o .1 se o atual for curto), nunca segue symlink plantado
/// e reaplica sanitizar+mascarar linha a linha — o log ja
/// nasce mascarado, isto e defesa em profundidade p/ linha
/// antiga/de outra versao. Ausente/ilegivel = vazio.
fn ler_cauda_log_dir(dir: &std::path::Path) -> String {
    const TETO_BYTES: usize = 96 * 1024;
    const TETO_LINHAS: usize = 400;
    let ler_cauda = |nome: &str, teto: usize| -> Vec<u8> {
        let caminho = dir.join(nome);
        if std::fs::symlink_metadata(&caminho)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
        {
            return Vec::new();
        }
        let Ok(mut arquivo) = std::fs::File::open(&caminho) else {
            return Vec::new();
        };
        use std::io::{Read, Seek, SeekFrom};
        let tamanho = arquivo.metadata().map(|m| m.len()).unwrap_or(0);
        let inicio = tamanho.saturating_sub(teto as u64);
        if arquivo.seek(SeekFrom::Start(inicio)).is_err() {
            return Vec::new();
        }
        let mut bytes = Vec::new();
        let _ = arquivo.take(teto as u64).read_to_end(&mut bytes);
        bytes
    };
    let atual = ler_cauda("fst-desktop.log", TETO_BYTES);
    let mut bytes = if atual.len() < TETO_BYTES {
        let mut junto = ler_cauda(
            "fst-desktop.log.1", TETO_BYTES - atual.len());
        junto.extend_from_slice(&atual);
        junto
    } else {
        atual
    };
    if bytes.len() > TETO_BYTES {
        bytes.drain(..bytes.len() - TETO_BYTES);
    }
    let texto = String::from_utf8_lossy(&bytes);
    let linhas: Vec<String> = texto.lines()
        .map(|l| mascarar_log(&sanitizar_log(l)))
        .filter(|l| !l.trim().is_empty())
        .collect();
    let inicio = linhas.len().saturating_sub(TETO_LINHAS);
    linhas[inicio..].join("\n")
}

/// Pagina do servidor salvo pede a cauda do log p/ montar o
/// diagnostico (item 7). Mesma trava dos outros comandos da
/// pagina: janela principal + origem exata do servidor salvo
/// + capability dinamica. Rate curto p/ nao virar leitura em
/// rajada.
#[tauri::command]
async fn ler_log_diagnostico(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    pagina_do_servidor_salvo(&app, &window, &request)?;
    if !comando_rate_ok("ler_log_diagnostico", 3000) {
        return Err(
            "diagnostico pedido rapido demais; tente de novo".into());
    }
    let dir = app.path().app_config_dir()
        .map_err(|e| format!("pasta de configuracao indisponivel: {e}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        // Segura a trava do log p/ nao ler no meio de uma
        // escrita/rotacao.
        let _trava = LOG_TRAVA.lock()
            .unwrap_or_else(|e| e.into_inner());
        ler_cauda_log_dir(&dir)
    })
    .await
    .map_err(|e| format!("ler log do diagnostico falhou: {e}"))
}

/// Args de abertura p/ o log (pos-2.37.0 item 37): so as
/// flags conhecidas do app vao inteiras; qualquer outro arg
/// (caminho, --chave=valor, token colado por engano) vira
/// marcador — o log nao e lugar de segredo nem de caminho
/// pessoal. Pura p/ teste.
fn sanitizar_args_log(args: &[String]) -> String {
    args.iter()
        .map(|a| match a.as_str() {
            "--minimized" | "--atualizado" | "--configuracoes" => a.clone(),
            outro if outro.starts_with("--") => {
                let nome = outro.split('=').next().unwrap_or("--");
                if nome.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    format!("{nome}=[omitido]")
                } else {
                    "[arg omitido]".to_string()
                }
            }
            _ => "[arg omitido]".to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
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

/// Login lembrado pelo APLICATIVO (2.40.7): apelido, senha do
/// servidor, senha de dono e codigo pessoal confirmados no
/// welcome ficam num arquivo proprio na pasta de configuracao
/// do app — NAO no localStorage da pagina. O link do tunel
/// (trycloudflare) muda a cada ligacao do servidor e o
/// localStorage e por ORIGEM: cada link novo nascia vazio e a
/// pessoa digitava nome/senha/dono de novo, mesmo com o
/// "lembrado neste aparelho" da 2.40.5 (que so valia enquanto
/// o link nao rodava). Arquivo separado do config.json p/ o
/// get_config da tela local nunca devolver senha nenhuma.
/// `servidor_chave` e a chave PUBLICA VAPID do servidor
/// (estavel enquanto o data.json dele viver): o login so e
/// entregue de volta p/ pagina do mesmo servidor, nunca p/
/// outro endereco que o app venha a abrir. Fica em texto
/// claro neste PC, igual ao localStorage de antes: quem tem
/// acesso ao usuario do Windows tem acesso a ele.
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
struct LoginSalvo {
    servidor_chave: String,
    nick: String,
    senha: String,
    dono_senha: String,
    pin: String,
}

fn login_salvo_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("pasta de configuração indisponível: {e}"))?;
    Ok(dir.join("login-salvo.json"))
}

/// Le o login salvo; qualquer problema (ausente, link
/// simbolico plantado, gigante, JSON quebrado) = vazio, sem
/// logar conteudo nenhum. A pagina cai no comportamento de
/// sempre (digitar uma vez e o welcome regrava).
fn ler_login_salvo(app: &AppHandle) -> LoginSalvo {
    let Ok(path) = login_salvo_path(app) else {
        return LoginSalvo::default();
    };
    let eh_link = std::fs::symlink_metadata(&path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    if eh_link {
        log_diag_limitado(app, "login-salvo-link",
            "login-salvo.json e um link simbolico; ignorado");
        return LoginSalvo::default();
    }
    let grande = std::fs::metadata(&path)
        .map(|m| m.len() > 16 * 1024)
        .unwrap_or(false);
    if grande {
        log_diag_limitado(app, "login-salvo-grande",
            "login-salvo.json grande demais; ignorado");
        return LoginSalvo::default();
    }
    match std::fs::read_to_string(&path) {
        Ok(texto) => serde_json::from_str(&texto).unwrap_or_default(),
        Err(_) => LoginSalvo::default(),
    }
}

/// Chave do servidor valida? E a publica VAPID em base64url
/// (~87 chars); teto e alfabeto fechados p/ arquivo/payload
/// adulterado nao gravar lixo gigante.
fn servidor_chave_valida(chave: &str) -> bool {
    (20..=200).contains(&chave.len())
        && chave.bytes().all(|b| b.is_ascii_alphanumeric()
            || b == b'-' || b == b'_' || b == b'=')
}

/// Mescla o que a pagina confirmou sobre o login salvo.
/// Campo ausente (None) = nao mexe; presente (inclusive "")
/// = vale o novo (limpeza de senha trocada/revogada). Chave
/// de OUTRO servidor substitui o registro inteiro: senha do
/// servidor antigo nunca carrega p/ o novo. Apelido vazio
/// limpa as credenciais junto. Pura p/ teste.
fn mesclar_login_salvo(
    atual: &LoginSalvo,
    servidor_chave: &str,
    nick: Option<String>,
    senha: Option<String>,
    dono_senha: Option<String>,
    pin: Option<String>,
) -> Result<LoginSalvo, String> {
    if !servidor_chave_valida(servidor_chave) {
        return Err("chave do servidor invalida".into());
    }
    for (nome, valor, teto) in [
        ("apelido", &nick, 64usize),
        ("senha", &senha, 256),
        ("senha de dono", &dono_senha, 256),
        ("codigo pessoal", &pin, 64),
    ] {
        if let Some(v) = valor {
            if v.chars().count() > teto
                || v.chars().any(|c| c.is_control())
            {
                return Err(format!("{nome} invalido p/ salvar"));
            }
        }
    }
    let mut novo = if atual.servidor_chave == servidor_chave {
        atual.clone()
    } else {
        LoginSalvo {
            servidor_chave: servidor_chave.to_string(),
            ..Default::default()
        }
    };
    if let Some(v) = nick {
        if v.trim().is_empty() {
            novo.nick.clear();
            novo.senha.clear();
            novo.dono_senha.clear();
            novo.pin.clear();
            return Ok(novo);
        }
        novo.nick = v;
    }
    if let Some(v) = senha { novo.senha = v; }
    if let Some(v) = dono_senha { novo.dono_senha = v; }
    if let Some(v) = pin { novo.pin = v; }
    Ok(novo)
}

/// O login do app so vale p/ servidor de tunel (link que
/// roda a cada ligacao — onde o localStorage nao sobrevive)
/// ou loopback (servidor na propria maquina). Endereco fixo
/// de terceiro tem origem estavel e o localStorage dele ja
/// lembra; entregar credencial salva la seria vazamento.
fn login_app_permitido(app: &AppHandle) -> bool {
    let salvo = server_url_do_app(app);
    let Ok(url) = salvo.trim().parse::<tauri::Url>() else {
        return false;
    };
    if eh_host_tunel(&url) {
        return true;
    }
    matches!(origem_de(&url).map(|(_, h, _)| h).as_deref(),
        Some("localhost" | "127.0.0.1" | "::1"))
}

/// Pagina do servidor salvo pede o login lembrado deste
/// servidor (2.40.7). Chave diferente/ausente = vazio, sem
/// dizer se existe login de outro servidor guardado.
#[tauri::command]
async fn get_login_salvo(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    servidor_chave: String,
) -> Result<LoginSalvo, String> {
    pagina_do_servidor_salvo(&app, &window, &request)?;
    if !login_app_permitido(&app)
        || !servidor_chave_valida(&servidor_chave)
    {
        return Ok(LoginSalvo::default());
    }
    let app2 = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let salvo = ler_login_salvo(&app2);
        if salvo.servidor_chave == servidor_chave {
            salvo
        } else {
            LoginSalvo::default()
        }
    })
    .await
    .map_err(|e| format!("ler login salvo falhou: {e}"))
}

/// Pagina grava o login CONFIRMADO (welcome/owner_ok/troca
/// de senha): so o que o servidor aceitou chega aqui — a
/// pagina nunca manda tentativa recusada. Identico ao
/// valendo = no-op sem escrita nem rate.
#[tauri::command]
async fn save_login_salvo(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    servidor_chave: String,
    nick: Option<String>,
    senha: Option<String>,
    dono_senha: Option<String>,
    pin: Option<String>,
) -> Result<(), String> {
    pagina_do_servidor_salvo(&app, &window, &request)?;
    if !login_app_permitido(&app) {
        return Ok(()); // endereco fixo: localStorage dele basta
    }
    tauri::async_runtime::spawn_blocking(move || {
        let _escrita = travar_escrita_config();
        let atual = ler_login_salvo(&app);
        let novo = mesclar_login_salvo(
            &atual, &servidor_chave, nick, senha, dono_senha, pin)?;
        if novo == atual {
            return Ok(());
        }
        if !comando_rate_ok("save_login_salvo", 500) {
            return Err("salvando login rapido demais; tente de novo".into());
        }
        let path = login_salvo_path(&app)?;
        let texto = serde_json::to_string_pretty(&novo)
            .map_err(|e| e.to_string())?;
        escrever_atomico(&path, &texto)
    })
    .await
    .map_err(|e| format!("salvar login falhou: {e}"))?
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
#[allow(dead_code)]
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

/// Reversao sem fallback (pos-2.37.1 frente B item 20):
/// atalho novo que nao registrou e sem antigo valendo nao
/// fica gravado morto — a config efetiva volta p/ o texto
/// anterior (vazio = sem atalho) e quem chamou grava a
/// efetiva + avisa. Nao reverte na abertura (antigo None:
/// config fica p/ tentar de novo no proximo boot, com
/// aviso), nem quando o pedido e o mesmo texto de antes
/// (restauracao), nem p/ tecla que outra funcao ja pegou
/// (criaria duplicado gravado). Pura p/ teste.
#[allow(dead_code)]
fn decidir_reversao_atalho(
    texto: &str,
    texto_antigo: &str,
    antigo_id: Option<u32>,
    valendo_ids: &[u32],
    tem_antigo: bool,
) -> Option<String> {
    if !tem_antigo || texto_antigo == texto {
        return None;
    }
    if let Some(id) = antigo_id {
        if valendo_ids.contains(&id) {
            return None;
        }
    } else if !texto_antigo.is_empty() {
        return None; // antigo ilegivel: nao grava lixo de volta
    }
    Some(texto_antigo.to_string())
}

/// 2.40.0 (itens 1/2): atalho de teclado NAO usa mais
/// RegisterHotKey (plugin global-shortcut) — ele CONSUMIA a
/// tecla no Windows inteiro: o padrao "V" em VAD fazia a
/// letra V sumir de qualquer programa, e em PTT nao dava
/// p/ digitar a tecla nem no chat do FST. Agora um hook
/// WH_KEYBOARD_LL so OBSERVA (sempre CallNextHookEx, nunca
/// consome), igual ao hook do mouse: a letra digita normal
/// e a acao dispara junto, como no Discord. Registrar =
/// validar (duplicado por VK, tecla reservada) + publicar
/// os VKs vigentes + garantir o hook instalado se houver
/// tecla valendo. Tecla "ocupada" nao existe mais: hook
/// observador convive com qualquer programa.
/// PTT so vale com ptt_ativo (modo PTT na pagina); mutar/
/// ensurdecer valem sempre. Devolve (config efetiva, Err
/// com o que nao valeu). Na abertura `antigo` e None.
fn register_shortcuts(
    app: &AppHandle,
    cfg: &Config,
    antigo: Option<&Config>,
) -> (Config, Result<(), String>) {
    let _registro = travar_registro_atalhos();
    let mut efetiva = cfg.clone();
    let mut falhas: Vec<String> = Vec::new();
    let desejados: [(&str, &str, &str); 3] = [
        ("apertar para falar", cfg.ptt_shortcut.trim(),
         antigo.map(|c| c.ptt_shortcut.trim()).unwrap_or("")),
        ("mutar", cfg.mute_shortcut.trim(),
         antigo.map(|c| c.mute_shortcut.trim()).unwrap_or("")),
        ("ensurdecer", cfg.deafen_shortcut.trim(),
         antigo.map(|c| c.deafen_shortcut.trim()).unwrap_or("")),
    ];
    // Suspenso p/ captura: valida sem publicar (a tecla
    // atual nao dispara no meio da captura) e mantem a
    // pendencia p/ a restauracao mostrar falha real.
    let suspenso = ATALHOS_SUSPENSOS
        .load(std::sync::atomic::Ordering::SeqCst);
    let mut vks_valendo: Vec<i32> = Vec::new();
    for (i, (nome, texto, texto_antigo)) in desejados.iter().enumerate() {
        if texto.is_empty() {
            continue;
        }
        let vk = if atalho_acelerador_valido(texto) {
            vk_do_acelerador(texto)
        } else {
            None
        };
        let falha = match vk {
            None => Some(format!(
                "{nome} (\"{texto}\") é um atalho inválido ou reservado")),
            Some(v) if vks_valendo.contains(&v) => Some(format!(
                "{nome} (\"{texto}\") usa a mesma tecla de outra função")),
            Some(v) => {
                vks_valendo.push(v);
                None
            }
        };
        if let Some(falha) = falha {
            // Sem fallback de registro: reverte p/ o anterior
            // (ou limpa) p/ nao gravar atalho morto.
            match decidir_reversao_atalho(
                texto, texto_antigo,
                vk_do_acelerador(texto_antigo).map(|v| v as u32),
                &vks_valendo.iter().map(|v| *v as u32)
                    .collect::<Vec<_>>(),
                antigo.is_some())
            {
                Some(revertido) => {
                    if let Some(v) = vk_do_acelerador(&revertido) {
                        if !vks_valendo.contains(&v) {
                            vks_valendo.push(v);
                        }
                    }
                    match i {
                        0 => efetiva.ptt_shortcut = revertido.clone(),
                        1 => efetiva.mute_shortcut = revertido.clone(),
                        _ => efetiva.deafen_shortcut = revertido.clone(),
                    }
                    falhas.push(format!(
                        "{falha}; {}",
                        if revertido.is_empty() {
                            format!("{nome} ficou sem atalho")
                        } else {
                            format!(
                                "mantido o atalho antigo \"{revertido}\"")
                        }));
                }
                None => falhas.push(falha),
            }
        }
    }
    if suspenso {
        let inalterados = antigo.map(|a| {
            a.ptt_shortcut.trim() == cfg.ptt_shortcut.trim()
                && a.mute_shortcut.trim() == cfg.mute_shortcut.trim()
                && a.deafen_shortcut.trim()
                    == cfg.deafen_shortcut.trim()
        }).unwrap_or(false);
        if !falhas.is_empty() {
            return (efetiva, Err(format!(
                "atalho(s) não registrado(s): {}. Os demais atalhos foram mantidos.",
                falhas.join("; "))));
        }
        if inalterados {
            return (efetiva, Ok(()));
        }
        ATALHOS_PENDENTE_VALIDACAO.store(
            true, std::sync::atomic::Ordering::SeqCst);
        return (efetiva, Err(
            "atalho(s) salvo(s) durante a captura: eles só valem ao terminar a captura"
                .to_string()));
    }
    *ATALHOS_REGISTRADOS
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = [
            efetiva.ptt_shortcut.trim(),
            efetiva.mute_shortcut.trim(),
            efetiva.deafen_shortcut.trim(),
        ]
        .iter()
        .filter(|t| !t.is_empty())
        .map(|t| t.to_string())
        .collect();
    atualizar_ids_atalhos(&efetiva);
    #[cfg(windows)]
    sincronizar_hook_teclado(app);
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

/// VKs vigentes (ptt/mutar/ensurdecer; 0 = sem tecla) p/ o
/// hook observador comparar sem alocar nem travar.
static ATALHO_VK_PTT: std::sync::atomic::AtomicI32 =
    std::sync::atomic::AtomicI32::new(0);
static ATALHO_VK_MUTAR: std::sync::atomic::AtomicI32 =
    std::sync::atomic::AtomicI32::new(0);
static ATALHO_VK_ENSURDECER: std::sync::atomic::AtomicI32 =
    std::sync::atomic::AtomicI32::new(0);
/// Modo PTT ligado na pagina (gate do item 1).
static PTT_ATIVO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn atualizar_ids_atalhos(cfg: &Config) {
    use std::sync::atomic::Ordering;
    PTT_ATIVO.store(cfg.ptt_ativo, Ordering::SeqCst);
    // PTT fora do modo PTT nao vale (item 1): VK zerado, o
    // hook nem ve a tecla e o vigia fisico nao decide.
    let vk_ptt = if cfg.ptt_ativo {
        vk_do_acelerador(cfg.ptt_shortcut.trim()).unwrap_or(0)
    } else {
        0
    };
    ATALHO_VK_PTT.store(vk_ptt, Ordering::SeqCst);
    ATALHO_VK_MUTAR.store(
        vk_do_acelerador(cfg.mute_shortcut.trim()).unwrap_or(0),
        Ordering::SeqCst);
    ATALHO_VK_ENSURDECER.store(
        vk_do_acelerador(cfg.deafen_shortcut.trim()).unwrap_or(0),
        Ordering::SeqCst);
    PTT_TECLA_VK.store(vk_ptt, Ordering::SeqCst);
    virar_epoca_atalhos();
}

/// Texto acelerador ("V", "F9", "Num1", "-", "NumpadAdd")
/// -> virtual-key do Windows. None = invalido/reservado/
/// combo (2.40.0 itens 5/6/13: combo com modificador,
/// Tab/Enter/Espaco/setas/CapsLock/NumpadEqual nao valem
/// como atalho global — defesa em profundidade no Rust,
/// alinhada com pagina e janelinha). Pura p/ teste.
fn vk_do_acelerador(texto: &str) -> Option<i32> {
    let texto = texto.trim();
    if texto.is_empty() || texto.contains('+') {
        return None;
    }
    if texto.len() == 1 {
        let c = texto.chars().next().unwrap();
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase() as i32);
        }
        return match c {
            '-' => Some(0xBD),
            '=' => Some(0xBB),
            '[' => Some(0xDB),
            ']' => Some(0xDD),
            ';' => Some(0xBA),
            '\'' => Some(0xDE),
            ',' => Some(0xBC),
            '.' => Some(0xBE),
            '/' => Some(0xBF),
            '\\' => Some(0xDC),
            '`' => Some(0xC0),
            _ => None,
        };
    }
    if let Some(f) = texto.strip_prefix('F') {
        if let Ok(n) = f.parse::<i32>() {
            return (1..=24).contains(&n).then_some(0x70 + n - 1);
        }
    }
    if let Some(num) = texto.strip_prefix("Num") {
        if num.len() == 1 {
            if let Ok(n) = num.parse::<i32>() {
                return Some(0x60 + n);
            }
        }
    }
    match texto {
        "Pause" => Some(0x13),
        "ScrollLock" => Some(0x91),
        "Delete" => Some(0x2E),
        "Backspace" => Some(0x08),
        "NumLock" => Some(0x90),
        "PrintScreen" => Some(0x2C),
        "NumpadAdd" => Some(0x6B),
        "NumpadSubtract" => Some(0x6D),
        "NumpadMultiply" => Some(0x6A),
        "NumpadDivide" => Some(0x6F),
        "NumpadDecimal" => Some(0x6E),
        _ => None,
    }
}

/// Nome do Code (keyboard_types, via Debug) -> virtual-key do
/// Windows p/ conferir o estado fisico da tecla do PTT
/// (item 7). None = tecla sem VK conhecido (vigia nao decide).
#[allow(dead_code)]
fn vk_do_codigo_tecla(codigo: &str) -> Option<i32> {
    if let Some(letra) = codigo.strip_prefix("Key") {
        let mut chars = letra.chars();
        if let (Some(c), None) = (chars.next(), chars.next()) {
            if c.is_ascii_uppercase() {
                return Some(c as i32); // VK_A..VK_Z = ASCII
            }
        }
        return None;
    }
    if let Some(digito) = codigo.strip_prefix("Digit") {
        return digito
            .parse::<i32>()
            .ok()
            .filter(|n| (0..=9).contains(n))
            .map(|n| 0x30 + n); // VK_0..VK_9
    }
    if let Some(numpad) = codigo.strip_prefix("Numpad") {
        if let Ok(n) = numpad.parse::<i32>() {
            return (0..=9).contains(&n).then_some(0x60 + n);
        }
    }
    if let Some(f) = codigo.strip_prefix('F') {
        if let Ok(n) = f.parse::<i32>() {
            return (1..=24).contains(&n).then_some(0x70 + n - 1);
        }
    }
    Some(match codigo {
        "Space" => 0x20,
        "Enter" | "NumpadEnter" => 0x0D,
        "Tab" => 0x09,
        "Escape" => 0x1B,
        "Backspace" => 0x08,
        "Delete" => 0x2E,
        "Insert" => 0x2D,
        "Home" => 0x24,
        "End" => 0x23,
        "PageUp" => 0x21,
        "PageDown" => 0x22,
        "ArrowLeft" => 0x25,
        "ArrowUp" => 0x26,
        "ArrowRight" => 0x27,
        "ArrowDown" => 0x28,
        "CapsLock" => 0x14,
        "NumLock" => 0x90,
        "ScrollLock" => 0x91,
        "Pause" => 0x13,
        "PrintScreen" => 0x2C,
        "Minus" => 0xBD,
        "Equal" => 0xBB,
        "BracketLeft" => 0xDB,
        "BracketRight" => 0xDD,
        "Backslash" | "IntlBackslash" => 0xDC,
        "Semicolon" => 0xBA,
        "Quote" => 0xDE,
        "Backquote" => 0xC0,
        "Comma" => 0xBC,
        "Period" => 0xBE,
        "Slash" => 0xBF,
        "NumpadMultiply" => 0x6A,
        "NumpadAdd" => 0x6B,
        "NumpadSubtract" => 0x6D,
        "NumpadDecimal" => 0x6E,
        "NumpadDivide" => 0x6F,
        // Item 31 (frente B): era a unica tecla aceita sem
        // VK — PTT nela nao tinha vigia fisico e um "soltou"
        // perdido prendia o mic. VK_OEM_NEC_EQUAL.
        "NumpadEqual" => 0x92,
        _ => return None,
    })
}

/// Atalhos da config efetiva diferem dos pedidos? (fallback do item 37)
fn atalhos_diferem(a: &Config, b: &Config) -> bool {
    a.ptt_shortcut != b.ptt_shortcut
        || a.mute_shortcut != b.mute_shortcut
        || a.deafen_shortcut != b.deafen_shortcut
}

/// Suspensao dos atalhos globais p/ captura (pos-2.35.2
/// item 6): capturar atalho novo apertando a tecla ATUAL do
/// PTT/mutar disparava de verdade (mutava no meio da captura;
/// digitar a tecla no campo de endereco tambem). A tela pede
/// suspender_atalhos_globais(true) ao comecar a captura (ou
/// ao focar o campo de endereco) e (false) ao terminar.
/// Suspender desregistra o teclado no sistema e o hook do
/// mouse ignora o botao; restaurar registra a config vigente.
/// Garantias de restauracao (suspensao esquecida nao deixa o
/// app sem atalho): vigia de 3 min (renovado a cada
/// suspender=true), fechar a janela de configuracoes e
/// fechar/esconder a principal restauram na hora. NAO e
/// automatico por foco: com config aberta atras do jogo, o
/// PTT tem que seguir valendo.
static ATALHOS_SUSPENSOS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
const ATALHOS_SUSPENSAO_TETO_SECS: u64 = 180;
/// Atalho alterado durante a suspensao aguardando registro
/// na restauracao (pos-2.37.1 frente B item 19): se la a
/// tecla estiver ocupada, o erro e MOSTRADO (dialogo), nao
/// so logado — quem salvou ja saiu da tela da captura.
static ATALHOS_PENDENTE_VALIDACAO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Ordem das travas dos atalhos (pos-2.36.0 item 2, deadlock):
/// FLUXO > CONFIG_ESCRITA (breve) > REGISTRO > PTT_DISPATCH.
/// FLUXO serializa salvar/sincronizar/suspender/restaurar entre
/// si (semantica antiga), mas NENHUMA delas e segurada pela
/// thread principal: fechar/Sair/restaurar-na-janela rodam em
/// thread separada (ver on_window_event/ExitRequested). Antes o
/// fechar (thread principal) esperava CONFIG/SUSPENSAO que o
/// salvar/suspender segurava enquanto o plugin de atalhos
/// despachava o registro de volta p/ a thread principal e
/// esperava ela — deadlock com a janela congelada. CONFIG
/// tambem nao e mais segurada durante register/unregister
/// (so leitura/escrita da config), entao salvar a geometria
/// nunca espera o registro de atalho.
static ATALHOS_FLUXO_TRAVA: Mutex<()> = Mutex::new(());
fn travar_fluxo_atalhos() -> std::sync::MutexGuard<'static, ()> {
    ATALHOS_FLUXO_TRAVA
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}
/// Serializa register/unregister no plugin + lista de
/// registrados/IDs (register_shortcuts e a suspensao).
static ATALHOS_REGISTRO_TRAVA: Mutex<()> = Mutex::new(());
fn travar_registro_atalhos() -> std::sync::MutexGuard<'static, ()> {
    ATALHOS_REGISTRO_TRAVA
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Estado da suspensao (pos-2.37.0 itens 4/11/12/21):
/// contribuicao POR JANELA (main/config): capturar numa
/// janela e restaurar na outra nao devolve os atalhos no
/// meio da captura alheia (antes um bool so: fechar as
/// configuracoes restaurava com a pagina capturando, e
/// vice-versa). Cada contribuicao tem prazo proprio (vigia
/// limpa so a vencida). Pendente do rate limit/orcamento e
/// POR JANELA e cancelavel: fechar a janela ou restaurar
/// forcado cancela o pendente — ele nunca aplica depois
/// (antes um suspender pendente aplicava apos o fechar/
/// restaurar e o PTT morria orfao ate o vigia de 3 min).
/// Timeout de quem espera CANCELA o pendente ainda nao
/// aplicado e devolve Err honesto (antes devolvia Err mas
/// a transicao aplicava em seguida, orfa). Orcamento de
/// transicoes aplicadas (balde) limita register/unregister
/// em churn sem descartar o estado final: o pendente espera
/// a ficha, e quem pediu espera junto (ou o timeout cancela).
struct EstadoSuspensao {
    /// Edge aplicado no sistema (desregistrado ou nao).
    suspenso: bool,
    geracao: u64,
    /// Prazo da contribuicao de cada janela (None = nao
    /// esta suspendendo).
    main_ate: Option<std::time::Instant>,
    config_ate: Option<std::time::Instant>,
    /// Inicio da suspensao continua de cada janela (frente
    /// C item 12): renovacao infinita mantinha atalho morto
    /// p/ sempre; ha teto total continuo por janela e, ao
    /// bater nele, um resfriamento antes de suspender de
    /// novo (heartbeat da pagina nao reabre na hora).
    main_desde: Option<std::time::Instant>,
    config_desde: Option<std::time::Instant>,
    main_bloqueado_ate: Option<std::time::Instant>,
    config_bloqueado_ate: Option<std::time::Instant>,
    pendente_main: Option<(bool, u64)>,
    pendente_config: Option<(bool, u64)>,
    maior_gen_pedido: u64,
    aplicada_gen: u64,
    aplicando_gen: Option<u64>,
    resultado: Option<(u64, Result<(), String>)>,
    ultimo_aplicado: Option<std::time::Instant>,
    fichas: f64,
    fichas_ultimo: Option<std::time::Instant>,
    vigia_iniciado: bool,
    trabalhador_iniciado: bool,
}
static SUSPENSAO_ESTADO: Mutex<EstadoSuspensao> = Mutex::new(EstadoSuspensao {
    suspenso: false,
    geracao: 0,
    main_ate: None,
    config_ate: None,
    main_desde: None,
    config_desde: None,
    main_bloqueado_ate: None,
    config_bloqueado_ate: None,
    pendente_main: None,
    pendente_config: None,
    maior_gen_pedido: 0,
    aplicada_gen: 0,
    aplicando_gen: None,
    resultado: None,
    ultimo_aplicado: None,
    fichas: 20.0,
    fichas_ultimo: None,
    vigia_iniciado: false,
    trabalhador_iniciado: false,
});
static SUSPENSAO_MUDOU: std::sync::Condvar = std::sync::Condvar::new();
/// Intervalo minimo entre transicoes aplicadas (item 5/12):
/// rajada da pagina nao vira register/unregister em loop, mas
/// a transicao final aguarda e aplica — nao some.
const SUSPENSAO_INTERVALO_MS: u64 = 100;
/// Orcamento de transicoes (item 21): rajada legitima
/// (foco no endereco + captura + salvar nas duas janelas)
/// cabe na capacidade; churn sustentado fica no refill.
const SUSPENSAO_FICHAS_CAPACIDADE: f64 = 20.0;
const SUSPENSAO_FICHAS_REFILL: f64 = 2.0;
/// Teto continuo de suspensao por janela (frente C item
/// 12): captura/campo focado legitimo cabe com folga;
/// pagina renovando p/ sempre bate no teto, os atalhos
/// voltam e a janela espera o resfriamento p/ suspender
/// de novo.
const SUSPENSAO_TETO_CONTINUO_SECS: u64 = 30 * 60;
const SUSPENSAO_RESFRIAMENTO_SECS: u64 = 120;
/// Prazo de uma contribuicao: agora+180s, nunca alem do
/// teto continuo desde o inicio. None = teto ja batido.
/// Pura p/ teste.
fn prazo_suspensao(
    agora: std::time::Instant,
    desde: std::time::Instant,
) -> Option<std::time::Instant> {
    let teto = desde
        + std::time::Duration::from_secs(SUSPENSAO_TETO_CONTINUO_SECS);
    if agora >= teto {
        return None;
    }
    Some((agora
        + std::time::Duration::from_secs(ATALHOS_SUSPENSAO_TETO_SECS))
        .min(teto))
}

fn estado_suspensao() -> std::sync::MutexGuard<'static, EstadoSuspensao> {
    SUSPENSAO_ESTADO.lock().unwrap_or_else(|e| e.into_inner())
}

impl EstadoSuspensao {
    fn contribuicao(&self, janela: &str) -> Option<std::time::Instant> {
        if janela == "config" { self.config_ate } else { self.main_ate }
    }
    fn definir_contribuicao(
        &mut self, janela: &str, ate: Option<std::time::Instant>,
    ) {
        if janela == "config" {
            self.config_ate = ate;
        } else {
            self.main_ate = ate;
        }
    }
    fn desde(&self, janela: &str) -> Option<std::time::Instant> {
        if janela == "config" { self.config_desde } else { self.main_desde }
    }
    fn definir_desde(
        &mut self, janela: &str, desde: Option<std::time::Instant>,
    ) {
        if janela == "config" {
            self.config_desde = desde;
        } else {
            self.main_desde = desde;
        }
    }
    fn bloqueado_ate(&self, janela: &str)
        -> Option<std::time::Instant>
    {
        if janela == "config" {
            self.config_bloqueado_ate
        } else {
            self.main_bloqueado_ate
        }
    }
    fn definir_bloqueado_ate(
        &mut self, janela: &str, ate: Option<std::time::Instant>,
    ) {
        if janela == "config" {
            self.config_bloqueado_ate = ate;
        } else {
            self.main_bloqueado_ate = ate;
        }
    }
    /// Limpa contribuicao + inicio (restaurar/fechar/navegar).
    fn limpar_janela(&mut self, janela: &str) {
        self.definir_contribuicao(janela, None);
        self.definir_desde(janela, None);
    }
    fn pendente(&self, janela: &str) -> Option<(bool, u64)> {
        if janela == "config" {
            self.pendente_config
        } else {
            self.pendente_main
        }
    }
    fn definir_pendente(&mut self, janela: &str, valor: Option<(bool, u64)>) {
        if janela == "config" {
            self.pendente_config = valor;
        } else {
            self.pendente_main = valor;
        }
    }
    fn desejado_suspenso(&self) -> bool {
        self.main_ate.is_some() || self.config_ate.is_some()
    }
    /// Cancela o pendente da janela (fechar/restaurar/timeout):
    /// quem esperava ele acorda como substituido, e o
    /// trabalhador nunca o aplica depois (item 4).
    fn cancelar_pendente(&mut self, janela: &str) {
        if let Some((_, gen)) = self.pendente(janela) {
            self.definir_pendente(janela, None);
            self.aplicada_gen = self.aplicada_gen.max(gen);
        }
    }
    fn cancelar_pendentes(&mut self) {
        self.cancelar_pendente("main");
        self.cancelar_pendente("config");
    }
    /// Fichas disponiveis agora (com refill), sem consumir.
    fn fichas_agora(&self, agora: std::time::Instant) -> f64 {
        let decorrido = self.fichas_ultimo
            .map(|u| agora.duration_since(u).as_millis() as u64)
            .unwrap_or(0);
        (self.fichas
            + decorrido as f64 / 1000.0 * SUSPENSAO_FICHAS_REFILL)
            .min(SUSPENSAO_FICHAS_CAPACIDADE)
    }
    fn consumir_ficha(&mut self, agora: std::time::Instant) -> bool {
        match balde_consumir(
            self.fichas,
            self.fichas_ultimo
                .map(|u| agora.duration_since(u).as_millis() as u64)
                .unwrap_or(0),
            1.0,
            SUSPENSAO_FICHAS_CAPACIDADE,
            SUSPENSAO_FICHAS_REFILL,
        ) {
            Some(restam) => {
                self.fichas = restam;
                self.fichas_ultimo = Some(agora);
                true
            }
            None => false,
        }
    }
    /// Espera ate a proxima transicao poder aplicar (rate
    /// limit + orcamento). Zero = pode ja.
    fn espera_transicao(&self, agora: std::time::Instant)
        -> std::time::Duration
    {
        let mut espera = std::time::Duration::ZERO;
        if let Some(t) = self.ultimo_aplicado {
            let livre = t
                + std::time::Duration::from_millis(SUSPENSAO_INTERVALO_MS);
            espera = espera.max(livre.saturating_duration_since(agora));
        }
        let fichas = self.fichas_agora(agora);
        if fichas < 1.0 {
            let falta = (1.0 - fichas) / SUSPENSAO_FICHAS_REFILL;
            espera = espera.max(
                std::time::Duration::from_secs_f64(falta));
        }
        espera
    }
}

/// Epoca dos atalhos (pos-2.37.0 item 24): sobe a cada
/// suspender/restaurar e a cada troca do conjunto registrado.
/// O handler global captura a epoca AO ENTRAR e reconfere sob
/// a trava de dispatch antes de agir — evento que entrou
/// antes da suspensao e esperou a trava nao dispara PTT/
/// mutar/ensurdecer no meio da captura.
static ATALHOS_EPOCA: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn virar_epoca_atalhos() {
    // Sob a trava de dispatch: serializa contra o handler
    // conferindo a epoca (ou ele age inteiro antes, ou ve a
    // epoca nova e descarta).
    let _trava = PTT_DISPATCH_TRAVA
        .lock().unwrap_or_else(|e| e.into_inner());
    ATALHOS_EPOCA.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// Vigia UNICO dos prazos (item 26 + 11): uma thread so
/// espera no condvar ate o prazo mais proximo; vencida uma
/// contribuicao, limpa SO ela (a outra janela pode estar
/// capturando de verdade) e sincroniza o edge.
fn garantir_vigia_suspensao(app: &AppHandle) {
    {
        let mut estado = estado_suspensao();
        if estado.vigia_iniciado {
            return;
        }
        estado.vigia_iniciado = true;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        let vencidas = {
            let mut estado = estado_suspensao();
            loop {
                let agora = std::time::Instant::now();
                let mut vencidas: Vec<&'static str> = Vec::new();
                for janela in ["main", "config"] {
                    if let Some(prazo) = estado.contribuicao(janela) {
                        if agora >= prazo {
                            vencidas.push(janela);
                        }
                    }
                }
                if !vencidas.is_empty() {
                    for janela in &vencidas {
                        // Bateu no teto continuo (item 12):
                        // resfriamento antes de suspender de
                        // novo; prazo comum vencido nao bloqueia.
                        let teto_batido = estado.desde(janela)
                            .map(|desde| agora >= desde
                                + std::time::Duration::from_secs(
                                    SUSPENSAO_TETO_CONTINUO_SECS))
                            .unwrap_or(false);
                        if teto_batido {
                            estado.definir_bloqueado_ate(
                                janela,
                                Some(agora
                                    + std::time::Duration::from_secs(
                                        SUSPENSAO_RESFRIAMENTO_SECS)));
                        }
                        estado.limpar_janela(janela);
                        estado.cancelar_pendente(janela);
                    }
                    break vencidas;
                }
                let proximo = [estado.main_ate, estado.config_ate]
                    .into_iter().flatten().min();
                estado = match proximo {
                    Some(prazo) => SUSPENSAO_MUDOU
                        .wait_timeout(estado,
                            prazo.saturating_duration_since(agora))
                        .unwrap_or_else(|e| e.into_inner()).0,
                    None => SUSPENSAO_MUDOU
                        .wait(estado)
                        .unwrap_or_else(|e| e.into_inner()),
                };
            }
        };
        SUSPENSAO_MUDOU.notify_all();
        log_diag(&app, &format!(
            "suspensao de atalhos venceu o prazo ({}); restaurando sozinho",
            vencidas.join("/")));
        if let Err(e) = sincronizar_suspensao(&app, "prazo da suspensao") {
            log_diag(&app, &format!(
                "restauracao automatica de atalhos falhou: {e}"));
        }
    });
}

/// Grava a config EFETIVA de atalhos (fallback manteve o
/// antigo) sem reverter o que mudou durante o registro
/// (item 2): CONFIG breve, mescla so os campos de atalho
/// sobre a config vigente e so se os atalhos vigentes ainda
/// sao os da foto registrada.
fn gravar_efetiva_atalhos(app: &AppHandle, foto: &Config, efetiva: &Config) -> Result<(), String> {
    let _escrita = travar_escrita_config();
    let mut atual = config_do_app(app);
    if atual.ptt_shortcut != foto.ptt_shortcut
        || atual.mute_shortcut != foto.mute_shortcut
        || atual.deafen_shortcut != foto.deafen_shortcut
    {
        return Err("atalhos mudaram durante o registro; efetiva nao gravada".to_string());
    }
    atual.ptt_shortcut = efetiva.ptt_shortcut.clone();
    atual.mute_shortcut = efetiva.mute_shortcut.clone();
    atual.deafen_shortcut = efetiva.deafen_shortcut.clone();
    save_config_file(app, &atual)?;
    guardar_config_app(app, atual);
    Ok(())
}

/// Sincroniza o edge aplicado com as contribuicoes vigentes
/// (item 11): so desregistra na transicao p/ suspenso e so
/// registra na transicao p/ restaurado. FLUXO serializa com
/// salvar/sincronizar; o estado so vira sob o mutex breve;
/// plugin/disco fora dele.
fn sincronizar_suspensao(app: &AppHandle, motivo: &str) -> Result<(), String> {
    let _fluxo = travar_fluxo_atalhos();
    let (suspender, ja) = {
        let mut estado = estado_suspensao();
        let desejado = estado.desejado_suspenso();
        let ja = estado.suspenso;
        if desejado != ja {
            estado.geracao = estado.geracao.wrapping_add(1);
            estado.suspenso = desejado;
        }
        (desejado, ja)
    };
    if suspender == ja {
        return Ok(());
    }
    if suspender {
        // Epoca + flag sob a trava de dispatch (item 24):
        // handler que entrou antes ve a epoca nova e descarta.
        {
            let _trava = PTT_DISPATCH_TRAVA
                .lock().unwrap_or_else(|e| e.into_inner());
            ATALHOS_EPOCA.fetch_add(
                1, std::sync::atomic::Ordering::SeqCst);
            ATALHOS_SUSPENSOS.store(
                true, std::sync::atomic::Ordering::SeqCst);
        }
        SUSPENSAO_MUDOU.notify_all();
        garantir_vigia_suspensao(app);
        soltar_ptt_preventivo(app, "suspensao de atalhos p/ captura");
        // Desregistra sob REGISTRO, reconferindo o estado: uma
        // restauracao que ja passou nao e desfeita por um
        // unregister atrasado (FLUXO ja impede, a reconferencia
        // e a rede de seguranca).
        // 2.40.0: hook observador nao desregistra nada no
        // sistema; a flag ATALHOS_SUSPENSOS faz o callback
        // ignorar a tecla durante a captura.
        log_diag(app, &format!(
            "atalhos globais suspensos ({motivo}); restauram ao terminar a captura, fechar a janela ou em {ATALHOS_SUSPENSAO_TETO_SECS}s"));
        Ok(())
    } else {
        {
            let _trava = PTT_DISPATCH_TRAVA
                .lock().unwrap_or_else(|e| e.into_inner());
            ATALHOS_EPOCA.fetch_add(
                1, std::sync::atomic::Ordering::SeqCst);
            ATALHOS_SUSPENSOS.store(
                false, std::sync::atomic::Ordering::SeqCst);
        }
        SUSPENSAO_MUDOU.notify_all();
        let cfg = config_do_app(app);
        let (efetiva, resultado) = register_shortcuts(app, &cfg, Some(&cfg));
        if atalhos_diferem(&efetiva, &cfg) {
            if let Err(e) = gravar_efetiva_atalhos(app, &cfg, &efetiva) {
                log_diag(
                    app,
                    &format!("config efetiva pos-restauracao nao gravada: {e}"),
                );
            }
        }
        log_diag(app, &format!("atalhos globais restaurados ({motivo})"));
        // Item 19 (frente B): falha real de atalho salvo
        // durante a captura e mostrada, nao so logada.
        if ATALHOS_PENDENTE_VALIDACAO
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            if let Err(e) = &resultado {
                mostrar_dialogo_informativo(
                    app, "FST — atalho não registrou",
                    &format!(
                        "{e} Confira em Configurações e escolha outra tecla se precisar."),
                    false);
            }
        }
        resultado
    }
}

/// Aplica a contribuicao de uma janela e sincroniza o edge.
fn aplicar_contribuicao_suspensao(
    app: &AppHandle, janela: &str, suspender: bool, motivo: &str,
) -> Result<(), String> {
    {
        let mut estado = estado_suspensao();
        if suspender {
            let agora = std::time::Instant::now();
            let desde = estado.desde(janela).unwrap_or(agora);
            match prazo_suspensao(agora, desde) {
                Some(prazo) => {
                    estado.definir_desde(janela, Some(desde));
                    estado.definir_contribuicao(janela, Some(prazo));
                }
                None => {
                    // Teto continuo batido na aplicacao:
                    // limpa + resfriamento (vigia pode nao
                    // ter prazo p/ acordar).
                    estado.limpar_janela(janela);
                    estado.definir_bloqueado_ate(janela, Some(
                        agora + std::time::Duration::from_secs(
                            SUSPENSAO_RESFRIAMENTO_SECS)));
                }
            }
        } else {
            estado.limpar_janela(janela);
        }
    }
    SUSPENSAO_MUDOU.notify_all();
    if suspender {
        garantir_vigia_suspensao(app);
    }
    sincronizar_suspensao(app, motivo)
}

#[allow(dead_code)]
fn suspender_atalhos(app: &AppHandle, motivo: &str) {
    let _ = aplicar_contribuicao_suspensao(app, "main", true, motivo);
}

/// Restaura forcado (fechar principal sem bandeja/sair):
/// cancela pendentes e limpa as contribuicoes das DUAS
/// janelas. No-op se nao estava suspenso. Err = algum atalho
/// nao registrou (ocupado etc.).
fn restaurar_atalhos(app: &AppHandle, motivo: &str) -> Result<(), String> {
    {
        let mut estado = estado_suspensao();
        estado.cancelar_pendentes();
        estado.limpar_janela("main");
        estado.limpar_janela("config");
    }
    SUSPENSAO_MUDOU.notify_all();
    sincronizar_suspensao(app, motivo)
}

/// Limpa a contribuicao de UMA janela (item 4/11): fechar as
/// configuracoes nao restaura por cima da captura da pagina
/// e vice-versa; pendente da janela fechada e cancelado e
/// nunca aplica depois.
fn limpar_suspensao_janela(app: &AppHandle, janela: &str, motivo: &str)
    -> Result<(), String>
{
    {
        let mut estado = estado_suspensao();
        estado.cancelar_pendente(janela);
        estado.limpar_janela(janela);
        // Janela fechou/navegou: pagina nova nao herda o
        // resfriamento da antiga (item 12).
        estado.definir_bloqueado_ate(janela, None);
    }
    SUSPENSAO_MUDOU.notify_all();
    sincronizar_suspensao(app, motivo)
}

/// Restauracao apos navegacao da janela principal (item 3 +
/// 11): quem suspendeu na pagina morreu na navegacao. Limpa
/// SO a contribuicao da principal, e so se o prazo nao foi
/// renovado depois da captura (captura nova na pagina nova
/// renova o prazo e nao e desfeita). A contribuicao das
/// configuracoes fica intacta — sem precisar conferir se a
/// janela esta visivel.
fn restaurar_atalhos_apos_navegacao(app: &AppHandle) {
    let prazo_capturado = {
        let estado = estado_suspensao();
        match estado.main_ate {
            Some(prazo) => prazo,
            None => return,
        }
    };
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        {
            let mut estado = estado_suspensao();
            if estado.main_ate != Some(prazo_capturado) {
                return; // renovada/limpa depois: nao mexe
            }
            estado.cancelar_pendente("main");
            estado.limpar_janela("main");
            estado.definir_bloqueado_ate("main", None);
        }
        SUSPENSAO_MUDOU.notify_all();
        if let Err(e) = sincronizar_suspensao(
            &app, "pagina principal navegou")
        {
            log_diag(&app, &format!(
                "restaurar atalhos apos navegacao falhou: {e}"));
        }
    });
}

/// Trabalhador UNICO das transicoes no rate limit/orcamento
/// (item 5/21/26): aplica o pendente mais antigo quando a
/// janela libera, um por vez, reconferindo que ele nao foi
/// cancelado/substituido enquanto esperava (item 4).
fn garantir_trabalhador_suspensao(app: &AppHandle) {
    {
        let mut estado = estado_suspensao();
        if estado.trabalhador_iniciado {
            return;
        }
        estado.trabalhador_iniciado = true;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        let (janela, suspender, geracao) = {
            let mut estado = estado_suspensao();
            loop {
                let pendentes: Vec<(&'static str, bool, u64)> =
                    [("main", estado.pendente_main),
                     ("config", estado.pendente_config)]
                    .into_iter()
                    .filter_map(|(j, p)| p.map(|(s, g)| (j, s, g)))
                    .collect();
                if pendentes.is_empty() {
                    estado = SUSPENSAO_MUDOU
                        .wait(estado)
                        .unwrap_or_else(|e| e.into_inner());
                    continue;
                }
                let espera = estado.espera_transicao(
                    std::time::Instant::now());
                if !espera.is_zero() {
                    let (nova, _) = SUSPENSAO_MUDOU
                        .wait_timeout(estado, espera)
                        .unwrap_or_else(|e| e.into_inner());
                    estado = nova;
                    continue;
                }
                // Mais antigo primeiro; consome a ficha e marca
                // aplicando (timeout de quem espera distingue
                // cancelavel de ja-aplicando, item 12).
                let (janela, suspender, geracao) = pendentes
                    .into_iter().min_by_key(|(_, _, g)| *g).unwrap();
                estado.definir_pendente(janela, None);
                estado.ultimo_aplicado =
                    Some(std::time::Instant::now());
                let _ = estado.consumir_ficha(
                    std::time::Instant::now());
                estado.aplicando_gen = Some(geracao);
                break (janela, suspender, geracao);
            }
        };
        let resultado = aplicar_contribuicao_suspensao(
            &app, janela, suspender, "captura na tela");
        let mut estado = estado_suspensao();
        estado.aplicando_gen = None;
        estado.aplicada_gen = estado.aplicada_gen.max(geracao);
        estado.resultado = Some((geracao, resultado));
        drop(estado);
        SUSPENSAO_MUDOU.notify_all();
    });
}

/// Pedido de suspender/restaurar vindo da tela (item 5 + 11
/// + 12 + 21): idempotente sem custo; fora do rate limit/
/// orcamento aplica na hora; dentro, fica pendente POR
/// JANELA (o ultimo da janela vale) e quem pediu ESPERA ele
/// aplicar, ser substituido/cancelado, ou o timeout — que
/// CANCELA o pendente nao aplicado e devolve Err (a
/// transicao nao aplica orfa depois do Err). Se ja estiver
/// aplicando, espera o resultado um pouco mais; estourado
/// tambem esse teto, o Err diz que pode aplicar em seguida.
fn pedir_suspensao_atalhos(
    app: &AppHandle, janela: &'static str, suspender: bool,
) -> Result<(), String> {
    // Resfriamento pos-teto continuo (item 12): suspender
    // de novo na hora nao vale; restaurar sempre vale.
    if suspender {
        let bloqueado = estado_suspensao().bloqueado_ate(janela);
        if let Some(ate) = bloqueado {
            if std::time::Instant::now() < ate {
                return Err(
                    "atalhos ficaram suspensos por muito tempo e foram restaurados; espere um pouco antes de capturar de novo"
                        .to_string());
            }
        }
    }
    let (geracao, aplicar_agora) = {
        let mut estado = estado_suspensao();
        // Idempotente: ja contribuindo (renova o prazo) ou ja
        // fora, sem pendente contrario — sem custo de rate/
        // orcamento e sem esperar.
        let contribuindo = estado.contribuicao(janela).is_some();
        if contribuindo == suspender
            && estado.pendente(janela).is_none()
            // Suspender so e idempotente com o edge ja
            // aplicado; contribuicao posta com sincronizacao
            // ainda na fila espera ela (contrato do item 12).
            && (!suspender || estado.suspenso)
        {
            if suspender {
                // Renovacao respeita o teto continuo
                // (item 12): nao estende alem dele. No teto,
                // restaura de verdade + resfriamento e avisa
                // (nunca Ok com edge suspenso orfao).
                let agora = std::time::Instant::now();
                let desde = estado.desde(janela).unwrap_or(agora);
                match prazo_suspensao(agora, desde) {
                    Some(prazo) => {
                        estado.definir_desde(janela, Some(desde));
                        estado.definir_contribuicao(
                            janela, Some(prazo));
                        drop(estado);
                        SUSPENSAO_MUDOU.notify_all();
                        garantir_vigia_suspensao(app);
                    }
                    None => {
                        estado.limpar_janela(janela);
                        estado.definir_bloqueado_ate(janela, Some(
                            agora + std::time::Duration::from_secs(
                                SUSPENSAO_RESFRIAMENTO_SECS)));
                        drop(estado);
                        SUSPENSAO_MUDOU.notify_all();
                        let _ = sincronizar_suspensao(
                            app, "teto continuo de suspensao");
                        return Err(
                            "atalhos ficaram suspensos por muito tempo e foram restaurados; espere um pouco antes de capturar de novo"
                                .to_string());
                    }
                }
            }
            return Ok(());
        }
        estado.maior_gen_pedido =
            estado.maior_gen_pedido.wrapping_add(1);
        let geracao = estado.maior_gen_pedido;
        let agora = std::time::Instant::now();
        let janela_livre = estado.pendente_main.is_none()
            && estado.pendente_config.is_none()
            && estado.espera_transicao(agora).is_zero();
        if janela_livre {
            estado.ultimo_aplicado = Some(agora);
            let _ = estado.consumir_ficha(agora);
            estado.aplicando_gen = Some(geracao);
            (geracao, true)
        } else {
            // Substituido o pendente anterior da janela: quem
            // esperava ele acorda como substituido.
            estado.cancelar_pendente(janela);
            estado.definir_pendente(janela, Some((suspender, geracao)));
            (geracao, false)
        }
    };
    if aplicar_agora {
        let resultado = aplicar_contribuicao_suspensao(
            app, janela, suspender, "captura na tela");
        let mut estado = estado_suspensao();
        estado.aplicando_gen = None;
        estado.aplicada_gen = estado.aplicada_gen.max(geracao);
        estado.resultado = Some((geracao, resultado.clone()));
        drop(estado);
        SUSPENSAO_MUDOU.notify_all();
        return resultado;
    }
    garantir_trabalhador_suspensao(app);
    SUSPENSAO_MUDOU.notify_all();
    let prazo = std::time::Instant::now()
        + std::time::Duration::from_secs(3);
    let mut estado = estado_suspensao();
    loop {
        if estado.aplicada_gen >= geracao {
            return match &estado.resultado {
                Some((gen, resultado)) if *gen == geracao => {
                    resultado.clone()
                }
                // Substituida/cancelada por pedido mais novo ou
                // pelo fechar da janela: nao aplicou por cima.
                _ => Ok(()),
            };
        }
        let agora = std::time::Instant::now();
        if agora >= prazo {
            if estado.pendente(janela)
                == Some((suspender, geracao))
            {
                // Item 12: timeout cancela — Err honesto, a
                // transicao nao aplica depois.
                estado.cancelar_pendente(janela);
                drop(estado);
                SUSPENSAO_MUDOU.notify_all();
                log_diag(app,
                    "transicao de suspensao de atalhos cancelada pelo timeout (nao aplicada)");
                return Err(
                    "suspender/restaurar atalhos demorou demais e nao foi aplicado; tente de novo"
                        .to_string());
            }
            if estado.aplicando_gen == Some(geracao)
                && agora < prazo + std::time::Duration::from_secs(7)
            {
                // Ja aplicando (plugin/dispatch): espera o
                // resultado em vez de fingir que cancelou.
                let (nova, _) = SUSPENSAO_MUDOU
                    .wait_timeout(estado,
                        std::time::Duration::from_millis(250))
                    .unwrap_or_else(|e| e.into_inner());
                estado = nova;
                continue;
            }
            log_diag(app,
                "transicao de suspensao de atalhos demorou alem do teto aplicando; ela ainda pode concluir");
            return Err(
                "suspender/restaurar atalhos demorou demais; confira o estado e tente de novo"
                    .to_string());
        }
        let resta = prazo.saturating_duration_since(agora);
        let (nova, _) = SUSPENSAO_MUDOU
            .wait_timeout(estado, resta)
            .unwrap_or_else(|e| e.into_inner());
        estado = nova;
    }
}

/// Pedido ja satisfeito/coalescivel (frente C item 12):
/// rajada identica nao ocupa thread do spawn_blocking
/// esperando — estado ja valendo (com prazo folgado, p/
/// renovacao de verdade nao se perder) ou pendente igual
/// ja na fila (o trabalhador aplica o estado final).
fn suspensao_pedido_coalescivel(janela: &str, suspender: bool) -> bool {
    let estado = estado_suspensao();
    if estado.pendente(janela)
        .map(|(s, _)| s == suspender).unwrap_or(false)
    {
        return true;
    }
    let contribuindo = estado.contribuicao(janela).is_some();
    if contribuindo != suspender
        || estado.pendente(janela).is_some()
        || (suspender && !estado.suspenso)
    {
        return false;
    }
    if !suspender {
        return true;
    }
    // Suspenso valendo: so coalesce se o prazo ainda esta
    // folgado (>60s); perto de vencer, a renovacao roda.
    estado.contribuicao(janela)
        .map(|prazo| prazo.saturating_duration_since(
            std::time::Instant::now())
            > std::time::Duration::from_secs(60))
        .unwrap_or(false)
}

/// Comando p/ a tela (configuracoes local ou pagina do
/// servidor salvo): invoke("suspender_atalhos_globais",
/// { suspender: true|false }). True ao comecar a captura de
/// tecla/botao ou focar o campo de endereco; false ao
/// terminar/cancelar/desfocar. A contribuicao e da JANELA
/// chamadora (item 11). Restaurar devolve Err se algum
/// atalho nao registrou (mostrar na tela).
#[tauri::command]
async fn suspender_atalhos_globais(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    suspender: bool,
) -> Result<(), String> {
    if somente_tela_local(&window, &request).is_err() {
        pagina_do_servidor_salvo(&app, &window, &request)?;
        renovar_prova_voz();
    }
    let janela: &'static str = if window.label() == "config" {
        "config"
    } else {
        "main"
    };
    // Item 12: idempotente/coalescivel responde sem ocupar
    // thread; transicao de verdade segue o caminho normal.
    if suspensao_pedido_coalescivel(janela, suspender) {
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || {
        pedir_suspensao_atalhos(&app, janela, suspender)
    })
        .await
        .map_err(|e| format!("suspender/restaurar atalhos falhou: {e}"))?
}

/// Injeta um evento na página do FST (janela principal).
/// Devolve se o eval foi aceito (pos-2.37.1 frente B
/// itens 9/35: quem precisa confirmar/avisar confere).
fn dispatch_to_page(app: &AppHandle, js: &str) -> bool {
    // Item 75: sem log por evento (PTT apertar/soltar enchia o log e
    // fazia I/O no caminho do atalho); so falha fica registrada.
    match app.get_webview_window("main") {
        Some(window) => match window.eval(js) {
            Ok(()) => true,
            Err(e) => {
                log_diag(app, &format!("dispatch para a página falhou: {e}"));
                false
            }
        },
        None => {
            log_diag(app, "dispatch: janela principal não encontrada");
            false
        }
    }
}

/// Acao de voz pela bandeja (item 35 frente B): sem pagina
/// do servidor na janela principal (tela local, principal
/// destruida), Mutar/Ensurdecer era clique morto em
/// silencio. Agora abre a janela e avisa; com pagina,
/// despacha e falha de eval tambem avisa.
static ITEM_BANDEJA_MUTAR: Mutex<Option<MenuItem<tauri::Wry>>> =
    Mutex::new(None);
static ITEM_BANDEJA_ENSURDECER: Mutex<Option<MenuItem<tauri::Wry>>> =
    Mutex::new(None);
/// Estado de voz mostrado na bandeja (2.40.10): igual ao
/// Discord, o icone ganha selo vermelho com microfone
/// riscado (mutado) ou fone riscado (ensurdecido, que
/// manda quando os dois). Fora de voz volta ao normal.
static BANDEJA_VOZ_ESTADO: Mutex<(Option<bool>, Option<bool>)> =
    Mutex::new((None, None));

/// Desenha o selo sobre o RGBA do icone (puro, testavel).
/// Sem mute/deafen devolve o original intacto.
fn icone_bandeja_com_estado(
    rgba: &[u8], largura: u32, altura: u32,
    muted: Option<bool>, deafened: Option<bool>,
) -> Vec<u8> {
    let mut saida = rgba.to_vec();
    let ensurdecido = deafened == Some(true);
    if !ensurdecido && muted != Some(true) {
        return saida;
    }
    let (w, h) = (largura as f32, altura as f32);
    if w < 16.0 || h < 16.0 || saida.len() < (largura * altura * 4) as usize {
        return saida;
    }
    let cx = w * 0.71;
    let cy = h * 0.71;
    let r = w.min(h) * 0.27;
    let pintar = |saida: &mut Vec<u8>, x: i32, y: i32, cor: [u8; 4]| {
        if x >= 0 && y >= 0 && (x as u32) < largura && (y as u32) < altura {
            let i = ((y as u32 * largura + x as u32) * 4) as usize;
            saida[i..i + 4].copy_from_slice(&cor);
        }
    };
    let vermelho = [237u8, 66, 69, 255];
    let branco = [255u8, 255, 255, 255];
    // Selo: circulo vermelho com anel branco de separacao.
    for y in 0..altura as i32 {
        for x in 0..largura as i32 {
            let d = ((x as f32 + 0.5 - cx).powi(2)
                + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            if d <= r {
                pintar(&mut saida, x, y, vermelho);
            } else if d <= r * 1.14 {
                pintar(&mut saida, x, y, branco);
            }
        }
    }
    // Segmento grosso (distancia ponto-segmento).
    let segmento = |saida: &mut Vec<u8>,
                    x1: f32, y1: f32, x2: f32, y2: f32,
                    espessura: f32, cor: [u8; 4]| {
        let (dx, dy) = (x2 - x1, y2 - y1);
        let comp2 = dx * dx + dy * dy;
        for y in 0..altura as i32 {
            for x in 0..largura as i32 {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let t = if comp2 > 0.0 {
                    (((px - x1) * dx + (py - y1) * dy) / comp2)
                        .clamp(0.0, 1.0)
                } else { 0.0 };
                let d = ((px - (x1 + t * dx)).powi(2)
                    + (py - (y1 + t * dy)).powi(2)).sqrt();
                if d <= espessura {
                    pintar(saida, x, y, cor);
                }
            }
        }
    };
    let u = r / 10.0; // unidade do desenho dentro do selo
    if ensurdecido {
        // Fone: arco + duas almofadas.
        for y in 0..altura as i32 {
            for x in 0..largura as i32 {
                let (px, py) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let d = (px * px + py * py).sqrt();
                if py <= u * 1.5 && (d - u * 5.2).abs() <= u * 1.15 {
                    pintar(&mut saida, x, y, branco);
                }
                let almofada = |lado: f32| {
                    (px - lado * u * 5.2).abs() <= u * 1.7
                        && (py - u * 2.6).abs() <= u * 3.0
                };
                if almofada(-1.0) || almofada(1.0) {
                    pintar(&mut saida, x, y, branco);
                }
            }
        }
    } else {
        // Microfone: capsula + arco de suporte + haste.
        for y in 0..altura as i32 {
            for x in 0..largura as i32 {
                let (px, py) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
                let capsula = px.abs() <= u * 2.1
                    && py >= -u * 5.6 && py <= u * 0.8;
                let d = (px * px + (py - u * 0.4).powi(2)).sqrt();
                let arco = py >= u * 0.4 && (d - u * 4.4).abs() <= u * 1.1;
                if capsula || arco {
                    pintar(&mut saida, x, y, branco);
                }
            }
        }
        segmento(&mut saida, cx, cy + u * 4.6, cx, cy + u * 6.6, u * 1.1, branco);
    }
    // Risco diagonal por cima do desenho.
    segmento(&mut saida,
        cx - u * 6.4, cy + u * 6.4, cx + u * 6.4, cy - u * 6.4,
        u * 1.35, branco);
    saida
}

/// Aplica o icone da bandeja conforme mute/deafen (so
/// quando muda; heartbeat repetido nao redesenha).
fn aplicar_icone_bandeja_voz(
    app: &AppHandle, muted: Option<bool>, deafened: Option<bool>,
) {
    {
        let mut estado = BANDEJA_VOZ_ESTADO
            .lock().unwrap_or_else(|e| e.into_inner());
        if *estado == (muted, deafened) {
            return;
        }
        *estado = (muted, deafened);
    }
    let Some(tray) = app.tray_by_id("fst-tray") else { return };
    let Some(base) = app.default_window_icon() else { return };
    let rgba = icone_bandeja_com_estado(
        base.rgba(), base.width(), base.height(), muted, deafened);
    let icone = tauri::image::Image::new_owned(
        rgba, base.width(), base.height());
    if let Err(e) = tray.set_icon(Some(icone)) {
        log_diag_limitado(app, "icone-bandeja-voz",
            &format!("icone da bandeja (mute/deafen) nao aplicado: {e}"));
    }
}

fn atualizar_rotulos_bandeja_voz(
    muted: Option<bool>, deafened: Option<bool>,
) {
    if let Some(item) = ITEM_BANDEJA_MUTAR
        .lock().unwrap_or_else(|e| e.into_inner()).as_ref()
    {
        let _ = item.set_text(match muted {
            Some(true) => "Desmutar microfone",
            Some(false) => "Mutar microfone",
            None => "Mutar / desmutar",
        });
    }
    if let Some(item) = ITEM_BANDEJA_ENSURDECER
        .lock().unwrap_or_else(|e| e.into_inner()).as_ref()
    {
        let _ = item.set_text(match deafened {
            Some(true) => "Desensurdecer",
            Some(false) => "Ensurdecer",
            None => "Ensurdecer / desensurdecer",
        });
    }
}

fn acao_voz_bandeja(app: &AppHandle, evento: &str, rotulo: &str) {
    let na_pagina = app.get_webview_window("main")
        .and_then(|w| w.url().ok())
        .map(|url| {
            !url_local_do_app(&url)
                && server_url_do_app(app).trim()
                    .parse::<tauri::Url>()
                    .map(|salvo| mesma_origem(&url, &salvo))
                    .unwrap_or(false)
        })
        .unwrap_or(false);
    // 2.40.0 item 31: fora de voz nao alterna "no escuro"
    // p/ surpreender na proxima call.
    if na_pagina && em_voz() != Some(true) {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder()
            .title("FST — fora de voz")
            .body(format!(
                "{rotulo} só funciona dentro de uma sala de voz. Entre numa sala e tente de novo."))
            .show();
        return;
    }
    if !na_pagina {
        log_diag(app, &format!(
            "{rotulo} pela bandeja sem pagina do servidor aberta; abrindo a janela"));
        show_main(app);
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder()
            .title("FST — ainda não conectado")
            .body(format!(
                "{rotulo} só funciona com o FST conectado. Abra a janela, conecte e tente de novo."))
            .show();
        return;
    }
    if !dispatch_to_page(app, &format!(
        "window.dispatchEvent(new CustomEvent('{evento}'))"))
    {
        use tauri_plugin_notification::NotificationExt;
        let _ = app.notification().builder()
            .title("FST — ação não chegou à página")
            .body(format!(
                "Não consegui {rotulo} agora. Abra a janela do FST e tente de novo."))
            .show();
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
/// PTT de teclado EMPACOTADO (pos-2.36.0 item 7, igual ao
/// mouse): (geracao << 1) | apertado. Antes era um bool sem
/// geracao: um "apertou" enfileirado no plugin e processado
/// DEPOIS do soltar preventivo (troca de tecla/suspensao)
/// reapertava o microfone e o "soltou" da tecla antiga nunca
/// chegava — mic aberto ate sair da voz. O handler captura a
/// geracao ao entrar e descarta apertou de geracao velha; o
/// vigia fisico abaixo cobre o apertou que so entra no
/// handler depois do preventivo (tecla ja solta no fisico).
static PTT_TECLA_ESTADO: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// VK da tecla do PTT vigente (0 = sem tecla/ilegivel).
static PTT_TECLA_VK: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);
static PTT_TECLA_APERTADO_DESDE: Mutex<Option<std::time::Instant>> = Mutex::new(None);
static PTT_TECLA_ESPERA: Mutex<()> = Mutex::new(());
static PTT_TECLA_MUDOU: std::sync::Condvar = std::sync::Condvar::new();
static PTT_TECLA_VIGIA_INICIADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn ptt_tecla_apertado() -> bool {
    PTT_TECLA_ESTADO.load(std::sync::atomic::Ordering::SeqCst) & 1 == 1
}
fn ptt_tecla_geracao() -> u64 {
    PTT_TECLA_ESTADO.load(std::sync::atomic::Ordering::SeqCst) >> 1
}
/// Transicao do handler (sob PTT_DISPATCH_TRAVA): devolve se
/// mudou (dedupe de auto-repeat, item 86).
fn ptt_tecla_transicao(pressed: bool) -> bool {
    let estado = PTT_TECLA_ESTADO.load(std::sync::atomic::Ordering::SeqCst);
    if (estado & 1 == 1) == pressed {
        return false;
    }
    PTT_TECLA_ESTADO.store(
        (estado & !1) | u64::from(pressed),
        std::sync::atomic::Ordering::SeqCst,
    );
    *PTT_TECLA_APERTADO_DESDE
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = if pressed {
        Some(std::time::Instant::now())
    } else {
        None
    };
    PTT_TECLA_MUDOU.notify_all();
    true
}
/// Soltar preventivo do teclado: geracao nova + apertado
/// zerado no mesmo passo (sob PTT_DISPATCH_TRAVA).
fn ptt_tecla_soltar_geracao() {
    let _ = PTT_TECLA_ESTADO.fetch_update(
        std::sync::atomic::Ordering::SeqCst,
        std::sync::atomic::Ordering::SeqCst,
        |estado| Some(((estado >> 1).wrapping_add(1)) << 1),
    );
    *PTT_TECLA_APERTADO_DESDE
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = None;
    PTT_TECLA_MUDOU.notify_all();
}

/// Tecla do PTT fisicamente apertada agora? None = sem
/// VK/plataforma sem a conferencia (vigia nao decide).
#[cfg(windows)]
fn ptt_tecla_fisica_apertada() -> Option<bool> {
    extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
    }
    let vk = PTT_TECLA_VK.load(std::sync::atomic::Ordering::SeqCst);
    if vk == 0 {
        return None;
    }
    Some(unsafe { GetAsyncKeyState(vk) } & (0x8000u16 as i16) != 0)
}
#[cfg(not(windows))]
fn ptt_tecla_fisica_apertada() -> Option<bool> {
    None
}

/// Vigia UNICO do PTT de teclado (item 7): estado apertado com
/// a tecla fisica ja solta ha 2s+ = "soltou" perdido (troca de
/// tecla, suspensao, evento velho reapertando) — solta em
/// segundos em vez de mic aberto p/ sempre. Dorme no condvar;
/// acordado a cada transicao, com teto de espera p/ wakeup
/// perdido nao prender o vigia.
fn garantir_vigia_ptt_tecla(app: &AppHandle) {
    if PTT_TECLA_VIGIA_INICIADO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        {
            let espera = if ptt_tecla_apertado() {
                std::time::Duration::from_secs(1)
            } else {
                std::time::Duration::from_secs(30)
            };
            let trava = PTT_TECLA_ESPERA.lock().unwrap_or_else(|e| e.into_inner());
            let _ = PTT_TECLA_MUDOU
                .wait_timeout(trava, espera)
                .unwrap_or_else(|e| e.into_inner());
        }
        let apertado_ha = PTT_TECLA_APERTADO_DESDE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map(|desde| desde.elapsed().as_secs())
            .unwrap_or(0);
        // 2.40.0 item 32: teto de apertado continuo igual
        // ao mouse (10 min) — tecla fisicamente presa nao
        // mantem o mic aberto p/ sempre.
        if ptt_tecla_apertado() && apertado_ha >= 10 * 60 {
            soltar_ptt_preventivo_fonte(
                &app,
                "tecla do PTT apertada alem do teto (presa?)",
                FontePtt::Tecla,
            );
        } else if vigia_deve_soltar_ptt(
            ptt_tecla_apertado(),
            apertado_ha,
            ptt_tecla_fisica_apertada(),
        ) {
            soltar_ptt_preventivo_fonte(
                &app,
                "tecla do PTT fisica solta com estado apertado (soltou perdido)",
                FontePtt::Tecla,
            );
        }
    });
}

/// Estado do PTT na pagina (item 20 + pos-2.37.1 frente B
/// item 9): teclado e mouse sao DUAS fontes do mesmo
/// apertar-para-falar — quem vai p/ a pagina e o OU das
/// duas. Antes o estado trocava ANTES do eval e falha so
/// logava: "soltou" perdido deixava a pagina falando, e
/// recarregar com a tecla segurada nao re-sincronizava.
/// Agora desejado x confirmado pela pagina (comando
/// confirmar_ptt_pagina com seq): sem confirmacao, o vigia
/// reenvia com espera crescente; pagina que (re)carrega e
/// heartbeat de voz reaplicam o desejado.
struct PttPagina {
    desejado: bool,
    confirmado: Option<bool>,
    seq: u64,
    tentativas: u32,
    ultimo_envio: Option<std::time::Instant>,
    desistiu_logado: bool,
}
static PTT_PAGINA: Mutex<PttPagina> = Mutex::new(PttPagina {
    desejado: false,
    confirmado: Some(false),
    seq: 0,
    tentativas: 0,
    ultimo_envio: None,
    desistiu_logado: false,
});
static PTT_PAGINA_MUDOU: std::sync::Condvar = std::sync::Condvar::new();
static PTT_PAGINA_VIGIA_INICIADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Reenvios sem confirmacao antes de desistir ate a
/// proxima reconciliacao (carga da pagina/heartbeat):
/// pagina antiga sem ack nao recebe eval p/ sempre.
const PTT_PAGINA_TETO_TENTATIVAS: u32 = 6;

fn ptt_combinado(tecla: bool, mouse: bool) -> bool {
    tecla || mouse
}

/// Espera antes do reenvio n (pura p/ teste): 300ms
/// dobrando, teto 5s.
#[allow(dead_code)]
fn espera_reenvio_ptt_pagina(tentativas: u32) -> u64 {
    300u64
        .saturating_mul(1u64 << tentativas.min(4))
        .min(5000)
}

/// Precisa (re)enviar o desejado p/ a pagina? (pura)
#[allow(dead_code)]
fn decidir_reenvio_ptt_pagina(
    desejado: bool,
    confirmado: Option<bool>,
    tentativas: u32,
    ms_desde_ultimo_envio: Option<u64>,
) -> bool {
    if confirmado == Some(desejado) {
        return false;
    }
    if tentativas >= PTT_PAGINA_TETO_TENTATIVAS {
        return false;
    }
    match ms_desde_ultimo_envio {
        None => true,
        Some(ms) => ms >= espera_reenvio_ptt_pagina(tentativas),
    }
}

/// Envia o desejado atual (com seq p/ a pagina confirmar).
/// Exige PTT_DISPATCH_TRAVA de quem chama. Registra a
/// tentativa mesmo se o eval falhar — o vigia reenvia.
fn enviar_ptt_pagina_com_trava(app: &AppHandle) {
    let (desejado, seq) = {
        let mut estado = PTT_PAGINA.lock().unwrap_or_else(|e| e.into_inner());
        estado.tentativas = estado.tentativas.saturating_add(1);
        estado.ultimo_envio = Some(std::time::Instant::now());
        (estado.desejado, estado.seq)
    };
    dispatch_to_page(
        app,
        &format!(
            "window.dispatchEvent(new CustomEvent('fst-global-ptt', {{ detail: {{ pressed: {desejado}, seq: {seq} }} }}))"
        ),
    );
    PTT_PAGINA_MUDOU.notify_all();
}

/// Vigia UNICO de confirmacao do PTT (item 9): dorme no
/// condvar; desejado sem confirmacao reenvia no prazo da
/// espera crescente, sob a trava de dispatch e reconferindo
/// o seq (transicao nova nao e atropelada por reenvio velho).
fn garantir_vigia_ptt_pagina(app: &AppHandle) {
    if PTT_PAGINA_VIGIA_INICIADO
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || loop {
        let seq_reenviar = {
            let mut estado =
                PTT_PAGINA.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let ms = estado.ultimo_envio
                    .map(|t| t.elapsed().as_millis() as u64);
                if decidir_reenvio_ptt_pagina(
                    estado.desejado, estado.confirmado,
                    estado.tentativas, ms)
                {
                    break Some(estado.seq);
                }
                if estado.confirmado != Some(estado.desejado)
                    && estado.tentativas >= PTT_PAGINA_TETO_TENTATIVAS
                    && !estado.desistiu_logado
                {
                    estado.desistiu_logado = true;
                    log_diag(&app, &format!(
                        "PTT na pagina sem confirmacao apos {} envios (desejado={}); reaplico ao recarregar a pagina ou no heartbeat de voz",
                        estado.tentativas, estado.desejado));
                }
                let espera = if estado.confirmado
                    == Some(estado.desejado)
                {
                    std::time::Duration::from_secs(30)
                } else {
                    std::time::Duration::from_millis(
                        espera_reenvio_ptt_pagina(estado.tentativas))
                };
                estado = PTT_PAGINA_MUDOU
                    .wait_timeout(estado, espera)
                    .unwrap_or_else(|e| e.into_inner()).0;
            }
        };
        if let Some(seq) = seq_reenviar {
            let _trava = PTT_DISPATCH_TRAVA
                .lock().unwrap_or_else(|e| e.into_inner());
            let ainda = {
                let estado =
                    PTT_PAGINA.lock().unwrap_or_else(|e| e.into_inner());
                estado.seq == seq
                    && estado.confirmado != Some(estado.desejado)
            };
            if ainda {
                enviar_ptt_pagina_com_trava(&app);
            }
        }
    });
}

/// Reconciliacao forcada (item 9): pagina (re)carregou ou
/// heartbeat provou pagina viva — confirmado volta a
/// desconhecido e o desejado reaplica ja (tecla segurada
/// durante o reload volta a falar; solto limpa pagina que
/// ficou falando). Sem mudanca se ja confirmado igual e
/// nao forcado.
fn reaplicar_ptt_pagina(app: &AppHandle, forcado: bool) {
    {
        let mut estado = PTT_PAGINA.lock().unwrap_or_else(|e| e.into_inner());
        if !forcado && estado.confirmado == Some(estado.desejado) {
            return;
        }
        estado.confirmado = None;
        estado.tentativas = 0;
        estado.ultimo_envio = None;
        estado.desistiu_logado = false;
        estado.seq = estado.seq.wrapping_add(1);
    }
    garantir_vigia_ptt_pagina(app);
    PTT_PAGINA_MUDOU.notify_all();
}

/// Confirmacao da pagina (comando confirmar_ptt_pagina):
/// so o seq atual confirma; ack velho nao confirma estado
/// novo.
fn confirmar_ptt_pagina_estado(pressed: bool, seq: u64) {
    let mut estado = PTT_PAGINA.lock().unwrap_or_else(|e| e.into_inner());
    if seq == estado.seq && pressed == estado.desejado {
        estado.confirmado = Some(pressed);
        estado.tentativas = 0;
        estado.desistiu_logado = false;
        drop(estado);
        PTT_PAGINA_MUDOU.notify_all();
    }
}

/// Atualiza o desejado (OU das fontes) e envia na transicao
/// ou se o confirmado diverge. Exige PTT_DISPATCH_TRAVA.
fn sincronizar_ptt_pagina_com_trava(app: &AppHandle) {
    let combinado = ptt_combinado(ptt_tecla_apertado(), ptt_mouse_apertado());
    let enviar = {
        let mut estado = PTT_PAGINA.lock().unwrap_or_else(|e| e.into_inner());
        if estado.desejado != combinado {
            estado.desejado = combinado;
            estado.seq = estado.seq.wrapping_add(1);
            estado.tentativas = 0;
            estado.ultimo_envio = None;
            estado.desistiu_logado = false;
            true
        } else {
            estado.confirmado != Some(combinado)
                && estado.tentativas == 0
        }
    };
    garantir_vigia_ptt_pagina(app);
    if enviar {
        enviar_ptt_pagina_com_trava(app);
    } else {
        PTT_PAGINA_MUDOU.notify_all();
    }
}

/// Fonte do PTT p/ soltar preventivo (pos-2.37.1 frente B
/// item 18): hook que morre/troca de botao com a TECLA
/// segurada matava as duas fontes e o mic fechava ate
/// soltar/reapertar a tecla. Soltar so a fonte afetada; a
/// outra segurada mantem o combinado apertado.
#[derive(Clone, Copy, PartialEq, Eq)]
enum FontePtt {
    Tecla,
    Mouse,
    Ambas,
}

fn soltar_ptt_preventivo(app: &AppHandle, motivo: &str) {
    soltar_ptt_preventivo_fonte(app, motivo, FontePtt::Ambas);
}

fn soltar_ptt_preventivo_fonte(
    app: &AppHandle, motivo: &str, fonte: FontePtt,
) {
    let _trava = PTT_DISPATCH_TRAVA.lock().unwrap_or_else(|e| e.into_inner());
    // Geracao nova da fonte afetada (item 7): apertou
    // enfileirado de antes deste soltar nao reaperta depois.
    if matches!(fonte, FontePtt::Tecla | FontePtt::Ambas) {
        ptt_tecla_soltar_geracao();
    }
    if matches!(fonte, FontePtt::Mouse | FontePtt::Ambas) {
        ptt_mouse_soltar_geracao();
        *PTT_MOUSE_APERTADO_DESDE
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }
    log_diag(app, &format!(
        "PTT solto preventivamente ({motivo}; fonte: {})",
        match fonte {
            FontePtt::Tecla => "tecla",
            FontePtt::Mouse => "mouse",
            FontePtt::Ambas => "tecla+mouse",
        }));
    // Combinado recalculado: outra fonte segurada mantem
    // apertado (item 18); solto de verdade envia o false
    // com confirmacao/retry (item 9).
    sincronizar_ptt_pagina_com_trava(app);
    // Mesmo sem transicao (ja estava solto), a pagina pode
    // estar falando por um soltar perdido anterior: forca
    // reconciliacao se o confirmado nao e o desejado.
    let divergente = {
        let estado = PTT_PAGINA.lock().unwrap_or_else(|e| e.into_inner());
        estado.confirmado != Some(estado.desejado)
    };
    if divergente {
        reaplicar_ptt_pagina(app, false);
    }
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

/// Evento de tecla global ja filtrado pelo hook observador
/// (2.40.0 itens 1/2): mesma semantica do handler antigo
/// do plugin (epoca/geracao/suspensao/dedupe), sem consumir
/// a tecla. Roda na thread processadora, nunca no callback.
fn tratar_tecla_global(app: &AppHandle, vk: i32, pressed: bool) {
    use std::sync::atomic::Ordering;
    let epoca_entrada = ATALHOS_EPOCA.load(Ordering::SeqCst);
    let geracao_entrada = ptt_tecla_geracao();
    if ATALHOS_SUSPENSOS.load(Ordering::SeqCst) {
        // Soltar durante a captura ainda fecha o PTT.
        if !pressed && vk == ATALHO_VK_PTT.load(Ordering::SeqCst)
            && vk != 0 && ptt_tecla_apertado()
        {
            let _trava = PTT_DISPATCH_TRAVA
                .lock().unwrap_or_else(|e| e.into_inner());
            if ptt_tecla_transicao(false) {
                sincronizar_ptt_pagina_com_trava(app);
            }
        }
        return;
    }
    let vk_ptt = ATALHO_VK_PTT.load(Ordering::SeqCst);
    let vk_mutar = ATALHO_VK_MUTAR.load(Ordering::SeqCst);
    let vk_ensurdecer = ATALHO_VK_ENSURDECER.load(Ordering::SeqCst);
    let _trava = PTT_DISPATCH_TRAVA
        .lock().unwrap_or_else(|e| e.into_inner());
    if ATALHOS_EPOCA.load(Ordering::SeqCst) != epoca_entrada
        || ATALHOS_SUSPENSOS.load(Ordering::SeqCst)
    {
        return;
    }
    if vk != 0 && vk == vk_ptt {
        if pressed && geracao_entrada != ptt_tecla_geracao() {
            return;
        }
        if !ptt_tecla_transicao(pressed) {
            return;
        }
        if pressed {
            renovar_prova_voz();
            garantir_vigia_ptt_tecla(app);
        }
        sincronizar_ptt_pagina_com_trava(app);
    } else if vk != 0 && vk == vk_mutar {
        if toggle_global_aceito(&TOGGLE_MUTAR, pressed) {
            renovar_prova_voz();
            dispatch_to_page(
                app,
                "window.dispatchEvent(new CustomEvent('fst-global-mute'))",
            );
        }
    } else if vk != 0 && vk == vk_ensurdecer {
        if toggle_global_aceito(&TOGGLE_ENSURDECER, pressed) {
            renovar_prova_voz();
            dispatch_to_page(
                app,
                "window.dispatchEvent(new CustomEvent('fst-global-deafen'))",
            );
        }
    }
}

/// Hook de teclado observador (WH_KEYBOARD_LL): so existe
/// com alguma tecla valendo; callback instantaneo, ignora
/// injetado, enfileira (vk, pressed) e SEMPRE chama o
/// proximo hook — a tecla nunca e consumida.
#[cfg(windows)]
static TECLADO_TX: std::sync::OnceLock<
    std::sync::mpsc::SyncSender<(i32, bool)>,
> = std::sync::OnceLock::new();
#[cfg(windows)]
static TECLADO_DESEJADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static TECLADO_TRAVA: Mutex<()> = Mutex::new(());
#[cfg(windows)]
static TECLADO_ACORDAR: std::sync::Condvar = std::sync::Condvar::new();
#[cfg(windows)]
static TECLADO_THREAD_ID: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
#[cfg(windows)]
static TECLADO_GERENTE_INICIADA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
const WM_FST_PARAR_HOOK_TECLADO: u32 = 0x8000 + 0x466;

#[cfg(windows)]
fn hook_teclado_necessario() -> bool {
    use std::sync::atomic::Ordering;
    ATALHO_VK_PTT.load(Ordering::SeqCst) != 0
        || ATALHO_VK_MUTAR.load(Ordering::SeqCst) != 0
        || ATALHO_VK_ENSURDECER.load(Ordering::SeqCst) != 0
}

#[cfg(windows)]
fn sincronizar_hook_teclado(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    let _ = APP_GLOBAL.set(app.clone());
    let desejado = hook_teclado_necessario();
    {
        let _trava = TECLADO_TRAVA
            .lock().unwrap_or_else(|e| e.into_inner());
        TECLADO_DESEJADO.store(desejado, Ordering::SeqCst);
        TECLADO_ACORDAR.notify_all();
    }
    if desejado {
        iniciar_hook_teclado(app);
    } else {
        let tid = TECLADO_THREAD_ID.load(Ordering::SeqCst);
        if tid != 0 {
            use windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
            unsafe {
                PostThreadMessageW(
                    tid, WM_FST_PARAR_HOOK_TECLADO, 0, 0);
            }
        }
        // Sem tecla valendo, PTT nao fica apertado orfao.
        if ptt_tecla_apertado() {
            soltar_ptt_preventivo_fonte(
                app, "sem atalho de teclado valendo",
                FontePtt::Tecla);
        }
    }
}

#[cfg(windows)]
unsafe extern "system" fn teclado_hook_proc(
    code: i32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use std::sync::atomic::Ordering;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    if code >= 0 {
        let info = &*(lparam as *const KBDLLHOOKSTRUCT);
        // LLKHF_INJECTED (0x10) / LOWER_IL (0x02): sintetico
        // nao vale, igual ao mouse.
        if info.flags & 0x12 == 0 {
            let vk = info.vkCode as i32;
            let pressed = matches!(
                wparam as u32, 0x0100 | 0x0104); // KEYDOWN/SYSKEYDOWN
            let released = matches!(
                wparam as u32, 0x0101 | 0x0105); // KEYUP/SYSKEYUP
            if (pressed || released)
                && vk != 0
                && (vk == ATALHO_VK_PTT.load(Ordering::Relaxed)
                    || vk == ATALHO_VK_MUTAR.load(Ordering::Relaxed)
                    || vk == ATALHO_VK_ENSURDECER
                        .load(Ordering::Relaxed))
            {
                if let Some(tx) = TECLADO_TX.get() {
                    let _ = tx.try_send((vk, pressed));
                }
            }
        }
    }
    // NUNCA consome: a tecla segue p/ o programa em foco.
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

#[cfg(windows)]
fn iniciar_hook_teclado(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    let _ = APP_GLOBAL.set(app.clone());
    let (tx, rx) = std::sync::mpsc::sync_channel::<(i32, bool)>(64);
    if TECLADO_TX.set(tx).is_ok() {
        std::thread::spawn(move || {
            while let Ok((vk, pressed)) = rx.recv() {
                if let Some(app) = APP_GLOBAL.get() {
                    tratar_tecla_global(app, vk, pressed);
                }
            }
        });
    }
    {
        let _trava = TECLADO_TRAVA
            .lock().unwrap_or_else(|e| e.into_inner());
        TECLADO_DESEJADO.store(
            hook_teclado_necessario(), Ordering::SeqCst);
        TECLADO_ACORDAR.notify_all();
    }
    if TECLADO_GERENTE_INICIADA.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| unsafe {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        extern "system" {
            fn GetCurrentThreadId() -> u32;
        }
        TECLADO_THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
        loop {
            {
                let mut trava = TECLADO_TRAVA
                    .lock().unwrap_or_else(|e| e.into_inner());
                while !TECLADO_DESEJADO.load(Ordering::SeqCst) {
                    let (nova, _) = TECLADO_ACORDAR
                        .wait_timeout(
                            trava,
                            std::time::Duration::from_secs(60))
                        .unwrap_or_else(|e| e.into_inner());
                    trava = nova;
                }
            }
            let esperas = [1u64, 2, 5, 15, 60, 300];
            let mut tentativa = 0usize;
            while TECLADO_DESEJADO.load(Ordering::SeqCst) {
                let hook = SetWindowsHookExW(
                    WH_KEYBOARD_LL,
                    Some(teclado_hook_proc),
                    GetModuleHandleW(std::ptr::null()),
                    0,
                );
                if hook.is_null() {
                    let erro = GetLastError();
                    if let Some(app) = APP_GLOBAL.get() {
                        log_diag(app, &format!(
                            "FALHA ao instalar o hook observador do teclado (erro {erro})"));
                        soltar_ptt_preventivo_fonte(
                            app, "hook do teclado nao instalou",
                            FontePtt::Tecla);
                    }
                } else {
                    if let Some(app) = APP_GLOBAL.get() {
                        log_diag(app,
                            "hook observador do teclado instalado (tecla nao e consumida)");
                    }
                    let instalado_em = std::time::Instant::now();
                    let mut msg: MSG = std::mem::zeroed();
                    let mut retorno = 1;
                    let mut parada_pedida = false;
                    loop {
                        retorno = GetMessageW(
                            &mut msg, std::ptr::null_mut(), 0, 0);
                        if retorno <= 0 {
                            break;
                        }
                        if msg.message == WM_FST_PARAR_HOOK_TECLADO {
                            if !TECLADO_DESEJADO
                                .load(Ordering::SeqCst)
                            {
                                parada_pedida = true;
                                break;
                            }
                            continue;
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    UnhookWindowsHookEx(hook);
                    if parada_pedida
                        || !TECLADO_DESEJADO.load(Ordering::SeqCst)
                    {
                        if let Some(app) = APP_GLOBAL.get() {
                            log_diag(app,
                                "hook observador do teclado desinstalado (sem tecla valendo)");
                        }
                        break;
                    }
                    if instalado_em.elapsed()
                        > std::time::Duration::from_secs(60)
                    {
                        tentativa = 0;
                    }
                    if let Some(app) = APP_GLOBAL.get() {
                        log_diag(app, &format!(
                            "hook observador do teclado encerrou (GetMessageW={retorno}); vou reinstalar"));
                        soltar_ptt_preventivo_fonte(
                            app, "hook do teclado encerrou",
                            FontePtt::Tecla);
                    }
                }
                if !TECLADO_DESEJADO.load(Ordering::SeqCst) {
                    break;
                }
                let espera = esperas[tentativa.min(esperas.len() - 1)];
                tentativa = tentativa.saturating_add(1);
                let mut restante = espera.saturating_mul(2);
                while restante > 0
                    && TECLADO_DESEJADO.load(Ordering::SeqCst)
                {
                    std::thread::sleep(
                        std::time::Duration::from_millis(500));
                    restante -= 1;
                }
            }
        }
    });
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

/// Supressao do Mouse2 em voz (auditoria pos-2.35.2 item 1):
/// decide um evento fisico do botao direito e o estado
/// "apertar foi suprimido" depois dele. O soltar SEMPRE consome
/// o pendente — antes, o curto-circuito do `||` no soltar em voz
/// nunca limpava a flag e o proximo soltar fora de voz era
/// suprimido (menu de contexto nao abria uma vez). Devolve
/// (suprimir este evento, pendente depois).
#[allow(dead_code)]
fn decidir_supressao_mouse2(
    suprimir_atual: bool, pressed: bool, pendente: bool,
) -> (bool, bool) {
    if pressed {
        (suprimir_atual, pendente || suprimir_atual)
    } else {
        (suprimir_atual || pendente, false)
    }
}

/// Mensagem do hook -> (botao interno, apertado) (pos-2.36.0
/// item 15): inclui DBLCLK e nao-cliente, que o hook ignorava.
/// Janela com CS_DBLCLKS manda o segundo apertar rapido como
/// WM_*BUTTONDBLCLK em vez de DOWN (reapertar o PTT depressa
/// nao falava), e apertar/soltar sobre titulo/borda de outro
/// programa vem como WM_NC*BUTTON* (soltar na borda prendia o
/// PTT apertado). DBLCLK e apertar de verdade. xbutton = palavra
/// alta do mouseData (1=Mouse4, 2=Mouse5) p/ os laterais.
#[allow(dead_code)]
fn mapear_mensagem_mouse(msg: u32, xbutton: u32) -> (u32, bool) {
    match msg {
        // meio: cliente, nao-cliente, duplo clique
        0x0207 | 0x00A7 | 0x0209 | 0x00A9 => (1, true),
        0x0208 | 0x00A8 => (1, false),
        // direito
        0x0204 | 0x00A4 | 0x0206 | 0x00A6 => (2, true),
        0x0205 | 0x00A5 => (2, false),
        // laterais
        0x020B | 0x00AB | 0x020D | 0x00AD => (
            match xbutton {
                1 => 3,
                2 => 4,
                _ => 0,
            },
            true,
        ),
        0x020C | 0x00AC => (
            match xbutton {
                1 => 3,
                2 => 4,
                _ => 0,
            },
            false,
        ),
        _ => (0, false),
    }
}

/// Hook WH_MOUSE_LL so existe com PTT de mouse configurado
/// (item 11): a supressao do Mouse2 e subconjunto disso
/// (botao 2), entao sem botao nao ha motivo p/ callback global
/// em todo evento do mouse, movimento incluso.
#[allow(dead_code)]
fn hook_necessario(btn: u32) -> bool {
    btn != 0
}

/// Botao interno -> virtual-key do Windows p/ conferir o estado
/// FISICO no vigia (item 5): 1=meio, 2=direito, 3=voltar,
/// 4=avancar.
#[allow(dead_code)]
fn vk_do_botao_mouse(btn: u32) -> Option<i32> {
    match btn {
        1 => Some(0x04), // VK_MBUTTON
        2 => Some(0x02), // VK_RBUTTON
        3 => Some(0x05), // VK_XBUTTON1
        4 => Some(0x06), // VK_XBUTTON2
        _ => None,
    }
}

/// Vigia anti-preso (item 5): estado diz apertado, mas o botao
/// fisico ja soltou (hook removido em silencio pelo Windows) —
/// solta em segundos, sem esperar o teto de 10 min. Carencia de
/// 2s p/ nao disputar com o evento de soltar ainda na fila.
/// fisico None (sem botao/ilegivel) nao decide nada.
#[allow(dead_code)]
fn vigia_deve_soltar_ptt(
    apertado: bool, apertado_ha_secs: u64, fisico_apertado: Option<bool>,
) -> bool {
    apertado && apertado_ha_secs >= 2 && fisico_apertado == Some(false)
}

/// Reconciliacao do PTT de mouse apos fila cheia
/// (pos-2.37.0 item 23), pura p/ teste: evento descartado
/// deixava estado apertado sem relogio (vigia fisico e teto
/// nunca disparavam, pois os dois leem o relogio que so o
/// evento processado ligava) e a pagina sem o apertou.
/// Devolve (ligar relogio agora, sincronizar pagina).
/// Fisico ja solto nao sincroniza apertou (o soltar se
/// perdeu; quem resolve e o vigia/pendente), mas o relogio
/// liga p/ o vigia ter de onde contar.
#[allow(dead_code)]
fn decidir_reconciliacao_mouse(
    apertado: bool, tem_relogio: bool, fisico: Option<bool>,
) -> (bool, bool) {
    if !apertado {
        // Soltou descartado com relogio ligado: limpa e
        // sincroniza (pagina nao fica falando).
        return (false, tem_relogio);
    }
    if tem_relogio {
        return (false, false);
    }
    (true, fisico != Some(false))
}

fn aplicar_ptt_mouse(texto: &str, ptt_ativo: bool) {
    // 2.40.0 item 8: em VAD o botao nao vale nem suprime
    // Mouse2, e o hook desinstala (config preservada).
    let btn = if ptt_ativo { botao_mouse_numero(texto) } else { 0 };
    let antigo = PTT_MOUSE_BTN.swap(btn, std::sync::atomic::Ordering::SeqCst);
    // Item 1/11: sem Mouse2 configurado, nenhum "apertar
    // suprimido" fica pendente p/ consumir um soltar futuro
    // (o hook pode nem estar instalado p/ ver esse soltar).
    #[cfg(windows)]
    if btn != 2 {
        MOUSE2_SUPRIMIDO.store(false, std::sync::atomic::Ordering::SeqCst);
        MOUSE2_SOLTAR_LIVRE.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    // Trocou o botão com o antigo apertado (ou apertado bem na janela
    // entre o soltar preventivo de quem chamou e esta troca): o
    // "soltou" do botão antigo não casa mais com o novo e nunca
    // chegaria — solta agora p/ não ficar preso falando.
    if antigo != btn && ptt_mouse_apertado() {
        #[cfg(windows)]
        if let Some(app) = APP_GLOBAL.get() {
            soltar_ptt_preventivo_fonte(app, "troca do botão do mouse com ele apertado", FontePtt::Mouse);
            sincronizar_hook_mouse();
            return;
        }
        // Sem app/hook ainda (início): só zera o estado e invalida a fila.
        ptt_mouse_soltar_geracao();
        *PTT_MOUSE_APERTADO_DESDE
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = None;
    }
    // Item 11: config mudou em runtime (janelinha/pagina) — o
    // hook instala/desinstala conforme o botao novo, sem
    // esperar reiniciar o app.
    #[cfg(windows)]
    sincronizar_hook_mouse();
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
/// "Em voz" com prazo (auditoria pos-2.35.2 item 3): a pagina
/// so avisa set_voice_state nas transicoes (conferido em
/// web/app.js — nao ha heartbeat), entao um aviso de saida
/// perdido prendia a supressao do Mouse2 no sistema inteiro e
/// o adiamento de atualizacao p/ sempre. Defesa em camadas:
/// 1) heartbeat sintetizado pelo Rust (iniciar_vigia_voz pede
///    p/ a pagina reavisar o estado real a cada minuto, lendo
///    o palco de voz do DOM; sem tocar na web);
/// 2) renovacao da prova em comando da pagina e em PTT/mutar/
///    ensurdecer global (atividade de quem esta em voz);
/// 3) TTLs generosos se nada disso chegar: Mouse2 libera em
///    1h sem prova (call longa silenciosa com heartbeat vivo
///    nunca expira; sem heartbeat, o pior caso e o menu de
///    contexto voltar uma vez) e o adiamento de atualizacao
///    em 12h (instalar no meio de call real e pior que adiar;
///    12h sem nenhuma prova nao e call, e estado preso).
/// Tradeoff: comando generico da pagina (mencao etc.) renova
/// a prova mesmo se a saida se perdeu — mas o heartbeat de
/// 1 min corrige o estado logo em seguida; sem heartbeat
/// (DOM mudou), a renovacao por comando pode esticar o
/// estado preso ate os TTLs acima, nunca alem deles sem
/// atividade nova.
const VOZ_MOUSE2_TTL_SECS: u64 = 60 * 60;
const VOZ_UPDATE_TTL_SECS: u64 = 12 * 60 * 60;
/// Ultima prova de "em voz" (unix secs; 0 = nenhuma). Atomico
/// p/ o callback do hook conferir sem Mutex nem Instant.
static EM_VOZ_ULTIMA_PROVA_SECS: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);

fn agora_unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Prova vencida? Sem prova (0) conta vencida; relogio andando
/// p/ tras nao expira nada (saturating).
fn voz_prova_expirada(ultima_prova: u64, agora: u64, ttl_secs: u64) -> bool {
    ultima_prova == 0 || agora.saturating_sub(ultima_prova) > ttl_secs
}

/// Renova a prova de voz se o estado ainda esta vivo dentro
/// do TTL maior. Estado ja expirado NAO ressuscita por
/// atividade generica: so set_voice_state(true) da pagina
/// (ou o heartbeat dela) liga de novo.
fn renovar_prova_voz() {
    use std::sync::atomic::Ordering;
    if EM_VOZ_ATOMICO.load(Ordering::SeqCst)
        && !voz_prova_expirada(
            EM_VOZ_ULTIMA_PROVA_SECS.load(Ordering::SeqCst),
            agora_unix_secs(),
            VOZ_UPDATE_TTL_SECS,
        )
    {
        EM_VOZ_ULTIMA_PROVA_SECS.store(agora_unix_secs(), Ordering::SeqCst);
    }
}

/// Em voz p/ fins de suprimir o Mouse2 agora (TTL curto).
#[allow(dead_code)]
fn em_voz_para_mouse2() -> bool {
    use std::sync::atomic::Ordering;
    EM_VOZ_ATOMICO.load(Ordering::Relaxed)
        && !voz_prova_expirada(
            EM_VOZ_ULTIMA_PROVA_SECS.load(Ordering::Relaxed),
            agora_unix_secs(),
            VOZ_MOUSE2_TTL_SECS,
        )
}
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
/// Apertar do Mouse2 DURANTE a suspensao (pos-2.37.0 item
/// 25): nao foi suprimido (captura), entao o soltar dele —
/// mesmo ja fora da suspensao — tambem nao suprime. Sem
/// isto, capturar o Mouse2 comia o menu de contexto no
/// soltar, e o soltar de um apertar suprimido que caia na
/// suspensao nunca consumia o pendente (o proximo soltar
/// era suprimido sem motivo).
#[cfg(windows)]
static MOUSE2_SOLTAR_LIVRE: std::sync::atomic::AtomicBool =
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
    // Captura de atalho (item 6): botao do PTT nao dispara
    // nem suprime enquanto suspenso. Item 25: o Mouse2 ainda
    // e acompanhado suspenso — soltar consome o pendente de
    // um apertar suprimido antes da suspensao (e suprime so
    // esse soltar), e apertar suspenso marca o soltar como
    // livre p/ ele nao ser suprimido depois da restauracao.
    if code >= 0 && ATALHOS_SUSPENSOS.load(Ordering::Relaxed) {
        let xbutton = {
            let info = &*(lparam as *const MSLLHOOKSTRUCT);
            (info.mouseData >> 16) & 0xffff
        };
        let (btn, pressed) = mapear_mensagem_mouse(wparam as u32, xbutton);
        let injetado = btn != 0 && {
            let info = &*(lparam as *const MSLLHOOKSTRUCT);
            info.flags & 0x3 != 0
        };
        if btn == 2 && !injetado {
            if pressed {
                MOUSE2_SUPRIMIDO.store(false, Ordering::SeqCst);
                MOUSE2_SOLTAR_LIVRE.store(true, Ordering::SeqCst);
            } else if MOUSE2_SUPRIMIDO.swap(false, Ordering::SeqCst) {
                return 1;
            } else {
                MOUSE2_SOLTAR_LIVRE.store(false, Ordering::SeqCst);
            }
        }
        return CallNextHookEx(
            std::ptr::null_mut(), code, wparam, lparam);
    }
    if code >= 0 {
        let btn_alvo = PTT_MOUSE_BTN.load(Ordering::Relaxed);
        if btn_alvo != 0 {
            // Item 15: DBLCLK e nao-cliente tambem sao apertar/
            // soltar (ver mapear_mensagem_mouse). O botao lateral
            // vem na palavra alta do mouseData da MSLLHOOKSTRUCT
            // (lParam): 1 = voltar (Mouse4), 2 = avancar
            // (Mouse5). NAO e o wParam — ler de la fazia os dois
            // laterais virarem Mouse5.
            let xbutton = {
                let info = &*(lparam as *const MSLLHOOKSTRUCT);
                (info.mouseData >> 16) & 0xffff
            };
            let (btn, pressed) = mapear_mensagem_mouse(wparam as u32, xbutton);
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
                && em_voz_para_mouse2()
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
            // Item 1: o soltar fisico SEMPRE consome o pendente
            // (swap antes de qualquer curto-circuito); injetado
            // nao consome nem suprime. Ver decidir_supressao_mouse2.
            let suprimir = if btn == 2 && !injetado {
                if !pressed
                    && MOUSE2_SOLTAR_LIVRE.swap(false, Ordering::SeqCst)
                {
                    // Apertar foi na suspensao (item 25): soltar
                    // livre, e nenhum pendente sobrevive a ele.
                    MOUSE2_SUPRIMIDO.store(false, Ordering::SeqCst);
                    false
                } else {
                    if pressed {
                        MOUSE2_SOLTAR_LIVRE.store(false, Ordering::SeqCst);
                    }
                    let pendente = if pressed {
                        MOUSE2_SUPRIMIDO.load(Ordering::SeqCst)
                    } else {
                        MOUSE2_SUPRIMIDO.swap(false, Ordering::SeqCst)
                    };
                    let (suprimir, depois) =
                        decidir_supressao_mouse2(suprimir_mouse2, pressed, pendente);
                    MOUSE2_SUPRIMIDO.store(depois, Ordering::SeqCst);
                    suprimir
                }
            } else {
                false
            };
            // Item 3: apertar o PTT em voz e prova de atividade
            // e renova o TTL — mas so se ainda nao expirou (p/
            // Mouse2, dentro do TTL curto): clique direito fora
            // de voz com estado preso expirado nao ressuscita a
            // supressao.
            if pressed && !injetado && btn == btn_alvo {
                let vivo = if btn_alvo == 2 {
                    em_voz_para_mouse2()
                } else {
                    EM_VOZ_ATOMICO.load(Ordering::Relaxed)
                        && !voz_prova_expirada(
                            EM_VOZ_ULTIMA_PROVA_SECS.load(Ordering::Relaxed),
                            agora_unix_secs(),
                            VOZ_UPDATE_TTL_SECS,
                        )
                };
                if vivo {
                    EM_VOZ_ULTIMA_PROVA_SECS
                        .store(agora_unix_secs(), Ordering::Relaxed);
                }
            }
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

/// Estado fisico do botao configurado (item 5). GetAsyncKeyState
/// declarado na mao: a feature Win32_UI_Input_KeyboardAndMouse
/// nao esta no Cargo.toml e este conserto e so no main.rs;
/// user32 ja entra no link pelos outros usos do windows-sys.
/// Bit alto = botao apertado agora (vale p/ outro programa em
/// foco, que e o caso do jogo).
#[cfg(windows)]
fn botao_mouse_fisico_apertado(btn: u32) -> Option<bool> {
    extern "system" {
        fn GetAsyncKeyState(vk: i32) -> i16;
    }
    let vk = vk_do_botao_mouse(btn)?;
    Some(unsafe { GetAsyncKeyState(vk) } & (0x8000u16 as i16) != 0)
}

/// Thread que injeta os eventos do mouse na página e loga — todo o I/O
/// fica aqui, nunca no callback do hook. Também é o vigia anti-preso:
/// apertado além do teto, fisico solto com estado apertado, ou
/// "soltou" descartado por fila cheia, solta preventivamente.
#[cfg(windows)]
fn processar_eventos_mouse(rx: std::sync::mpsc::Receiver<EventoMouse>) {
    use std::sync::atomic::Ordering;
    let mut descartados_logados = 0u32;
    // Desde quando a supressao do Mouse2 esta pendente com o
    // botao fisico ja solto (item 1: hook morto nao entrega o
    // soltar que consumiria a flag).
    let mut suprimido_solto_desde: Option<std::time::Instant> = None;
    loop {
        // Espera adaptativa (item 39): parado sem PTT apertado,
        // acorda so a cada 5 min (antes 10s p/ sempre); apertado,
        // acorda a cada 2s p/ conferir o botao fisico (item 5:
        // hook removido em silencio soltava so no teto de
        // 10 min, mic aberto esse tempo todo); soltar pendente,
        // logo.
        // Item 16: supressao do Mouse2 pendente tambem acorda
        // logo — antes a espera parada era 300s e a flag so
        // limpava minutos depois (menu de contexto suprimido
        // num soltar futuro bem depois do fato).
        let espera = if MOUSE_SOLTAR_PENDENTE.load(Ordering::SeqCst)
            || MOUSE2_SUPRIMIDO.load(Ordering::SeqCst)
        {
            std::time::Duration::from_secs(1)
        } else if ptt_mouse_apertado()
            || PTT_MOUSE_APERTADO_DESDE
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some()
        {
            std::time::Duration::from_secs(2)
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
            && (!ptt_mouse_apertado()
                // Item 23: apertou novo tambem descartado e o
                // botao fisico ja soltou — o estado apertado e
                // orfao da fila cheia, solta ja em vez de
                // descartar o pendente e esperar o vigia.
                || botao_mouse_fisico_apertado(
                    PTT_MOUSE_BTN.load(Ordering::SeqCst))
                    == Some(false))
        {
            soltar_ptt_preventivo_fonte(app, "\"soltou\" do mouse descartado por fila cheia", FontePtt::Mouse);
        }
        // Item 23: estado/relogio/pagina reconciliados a cada
        // volta — fila cheia nao deixa apertado sem relogio
        // (vigia/teto cegos) nem pagina sem o apertou.
        {
            let tem_relogio = PTT_MOUSE_APERTADO_DESDE
                .lock().unwrap_or_else(|e| e.into_inner()).is_some();
            let (ligar_relogio, sincronizar) =
                decidir_reconciliacao_mouse(
                    ptt_mouse_apertado(), tem_relogio,
                    botao_mouse_fisico_apertado(
                        PTT_MOUSE_BTN.load(Ordering::SeqCst)));
            if ligar_relogio {
                *PTT_MOUSE_APERTADO_DESDE
                    .lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(std::time::Instant::now());
            }
            if sincronizar {
                if !ptt_mouse_apertado() {
                    *PTT_MOUSE_APERTADO_DESDE
                        .lock().unwrap_or_else(|e| e.into_inner()) =
                        None;
                }
                let _trava = PTT_DISPATCH_TRAVA
                    .lock().unwrap_or_else(|e| e.into_inner());
                sincronizar_ptt_pagina_com_trava(app);
            }
        }
        let apertado_ha = PTT_MOUSE_APERTADO_DESDE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .map(|desde| desde.elapsed());
        // Item 5: fisico solto com estado apertado = "soltou"
        // perdido (hook removido em silencio); solta ja, sem
        // esperar o teto de 10 min abaixo.
        let btn = PTT_MOUSE_BTN.load(Ordering::SeqCst);
        let soltou_pelo_fisico = vigia_deve_soltar_ptt(
            ptt_mouse_apertado(),
            apertado_ha.map(|d| d.as_secs()).unwrap_or(0),
            botao_mouse_fisico_apertado(btn),
        );
        if soltou_pelo_fisico {
            soltar_ptt_preventivo_fonte(
                app, "botao do mouse fisico solto com PTT apertado (hook removido?)",
                FontePtt::Mouse);
        }
        // Item 1: supressao pendente com o direito fisico solto
        // ha mais de 2s = soltar nunca chegou (hook morto);
        // limpa a flag p/ ela nao suprimir um soltar futuro.
        if MOUSE2_SUPRIMIDO.load(Ordering::SeqCst)
            && botao_mouse_fisico_apertado(2) == Some(false)
            && !ptt_mouse_apertado()
        {
            // Item 16: se o vigia fisico acabou de soltar o PTT
            // nesta volta, o soltar ja se provou perdido — limpa
            // ja, sem somar a carencia de 2s a espera.
            if soltou_pelo_fisico {
                MOUSE2_SUPRIMIDO.store(false, Ordering::SeqCst);
                suprimido_solto_desde = None;
                log_diag(app,
                    "supressao do Mouse2 pendente limpa junto do soltar fisico");
            }
            let desde = *suprimido_solto_desde
                .get_or_insert_with(std::time::Instant::now);
            if MOUSE2_SUPRIMIDO.load(Ordering::SeqCst)
                && desde.elapsed() >= std::time::Duration::from_secs(2) {
                MOUSE2_SUPRIMIDO.store(false, Ordering::SeqCst);
                suprimido_solto_desde = None;
                log_diag(app,
                    "supressao do Mouse2 pendente limpa pelo vigia (soltar nao chegou)");
            }
        } else {
            suprimido_solto_desde = None;
        }
        if !soltou_pelo_fisico
            && apertado_ha.map(|d| d > PTT_MOUSE_TETO_APERTADO).unwrap_or(false)
        {
            soltar_ptt_preventivo_fonte(app, "botão do mouse apertado além do teto (preso?)", FontePtt::Mouse);
        }
    }
}

/// Hook sob demanda (auditoria pos-2.35.2 item 11): o
/// WH_MOUSE_LL so fica instalado com PTT de mouse configurado
/// (a supressao do Mouse2 e subconjunto: botao 2). Sem botao,
/// nenhum callback global em movimento de mouse de jogo com
/// polling alto. Uma thread gerente dona do ciclo de vida:
/// espera o desejo, instala, bombeia mensagens, desinstala
/// quando a config limpa o botao (sincronizar_hook_mouse
/// acorda a gerente e posta WM_FST_PARAR_HOOK p/ sair do
/// GetMessageW) e reinstala com espera crescente se morrer
/// sozinho. A thread processadora da fila fica (recv_timeout
/// de 5 min parado, custo ~zero); quem pesava era o hook.
#[cfg(windows)]
static HOOK_DESEJADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
#[cfg(windows)]
static HOOK_TRAVA: Mutex<()> = Mutex::new(());
#[cfg(windows)]
static HOOK_ACORDAR: std::sync::Condvar = std::sync::Condvar::new();
#[cfg(windows)]
static HOOK_THREAD_ID: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);
#[cfg(windows)]
static HOOK_GERENTE_INICIADA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// WM_APP + 0x465: "desinstala o hook" p/ a thread gerente.
#[cfg(windows)]
const WM_FST_PARAR_HOOK: u32 = 0x8000 + 0x465;

/// Config do botao mudou (ou o app abriu): ajusta o desejo e
/// acorda a gerente. Chamado por aplicar_ptt_mouse e pelo
/// setup (iniciar_hook_mouse).
#[cfg(windows)]
fn sincronizar_hook_mouse() {
    use std::sync::atomic::Ordering;
    let desejado = hook_necessario(PTT_MOUSE_BTN.load(Ordering::SeqCst));
    // Item 19: desejo + notify sob a MESMA trava que a gerente
    // segura ao conferir o predicado e esperar no condvar.
    // Sem a trava, o notify caia entre a conferencia e a
    // espera (wakeup perdido) e o hook so instalava/desinstalava
    // no timeout de 60s da gerente.
    {
        let _trava = HOOK_TRAVA.lock().unwrap_or_else(|e| e.into_inner());
        HOOK_DESEJADO.store(desejado, Ordering::SeqCst);
        HOOK_ACORDAR.notify_all();
    }
    if desejado {
        if let Some(app) = APP_GLOBAL.get() {
            iniciar_hook_mouse(app);
        }
    } else {
        let tid = HOOK_THREAD_ID.load(Ordering::SeqCst);
        if tid != 0 {
            use windows_sys::Win32::UI::WindowsAndMessaging::PostThreadMessageW;
            unsafe {
                PostThreadMessageW(tid, WM_FST_PARAR_HOOK, 0, 0);
            }
        }
    }
}

#[cfg(windows)]
fn iniciar_hook_mouse(app: &AppHandle) {
    use std::sync::atomic::Ordering;
    let _ = APP_GLOBAL.set(app.clone());
    // Fila + thread processadora, uma única vez: uma segunda chamada
    // não pode trocar a fila (a processadora antiga morreria e o
    // callback passaria a descartar tudo).
    let (tx, rx) = std::sync::mpsc::sync_channel::<EventoMouse>(64);
    if MOUSE_TX.set(tx).is_ok() {
        std::thread::spawn(move || processar_eventos_mouse(rx));
    }
    // Item 19: idem sincronizar_hook_mouse (trava + notify).
    {
        let _trava = HOOK_TRAVA.lock().unwrap_or_else(|e| e.into_inner());
        HOOK_DESEJADO.store(
            hook_necessario(PTT_MOUSE_BTN.load(Ordering::SeqCst)),
            Ordering::SeqCst);
        HOOK_ACORDAR.notify_all();
    }
    if HOOK_GERENTE_INICIADA.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| unsafe {
        use windows_sys::Win32::Foundation::GetLastError;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        extern "system" {
            fn GetCurrentThreadId() -> u32;
        }
        HOOK_THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
        // Espera interruptivel: desistir do hook no meio da
        // espera crescente nao segura a desinstalacao.
        let dormir_enquanto_desejado = |segundos: u64| {
            let mut restante = segundos.saturating_mul(2);
            while restante > 0 && HOOK_DESEJADO.load(Ordering::SeqCst) {
                std::thread::sleep(std::time::Duration::from_millis(500));
                restante -= 1;
            }
        };
        loop {
            // Sem botao configurado: dorme sem hook nenhum.
            {
                let mut trava = HOOK_TRAVA
                    .lock().unwrap_or_else(|e| e.into_inner());
                while !HOOK_DESEJADO.load(Ordering::SeqCst) {
                    let (nova, _) = HOOK_ACORDAR
                        .wait_timeout(trava, std::time::Duration::from_secs(60))
                        .unwrap_or_else(|e| e.into_inner());
                    trava = nova;
                }
            }
            // Reinstala se morrer, com espera crescente (1s, 2s,
            // 5s, 15s, 60s, teto 5 min): sem loop apertado nem
            // log a cada instante, e volta sozinho quando o
            // Windows deixar. Rodou bem por mais de 1 min antes
            // de morrer: a espera volta ao começo.
            let esperas = [1u64, 2, 5, 15, 60, 300];
            let mut tentativa = 0usize;
            while HOOK_DESEJADO.load(Ordering::SeqCst) {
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
                        soltar_ptt_preventivo_fonte(app, "hook do mouse não instalou", FontePtt::Mouse);
                    }
                } else {
                    if let Some(app) = APP_GLOBAL.get() {
                        log_diag(app, "hook global do mouse instalado");
                    }
                    let instalado_em = std::time::Instant::now();
                    // O hook só recebe eventos com uma fila de mensagens ativa.
                    let mut msg: MSG = std::mem::zeroed();
                    let mut retorno = 1;
                    let mut parada_pedida = false;
                    loop {
                        retorno = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
                        if retorno <= 0 {
                            break;
                        }
                        if msg.message == WM_FST_PARAR_HOOK {
                            // Parada velha (postada e o desejo
                            // voltou antes de bombear) nao
                            // desinstala hook recem-querido.
                            if !HOOK_DESEJADO.load(Ordering::SeqCst) {
                                parada_pedida = true;
                                break;
                            }
                            continue;
                        }
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    UnhookWindowsHookEx(hook);
                    if parada_pedida || !HOOK_DESEJADO.load(Ordering::SeqCst) {
                        if let Some(app) = APP_GLOBAL.get() {
                            log_diag(app,
                                "hook global do mouse desinstalado (sem PTT de mouse)");
                        }
                        break;
                    }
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
                        soltar_ptt_preventivo_fonte(app, "hook do mouse encerrou", FontePtt::Mouse);
                    }
                }
                if !HOOK_DESEJADO.load(Ordering::SeqCst) {
                    break;
                }
                let espera = esperas[tentativa.min(esperas.len() - 1)];
                tentativa = tentativa.saturating_add(1);
                dormir_enquanto_desejado(espera);
            }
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
/// Espera entre respawns da janela vigia (item 18).
/// Pura p/ teste: sem cfg(windows) — o cfg deslocado p/ ca
/// (2.38.0) deixava vigiar_bandeja_explorer sem cfg e a
/// suite desktop nao compilava fora do Windows.
#[allow(dead_code)]
fn espera_respawn_vigia(tentativa: usize) -> u64 {
    [1u64, 2, 5, 15, 60][tentativa.min(4)]
}

/// Nomes da janela vigia derivados do caminho do exe
/// (pos-2.37.1 frente B item 34): classe+titulo+mensagem
/// fixos eram identificaveis/falsificaveis por qualquer
/// processo local (janela falsa plantada recebia o
/// "mostrar" da segunda abertura; postar na verdadeira
/// pipocava a janela). O sufixo e hash do caminho do exe:
/// as duas instancias do mesmo exe derivam igual, outro
/// programa nao adivinha sem saber o caminho — e a
/// validacao de processo abaixo e a defesa de verdade.
/// Pura p/ teste.
#[allow(dead_code)]
fn nomes_vigia(caminho_exe: &str) -> (String, String, String) {
    // FNV-1a 64 sobre o caminho normalizado (caixa/barras).
    let normalizado = caminho_exe.replace('/', "\\").to_lowercase();
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in normalizado.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    let sufixo = format!("{hash:012x}");
    (
        format!("FstTaskbarWatcher-{sufixo}"),
        format!("FST Taskbar Watcher {sufixo}"),
        format!("FSTShowMainWindow-{sufixo}"),
    )
}

fn nomes_vigia_atual() -> (String, String, String) {
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default();
    nomes_vigia(&exe)
}

/// Remetente do "mostrar" e outra instancia deste exe?
/// (item 34) PID proprio/zero nao vale (processo local
/// forjando com o PID do FST nao passa); imagem precisa
/// ser o mesmo exe. Pura p/ teste.
#[allow(dead_code)]
fn remetente_vigia_valido(
    pid_remetente: u32,
    pid_proprio: u32,
    imagem_igual: Option<bool>,
) -> bool {
    pid_remetente != 0
        && pid_remetente != pid_proprio
        && imagem_igual == Some(true)
}

/// Imagem do processo `pid` e o mesmo exe desta instancia?
/// None = nao deu p/ consultar (processo sumiu/sem acesso).
/// PROCESS_QUERY_LIMITED_INFORMATION atravessa integridade
/// (instancia elevada consultada pela abertura normal).
#[cfg(windows)]
fn imagem_processo_igual(pid: u32) -> Option<bool> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW,
        PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    if pid == 0 {
        return None;
    }
    unsafe {
        let processo = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if processo.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut tamanho = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            processo, PROCESS_NAME_WIN32,
            buf.as_mut_ptr(), &mut tamanho);
        CloseHandle(processo);
        if ok == 0 || tamanho == 0 {
            return None;
        }
        let imagem = String::from_utf16_lossy(
            &buf[..tamanho as usize]);
        let exe = std::env::current_exe().ok()?;
        Some(imagem.replace('/', "\\").to_lowercase()
            == exe.to_string_lossy().replace('/', "\\").to_lowercase())
    }
}
#[cfg(not(windows))]
fn imagem_processo_igual(_pid: u32) -> Option<bool> {
    None
}

#[cfg(windows)]
fn vigiar_bandeja_explorer(app: AppHandle) {
    static INICIADO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if INICIADO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    // Respawn (pos-2.36.0 item 18): antes qualquer falha
    // (RegisterWindowMessage/RegisterClass/CreateWindow) ou o
    // fim da fila de mensagens matava a vigia p/ sempre, com o
    // INICIADO impedindo nova tentativa — Explorer reiniciando
    // depois disso nao readicionava o icone e a segunda
    // abertura nao alcancava a instancia elevada. Agora a
    // thread gerente recria a janela vigia com espera
    // crescente; rodou bem por 1 min+, a espera volta ao inicio.
    std::thread::spawn(move || unsafe {
        use windows_sys::Win32::Foundation::{GetLastError, HWND, LPARAM, LRESULT, WPARAM};
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        // O AppHandle vai pelo GWLP_USERDATA da janela.
        unsafe extern "system" fn proc_bandeja(
            hwnd: HWND,
            msg: u32,
            wparam: WPARAM,
            lparam: LPARAM,
        ) -> LRESULT {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                DefWindowProcW, GetWindowLongPtrW, GWLP_USERDATA,
            };
            let bruto = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
            if bruto != 0 {
                let dados = &*(bruto as *const (AppHandle, u32, u32));
                if msg == dados.1 {
                    // Item 34 (frente B): TaskbarCreated nao
                    // traz remetente — broadcast forjado por
                    // processo local no maximo readiciona o
                    // icone, e coalescido (5s) nao vira churn
                    // de esconde+mostra na thread principal.
                    static ULTIMO_TASKBAR: std::sync::atomic::AtomicU64 =
                        std::sync::atomic::AtomicU64::new(0);
                    let agora = agora_unix_secs();
                    let ultimo = ULTIMO_TASKBAR.load(
                        std::sync::atomic::Ordering::SeqCst);
                    if agora.saturating_sub(ultimo) < 5 && ultimo != 0 {
                        return 0;
                    }
                    ULTIMO_TASKBAR.store(
                        agora, std::sync::atomic::Ordering::SeqCst);
                    // Itens 2/15: Explorer voltou — se a bandeja
                    // nunca nasceu, tenta criar agora; se existe,
                    // readiciona o icone E reaplica o tooltip com
                    // as mencoes pendentes (antes zerava p/ o
                    // tooltip normal com mencao esperando).
                    // Na thread principal: criar menu/bandeja
                    // fora dela nao e garantido pelo Tauri.
                    let app = dados.0.clone();
                    let _ =
                        dados.0.run_on_main_thread(move || {
                            // Item 8 (frente B): resultado do
                            // esconde+mostra conferido — antes
                            // set_visible(true) falhando deixava
                            // a bandeja "viva" sem icone e fechar
                            // escondia a janela sem jeito de
                            // reabrir. Falhou mostrar: marca
                            // nao-viva, remove o objeto morto e
                            // recria; se nem recriar der, fechar
                            // nao esconde (decidir_fechamento) e
                            // o retry segue tentando.
                            if let Some(tray) = app.tray_by_id("fst-tray") {
                                if let Err(e) = tray.set_visible(false) {
                                    log_diag(&app, &format!(
                                        "Explorer voltou: esconder icone p/ readicionar falhou: {e}"));
                                }
                                match tray.set_visible(true) {
                                    Ok(()) => {
                                        invalidar_tooltip_cache();
                                        aplicar_tooltip_bandeja(&app);
                                        log_diag(&app,
                                        "Explorer reiniciou (TaskbarCreated): icone da bandeja readicionado");
                                    }
                                    Err(e) => {
                                        log_diag(&app, &format!(
                                            "Explorer voltou, mas mostrar o icone falhou: {e}; recriando a bandeja"));
                                        BANDEJA_CRIADA.store(false,
                                            std::sync::atomic::Ordering::SeqCst);
                                        let _ = app.remove_tray_by_id("fst-tray");
                                        if !tentar_criar_bandeja(
                                            &app, "Explorer reiniciou (icone morto)")
                                        {
                                            agendar_retry_bandeja(&app, false);
                                        }
                                    }
                                }
                            } else if !tentar_criar_bandeja(&app, "Explorer reiniciou") {
                                agendar_retry_bandeja(&app, false);
                            }
                        });
                    return 0;
                }
                if dados.2 != 0 && msg == dados.2 {
                    // Item 34 (frente B): wparam = PID da
                    // segunda abertura; so age se for outra
                    // instancia DESTE exe (processo local
                    // forjando a mensagem nao pipoca a janela).
                    let pid_remetente = wparam as u32;
                    if !remetente_vigia_valido(
                        pid_remetente,
                        std::process::id(),
                        imagem_processo_igual(pid_remetente),
                    ) {
                        log_diag_limitado(&dados.0, "vigia-remetente",
                            &format!(
                                "mensagem de mostrar ignorada: remetente pid={pid_remetente} nao e outra instancia do FST"));
                        return 0;
                    }
                    let app = dados.0.clone();
                    let _ = dados.0.run_on_main_thread(move || {
                        log_diag(&app,
                            "segunda abertura avisou pela janela vigia; trazendo a janela p/ frente");
                        show_main(&app);
                    });
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        // Dados vazados UMA vez (respawn reusa o mesmo ponteiro;
        // os ids de mensagem registrada sao os mesmos na sessao).
        static DADOS_VIGIA: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let mut tentativa = 0usize;
        loop {
            let nasceu_em = std::time::Instant::now();
            // Item 34 (frente B): nomes derivados do exe.
            let (classe_vigia, titulo_vigia_txt, msg_mostrar_txt) =
                nomes_vigia_atual();
            let nome_classe: Vec<u16> =
                format!("{classe_vigia}\0").encode_utf16().collect();
            let nome_msg: Vec<u16> = "TaskbarCreated\0".encode_utf16().collect();
            let msg_taskbar = RegisterWindowMessageW(nome_msg.as_ptr());
            // Item 21: segunda abertura normal com a instancia
            // atual ELEVADA nao tinha efeito (o sinal do
            // single-instance nao atravessa a integridade). Esta
            // janela vigia aceita uma mensagem registrada propria
            // liberada no filtro UIPI (abaixo): a segunda abertura
            // posta nela antes do builder e a janela vem p/ frente
            // mesmo elevada x normal.
            let nome_mostrar: Vec<u16> =
                format!("{msg_mostrar_txt}\0").encode_utf16().collect();
            let msg_mostrar = RegisterWindowMessageW(nome_mostrar.as_ptr());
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
            // Classe ja registrada (respawn: ela sobrevive a
            // janela) nao e falha: ERROR_CLASS_ALREADY_EXISTS.
            let classe_ok = RegisterClassW(&classe) != 0 || GetLastError() == 1410;
            // Top-level OCULTA (sem WS_VISIBLE, nunca ShowWindow):
            // WS_POPUP + TOOLWINDOW/NOACTIVATE = fora da barra de
            // tarefas e do Alt-Tab, sem roubar foco; pai nulo e o
            // que a coloca na lista de broadcast do TaskbarCreated.
            // Titulo derivado do exe (item 34): a segunda
            // abertura acha esta janela por classe+titulo
            // (FindWindowW) e confere o processo dono antes
            // de postar o "mostrar".
            let titulo_vigia: Vec<u16> =
                format!("{titulo_vigia_txt}\0").encode_utf16().collect();
            let hwnd = if msg_taskbar != 0 && classe_ok {
                CreateWindowExW(
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    nome_classe.as_ptr(),
                    titulo_vigia.as_ptr(),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    classe.hInstance,
                    std::ptr::null(),
                )
            } else {
                std::ptr::null_mut()
            };
            if hwnd.is_null() {
                log_diag(&app, &format!(
                    "janela vigia da bandeja nao nasceu (msg={msg_taskbar}, classe_ok={classe_ok}, erro={}); tento de novo",
                    GetLastError()));
            } else {
                // App elevado x Explorer nao: sem liberar a
                // mensagem no filtro UIPI, o broadcast do
                // Explorer (integridade menor) nao atravessa
                // p/ esta janela.
                ChangeWindowMessageFilterEx(hwnd, msg_taskbar, MSGFLT_ALLOW, std::ptr::null_mut());
                if msg_mostrar != 0 {
                    ChangeWindowMessageFilterEx(
                        hwnd,
                        msg_mostrar,
                        MSGFLT_ALLOW,
                        std::ptr::null_mut(),
                    );
                }
                let dados = *DADOS_VIGIA.get_or_init(|| {
                    Box::leak(Box::new((app.clone(), msg_taskbar, msg_mostrar))) as *mut _ as usize
                });
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, dados as isize);
                let mut msg: MSG = std::mem::zeroed();
                let mut retorno = 1;
                loop {
                    retorno = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
                    if retorno <= 0 {
                        break;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                DestroyWindow(hwnd);
                log_diag(
                    &app,
                    &format!(
                        "janela vigia da bandeja encerrou (GetMessageW={retorno}); vou recriar"
                    ),
                );
            }
            if nasceu_em.elapsed() > std::time::Duration::from_secs(60) {
                tentativa = 0;
            }
            std::thread::sleep(std::time::Duration::from_secs(espera_respawn_vigia(
                tentativa,
            )));
            tentativa = tentativa.saturating_add(1);
        }
    });
}

/// Tooltip normal da bandeja (sem aviso pendente).
const TOOLTIP_BANDEJA: &str = "FST — Discord caseiro";
/// Menções aguardando o usuário abrir/focar a janela (p/ o tooltip).
static AVISOS_PENDENTES: std::sync::atomic::AtomicU32 =
    std::sync::atomic::AtomicU32::new(0);

/// Texto do tooltip conforme as mencoes pendentes (item 15:
/// um lugar so — aviso novo, suprimidas, recriacao da bandeja
/// e volta do Explorer reaplicam o mesmo texto; antes cada
/// caminho montava o seu e a volta do Explorer zerava).
fn tooltip_mencoes(pendentes: u32) -> String {
    tooltip_bandeja(pendentes, "")
}

/// Aviso curto de atualizacao no tooltip (pos-2.36.0 itens
/// 8/35): "Depois"/pendente/baixando nao somem sem rastro —
/// passar o mouse na bandeja diz o que esta esperando e o
/// progresso do download, sem dialogo pipocando. Vazio =
/// sem aviso. Quem grava chama aplicar_tooltip_bandeja.
static AVISO_ATUALIZACAO_TOOLTIP: Mutex<String> =
    Mutex::new(String::new());

fn definir_aviso_atualizacao_tooltip(app: &AppHandle, aviso: &str) {
    {
        let mut atual = AVISO_ATUALIZACAO_TOOLTIP
            .lock().unwrap_or_else(|e| e.into_inner());
        if *atual == aviso {
            return;
        }
        *atual = aviso.to_string();
    }
    aplicar_tooltip_bandeja(app);
}

/// Tooltip unico: mencoes pendentes + aviso de atualizacao
/// (um nao apaga o outro; antes cada caminho montava o seu).
fn tooltip_bandeja(pendentes: u32, aviso_atualizacao: &str) -> String {
    let mut texto = if pendentes >= 99 {
        format!("{TOOLTIP_BANDEJA} — 99+ menções novas")
    } else if pendentes > 1 {
        format!("{TOOLTIP_BANDEJA} — {pendentes} menções novas")
    } else if pendentes == 1 {
        format!("{TOOLTIP_BANDEJA} — menção nova")
    } else {
        TOOLTIP_BANDEJA.to_string()
    };
    if !aviso_atualizacao.is_empty() {
        texto.push_str(" — ");
        texto.push_str(aviso_atualizacao);
    }
    texto
}

/// Ultimo tooltip aplicado (pos-2.37.1 frente B item 36):
/// mencao com orcamento estourado chamava set_tooltip por
/// chamada (trabalho na thread principal) mesmo com o texto
/// identico (teto 99+). Dedupe pelo texto; bandeja
/// (re)criada invalida o cache (icone novo nasce com o
/// tooltip padrao).
static TOOLTIP_APLICADO: Mutex<Option<String>> = Mutex::new(None);

fn invalidar_tooltip_cache() {
    *TOOLTIP_APLICADO.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Reaplica o tooltip a partir da contagem guardada. Sem
/// bandeja, nao faz nada — a contagem fica e a criacao da
/// bandeja reaplica (tentar_criar_bandeja).
fn aplicar_tooltip_bandeja(app: &AppHandle) {
    if let Some(tray) = app.tray_by_id("fst-tray") {
        let pendentes = AVISOS_PENDENTES
            .load(std::sync::atomic::Ordering::Relaxed);
        let aviso = AVISO_ATUALIZACAO_TOOLTIP
            .lock().unwrap_or_else(|e| e.into_inner()).clone();
        let texto = tooltip_bandeja(pendentes, &aviso);
        {
            let aplicado = TOOLTIP_APLICADO
                .lock().unwrap_or_else(|e| e.into_inner());
            if aplicado.as_deref() == Some(texto.as_str()) {
                return;
            }
        }
        match tray.set_tooltip(Some(texto.as_str())) {
            Ok(()) => {
                *TOOLTIP_APLICADO
                    .lock().unwrap_or_else(|e| e.into_inner()) =
                    Some(texto);
            }
            Err(e) => log_diag_limitado(app, "tooltip-bandeja",
                &format!("tooltip da bandeja nao aplicado: {e}")),
        }
    }
}

/// Tooltip coalescido fora da thread de quem chamou
/// (item 36): rajada de mencoes suprimidas agenda UMA
/// aplicacao com o texto mais novo, em vez de trabalho na
/// thread principal por chamada.
fn agendar_aplicar_tooltip_bandeja(app: &AppHandle) {
    static PENDENTE: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if PENDENTE.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(300));
        PENDENTE.store(false, std::sync::atomic::Ordering::SeqCst);
        aplicar_tooltip_bandeja(&app);
    });
}

/// Bandeja criada de verdade nesta sessao (item 2). O objeto
/// no Tauri so existe se o build() da bandeja deu certo.
static BANDEJA_CRIADA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static BANDEJA_RETRY_ATIVO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn bandeja_viva(app: &AppHandle) -> bool {
    let existe = app.tray_by_id("fst-tray").is_some();
    if existe {
        BANDEJA_CRIADA.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    existe && BANDEJA_CRIADA.load(std::sync::atomic::Ordering::SeqCst)
}

/// Tenta criar a bandeja se ela nao existe (item 2: antes a
/// falha da abertura era definitiva — autostart com o Explorer
/// ainda subindo deixava o app sem icone e fechar escondia a
/// janela sem jeito de reabrir). Chamado na abertura, ao
/// fechar a janela, ao abrir a janela, na volta do Explorer
/// e pelo retry agendado. Devolve se ha bandeja viva.
fn tentar_criar_bandeja(app: &AppHandle, motivo: &str) -> bool {
    if bandeja_viva(app) {
        aplicar_tooltip_bandeja(app);
        return true;
    }
    match criar_bandeja(app) {
        Ok(()) => {
            BANDEJA_CRIADA.store(true, std::sync::atomic::Ordering::SeqCst);
            invalidar_tooltip_cache();
            aplicar_tooltip_bandeja(app);
            log_diag(app, &format!("bandeja criada ({motivo})"));
            true
        }
        Err(e) => {
            BANDEJA_CRIADA.store(false, std::sync::atomic::Ordering::SeqCst);
            log_diag(app, &format!(
                "nao consegui criar a bandeja ({motivo}): {e}; janela nao esconde sem bandeja"));
            false
        }
    }
}

/// Retry com espera crescente apos falha na abertura (Explorer
/// subindo no autostart): ~5 min de tentativas na thread
/// principal. Se nascer logo no comeco e a abertura era
/// minimizada, esconde a janela como o autostart queria —
/// depois das primeiras tentativas nao esconde mais (o
/// usuario ja pode estar usando a janela que apareceu).
/// Usuario ja usou a janela que apareceu sem bandeja no
/// autostart (pos-2.36.0 item 6): foco que volta depois de
/// desfocar, mover/redimensionar, ou interacao na tela local
/// (marcador no titulo, main.js). Com uso, o retry da bandeja
/// NAO reesconde a janela na cara de quem esta usando.
static ABERTURA_USUARIO_USOU: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static JANELA_DESFOCADA_NA_ABERTURA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Reesconder no retry? So nas primeiras tentativas, abertura
/// minimizada ainda valendo, opcao ligada, janela visivel e
/// SEM sinal de uso (item 6). Foco sozinho nao e uso: o setup
/// foca a janela ao mostrar; uso e foco+input recente, foco
/// que voltou, mover/redimensionar ou interacao na tela local.
#[allow(dead_code)]
fn decidir_reesconder_retry(
    tentativa: usize,
    abertura_minimizada: bool,
    autostart_minimized: bool,
    janela_visivel: bool,
    usuario_usou: bool,
) -> bool {
    tentativa < 3 && abertura_minimizada && autostart_minimized && janela_visivel && !usuario_usou
}

/// Uso da janela na abertura (pos-2.37.1 frente B item 33):
/// lendo a janela sem input por mais de 15s o retry
/// reescondia na cara da pessoa (focada + idle 16s nao era
/// "uso"). Agora foco com atividade recente (mouse/teclado/
/// scroll em qualquer lugar nos ultimos 120s — GetLastInput
/// conta os tres) impede reesconder; so reesconde intocada
/// de verdade (sem foco, ou focada e idle alem de 120s).
/// Marcador da tela local (pointerdown/keydown/wheel/scroll/
/// touch) e flag de eventos seguem valendo sozinhos. Pura.
#[allow(dead_code)]
fn uso_na_abertura(
    flag_eventos: bool,
    marcador_tela: bool,
    focada: bool,
    idle_secs: Option<u64>,
) -> bool {
    flag_eventos
        || marcador_tela
        || (focada && idle_secs.map(|idle| idle < 120).unwrap_or(false))
}

/// Segundos desde o ultimo input do usuario (teclado/mouse) no
/// Windows; None fora dele/sem leitura.
#[cfg(windows)]
fn segundos_desde_ultimo_input() -> Option<u64> {
    #[repr(C)]
    struct LastInputInfo {
        cb_size: u32,
        dw_time: u32,
    }
    extern "system" {
        fn GetLastInputInfo(info: *mut LastInputInfo) -> i32;
        fn GetTickCount() -> u32;
    }
    let mut info = LastInputInfo {
        cb_size: std::mem::size_of::<LastInputInfo>() as u32,
        dw_time: 0,
    };
    if unsafe { GetLastInputInfo(&mut info) } == 0 {
        return None;
    }
    Some(u64::from(unsafe { GetTickCount() }.wrapping_sub(info.dw_time)) / 1000)
}
#[cfg(not(windows))]
fn segundos_desde_ultimo_input() -> Option<u64> {
    None
}

fn agendar_retry_bandeja(app: &AppHandle, reesconder_se_minimizado: bool) {
    use std::sync::atomic::Ordering;
    if bandeja_viva(app)
        || BANDEJA_RETRY_ATIVO.swap(true, Ordering::SeqCst)
    {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        for (tentativa, espera) in
            [2u64, 5, 10, 20, 30, 60, 60, 60, 60, 60].iter().enumerate()
        {
            std::thread::sleep(std::time::Duration::from_secs(*espera));
            if bandeja_viva(&app) {
                break;
            }
            let app2 = app.clone();
            let _ = app.run_on_main_thread(move || {
                if !tentar_criar_bandeja(&app2, "retry apos falha") || !reesconder_se_minimizado {
                    return;
                }
                let Some(main) = app2.get_webview_window("main") else {
                    return;
                };
                // Item 6: sinais de uso — flag dos eventos de
                // janela, marcador de interacao da tela local no
                // titulo, ou janela focada com input recente.
                let titulo_usou = main
                    .title()
                    .map(|t| t.ends_with('\u{200b}'))
                    .unwrap_or(false);
                // Item 33 (frente B): foco + atividade
                // recente (120s) e uso — lendo sem tocar por
                // 16s nao reesconde mais.
                let usuario_usou = uso_na_abertura(
                    ABERTURA_USUARIO_USOU.load(Ordering::SeqCst),
                    titulo_usou,
                    main.is_focused().unwrap_or(false),
                    segundos_desde_ultimo_input(),
                );
                if decidir_reesconder_retry(
                    tentativa,
                    ABERTURA_MINIMIZADA.load(Ordering::SeqCst),
                    config_do_app(&app2).autostart_minimized,
                    main.is_visible().unwrap_or(false),
                    usuario_usou,
                ) {
                    match main.hide() {
                        Ok(()) => log_diag(
                            &app2,
                            "bandeja nasceu no retry: janela escondida como no autostart",
                        ),
                        Err(e) => log_diag(
                            &app2,
                            &format!(
                                "bandeja nasceu no retry, mas nao consegui esconder a janela: {e}"
                            ),
                        ),
                    }
                } else if usuario_usou {
                    ABERTURA_MINIMIZADA.store(false, Ordering::SeqCst);
                    log_diag(
                        &app2,
                        "bandeja nasceu no retry, mas a janela ja esta em uso: nao reescondi",
                    );
                }
            });
            std::thread::sleep(std::time::Duration::from_millis(500));
            if bandeja_viva(&app) {
                break;
            }
        }
        BANDEJA_RETRY_ATIVO.store(false, Ordering::SeqCst);
        if !bandeja_viva(&app) {
            log_diag(&app,
                "bandeja nao nasceu nos retries; janela segue visivel e fechar tenta de novo");
        }
    });
}

/// O que fazer ao fechar a principal (item 2): esconder so
/// com bandeja viva; sem bandeja, minimizar p/ a barra de
/// tarefas (alcancavel) em vez de sumir sem icone.
#[derive(Debug, PartialEq, Eq)]
enum FechamentoPrincipal {
    EsconderBandeja,
    MinimizarBarra,
    Encerrar,
}

fn decidir_fechamento(
    minimize_to_tray: bool, bandeja_viva: bool,
) -> FechamentoPrincipal {
    if !minimize_to_tray {
        FechamentoPrincipal::Encerrar
    } else if bandeja_viva {
        FechamentoPrincipal::EsconderBandeja
    } else {
        FechamentoPrincipal::MinimizarBarra
    }
}

/// Limpa o aviso de menção: tooltip volta ao normal e a barra de tarefas
/// para de piscar. Chamado ao mostrar/focar a janela principal.
fn limpar_aviso_bandeja(app: &AppHandle) {
    AVISOS_PENDENTES.store(0, std::sync::atomic::Ordering::Relaxed);
    // Focou: backoff de mencao (item 13) recomeca do zero e
    // resumo agendado da rajada anterior nao dispara depois.
    resetar_backoff_mencoes();
    aplicar_tooltip_bandeja(app);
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

/// Geracao da navegacao automatica (auditoria pos-2.35.2
/// item 27): a prova do setup e a reprova do JS (connect)
/// disputavam navegar logo ao abrir — a prova velha podia
/// recarregar a pagina que o JS acabou de abrir. Cada prova
/// nova e cada connect manual sobem a geracao; a prova so
/// navega se a geracao dela ainda for a atual, conferido sob
/// a mesma trava que o connect usa p/ navegar.
static NAVEGACAO_GERACAO: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static NAVEGACAO_TRAVA: Mutex<()> = Mutex::new(());

fn invalidar_probe_navegacao() {
    NAVEGACAO_GERACAO.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// A prova pode navegar? Geracao atual, janela ainda na tela
/// local e servidor salvo ainda o mesmo provado.
fn probe_pode_navegar(
    geracao_capturada: u64, geracao_atual: u64,
    ainda_local: bool, salvo_igual: bool,
) -> bool {
    geracao_capturada == geracao_atual && ainda_local && salvo_igual
}

/// Navega p/ o servidor salvo com a MESMA prova da abertura
/// (itens 19/27): tunel nao navega direto (a tela local acha o
/// link atual), https quem prova e a tela local (health/
/// icones — TCP aberto nao prova que e o FST), http prova o
/// /api/health exato em thread antes de navegar. Usado pelo
/// setup e pela recriacao da principal no show_main (antes a
/// recriacao navegava sem prova nenhuma, inclusive p/ https/
/// servidor morto).
fn navegar_servidor_salvo_com_prova(app: &AppHandle) {
    let salvo = server_url_do_app(app);
    if salvo.trim().is_empty() || url_eh_tunel(&salvo) {
        return;
    }
    let Ok(url) = salvo.trim().parse::<tauri::Url>() else { return };
    if url.scheme() == "https" {
        log_diag(app,
            "servidor salvo https: tela local prova health/icones antes de navegar");
        return;
    }
    let geracao = NAVEGACAO_GERACAO
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        if !servidor_responde_com_guarda(&url, 3) {
            log_diag(&app,
                "servidor salvo nao respondeu; tela local procura");
            return;
        }
        // Item 27: conferir e navegar sob a trava — connect do
        // JS no meio nao e atropelado nem atropela.
        let _trava = NAVEGACAO_TRAVA
            .lock().unwrap_or_else(|e| e.into_inner());
        let Some(main) = app.get_webview_window("main") else { return };
        let ainda_local = main.url()
            .map(|u| url_local_do_app(&u) || u.as_str() == "about:blank")
            .unwrap_or(false);
        let salvo_igual = server_url_do_app(&app)
            .trim()
            .parse::<tauri::Url>()
            .map(|u| u.as_str() == url.as_str())
            .unwrap_or(false);
        if probe_pode_navegar(
            geracao,
            NAVEGACAO_GERACAO.load(std::sync::atomic::Ordering::SeqCst),
            ainda_local,
            salvo_igual,
        ) {
            // Item 38: falha de navegacao nao some em silencio.
            if let Err(e) = main.navigate(url) {
                log_diag(&app, &format!(
                    "prova do servidor salvo: navegar falhou: {e}"));
            }
        } else {
            log_diag(&app,
                "prova do servidor salvo descartada (navegacao mais nova venceu)");
        }
    });
}

fn show_main(app: &AppHandle) {
    ABERTURA_MINIMIZADA.store(false, std::sync::atomic::Ordering::SeqCst);
    // Item 2: abrir a janela e mais uma chance de a bandeja
    // nascer se ela falhou na abertura.
    tentar_criar_bandeja(app, "abrir janela");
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
            // Item 19: HWND registrado dentro de
            // criar_janela_principal; navegacao com a mesma
            // prova da abertura, nunca direto sem provar.
            Ok(_window) => navegar_servidor_salvo_com_prova(app),
            Err(e) => log_diag(app, &format!("não consegui recriar a janela principal: {e}")),
        }
    } else if JANELA_PRINCIPAL_DEGRADADA
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        // Item 20: janela reserva/conf antigo marcada — nao
        // some em silencio; o log limitado lembra o estado.
        log_diag_limitado(app, "janela-degradada",
            "janela principal degradada em uso (reserva ou conf antigo); handlers de navegacao/download podem faltar");
    }
    // Item 20: mostrar nao e silencioso — resultado conferido,
    // falha logada e avisada, e aviso de mencao/atualizacao
    // pendente so limpa/dispara se a janela apareceu de verdade
    // (antes show() falhando limpava o aviso sem ninguem ver a
    // janela, e clicar na bandeja parecia nao fazer nada).
    let mut apareceu = false;
    let mut falha: Option<String> = None;
    if let Some(window) = app.get_webview_window("main") {
        // Item 7 (frente B): monitor que saiu com o app
        // escondido deixava a janela fora da tela — clique
        // na bandeja mostrava/focava no vazio e a mencao
        // limpava sem ninguem ver. Reposiciona ANTES de
        // mostrar e so conta como "abriu" na tela.
        let na_tela = garantir_janela_na_tela(app, &window);
        // Desminimiza antes de mostrar/focar: show() em janela
        // minimizada nem sempre restaura no Windows.
        for (passo, resultado) in [
            ("desminimizar", window.unminimize()),
            ("mostrar", window.show()),
            ("focar", window.set_focus()),
        ] {
            if let Err(e) = resultado {
                falha = Some(format!("{passo}: {e}"));
            }
        }
        apareceu = na_tela
            && janela_na_tela(app, &window)
            && window.is_visible().unwrap_or(false)
            && !window.is_minimized().unwrap_or(false);
        if !na_tela && falha.is_none() {
            falha = Some(
                "janela fora da area visivel dos monitores atuais".into());
        }
        if !apareceu && falha.is_none() {
            falha = Some("janela segue invisivel/minimizada apos mostrar".into());
        }
        // Item 22: visivel atras do jogo (foco falhou) nao e
        // "abriu": nao limpa a mencao nem dispara a
        // atualizacao pendente p/ tras do jogo.
        if apareceu
            && !window.is_focused().unwrap_or(false)
            && !janela_nossa_na_frente(app)
        {
            apareceu = false;
            if falha.is_none() {
                falha = Some(
                    "janela visivel mas sem foco (jogo na frente?)".into());
            }
        }
    } else if falha.is_none() {
        falha = Some("janela principal nao existe".into());
    }
    if let Some(falha) = &falha {
        log_diag(
            app,
            &format!("show_main nao trouxe a janela p/ frente: {falha}"),
        );
        if !apareceu {
            use tauri_plugin_notification::NotificationExt;
            let _ = app.notification().builder()
                .title("FST — nao consegui abrir a janela")
                .body("Clique de novo no icone da bandeja; se repetir, feche pelo menu Sair e abra o FST de novo.")
                .show();
        }
    }
    if apareceu {
        limpar_aviso_bandeja(app);
        // Abriu a janela: se havia atualização adiada (em voz/bandeja), é
        // agora que o aviso pode aparecer (se ainda estiver em voz com o
        // adiamento ligado, a verificação adia de novo sozinha).
        disparar_atualizacao_pendente(app);
    }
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
    [".trycloudflare.com", ".ngrok-free.app", ".ngrok.app", ".ngrok.io",
     ".pinggy.link", ".lhr.life", ".ts.net"]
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
/// Com instante p/ poda periodica (frente C item 46):
/// recusada vencida sai da lista (o panic trava o registro
/// da sessao de qualquer jeito; a lista nao cresce).
static CAPABILITY_RECUSADAS: Mutex<Vec<(String, std::time::Instant)>> =
    Mutex::new(Vec::new());
/// Aviso de teto de capability ja mostrado (item 46): no
/// teto, comando da pagina morre — usuario precisa saber
/// que reiniciar resolve, nao so o log.
static CAPABILITY_TETO_AVISADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Teto de origens na capability dinamica (auditoria
/// pos-2.35.2 item 16): a API do Tauri nao remove capability
/// registrada, entao cada link novo de tunel numa sessao
/// longa somava uma p/ sempre. 64 origens ~= 32 links de
/// tunel (nome + forma com ponto final) — folga larga p/ uso
/// real; batendo no teto, o registro novo e recusado com log
/// claro e reiniciar o app limpa a lista.
const CAPABILITY_MAX_ORIGENS: usize = 64;
/// Um add_capability panicou nesta sessao (item 26): o panic
/// pode ter envenenado a trava do ACL do Tauri e o IPC
/// morrer ate reiniciar. Depois disso NENHUM registro novo e
/// tentado (cada tentativa seria outra chance de travar o
/// IPC de vez) e o usuario e avisado p/ reiniciar.
static CAPABILITY_PANICOU: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// O lote de origens novas cabe no teto? (item 16 — lote
/// inteiro ou nada: registrar metade das grafias do mesmo
/// servidor deixaria comando funcionando numa grafia e morto
/// na outra.)
fn capability_cabe(registradas: usize, novas: usize, teto: usize) -> bool {
    registradas.saturating_add(novas) <= teto
}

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
    // Item 26: panic anterior pode ter envenenado o ACL —
    // nao registra mais nada nesta sessao.
    if CAPABILITY_PANICOU.load(std::sync::atomic::Ordering::SeqCst) {
        log_diag_limitado(app, "capability-panicou",
            "capability nao registrada: um registro anterior panicou nesta sessao; reinicie o FST");
        return;
    }
    // Item 28: registro serializado do comeco ao fim (ver
    // CAPABILITY_REGISTRO). add_capability so registra no
    // gerenciador de ACL do Tauri, sem chamar de volta p/ ca.
    let _registro = CAPABILITY_REGISTRO
        .lock().unwrap_or_else(|e| e.into_inner());
    // Candidatas do lote (grafias do mesmo servidor), ja sem
    // as registradas/recusadas e sem padrao invalido.
    let mut candidatas: Vec<(String, String)> = Vec::new();
    for host in hosts_capability(&host) {
        let origem = origem_capability(&scheme, &host, porta);
        // 2.35.2: padrao validado ANTES (IPv6 escapado; host
        // estranho nao vira padrao) — padrao invalido faz o
        // Tauri panicar dentro do add_capability, nao devolver
        // Err, e no setup isso matava o app sem janela/bandeja.
        let Some(padrao) = padrao_remote_capability(&scheme, &host, porta)
        else {
            log_diag(app, &format!(
                "capability nao registrada p/ {}: host fora do padrao aceito",
                mascarar_log(&origem)));
            continue;
        };
        let recusada = {
            let mut lista = CAPABILITY_RECUSADAS
                .lock().unwrap_or_else(|e| e.into_inner());
            // Poda periodica (item 46): recusada com mais
            // de 1h sai; teto duro de entradas tambem.
            lista.retain(|(_, quando)| {
                quando.elapsed()
                    < std::time::Duration::from_secs(3600)
            });
            if lista.len() > 128 {
                let excesso = lista.len() - 128;
                lista.drain(..excesso);
            }
            lista.iter().any(|(o, _)| o == &origem)
        };
        let registrada = CAPABILITY_ORIGENS
            .lock().unwrap_or_else(|e| e.into_inner())
            .contains(&origem);
        if !recusada && !registrada {
            candidatas.push((origem, padrao));
        }
    }
    if candidatas.is_empty() {
        return;
    }
    // Item 16: teto da sessao, lote inteiro ou nada.
    let registradas = CAPABILITY_ORIGENS
        .lock().unwrap_or_else(|e| e.into_inner()).len();
    if !capability_cabe(registradas, candidatas.len(), CAPABILITY_MAX_ORIGENS) {
        // Item 46: a API do Tauri nao remove capability —
        // poda de verdade so reiniciando. Avisa UMA vez na
        // tela (comando da pagina novo nao vai funcionar),
        // nao so no log.
        log_diag(app, &format!(
            "capability nao registrada p/ {}: teto de {CAPABILITY_MAX_ORIGENS} origens da sessao atingido ({registradas} registradas); reinicie o FST p/ liberar",
            mascarar_log(&candidatas[0].0)));
        if !CAPABILITY_TETO_AVISADO.swap(
            true, std::sync::atomic::Ordering::SeqCst)
        {
            mostrar_dialogo_informativo(
                app, "FST — reinicie o aplicativo",
                "O FST trocou de endereço muitas vezes nesta abertura e atingiu o limite interno de endereços liberados: atalhos globais, avisos de menção e presença podem parar de funcionar neste servidor. Feche e abra o FST de novo para liberar.",
                false);
        }
        return;
    }
    if registradas + candidatas.len() >= CAPABILITY_MAX_ORIGENS * 3 / 4 {
        log_diag_limitado(app, "capability-teto-perto", &format!(
            "capability: {} de {CAPABILITY_MAX_ORIGENS} origens usadas nesta sessao",
            registradas + candidatas.len()));
    }
    for (origem, padrao) in candidatas {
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
            .permission("allow-confirmar-ptt-pagina")
            .permission("allow-suspender-atalhos-globais")
            .permission("allow-registrar-gesto-usuario")
            .permission("allow-get-login-salvo")
            .permission("allow-save-login-salvo")
            .permission("allow-ler-log-diagnostico")
            .permission("core:app:allow-version");
        // Ultima defesa (2.35.2): mesmo validado, panic do
        // Tauri aqui nao derruba o app; a origem entra na
        // lista de recusadas e nao tenta de novo nesta sessao.
        let resultado = std::panic::catch_unwind(
            std::panic::AssertUnwindSafe(|| app.add_capability(capability)));
        match resultado {
            Ok(Ok(())) => log_diag(app, &format!(
                "capability remota registrada p/ o servidor salvo {}",
                mascarar_log(&origem))),
            Ok(Err(e)) => {
                // Item 27: falha NAO marca a origem como liberada — tira
                // da lista p/ a proxima chamada (conectar/salvar/abrir)
                // tentar de novo, em vez de nunca mais registrar nesta
                // sessao e os comandos da pagina morrerem em silencio.
                CAPABILITY_ORIGENS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .retain(|o| o != &origem);
                log_diag(app, &format!(
                    "não consegui registrar capability p/ {}: {e} (tento de novo na próxima)",
                    mascarar_log(&origem)));
            }
            Err(_) => {
                CAPABILITY_ORIGENS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .retain(|o| o != &origem);
                CAPABILITY_RECUSADAS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .push((origem.clone(), std::time::Instant::now()));
                // Item 26: para de registrar na sessao e avisa
                // — o IPC pode ter morrido com a trava do ACL
                // envenenada, e so reiniciar recupera.
                CAPABILITY_PANICOU.store(
                    true, std::sync::atomic::Ordering::SeqCst);
                log_diag(app, &format!(
                    "capability p/ {} panicou no Tauri; nenhum registro novo nesta sessao, reinicie o FST se os atalhos/avisos pararem",
                    mascarar_log(&origem)));
                mostrar_dialogo_informativo(
                    app, "FST — reinicie o aplicativo",
                    "O FST teve um erro interno ao liberar os comandos da pagina (atalhos globais, avisos de mencao e estado de voz podem parar de funcionar). Feche e abra o FST de novo p/ recuperar.",
                    false);
                return;
            }
        }
    }
}

/// So o endereco salvo, sem clonar a config inteira (item 33:
/// navegacao/download/comando chamam isto a cada evento).
/// Parse do servidor salvo cacheado (pos-2.37.0 item 21):
/// heartbeat/comando da pagina conferia origem parseando a
/// URL salva toda vez. Cache por texto: trocou o salvo,
/// reparseia uma vez.
static SERVIDOR_SALVO_PARSEADO: Mutex<Option<(String, tauri::Url)>> =
    Mutex::new(None);
fn servidor_salvo_parseado(app: &AppHandle) -> Option<tauri::Url> {
    let salvo = server_url_do_app(app);
    let texto = salvo.trim().to_string();
    if texto.is_empty() {
        return None;
    }
    let mut cache = SERVIDOR_SALVO_PARSEADO
        .lock().unwrap_or_else(|e| e.into_inner());
    if let Some((guardado, url)) = cache.as_ref() {
        if guardado == &texto {
            return Some(url.clone());
        }
    }
    let url = texto.parse::<tauri::Url>().ok()?;
    *cache = Some((texto, url.clone()));
    Some(url)
}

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
    let salvo_url = servidor_salvo_parseado(app)
        .ok_or_else(|| "nenhum servidor salvo para conferir a origem".to_string())?;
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

/// Orcamento de comandos da pagina (item 12): rate limit por
/// comando nao bastava — pagina em churn alternava comandos
/// (cada um dentro do proprio limite) e enfileirava
/// spawn_blocking/escrita de config sem teto conjunto. Balde
/// de fichas global, conferido ANTES do spawn_blocking: rajada
/// legitima da abertura/reconexao (sincronizar atalhos +
/// presenca + voz) cabe na capacidade; churn sustentado fica
/// no refill. Quem estoura nao perde o estado final: atalhos/
/// presenca/voz coalescem no pendente, mencao vira resumo,
/// verificar devolve false (igual ao rate limit dele).
/// Suspender atalhos fica fora de proposito: descartar a
/// transicao dele e o item 5, nao este.
struct BaldeFichas {
    fichas: f64,
    // None ate o primeiro uso (Instant::now nao e const).
    ultimo: Option<std::time::Instant>,
}
/// Nucleo puro do balde (testavel): devolve as fichas que
/// sobram se o custo cabe, None se nao cabe.
fn balde_consumir(
    fichas: f64,
    decorrido_ms: u64,
    custo: f64,
    capacidade: f64,
    refill_por_seg: f64,
) -> Option<f64> {
    let atuais = (fichas + decorrido_ms as f64 / 1000.0 * refill_por_seg).min(capacidade);
    if atuais >= custo {
        Some(atuais - custo)
    } else {
        None
    }
}
fn balde_tentar(
    balde: &Mutex<BaldeFichas>,
    custo: f64,
    capacidade: f64,
    refill_por_seg: f64,
) -> bool {
    let agora = std::time::Instant::now();
    let mut b = balde.lock().unwrap_or_else(|e| e.into_inner());
    let decorrido = b
        .ultimo
        .map(|u| agora.duration_since(u).as_millis() as u64)
        .unwrap_or(0);
    match balde_consumir(b.fichas, decorrido, custo, capacidade, refill_por_seg) {
        Some(restam) => {
            b.fichas = restam;
            b.ultimo = Some(agora);
            true
        }
        None => {
            // Mesmo recusando, o refill parcial fica creditado.
            b.fichas = (b.fichas + decorrido as f64 / 1000.0 * refill_por_seg).min(capacidade);
            b.ultimo = Some(agora);
            false
        }
    }
}
static ORCAMENTO_PAGINA: Mutex<BaldeFichas> = Mutex::new(BaldeFichas {
    fichas: 120.0,
    ultimo: None,
});
fn orcamento_pagina_ok(custo: f64) -> bool {
    balde_tentar(&ORCAMENTO_PAGINA, custo, 120.0, 20.0)
}
/// Orcamento de ESCRITA (item 12): mudanca efetiva de atalhos/
/// presenca grava config.json (atomico, com fsync) e
/// re-registra atalho global. Alternar valores a cada segundo
/// era escrita+registro sustentados sem teto. Capacidade 12
/// cobre configurar na mao (trocar as 3 teclas + presenca
/// algumas vezes); refill de 1 a cada 5s limita o churn a
/// 12 escritas/min no pior caso, com o estado final sempre
/// aplicado pelo pendente quando a ficha volta. Chamada
/// identica ao estado valendo nao consome (no-op antes).
static ORCAMENTO_ESCRITA: Mutex<BaldeFichas> = Mutex::new(BaldeFichas {
    fichas: 12.0,
    ultimo: None,
});
fn orcamento_escrita_ok() -> bool {
    balde_tentar(&ORCAMENTO_ESCRITA, 1.0, 12.0, 0.2)
}
/// Orcamento CENTRAL de comandos (pos-2.37.1 frente C
/// item 44): o shim nao e fronteira — __TAURI_INTERNALS__
/// direto fura o teto dele. Capability + origem ja barram
/// quem nao e tela local/servidor salvo; o resíduo e a
/// pagina salva (ou tela local comprometida) em churn
/// chamando qualquer comando sem teto conjunto. Balde
/// unico no wrapper do invoke_handler, custo por comando
/// (escrita/rede pesam mais), conferido ANTES de
/// desserializar/spawn_blocking. Uso legitimo (heartbeat,
/// foco, captura, salvar) fica muito abaixo do refill.
fn custo_comando_ipc(comando: &str) -> f64 {
    match comando {
        "get_config" | "get_login_salvo" | "set_voice_state"
        | "confirmar_ptt_pagina" | "registrar_gesto_usuario" => 1.0,
        "suspender_atalhos_globais" | "avisar_bandeja" => 2.0,
        "set_global_shortcuts" | "set_game_presence"
        | "save_login_salvo" | "ler_log_diagnostico" => 3.0,
        "verificar_atualizacao_agora" => 10.0,
        "save_config" | "connect" => 20.0,
        _ => 5.0,
    }
}
static ORCAMENTO_COMANDOS: Mutex<BaldeFichas> = Mutex::new(BaldeFichas {
    fichas: 300.0,
    ultimo: None,
});
/// 2.40.0 item 24: balde separado p/ comandos da tela
/// local — churn da pagina remota nao recusa salvar/
/// conectar/verificar da janelinha.
static ORCAMENTO_COMANDOS_LOCAIS: Mutex<BaldeFichas> =
    Mutex::new(BaldeFichas { fichas: 300.0, ultimo: None });
fn comando_local(comando: &str) -> bool {
    matches!(comando,
        "get_config" | "save_config" | "connect"
        | "verificar_atualizacao_agora")
}
fn orcamento_comando_ok(comando: &str) -> bool {
    if comando_local(comando) {
        balde_tentar(&ORCAMENTO_COMANDOS_LOCAIS,
            custo_comando_ipc(comando), 300.0, 50.0)
    } else {
        balde_tentar(&ORCAMENTO_COMANDOS,
            custo_comando_ipc(comando), 300.0, 50.0)
    }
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
/// Duplicidade entre funcoes (pos-2.37.1 frente B item 20):
/// mesma tecla em duas funcoes nao registra p/ a segunda —
/// conferir ANTES de gravar, comparando pelo id do
/// acelerador (ordem de modificadores/caixa nao enganam).
/// Devolve (funcao, outra funcao, tecla).
fn atalho_duplicado(
    ptt: &str, mute: &str, deafen: &str,
) -> Option<(&'static str, &'static str, String)> {
    let campos = [
        ("apertar para falar", ptt.trim()),
        ("mutar", mute.trim()),
        ("ensurdecer", deafen.trim()),
    ];
    for i in 0..campos.len() {
        for j in (i + 1)..campos.len() {
            let (nome_a, texto_a) = campos[i];
            let (nome_b, texto_b) = campos[j];
            if texto_a.is_empty() || texto_b.is_empty() {
                continue;
            }
            // 2.40.0 item 13: duplicidade pelo VK — Enter e
            // NumpadEnter (mesmo VK) colidem de verdade.
            let id_a = vk_do_acelerador(texto_a)
                .or_else(|| vk_do_codigo_tecla(texto_a));
            let id_b = vk_do_acelerador(texto_b)
                .or_else(|| vk_do_codigo_tecla(texto_b));
            let igual = match (id_a, id_b) {
                (Some(a), Some(b)) => a == b,
                _ => texto_a.eq_ignore_ascii_case(texto_b),
            };
            if igual {
                return Some((nome_a, nome_b, texto_b.to_string()));
            }
        }
    }
    None
}

fn atalho_acelerador_valido(texto: &str) -> bool {
    let texto = texto.trim();
    texto.is_empty()
        || (texto.len() <= 40 && vk_do_acelerador(texto).is_some())
}

/// Botao do mouse do PTT: so os conhecidos (ou vazio).
fn ptt_mouse_valido(texto: &str) -> bool {
    matches!(texto.trim(), "" | "Mouse2" | "Mouse3" | "Mouse4" | "Mouse5")
}

/// Gesto do usuario no frame principal (pos-2.37.1 frente C
/// itens 10/11/17): o shim (so frame principal) escuta
/// pointerdown/keydown/click CONFIADOS (isTrusted — script
/// nao forja evento confiado) e avisa por comando proprio,
/// cuja origem o Rust confere (tela local ou servidor
/// salvo; iframe de terceiro nao tem capability nem passa
/// na origem). E o que distingue clique de verdade de
/// embed/previa/pagina em churn disparando download ou
/// abertura externa sozinha. Limite honesto: a pagina do
/// servidor salvo comprometida pode chamar o comando na
/// mao e fingir gesto — contra ela valem os orcamentos de
/// bytes/sessao e de aberturas, nao o gesto.
static GESTO_ULTIMO: Mutex<Option<std::time::Instant>> =
    Mutex::new(None);
/// Intencoes de download (clique em link/botao/download):
/// cada uma autoriza UM download e expira. Longa (link de
/// download/botao: o anexo e buscado antes e o blob baixa
/// depois do fetch) vale 10 min; imediata (link comum que
/// vira download, menu de contexto) vale 30s.
static GESTO_INTENCOES_DOWNLOAD: Mutex<Vec<std::time::Instant>> =
    Mutex::new(Vec::new());
const GESTO_JANELA_SECS: u64 = 15;
const INTENCAO_DOWNLOAD_LONGA_SECS: u64 = 180;
const INTENCAO_DOWNLOAD_IMEDIATA_SECS: u64 = 60;
const INTENCOES_DOWNLOAD_TETO: usize = 8;

fn gesto_recente() -> bool {
    GESTO_ULTIMO.lock().unwrap_or_else(|e| e.into_inner())
        .map(|t| t.elapsed()
            < std::time::Duration::from_secs(GESTO_JANELA_SECS))
        .unwrap_or(false)
}
/// Consome uma intencao valida (a que vence primeiro).
fn consumir_intencao_download() -> bool {
    let agora = std::time::Instant::now();
    let mut lista = GESTO_INTENCOES_DOWNLOAD
        .lock().unwrap_or_else(|e| e.into_inner());
    lista.retain(|expira| *expira > agora);
    if lista.is_empty() {
        return false;
    }
    let pos = lista.iter().enumerate()
        .min_by_key(|(_, expira)| **expira)
        .map(|(i, _)| i).unwrap_or(0);
    lista.remove(pos);
    true
}
fn devolver_intencao_download() {
    let mut lista = GESTO_INTENCOES_DOWNLOAD
        .lock().unwrap_or_else(|e| e.into_inner());
    if lista.len() < INTENCOES_DOWNLOAD_TETO {
        lista.push(std::time::Instant::now()
            + std::time::Duration::from_secs(
                INTENCAO_DOWNLOAD_LONGA_SECS));
    }
}

/// Comando do shim: gesto confiado no frame principal.
/// intencao_download = clique em link/botao/download ou
/// menu de contexto; longa = o download pode vir depois de
/// um fetch (anexo/backup). Sem spawn_blocking: so marca
/// instantes sob trava breve (rajada nao ocupa threads).
#[tauri::command]
async fn registrar_gesto_usuario(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    intencao_download: bool,
    longa: bool,
) -> Result<(), String> {
    if somente_tela_local(&window, &request).is_err() {
        pagina_do_servidor_salvo(&app, &window, &request)?;
    }
    *GESTO_ULTIMO.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(std::time::Instant::now());
    if intencao_download {
        let mut lista = GESTO_INTENCOES_DOWNLOAD
            .lock().unwrap_or_else(|e| e.into_inner());
        let agora = std::time::Instant::now();
        lista.retain(|expira| *expira > agora);
        if lista.len() < INTENCOES_DOWNLOAD_TETO {
            lista.push(agora + std::time::Duration::from_secs(
                if longa {
                    INTENCAO_DOWNLOAD_LONGA_SECS
                } else {
                    INTENCAO_DOWNLOAD_IMEDIATA_SECS
                }));
        }
    }
    Ok(())
}

/// Abre link externo no navegador do sistema (item 29): so
/// http/https/mailto/tel, sem shell (argumento unico; no Windows,
/// ShellExecute). Link da pagina nunca navega a janela do FST p/ fora.
/// Orcamento de aberturas externas (item 39 + frente C
/// item 17): com gesto recente, 5 em 10s (clicar em varios
/// links); SEM gesto (pagina/embed abrindo sozinha), 2 por
/// minuto, teto de sessao e backoff crescente a cada
/// recusa — loop nao abre abas/programas indefinidamente.
struct EstadoExternos {
    com_gesto: Vec<u64>,
    sem_gesto: Vec<u64>,
    sem_gesto_sessao: u32,
    bloqueado_ate: u64,
    recusas_seguidas: u32,
}
static EXTERNOS_ESTADO: Mutex<EstadoExternos> =
    Mutex::new(EstadoExternos {
        com_gesto: Vec::new(),
        sem_gesto: Vec::new(),
        sem_gesto_sessao: 0,
        bloqueado_ate: 0,
        recusas_seguidas: 0,
    });
const EXTERNO_SEM_GESTO_POR_MINUTO: usize = 2;
const EXTERNO_SEM_GESTO_SESSAO: u32 = 12;
/// Decisao pura (segundos unix injetados) p/ teste.
fn externo_decidir(
    estado: &mut EstadoExternos,
    agora: u64,
    com_gesto: bool,
) -> bool {
    if com_gesto {
        estado.com_gesto.retain(|t| agora.saturating_sub(*t) < 10);
        if estado.com_gesto.len() >= 5 {
            return false;
        }
        estado.com_gesto.push(agora);
        return true;
    }
    estado.sem_gesto.retain(|t| agora.saturating_sub(*t) < 60);
    if agora < estado.bloqueado_ate
        || estado.sem_gesto.len() >= EXTERNO_SEM_GESTO_POR_MINUTO
        || estado.sem_gesto_sessao >= EXTERNO_SEM_GESTO_SESSAO
    {
        estado.recusas_seguidas =
            estado.recusas_seguidas.saturating_add(1);
        let espera = (60u64 << estado.recusas_seguidas.min(4))
            .min(900);
        estado.bloqueado_ate = agora.saturating_add(espera);
        return false;
    }
    estado.recusas_seguidas = 0;
    estado.sem_gesto.push(agora);
    estado.sem_gesto_sessao += 1;
    true
}
fn externo_rate_ok() -> bool {
    let mut estado = EXTERNOS_ESTADO
        .lock().unwrap_or_else(|e| e.into_inner());
    externo_decidir(&mut estado, agora_unix_secs(), gesto_recente())
}

fn abrir_externo(app: &AppHandle, url: &tauri::Url) {
    // 2.40.0 item 23: userinfo embutido (phishing
    // https://banco@evil) e URL gigante nao abrem.
    if url.as_str().len() > 2048
        || !url.username().is_empty()
        || url.password().is_some()
    {
        log_diag_limitado(app, "externo-recusado",
            "link externo recusado (userinfo embutido ou longo demais)");
        return;
    }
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
            | '\u{200b}'..='\u{200f}' | '\u{feff}'
            | '\u{061c}' | '\u{180e}' | '\u{2060}'))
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
    // Tunel: subdominio e credencial (item 38) — mascara
    // aqui tambem, nao so no mascarar_log central.
    if eh_host_tunel(&limpa) {
        if let Some(host) = limpa.host_str().map(|h| h.to_string()) {
            if let Some((_, sufixo)) = host.split_once('.') {
                let _ = limpa.set_host(Some(&format!("***.{sufixo}")));
            }
        }
    }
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
/// Registro completo em RegistroDownload abaixo.
/// Item 19: Finished que nunca vem (WebView morto no meio)
/// vazava a vaga p/ sempre — 4 vazamentos e nenhum download
/// novo ate reiniciar o app. A vaga expira por timeout
/// (DOWNLOAD_VAGA_TIMEOUT): o registro fica p/ um Finished
/// tardio casar/notificar sem liberar a vaga de novo, e o
/// vigia de teto continua truncando ate o Finished/12h.
/// Registro de um download reservado (item 30): id unico por
/// download — destino sozinho nao e identidade (arquivo
/// apagado no Finished libera o nome e o proximo download
/// reusa o mesmo caminho; vigia/Finished do antigo nao pode
/// truncar/casar o novo). nome_pedido = nome sugerido
/// (destino do WebView ou ultimo trecho da URL), p/ casar
/// Finished com caminho normalizado diferente.
struct RegistroDownload {
    id: u64,
    /// Arquivo PARCIAL (.fst-parcial-<id>-<nome>): o nome
    /// final so aparece no Finished com sucesso (2.40.0
    /// item 20 — app morrendo no meio nao deixa parcial
    /// com nome final).
    destino: PathBuf,
    destino_final: PathBuf,
    nome_pedido: String,
    hash_url: u64,
    inicio: std::time::Instant,
    vaga_ocupada: bool,
    /// Onde caiu de verdade (frente C item 42): "downloads",
    /// "configuracao" ou "atual" — notificacao/log honestos
    /// quando a pasta de downloads nao existe.
    pasta_tipo: &'static str,
    /// Bytes reservados no orcamento (frente C item 10),
    /// reconciliados com o tamanho real no Finished.
    reserva_bytes: u64,
    /// mtime do placeholder vazio reservado (item 39):
    /// sucesso sem escrever nada mantem este mtime e
    /// tamanho 0 — nao e arquivo conferido.
    placeholder_modificado: Option<std::time::SystemTime>,
}
static DOWNLOADS_DESTINOS: Mutex<Vec<RegistroDownload>> = Mutex::new(Vec::new());
static DOWNLOAD_PROXIMO_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
const DOWNLOAD_VAGA_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

fn vaga_download_expirada(inicio: std::time::Instant, agora: std::time::Instant) -> bool {
    agora.duration_since(inicio) >= DOWNLOAD_VAGA_TIMEOUT
}

/// Libera a vaga de download sem Finished alem do timeout.
/// Chamado no Requested (antes de reservar) e pelo vigia —
/// vaga vencida nao espera download novo p/ voltar. Registro
/// com mais de 12h (prazo do vigia) sai de vez, junto do
/// marcador de estourado dele (por id, item 30).
fn expirar_vagas_download() {
    let agora = std::time::Instant::now();
    let mut destinos = DOWNLOADS_DESTINOS.lock().unwrap_or_else(|e| e.into_inner());
    let mut expiradas = 0u32;
    for registro in destinos.iter_mut() {
        if registro.vaga_ocupada && vaga_download_expirada(registro.inicio, agora) {
            registro.vaga_ocupada = false;
            expiradas += 1;
        }
    }
    let antes = destinos.len();
    destinos.retain(|registro| {
        agora.duration_since(registro.inicio) < std::time::Duration::from_secs(12 * 60 * 60)
    });
    let removidos = antes - destinos.len();
    let vivos: Vec<u64> = destinos.iter().map(|r| r.id).collect();
    drop(destinos);
    for _ in 0..expiradas {
        liberar_download(&DOWNLOADS_ATIVOS);
    }
    if removidos > 0 {
        DOWNLOADS_ESTOURADOS
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .retain(|id| vivos.contains(id));
    }
}
/// Recusas registradas (hash + nome pedido, item 30): o
/// Finished sem caminho de um download recusado e reconhecido
/// e ignorado. Hash sozinho casava download legitimo de URL
/// parecida; nome junto estreita a identidade.
static DOWNLOADS_RECUSADOS: Mutex<Vec<(u64, String, std::time::Instant)>> = Mutex::new(Vec::new());
/// Teto de tamanho por download (http/blob; data: ja tinha o
/// mesmo teto na URL): anexo do servidor tem no maximo 10 MB e
/// backup e JSON de metadados — 64 MiB e folga larga. Sem teto,
/// servidor salvo comprometido (ou blob gigante da pagina dele)
/// enchia o disco ate acabar, 4 downloads de cada vez. O
/// Tauri/wry nao expoe progresso nem cancelamento de download
/// (so Requested/Finished), entao quem impoe o teto DURANTE e
/// o vigia: passou do teto, marca estourado e trunca o arquivo
/// a cada conferencia (o disco fica limitado ao que chega
/// entre conferencias); no Finished o arquivo estourado e
/// apagado e vira falha avisada, nunca "concluido". Download
/// rapido que pula o vigia cai na conferencia final de
/// tamanho. Limite honesto: se o WebView travar o
/// compartilhamento e o truncar falhar, o arquivo so sai no
/// Finished — o teto final continua valendo.
const DOWNLOAD_TETO_BYTES: u64 = 64 * 1024 * 1024;
/// Ids que estouraram o teto (item 30: por id, nao por
/// caminho reusado).
static DOWNLOADS_ESTOURADOS: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static VIGIA_DOWNLOAD_ATIVO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Vigia UNICO de teto (item 14): antes era uma thread por
/// download acordando a cada 200ms por ate 12h, cada uma
/// varrendo/expirando a lista inteira. Agora uma thread so,
/// com sono adaptativo (1s longe do teto, 200ms perto/acima)
/// e saida quando nao ha registro. A conferencia+truncar
/// acontece SOB a trava dos registros (item 14/30): o
/// Finished remove o registro sob a mesma trava, entao o
/// vigia nunca trunca arquivo ja concluido/apagado nem o
/// download novo que reusou o caminho — ele so age se o id
/// ainda esta registrado.
fn iniciar_vigia_downloads() {
    if VIGIA_DOWNLOAD_ATIVO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut espera_ms = 1000u64;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(espera_ms));
            expirar_vagas_download();
            let mut maior = 0u64;
            {
                let destinos = DOWNLOADS_DESTINOS.lock().unwrap_or_else(|e| e.into_inner());
                if destinos.is_empty() {
                    drop(destinos);
                    VIGIA_DOWNLOAD_ATIVO.store(false, std::sync::atomic::Ordering::SeqCst);
                    // Registro que chegou entre a conferencia e
                    // o store nao fica sem vigia.
                    if DOWNLOADS_DESTINOS
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .is_empty()
                        || VIGIA_DOWNLOAD_ATIVO.swap(true, std::sync::atomic::Ordering::SeqCst)
                    {
                        return;
                    }
                    continue;
                }
                for registro in destinos.iter() {
                    let tamanho = std::fs::metadata(&registro.destino)
                        .map(|m| m.len())
                        .unwrap_or(0);
                    maior = maior.max(tamanho);
                    if tamanho > DOWNLOAD_TETO_BYTES {
                        {
                            let mut lista = DOWNLOADS_ESTOURADOS
                                .lock()
                                .unwrap_or_else(|e| e.into_inner());
                            if !lista.contains(&registro.id) {
                                lista.push(registro.id);
                            }
                        }
                        if let Ok(arquivo) = std::fs::OpenOptions::new()
                            .write(true)
                            .open(&registro.destino)
                        {
                            let _ = arquivo.set_len(0);
                        }
                    }
                }
            }
            espera_ms = if maior > DOWNLOAD_TETO_BYTES / 2 {
                200
            } else {
                5000
            };
        }
    });
}

/// Hash da URL INTEIRA p/ casar Requested x Finished sem
/// guardar a URL (data: tem MBs). Item 30: antes era tamanho
/// + primeiros/ultimos 4 KB — dois data:/backup diferentes no
/// meio casavam como o mesmo download. FNV-1a em blocos de
/// 8 bytes sobre todos os bytes + tamanho no fim.
fn hash_bytes_download(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut blocos = bytes.chunks_exact(8);
    for bloco in &mut blocos {
        h ^= u64::from_le_bytes(bloco.try_into().unwrap());
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        h = h.rotate_left(13);
    }
    for &b in blocos.remainder() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h ^= bytes.len() as u64;
    h.wrapping_mul(0x0000_0100_0000_01b3)
}
fn hash_url_download(url: &tauri::Url) -> u64 {
    hash_bytes_download(url.as_str().as_bytes())
}

/// Nome pedido do download: destino sugerido pelo WebView ou
/// ultimo trecho da URL (item 27/30, um lugar so p/ Requested,
/// recusa e Finished derivarem o mesmo nome).
fn nome_pedido_download(destination: &std::path::Path, url: &tauri::Url) -> String {
    destination
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|n| !n.trim().is_empty())
        .or_else(|| {
            url.path_segments()
                .and_then(|mut seg| seg.next_back().map(|v| v.to_string()))
                .filter(|n| !n.trim().is_empty())
        })
        .unwrap_or_else(|| "download".into())
}

/// Registra recusa no Requested: o Finished que vier dela e
/// reconhecido e ignorado (sem liberar vaga nem notificar).
/// Entrada velha (>60s, Finished que nunca veio) expira.
fn registrar_recusa_download(url: &tauri::Url, nome_pedido: &str) {
    let agora = std::time::Instant::now();
    let mut lista = DOWNLOADS_RECUSADOS
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    lista.retain(|(_, _, t)| agora.duration_since(*t) < std::time::Duration::from_secs(60));
    if lista.len() < 64 {
        lista.push((hash_url_download(url), nome_pedido.to_string(), agora));
    }
}

/// Casa o Finished com um registro (item 30), por prioridade:
/// caminho exato do destino; hash + nome final; hash + nome
/// pedido; sem caminho, hash (o mais antigo). Caminho
/// presente sem casar nome/hash = estranho, nao casa.
fn escolher_registro_download(
    registros: &[RegistroDownload],
    hash: u64,
    path: Option<&std::path::Path>,
) -> Option<usize> {
    if let Some(caminho) = path {
        // 2.40.0 item 21: caminho reportado so vale se for
        // EXATAMENTE o parcial reservado (caixa ignorada no
        // Windows). Nome/hash parecidos nao casam: path
        // estranho nao entra em tamanho nem apagamento.
        return registros.iter().position(|r| {
            r.destino == caminho
                || (cfg!(windows)
                    && r.destino.to_string_lossy()
                        .eq_ignore_ascii_case(
                            &caminho.to_string_lossy()))
        });
    }
    registros.iter().position(|r| r.hash_url == hash)
}

/// Orcamento de downloads (item 12/30): teto simultaneo nao
/// limita rajada sequencial (iframe/pagina disparando arquivo
/// atras de arquivo p/ Downloads). 20 de rajada, refill de
/// 20/min — baixar varios anexos na mao nao encosta nisto.
static ORCAMENTO_DOWNLOADS: Mutex<BaldeFichas> = Mutex::new(BaldeFichas {
    fichas: 20.0,
    ultimo: None,
});
fn orcamento_download_ok() -> bool {
    balde_tentar(&ORCAMENTO_DOWNLOADS, 1.0, 20.0, 20.0 / 60.0)
}
/// Devolve a ficha (item 32): recusa depois do orcamento
/// (sem destino seguro) nao consome o download legitimo.
fn orcamento_download_devolver() {
    let mut balde = ORCAMENTO_DOWNLOADS
        .lock().unwrap_or_else(|e| e.into_inner());
    balde.fichas = (balde.fichas + 1.0).min(20.0);
}

/// Orcamento de BYTES de download (pos-2.37.1 frente C
/// item 10): contagem sozinha (20/min) com teto de 64 MiB
/// por arquivo permitia ~1,25 GiB/min sem gesto nenhum.
/// Agora cada download RESERVA bytes (data: pelo tamanho
/// da URL; blob/http pela estimativa de anexo+folga) contra
/// um teto por minuto e um teto total da sessao, e o
/// Finished reconcilia com o tamanho real (reserva maior
/// que o real devolve a diferenca; real maior cobra a
/// diferenca da sessao e bloqueia os proximos). Download
/// sem intencao de clique nem chega aqui (item 11).
const DOWNLOAD_BYTES_POR_MINUTO: u64 = 256 * 1024 * 1024;
const DOWNLOAD_BYTES_SESSAO: u64 = 2 * 1024 * 1024 * 1024;
const DOWNLOAD_RESERVA_ESTIMADA: u64 = 16 * 1024 * 1024;
struct OrcamentoBytesDownload {
    /// (id, segundo unix, bytes reservados/reais)
    eventos: Vec<(u64, u64, u64)>,
    sessao_bytes: u64,
}
static DOWNLOAD_BYTES: Mutex<OrcamentoBytesDownload> =
    Mutex::new(OrcamentoBytesDownload {
        eventos: Vec::new(),
        sessao_bytes: 0,
    });
/// Reserva cabe? Pura p/ teste (segundos injetados).
fn download_bytes_cabe(
    eventos: &[(u64, u64, u64)],
    sessao_bytes: u64,
    agora: u64,
    reserva: u64,
) -> bool {
    let no_minuto: u64 = eventos.iter()
        .filter(|(_, t, _)| agora.saturating_sub(*t) < 60)
        .map(|(_, _, b)| *b)
        .sum();
    no_minuto.saturating_add(reserva) <= DOWNLOAD_BYTES_POR_MINUTO
        && sessao_bytes.saturating_add(reserva)
            <= DOWNLOAD_BYTES_SESSAO
}
fn reservar_bytes_download(id: u64, reserva: u64) -> bool {
    let agora = agora_unix_secs();
    let mut orc = DOWNLOAD_BYTES
        .lock().unwrap_or_else(|e| e.into_inner());
    orc.eventos.retain(|(_, t, _)| agora.saturating_sub(*t) < 3600);
    if !download_bytes_cabe(&orc.eventos, orc.sessao_bytes,
        agora, reserva)
    {
        return false;
    }
    orc.eventos.push((id, agora, reserva));
    orc.sessao_bytes = orc.sessao_bytes.saturating_add(reserva);
    true
}
fn devolver_bytes_download(id: u64) {
    let mut orc = DOWNLOAD_BYTES
        .lock().unwrap_or_else(|e| e.into_inner());
    if let Some(pos) = orc.eventos.iter().position(|(i, _, _)| *i == id) {
        let (_, _, reserva) = orc.eventos.remove(pos);
        orc.sessao_bytes = orc.sessao_bytes.saturating_sub(reserva);
    }
}
/// Finished: troca a reserva pelo real no evento e na
/// sessao (real maior que a reserva cobra a diferenca).
fn reconciliar_bytes_download(id: u64, reserva: u64, real: u64) {
    let mut orc = DOWNLOAD_BYTES
        .lock().unwrap_or_else(|e| e.into_inner());
    if let Some(evento) =
        orc.eventos.iter_mut().find(|(i, _, _)| *i == id)
    {
        evento.2 = real;
    }
    orc.sessao_bytes = orc.sessao_bytes
        .saturating_sub(reserva)
        .saturating_add(real);
}
/// Reserva estimada pelo tipo de URL (pura p/ teste).
fn reserva_bytes_download(url: &tauri::Url) -> u64 {
    if url.scheme() == "data" {
        // base64: ~3/4 do texto; teto do data: e 16 MiB.
        ((url.as_str().len() as u64) * 3 / 4)
            .clamp(1, DOWNLOAD_TETO_BYTES)
    } else {
        DOWNLOAD_RESERVA_ESTIMADA
    }
}
/// Arquivo de download conferido de verdade (item 39):
/// tamanho > 0, ou vazio MAS com mtime diferente do
/// placeholder reservado (download legitimo de 0 byte
/// reescreve o arquivo). Placeholder intacto = o WebView
/// disse sucesso sem escrever nada.
fn arquivo_download_conferido(
    tamanho: u64,
    modificado: Option<std::time::SystemTime>,
    placeholder: Option<std::time::SystemTime>,
) -> bool {
    tamanho > 0
        || (modificado.is_some() && placeholder.is_some()
            && modificado != placeholder)
}
/// Nome p/ notificacao/log (item 40): seguro (sem bidi/
/// controle/zero-width/caminho) e curto.
fn nome_download_exibicao(nome: &str) -> String {
    let seguro = nome_download_seguro(nome);
    let curto = sanitizar_texto_exibicao(&seguro, 120);
    if curto.is_empty() { "arquivo".into() } else { curto }
}
/// Texto honesto do destino (item 42).
fn texto_pasta_download(pasta_tipo: &str) -> &'static str {
    match pasta_tipo {
        "downloads" => "na pasta de downloads",
        "configuracao" => "na pasta de configuração do FST             (não achei a pasta de downloads)",
        _ => "na pasta atual do aplicativo             (não achei a pasta de downloads)",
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
        // Teto do data: (28 + item 30): o uso legitimo do FST
        // e blob: (backup/anexo) ou http do servidor; data:
        // nao carrega origem e o on_download do Tauri nao diz
        // o frame — iframe alheio embutido na pagina do
        // servidor nao e distinguivel do frame principal aqui
        // (limite honesto). Mitigacao: teto bem menor (anexo
        // tem no maximo 10 MB), mediatype inofensivo abaixo,
        // extensao perigosa barrada e orcamento de downloads.
        if url.as_str().len() > 16 * 1024 * 1024 { return false; }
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
            | "dylib" | "ax" | "nupkg" | "mof" | "pol"
            // 2.40.0 item 22: lacunas da lista.
            | "cab" | "asx" | "msh" | "msh1" | "msh2" | "mshxml"
            | "msh1xml" | "msh2xml" | "vb" | "wmd" | "wmz" | "xnk"
            | "csh" | "ksh" | "tcsh" | "action" | "terminal")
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
/// CSP da tela local (tauri.conf, frente C item 43):
/// script/style/font/manifest so 'self'; frame/worker/
/// media/object 'none'; img sem data:. O resíduo
/// connect-src/img-src http:/https: e necessario: a prova
/// do servidor (health + icones) e a busca do link falam
/// com origem arbitraria digitada/salva/publicada (tunel,
/// LAN, localhost) que nao da p/ listar na CSP estatica.
/// JS local comprometido ainda poderia sondar a LAN por
/// fetch/img — mitigado por script-src 'self' (nada
/// externo executa) e pelos tetos de comando no Rust.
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
// Frente C item 24 (irmao): ponte interna ausente nao mata
// o script com TypeError sincrono — invoke/getVersion
// rejeitam com erro legivel e o rotulo volta null.
const invocarInterno = (cmd, args) => {
  const internos = window.__TAURI_INTERNALS__;
  if (!internos || typeof internos.invoke !== 'function') {
    return Promise.reject(
      new Error('ponte do aplicativo indisponivel'));
  }
  // Token de sessao do frame principal (2.40.0 item 9):
  // iframe de origem antiga com capability acumulada nao
  // tem o token (script so roda no frame principal) e o
  // Rust recusa o comando dele.
  if (!cmd.startsWith('plugin:')) {
    args = Object.assign({}, args || {},
      { __fstToken: '__FST_TOKEN_SESSAO__' });
  }
  return internos.invoke(cmd, args);
};
Object.defineProperty(window, '__TAURI__', { value: Object.freeze({
  core: Object.freeze({
    invoke: (cmd, args) => {
      // Teto antes do IPC (item 29): pagina legitima nunca
      // manda payload gigante; o Rust confere de novo.
      try {
        if (JSON.stringify(args || {}).length > 65536) {
          return Promise.reject(new Error('payload grande demais'));
        }
      } catch (e) { return Promise.reject(e); }
      return invocarInterno(cmd, args);
    },
  }),
  app: Object.freeze({
    getVersion: () => invocarInterno('plugin:app|version'),
  }),
  window: Object.freeze({
    getCurrentWindow: () => ({
      label: (window.__TAURI_INTERNALS__ &&
        window.__TAURI_INTERNALS__.metadata &&
        window.__TAURI_INTERNALS__.metadata.currentWindow &&
        window.__TAURI_INTERNALS__.metadata.currentWindow.label)
        || null,
    }),
  }),
}) });
// Gesto confiado (frente C itens 10/11/17): so evento
// isTrusted no frame principal conta; script nao forja.
// Clique em link/botao/download/menu de contexto registra
// intencao de UM download no Rust (que confere a origem).
let ultimoGestoEm = 0;
const registrarGesto = (intencaoDownload, longa) => {
  try {
    invocarInterno('registrar_gesto_usuario', {
      intencaoDownload: !!intencaoDownload, longa: !!longa,
    }).catch(() => {});
  } catch (e) { /* sem ponte: download/abertura sem gesto */ }
};
const gestoGenerico = (e) => {
  if (!e.isTrusted || e.repeat) return;
  const agora = Date.now();
  if (agora - ultimoGestoEm < 2000) return;
  ultimoGestoEm = agora;
  registrarGesto(false, false);
};
window.addEventListener('pointerdown', gestoGenerico, true);
window.addEventListener('keydown', gestoGenerico, true);
window.addEventListener('click', (e) => {
  if (!e.isTrusted || !e.target || !e.target.closest) return;
  ultimoGestoEm = Date.now();
  // 2.40.0 item 15: intencao de download so de link de
  // download (longa) ou link comum (imediata). Botao
  // generico (mutar etc.) e so gesto, sem armar download.
  // Backup pede intencao explicita no codigo da pagina.
  if (e.target.closest('a[download]')) {
    registrarGesto(true, true);
  } else if (e.target.closest('a[href]')) {
    registrarGesto(true, false);
  } else {
    registrarGesto(false, false);
  }
}, true);
window.addEventListener('contextmenu', (e) => {
  if (e.isTrusted) registrarGesto(true, false);
}, true);
}
"#;

/// Token de sessao do frame principal (2.40.0 item 9):
/// aleatorio por processo, embutido so no script do frame
/// principal; o wrapper IPC exige ele em todo comando do
/// app. Iframe de origem antiga (capability acumulada)
/// chamando __TAURI_INTERNALS__ direto nao tem o token.
static TOKEN_SESSAO: std::sync::OnceLock<String> =
    std::sync::OnceLock::new();

fn token_sessao() -> &'static str {
    TOKEN_SESSAO.get_or_init(|| {
        let mut bytes = [0u8; 32];
        let mut ok = false;
        #[cfg(windows)]
        {
            use windows_sys::Win32::Security::Cryptography::{
                BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            };
            ok = unsafe {
                BCryptGenRandom(
                    std::ptr::null_mut(),
                    bytes.as_mut_ptr(),
                    bytes.len() as u32,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                ) >= 0
            };
        }
        #[cfg(not(windows))]
        {
            use std::io::Read;
            if let Ok(mut f) = std::fs::File::open("/dev/urandom") {
                ok = f.read_exact(&mut bytes).is_ok();
            }
        }
        if !ok {
            // Ultimo recurso (nunca so tempo/pid): mistura
            // nanos, pid e endereco de pilha em xorshift.
            let mut estado = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(0x9e3779b97f4a7c15)
                ^ (std::process::id() as u64) << 32
                ^ (&bytes as *const _ as u64);
            for b in bytes.iter_mut() {
                estado ^= estado << 13;
                estado ^= estado >> 7;
                estado ^= estado << 17;
                *b = estado as u8;
            }
        }
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    })
}

fn shim_tauri() -> String {
    SHIM_TAURI.replace("__FST_TOKEN_SESSAO__", token_sessao())
}

/// Payload traz o token do frame principal? Pura p/ teste.
fn token_ipc_ok(corpo: &tauri::ipc::InvokeBody, token: &str) -> bool {
    match corpo {
        tauri::ipc::InvokeBody::Json(valor) => valor
            .get("__fstToken")
            .and_then(|v| v.as_str())
            .map(|t| {
                t.len() == token.len()
                    && t.bytes().zip(token.bytes())
                        .fold(0u8, |acc, (a, b)| acc | (a ^ b)) == 0
            })
            .unwrap_or(false),
        tauri::ipc::InvokeBody::Raw(_) => false,
    }
}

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
    geometria_ajustada(x, y, largura, altura, areas)
        .map(|(x, y, _, _, _)| (x, y))
}

/// Geometria salva ajustada a work area de MAIOR intersecao
/// (pos-2.36.0 item 32): posicao E tamanho juntos — antes a
/// posicao clampava com o tamanho salvo e o tamanho era
/// cortado depois contra outra area (a do canto), e janela
/// maior que a area de maior intersecao nascia transbordando
/// dela. Devolve (x, y, largura, altura, area escolhida) com
/// tamanho no maximo o da area e posicao clampada p/ caber
/// inteira; intersecao pequena demais (<160x80 visiveis, ex.:
/// monitor que saiu) = None e a janela nasce na posicao padrao.
fn geometria_ajustada(
    x: f64, y: f64, largura: f64, altura: f64,
    areas: &[(f64, f64, f64, f64)],
) -> Option<(f64, f64, f64, f64, (f64, f64, f64, f64))> {
    geometria_ajustada_moldura(x, y, largura, altura, areas, 0.0, 0.0, 0.0)
}

/// Geometria com moldura (pos-2.37.0 item 14): posicao e a
/// EXTERNA (outer_position) e tamanho e o INTERNO
/// (inner_size) — clamp direto misturava os dois e a janela
/// nascia transbordando a work area pela moldura (titulo +
/// bordas, ~16x40 logicos) ou deslocada do snap. Aqui o
/// retangulo externo (posicao + interno + moldura) e que
/// cabe na area, com tolerancia de borda p/ o snap do
/// Windows (retangulo externo snapado passa ~8px da work
/// area pelas bordas invisiveis; clamp duro deslocava a
/// janela snapada). Devolve posicao externa e tamanho
/// interno ajustados. Pura p/ teste.
fn geometria_ajustada_moldura(
    x: f64, y: f64, largura: f64, altura: f64,
    areas: &[(f64, f64, f64, f64)],
    moldura_w: f64, moldura_h: f64, borda_snap: f64,
) -> Option<(f64, f64, f64, f64, (f64, f64, f64, f64))> {
    if !x.is_finite() || !y.is_finite()
        || !largura.is_finite() || !altura.is_finite()
        || largura <= 0.0 || altura <= 0.0
    {
        return None;
    }
    let externa_w = largura + moldura_w.max(0.0);
    let externa_h = altura + moldura_h.max(0.0);
    let mut melhor: Option<((f64, f64, f64, f64), f64)> = None;
    for &(ax, ay, aw, ah) in areas {
        if !(aw > 0.0 && ah > 0.0) { continue; }
        let vis_w = (x + externa_w).min(ax + aw) - x.max(ax);
        let vis_h = (y + externa_h).min(ay + ah) - y.max(ay);
        if vis_w < 160.0 || vis_h < 80.0 { continue; }
        let area_vis = vis_w * vis_h;
        if melhor.map(|(_, a)| area_vis > a).unwrap_or(true) {
            melhor = Some(((ax, ay, aw, ah), area_vis));
        }
    }
    let ((ax, ay, aw, ah), _) = melhor?;
    let borda = borda_snap.max(0.0);
    let externa_w = externa_w.min(aw + 2.0 * borda);
    let externa_h = externa_h.min(ah + 2.0 * borda);
    let novo_x = x.clamp(
        ax - borda, (ax + aw - externa_w + borda).max(ax - borda));
    let novo_y = y.clamp(
        ay - borda, (ay + ah - externa_h + borda).max(ay - borda));
    let largura = (externa_w - moldura_w.max(0.0)).max(1.0);
    let altura = (externa_h - moldura_h.max(0.0)).max(1.0);
    Some((novo_x, novo_y, largura, altura, (ax, ay, aw, ah)))
}

/// Reposicao de janela EXISTENTE fora da tela (pos-2.37.1
/// frente B item 7): retangulo EXTERNO atual contra as work
/// areas atuais. Intersecao suficiente = clamp p/ caber
/// inteira na area de maior intersecao; fora de tudo
/// (monitor desconectado com o app escondido) = centro da
/// area principal (a que contem a origem, senao a primeira),
/// tamanho cortado p/ caber. Sem areas legiveis = None
/// (nao mexe: nao da p/ provar que esta fora). Pura p/ teste.
#[allow(dead_code)]
fn reposicao_janela_fora_da_tela(
    x: f64, y: f64, largura_externa: f64, altura_externa: f64,
    areas: &[(f64, f64, f64, f64)],
) -> Option<(f64, f64, f64, f64)> {
    if areas.is_empty()
        || !x.is_finite() || !y.is_finite()
        || !(largura_externa > 0.0) || !(altura_externa > 0.0)
    {
        return None;
    }
    if let Some((nx, ny, nw, nh, _)) = geometria_ajustada(
        x, y, largura_externa, altura_externa, areas)
    {
        return Some((nx, ny, nw, nh));
    }
    let &(ax, ay, aw, ah) = areas.iter()
        .find(|(ax, ay, aw, ah)| {
            *ax <= 0.0 && 0.0 < ax + aw && *ay <= 0.0 && 0.0 < ay + ah
        })
        .or_else(|| areas.first())?;
    if !(aw > 0.0 && ah > 0.0) {
        return None;
    }
    let nw = largura_externa.min(aw);
    let nh = altura_externa.min(ah);
    Some((
        ax + ((aw - nw) / 2.0).max(0.0),
        ay + ((ah - nh) / 2.0).max(0.0),
        nw,
        nh,
    ))
}

/// Janela esta alcancavel numa work area atual? (item 7:
/// visivel/focada fora da tela nao e "abriu" — a mencao nao
/// limpa e o clique na bandeja nao parece morto.)
fn janela_na_tela(app: &AppHandle, window: &WebviewWindow) -> bool {
    if window.is_maximized().unwrap_or(false) {
        return true;
    }
    let (Ok(posicao), Ok(externo)) =
        (window.outer_position(), window.outer_size())
    else {
        return false;
    };
    let (_, areas_fisicas, _) = areas_monitores(app);
    if areas_fisicas.is_empty() {
        return true; // sem leitura de monitor, nao condena
    }
    geometria_ajustada(
        posicao.x as f64, posicao.y as f64,
        externo.width as f64, externo.height as f64,
        &areas_fisicas,
    ).is_some()
}

/// Antes de mostrar janela existente (principal ou
/// configuracoes), confere a geometria contra os monitores
/// DE AGORA e reposiciona/clampa se preciso (item 7:
/// monitor desconectado com o app escondido fazia o clique
/// na bandeja "nao fazer nada" — janela visivel fora da
/// tela, mencao limpa). Maximizada nao mexe. Devolve se a
/// janela ficou alcancavel.
fn garantir_janela_na_tela(
    app: &AppHandle, window: &WebviewWindow,
) -> bool {
    if window.is_maximized().unwrap_or(false) {
        return true;
    }
    let (Ok(posicao), Ok(externo), Ok(interno)) = (
        window.outer_position(),
        window.outer_size(),
        window.inner_size(),
    ) else {
        return janela_na_tela(app, window);
    };
    let (_, areas_fisicas, _) = areas_monitores(app);
    let Some((nx, ny, nw, nh)) = reposicao_janela_fora_da_tela(
        posicao.x as f64, posicao.y as f64,
        externo.width as f64, externo.height as f64,
        &areas_fisicas,
    ) else {
        return janela_na_tela(app, window);
    };
    let delta_w = externo.width.saturating_sub(interno.width) as f64;
    let delta_h = externo.height.saturating_sub(interno.height) as f64;
    let mudou_pos = (nx - posicao.x as f64).abs() > 1.0
        || (ny - posicao.y as f64).abs() > 1.0;
    let mudou_tam = (nw - externo.width as f64).abs() > 1.0
        || (nh - externo.height as f64).abs() > 1.0;
    if mudou_pos || mudou_tam {
        log_diag(app, &format!(
            "janela {} fora da area visivel: reposicionada de ({}, {}) {}x{} p/ ({:.0}, {:.0}) {:.0}x{:.0} (monitor saiu?)",
            window.label(), posicao.x, posicao.y,
            externo.width, externo.height, nx, ny, nw, nh));
        if mudou_tam {
            if let Err(e) = window.set_size(tauri::PhysicalSize::new(
                (nw - delta_w).max(1.0).round() as u32,
                (nh - delta_h).max(1.0).round() as u32,
            )) {
                log_diag(app, &format!(
                    "reposicionar janela {}: tamanho falhou: {e}",
                    window.label()));
            }
        }
        if let Err(e) = window.set_position(
            tauri::PhysicalPosition::new(
                nx.round() as i32, ny.round() as i32))
        {
            log_diag(app, &format!(
                "reposicionar janela {}: posicao falhou: {e}",
                window.label()));
        }
    }
    janela_na_tela(app, window)
}

/// Janela principal degradada em uso (auditoria pos-2.35.2
/// item 20): reserva simples ou janela vinda de tauri.conf
/// antigo. Marcada e logada, nunca silenciosa.
static JANELA_PRINCIPAL_DEGRADADA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);


/// Minimo adaptado a work area logica (pos-2.35.2 item 14):
/// 800x560/420x520 fixos nasciam cortados em 1366x768 a
/// 150-200% (work area logica ~683x344 a 200%). O minimo
/// nunca passa da work area (margem de 8) e nunca cai abaixo
/// de 280x200 logicos quando a tela comporta — layout rola,
/// janela cortada sem alcancar botoes e pior.
fn tamanho_minimo_adaptado(
    min_w: f64, min_h: f64, work_w: f64, work_h: f64,
) -> (f64, f64) {
    let adapta = |minimo: f64, work: f64, piso: f64| {
        if !work.is_finite() || work <= 0.0 {
            return minimo;
        }
        minimo.min((work - 8.0).max(piso.min(work)))
    };
    (adapta(min_w, work_w, 280.0), adapta(min_h, work_h, 200.0))
}

/// Tamanho inicial que cabe na work area logica (item 14):
/// padrao/salvo maior que a tela nasce do tamanho da tela,
/// nao cortado; nunca abaixo do minimo adaptado.
fn tamanho_inicial_adaptado(
    largura: f64, altura: f64,
    min_w: f64, min_h: f64, work_w: f64, work_h: f64,
) -> (f64, f64) {
    let (min_w, min_h) =
        tamanho_minimo_adaptado(min_w, min_h, work_w, work_h);
    let cabe = |valor: f64, minimo: f64, work: f64| {
        if !work.is_finite() || work <= 0.0 {
            return valor.max(minimo);
        }
        valor.min(work).max(minimo)
    };
    (cabe(largura, min_w, work_w), cabe(altura, min_h, work_h))
}

/// Work areas dos monitores lidas UMA vez (item 23: a
/// criacao da principal lia available_monitors 2x — logica
/// e fisica). Devolve (areas logicas, areas fisicas,
/// work area logica do monitor principal p/ minimo/tamanho).
fn areas_monitores(
    app: &AppHandle,
) -> (Vec<(f64, f64, f64, f64)>, Vec<(f64, f64, f64, f64)>, (f64, f64)) {
    let monitores = app.available_monitors().unwrap_or_default();
    let mut logicas = Vec::new();
    let mut fisicas = Vec::new();
    for m in &monitores {
        let escala = m.scale_factor();
        let area = m.work_area();
        fisicas.push((area.position.x as f64,
            area.position.y as f64,
            area.size.width as f64,
            area.size.height as f64));
        logicas.push((area.position.x as f64 / escala,
            area.position.y as f64 / escala,
            area.size.width as f64 / escala,
            area.size.height as f64 / escala));
    }
    // Monitor principal p/ minimo: o primario se der p/
    // identificar pela posicao (0,0 logico/fisico), senao a
    // MENOR work area (minimo que cabe em qualquer monitor).
    let principal = logicas.iter()
        .find(|(x, y, _, _)| *x == 0.0 && *y == 0.0)
        .map(|(_, _, w, h)| (*w, *h))
        .or_else(|| logicas.iter()
            .map(|(_, _, w, h)| (*w, *h))
            .min_by(|a, b| (a.0 * a.1).partial_cmp(&(b.0 * b.1))
                .unwrap_or(std::cmp::Ordering::Equal)))
        .unwrap_or((0.0, 0.0));
    (logicas, fisicas, principal)
}

/// Minimo acompanha o monitor atual (pos-2.36.0 item 21): o
/// min_inner_size nascia adaptado a work area da abertura e
/// nunca mudava — arrastar p/ monitor menor/escala maior
/// deixava o minimo maior que a tela (janela cortada, botoes
/// inalcancaveis) e p/ monitor maior o minimo pequeno demais
/// perdia o piso do layout. Chamado em Moved/ScaleFactorChanged;
/// cache evita set_min_size a cada pixel do arrasto.
fn ajustar_minimo_janela(window: &WebviewWindow) {
    // 2.40.0 item 35: arrasto nao consulta monitor a cada
    // pixel — no maximo a cada 100ms por janela.
    {
        static ULTIMO: Mutex<Vec<(String, std::time::Instant)>> =
            Mutex::new(Vec::new());
        let agora = std::time::Instant::now();
        let mut lista = ULTIMO.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, ultimo)) =
            lista.iter_mut().find(|(l, _)| l == window.label())
        {
            if agora.duration_since(*ultimo)
                < std::time::Duration::from_millis(100)
            {
                return;
            }
            *ultimo = agora;
        } else {
            lista.push((window.label().to_string(), agora));
        }
    }
    let (base_w, base_h) = match window.label() {
        "main" => (800.0, 560.0),
        "config" => (420.0, 520.0),
        _ => return,
    };
    if window.is_maximized().unwrap_or(false)
        || window.is_minimized().unwrap_or(false)
    {
        return;
    }
    let Ok(Some(monitor)) = window.current_monitor() else { return };
    let escala = monitor.scale_factor();
    if !(escala > 0.0) {
        return;
    }
    let area = monitor.work_area();
    let (work_w, work_h) = (
        area.size.width as f64 / escala,
        area.size.height as f64 / escala,
    );
    let (min_w, min_h) =
        tamanho_minimo_adaptado(base_w, base_h, work_w, work_h);
    let chave = (
        window.label().to_string(),
        (min_w * 100.0).round() as i64,
        (min_h * 100.0).round() as i64,
    );
    {
        let aplicados = MINIMO_APLICADO
            .lock().unwrap_or_else(|e| e.into_inner());
        if aplicados.contains(&chave) {
            return;
        }
    }
    // Item 15: so cacheia se aplicou de verdade.
    if window.set_min_size(
        Some(tauri::LogicalSize::new(min_w, min_h))).is_ok()
    {
        let mut aplicados = MINIMO_APLICADO
            .lock().unwrap_or_else(|e| e.into_inner());
        aplicados.retain(|(rotulo, _, _)| rotulo != window.label());
        aplicados.push(chave);
    }
}

/// Cache do minimo aplicado por rotulo (item 21 + pos-2.37.0
/// item 15): janela destruida/recriada nasce com o minimo do
/// builder, nao o do cache — invalidar no Destroyed e na
/// criacao, senao o ajuste p/ o monitor atual era pulado
/// como "ja aplicado" numa janela que nunca o recebeu.
static MINIMO_APLICADO: Mutex<Vec<(String, i64, i64)>> =
    Mutex::new(Vec::new());
fn invalidar_minimo_aplicado(rotulo: &str) {
    MINIMO_APLICADO
        .lock().unwrap_or_else(|e| e.into_inner())
        .retain(|(r, _, _)| r != rotulo);
}

fn criar_janela_principal(app: &AppHandle) -> Result<WebviewWindow, String> {
    criar_janela_principal_com(app, false)
}

/// simples=true e a reserva do setup (item 20): sem tamanho/
/// posicao salvos nem maximizada, mas com os MESMOS handlers
/// de navegacao/nova janela/download da principal completa —
/// antes a reserva nascia sem handler nenhum e virava a
/// janela permanente degradada em silencio.
fn criar_janela_principal_com(
    app: &AppHandle, simples: bool,
) -> Result<WebviewWindow, String> {
    let handle_nav = app.clone();
    let handle_new = app.clone();
    let handle_dl = app.clone();
    // Tamanho/posicao salvos (46), conferidos contra os monitores:
    // posicao fora de qualquer monitor atual e ignorada (janela
    // nunca nasce fora da tela porque um monitor saiu).
    let cfg = config_do_app(app);
    // Monitores lidos uma vez so (item 23), reusados na
    // posicao logica e no fisico salvo abaixo.
    let (areas_logicas, areas_fisicas, work_principal) =
        areas_monitores(app);
    // Item 32: salvo menor que o minimo cheio (800x560) e
    // legitimo em tela pequena/escala alta (minimo adaptado
    // desce a 280x200) — o filtro antigo descartava e a janela
    // renascia 1280x800 cortada a cada abertura.
    let largura_salva = if simples { 1280.0 } else {
        cfg.window_width.filter(|v| (280.0..=7680.0).contains(v))
            .unwrap_or(1280.0)
    };
    let altura_salva = if simples { 800.0 } else {
        cfg.window_height.filter(|v| (200.0..=4320.0).contains(v))
            .unwrap_or(800.0)
    };
    // Item 14: minimo e tamanho inicial cabem na work area
    // (tela pequena/escala alta nao nasce cortada). Salvo
    // maior continua valendo em tela que comporta. Monitor
    // da posicao salva manda (secundario maior nao e
    // espremido pelo primario pequeno, e vice-versa).
    let work_janela = match (cfg.window_x, cfg.window_y) {
        (Some(x), Some(y)) if !simples => areas_logicas.iter()
            .find(|(ax, ay, aw, ah)| {
                x >= *ax && x < ax + aw && y >= *ay && y < ay + ah
            })
            .map(|(_, _, w, h)| (*w, *h))
            .unwrap_or(work_principal),
        _ => work_principal,
    };
    let (mut min_w, mut min_h) = tamanho_minimo_adaptado(
        800.0, 560.0, work_janela.0, work_janela.1);
    let (mut largura, mut altura) = tamanho_inicial_adaptado(
        largura_salva, altura_salva, 800.0, 560.0,
        work_janela.0, work_janela.1);
    // Posicao+tamanho logicos ajustados juntos a area de maior
    // intersecao (itens 5/19/32): a area escolhida manda no
    // minimo e no teto do tamanho, nao a do canto salvo.
    let mut posicao_ajustada = match if simples {
        (None, None)
    } else {
        (cfg.window_x, cfg.window_y)
    } {
        (Some(x), Some(y)) => geometria_ajustada_moldura(
            x, y, largura, altura, &areas_logicas,
            16.0, 40.0, 8.0)
            .map(|(ax, ay, aw, ah, area)| {
                let (novo_min_w, novo_min_h) = tamanho_minimo_adaptado(
                    800.0, 560.0, area.2, area.3);
                min_w = novo_min_w;
                min_h = novo_min_h;
                largura = aw.max(min_w).min(area.2.max(min_w));
                altura = ah.max(min_h).min(area.3.max(min_h));
                (ax, ay)
            }),
        _ => None,
    };
    // Maximizada no monitor onde ela estava maximizada
    // (item 32): o ponto fisico salvo escolhe a area; a janela
    // nasce dentro dela (posicao de restauracao clampada) e o
    // builder maximiza nesse monitor, nao no do retangulo
    // antigo de restauracao.
    if cfg.window_maximized && !simples {
        if let (Some(mx), Some(my)) = (cfg.window_max_x, cfg.window_max_y) {
            if let Some(indice) = areas_fisicas.iter().position(
                |(ax, ay, aw, ah)| {
                    (mx as f64) >= *ax && (mx as f64) < ax + aw
                        && (my as f64) >= *ay && (my as f64) < ay + ah
                })
            {
                if let Some(&(ax, ay, aw, ah)) =
                    areas_logicas.get(indice)
                {
                    let (novo_min_w, novo_min_h) =
                        tamanho_minimo_adaptado(800.0, 560.0, aw, ah);
                    min_w = novo_min_w;
                    min_h = novo_min_h;
                    largura = largura.min(aw.max(min_w));
                    altura = altura.min(ah.max(min_h));
                    let (px, py) = posicao_ajustada
                        .unwrap_or((ax + 40.0, ay + 40.0));
                    // Item 14: retangulo externo (interno +
                    // moldura) dentro do monitor da maximizada.
                    posicao_ajustada = Some((
                        px.clamp(ax - 8.0,
                            (ax + aw - largura - 16.0 + 8.0)
                                .max(ax - 8.0)),
                        py.clamp(ay - 8.0,
                            (ay + ah - altura - 40.0 + 8.0)
                                .max(ay - 8.0)),
                    ));
                }
            }
        }
    }
    let handle_perm = app.clone();
    let mut builder = WebviewWindowBuilder::new(
        app, "main", WebviewUrl::App("index.html".into()))
        .title("FST - Discord caseiro")
        .initialization_script(shim_tauri())
        // 2.40.0 item 17: zoom por teclado/pinca acessivel.
        .zoom_hotkeys_enabled(true)
        // 2.40.0 item 16: sem autofill de senha/cartao e
        // autoplay so apos gesto no documento.
        .additional_browser_args(
            "--disable-features=AutofillServerCommunication,PasswordManagerOnboarding --autoplay-policy=document-user-activation-required")
        // 2.40.0 item 16: politica explicita — mic/camera/
        // tela/notificacao/clipboard so na pagina do
        // servidor salvo (ou tela local); resto negado.
        .on_permission_request(move |webview, kind| {
            let na_pagina = webview.url().map(|url| {
                url_local_do_app(&url)
                    || server_url_do_app(&handle_perm).trim()
                        .parse::<tauri::Url>()
                        .map(|salvo| mesma_origem(&url, &salvo))
                        .unwrap_or(false)
            }).unwrap_or(false);
            if na_pagina && matches!(kind,
                PermissionKind::Microphone
                | PermissionKind::Camera
                | PermissionKind::DisplayCapture
                | PermissionKind::Notifications
                | PermissionKind::ClipboardRead)
            {
                PermissionResponse::Allow
            } else {
                PermissionResponse::Deny
            }
        })
        // Fundo escuro desde o nascimento (item 23): sem
        // isto a janela piscava branca antes da pagina
        // pintar (Onix/tela local sao escuros).
        .background_color(tauri::window::Color(0x0a, 0x0a, 0x0a, 0xff))
        .inner_size(largura, altura)
        .min_inner_size(min_w, min_h)
        .visible(false);
    if let Some((pos_x, pos_y)) = posicao_ajustada {
        builder = builder.position(pos_x, pos_y);
    }
    if cfg.window_maximized && !simples {
        builder = builder.maximized(true);
    }
    let janela = builder
        .on_navigation(move |url| navegacao_permitida(&handle_nav, url))
        .on_new_window(move |url, _features| {
            // Pos-2.37.0 item 35: _blank NUNCA navega a janela
            // principal — nem mesma origem, nem /uploads/ em
            // qualquer variante de prefixo (sem barra, caixa
            // alta, %2f, barra dupla...): navegar derrubava a
            // call/tela do chat. Link web abre no navegador do
            // sistema (com rate limit); resto e negado.
            if matches!(url.scheme(), "http" | "https" | "mailto" | "tel") {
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
                let nome_pedido = nome_pedido_download(destination, &url);
                // Pos-2.37.0 item 32: recusa barata (origem/
                // executavel) ANTES de orcamento e vaga — spam
                // de download recusado nao queima o orcamento
                // do download legitimo seguinte.
                if !download_permitido(
                    &handle_dl, &url, webview.url().ok().as_ref()) {
                    registrar_recusa_download(&url, &nome_pedido);
                    log_diag_limitado(&handle_dl, "download-recusado",
                        &format!("download recusado (origem alheia): {}", url_sem_token(&url)));
                    return false;
                }
                // Item 27/38: executavel/script nao baixa em
                // silencio — e a conferencia e no nome FINAL
                // (destino sugerido OU ultimo trecho da URL quando
                // o destino vem vazio; antes esse caminho nao era
                // conferido e um .exe da URL baixava).
                if extensao_perigosa_download(&nome_pedido) {
                    registrar_recusa_download(&url, &nome_pedido);
                    // Item 40: nome cru (bidi/controle/
                    // zero-width/tamanho) nao vai p/ log nem
                    // notificacao.
                    let nome_exibicao =
                        nome_download_exibicao(&nome_pedido);
                    log_diag_limitado(&handle_dl, "download-executavel",
                        &format!("download de executavel bloqueado: {nome_exibicao}"));
                    // Item 32: notificacao com rate — spam de
                    // .exe nao vira enxurrada de notificacao.
                    if comando_rate_ok("download-executavel-aviso", 60_000) {
                        use tauri_plugin_notification::NotificationExt;
                        if let Err(e) = handle_dl.notification().builder()
                            .title("FST — download bloqueado")
                            .body(format!(
                                "{nome_exibicao} e executavel/script e nao foi baixado. Se voce confia, baixe pelo navegador."))
                            .show()
                        {
                            log_diag(&handle_dl, &format!(
                                "FALHA ao avisar download bloqueado: {e}"));
                        }
                    }
                    return false;
                }
                // Frente C item 11: download exige intencao
                // de clique no frame principal (link/botao/
                // download/menu de contexto, gesto confiado
                // do shim). Iframe de terceiro/embed/previa
                // disparando download (blob/data/http da
                // origem salva) sem clique nao baixa. Recusa
                // abaixo devolve a intencao.
                if !consumir_intencao_download() {
                    registrar_recusa_download(&url, &nome_pedido);
                    log_diag_limitado(&handle_dl, "download-sem-clique",
                        &format!("download recusado sem clique no FST (embed/previa nao baixa sozinho): {}",
                            url_sem_token(&url)));
                    if comando_rate_ok("download-sem-clique-aviso", 60_000) {
                        use tauri_plugin_notification::NotificationExt;
                        let _ = handle_dl.notification().builder()
                            .title("FST — download bloqueado")
                            .body("Um download sem clique seu foi bloqueado. Se era voce, clique no anexo de novo.")
                            .show();
                    }
                    return false;
                }
                // item 20: vaga reservada atomicamente; recusa
                // abaixo devolve a vaga (e a ficha, item 32)
                if !reservar_download(&DOWNLOADS_ATIVOS) {
                    registrar_recusa_download(&url, &nome_pedido);
                    devolver_intencao_download();
                    log_diag_limitado(&handle_dl, "download-rajada",
                        "download recusado: teto de simultaneos");
                    return false;
                }
                // Orcamento de rajada sequencial (item 12/30),
                // so p/ download que passou nas recusas.
                if !orcamento_download_ok() {
                    registrar_recusa_download(&url, &nome_pedido);
                    liberar_download(&DOWNLOADS_ATIVOS);
                    devolver_intencao_download();
                    log_diag_limitado(&handle_dl, "download-orcamento",
                        "download recusado: orcamento de downloads esgotado");
                    return false;
                }
                // Orcamento de BYTES (frente C item 10).
                let id_download = DOWNLOAD_PROXIMO_ID.fetch_add(
                    1, std::sync::atomic::Ordering::SeqCst);
                let reserva_bytes = reserva_bytes_download(&url);
                if !reservar_bytes_download(id_download, reserva_bytes) {
                    registrar_recusa_download(&url, &nome_pedido);
                    liberar_download(&DOWNLOADS_ATIVOS);
                    orcamento_download_devolver();
                    devolver_intencao_download();
                    log_diag_limitado(&handle_dl, "download-orcamento-bytes",
                        "download recusado: orcamento de bytes (minuto/sessao) esgotado");
                    if comando_rate_ok("download-bytes-aviso", 60_000) {
                        use tauri_plugin_notification::NotificationExt;
                        let _ = handle_dl.notification().builder()
                            .title("FST — download bloqueado")
                            .body("Baixou muita coisa em pouco tempo; espere um minuto e tente de novo.")
                            .show();
                    }
                    return false;
                }
                // Pasta de destino (frente C item 42):
                // fallback nao e silencioso — log + registro
                // dizem onde caiu de verdade.
                let (pasta, pasta_tipo) = match handle_dl
                    .path().download_dir()
                {
                    Ok(pasta) => (pasta, "downloads"),
                    Err(e) => {
                        log_diag(&handle_dl, &format!(
                            "pasta de downloads nao encontrada ({e}); download vai p/ a pasta de configuracao"));
                        match handle_dl.path().app_config_dir() {
                            Ok(pasta) => (pasta, "configuracao"),
                            Err(e2) => {
                                log_diag(&handle_dl, &format!(
                                    "pasta de configuracao tambem nao encontrada ({e2}); download vai p/ a pasta atual"));
                                (PathBuf::from("."), "atual")
                            }
                        }
                    }
                };
                if let Err(e) = std::fs::create_dir_all(&pasta) {
                    log_diag_limitado(&handle_dl, "download-pasta",
                        &format!("nao consegui criar a pasta de destino ({pasta_tipo}): {e}"));
                }
                let destino_final_reservado =
                    destino_download_unico(&pasta, &nome_pedido);
                match destino_final_reservado
                    .as_ref()
                    .and_then(|final_| {
                        let nome_final = final_
                            .file_name()
                            .map(|n| n.to_string_lossy()
                                .into_owned())
                            .unwrap_or_else(|| "download".into());
                        destino_download_unico(
                            &pasta,
                            &format!(
                                ".fst-parcial-{id_download}-{nome_final}"))
                    }) {
                    Some(destino) => *destination = destino,
                    None => {
                        registrar_recusa_download(&url, &nome_pedido);
                        liberar_download(&DOWNLOADS_ATIVOS);
                        orcamento_download_devolver();
                        devolver_bytes_download(id_download);
                        devolver_intencao_download();
                        log_diag_limitado(&handle_dl, "download-sem-destino",
                            "download recusado: nao consegui reservar destino seguro");
                        return false;
                    }
                }
                let placeholder_modificado =
                    std::fs::metadata(&*destination)
                        .and_then(|m| m.modified()).ok();
                // Trava envenenada recupera (item 27): pular o
                // registro vazava a vaga e o Finished virava
                // "estranho" p/ sempre.
                DOWNLOADS_DESTINOS
                    .lock().unwrap_or_else(|e| e.into_inner())
                    .push(RegistroDownload {
                        id: id_download,
                        destino: destination.clone(),
                        destino_final: destino_final_reservado
                            .clone().unwrap_or_else(|| destination.clone()),
                        nome_pedido: nome_pedido.clone(),
                        hash_url: hash_url_download(&url),
                        inicio: std::time::Instant::now(),
                        vaga_ocupada: true,
                        pasta_tipo,
                        reserva_bytes,
                        placeholder_modificado,
                    });
                iniciar_vigia_downloads();
                // Item 38 + frente C item 38: Requested aceito
                // nao e download comecado/concluido, e o log
                // nao guarda caminho completo (nome de
                // usuario) — so nome seguro + tipo de pasta.
                log_diag(&handle_dl, &format!(
                    "download aceito (destino reservado): {} {}",
                    nome_download_exibicao(&nome_pedido),
                    texto_pasta_download(pasta_tipo)));
                true
            }
            DownloadEvent::Finished { url, path, success } => {
                // Pos-2.28.0 item 20 + item 30: so libera/
                // notifica quem reservou de verdade, casado por
                // escolher_registro_download (caminho exato >
                // hash+nome final > hash+nome pedido > hash sem
                // caminho). Finished de recusado/estranho nao
                // libera vaga de outro nem notifica falha de
                // download que nunca comecou; recusa registrada
                // (hash+nome) tem prioridade no sem-caminho.
                let hash = hash_url_download(&url);
                if path.is_none() {
                    let nome_url = nome_pedido_download(
                        std::path::Path::new(""), &url);
                    let recusado = {
                        let agora = std::time::Instant::now();
                        let mut lista = DOWNLOADS_RECUSADOS
                            .lock().unwrap_or_else(|e| e.into_inner());
                        lista.retain(|(_, _, t)| {
                            agora.duration_since(*t)
                                < std::time::Duration::from_secs(60)
                        });
                        match lista.iter().position(|(h, nome, _)| {
                            *h == hash && *nome == nome_url
                        }) {
                            Some(pos) => { lista.remove(pos); true }
                            None => false,
                        }
                    };
                    if recusado {
                        log_diag_limitado(&handle_dl,
                            "download-finished-recusado",
                            "finished de download recusado ignorado (sem liberar vaga nem notificar)");
                        return true;
                    }
                }
                // Remocao sob a mesma trava do vigia (item 14):
                // depois daqui o vigia nao ve mais este id e
                // nunca trunca o arquivo concluido.
                let registro = {
                    let mut destinos = DOWNLOADS_DESTINOS
                        .lock().unwrap_or_else(|e| e.into_inner());
                    escolher_registro_download(
                        &destinos, hash, path.as_deref())
                        .map(|pos| destinos.remove(pos))
                };
                let Some(registro) = registro else {
                    log_diag_limitado(&handle_dl, "download-finished-estranho",
                        "finished de download estranho ignorado (sem liberar vaga nem notificar)");
                    return true;
                };
                if registro.vaga_ocupada {
                    liberar_download(&DOWNLOADS_ATIVOS);
                }
                let destino_reservado = registro.destino.clone();
                let destino_final = registro.destino_final.clone();
                // 2.40.0 item 21: path reportado estranho e
                // ignorado por completo (nem tamanho, nem
                // apagamento) — so o parcial reservado conta.
                let path = path.filter(|c| {
                    *c == destino_reservado
                        || (cfg!(windows)
                            && c.to_string_lossy()
                                .eq_ignore_ascii_case(
                                    &destino_reservado
                                        .to_string_lossy()))
                });
                // Teto estourado (vigia durante, por id, ou
                // tamanho final conferido no destino E no path
                // reportado): apaga e conta como falha, mesmo
                // com success do WebView.
                let estourou = {
                    let mut lista = DOWNLOADS_ESTOURADOS
                        .lock().unwrap_or_else(|e| e.into_inner());
                    let antes = lista.len();
                    lista.retain(|id| *id != registro.id);
                    lista.len() != antes
                } || [&destino_reservado]
                    .into_iter().chain(path.iter())
                    .any(|c| std::fs::metadata(c)
                        .map(|m| m.len() > DOWNLOAD_TETO_BYTES)
                        .unwrap_or(false));
                // Item 38 + frente C item 39: success do
                // WebView sem arquivo de verdade no disco nao
                // e "concluido" — o placeholder vazio
                // reservado sempre existia e is_file() sempre
                // passava. Confere tamanho/mtime real.
                let tamanho_real = [&destino_reservado]
                    .into_iter().chain(path.iter())
                    .filter_map(|c| std::fs::metadata(c).ok())
                    .filter(|m| m.is_file())
                    .map(|m| m.len())
                    .max().unwrap_or(0);
                let arquivo_presente = [&destino_reservado]
                    .into_iter().chain(path.iter())
                    .any(|c| std::fs::metadata(c)
                        .map(|m| m.is_file()
                            && arquivo_download_conferido(
                                m.len(),
                                m.modified().ok(),
                                registro.placeholder_modificado))
                        .unwrap_or(false));
                // Orcamento de bytes reconciliado com o real
                // (estourado cobra pelo menos o teto).
                reconciliar_bytes_download(
                    registro.id, registro.reserva_bytes,
                    if estourou {
                        tamanho_real.max(DOWNLOAD_TETO_BYTES)
                    } else {
                        tamanho_real
                    });
                let mut sucesso = success && !estourou && arquivo_presente;
                // 2.40.0 item 20: nome final so agora, com
                // arquivo conferido. Se o nome final foi
                // ocupado no meio, escolhe outro unico.
                let mut nome_final_exibicao = destino_final.clone();
                if sucesso {
                    let alvo = if destino_final.exists()
                        && std::fs::metadata(&destino_final)
                            .map(|m| m.len() > 0)
                            .unwrap_or(false)
                    {
                        destino_final.parent()
                            .and_then(|pasta| {
                                destino_download_unico(
                                    pasta,
                                    &destino_final.file_name()
                                        .map(|n| n.to_string_lossy()
                                            .into_owned())
                                        .unwrap_or_else(
                                            || "download".into()))
                            })
                            .unwrap_or_else(|| destino_final.clone())
                    } else {
                        // Placeholder vazio reservado sai p/ o
                        // rename nao falhar no Windows.
                        let _ = std::fs::remove_file(&destino_final);
                        destino_final.clone()
                    };
                    match std::fs::rename(&destino_reservado, &alvo) {
                        Ok(()) => nome_final_exibicao = alvo,
                        Err(e) => {
                            log_diag(&handle_dl, &format!(
                                "download conferido mas nao consegui dar o nome final: {e}"));
                            sucesso = false;
                        }
                    }
                }
                // Falha (pos-2.34.1 item 29): limpa destino
                // reservado E path reportado (parcial de
                // download falho nao e o anexo) e a notificacao
                // conta a verdade conforme a limpeza. Estourado
                // idem: so afirma apagado se apagou.
                let mut falhou_apagar = false;
                if !sucesso {
                    let mut alvos = vec![destino_reservado.clone()];
                    // Placeholder do nome final (vazio, nosso):
                    // sai junto p/ nao sobrar arquivo vazio.
                    if std::fs::metadata(&destino_final)
                        .map(|m| m.len() == 0)
                        .unwrap_or(false)
                    {
                        alvos.push(destino_final.clone());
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
                // Frente C item 38: sem caminho completo no
                // log (nome de usuario) — nome seguro + pasta.
                log_diag(
                    &handle_dl,
                    &format!("download {}: {} {} ({tamanho_real} bytes)",
                        if sucesso { "concluido (arquivo conferido no disco)" }
                        else if estourou { "recusado (teto de tamanho)" }
                        else if success && !arquivo_presente {
                            "falhou (WebView disse sucesso, mas nao ha arquivo de verdade no destino)"
                        }
                        else { "falhou" },
                        nome_download_exibicao(&registro.nome_pedido),
                        texto_pasta_download(registro.pasta_tipo)),
                );
                {
                    use tauri_plugin_notification::NotificationExt;
                    // Item 40/42: nome seguro/curto e destino
                    // real (fallback nao mente "downloads").
                    let nome = nome_download_exibicao(
                        &nome_final_exibicao.file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "arquivo".into()));
                    let onde = texto_pasta_download(registro.pasta_tipo);
                    let resultado = if sucesso {
                        handle_dl.notification().builder()
                            .title("FST — download concluído")
                            .body(format!("{nome} salvo {onde}."))
                            .show()
                    } else {
                        handle_dl.notification().builder()
                            .title("FST — download falhou")
                            .body(if falhou_apagar {
                                format!(
                                    "{nome} nao foi baixado e nao consegui apagar o arquivo parcial {onde}; apague {nome} na mao antes de tentar de novo.")
                            } else if estourou {
                                format!(
                                    "{nome} passou do teto de 64 MiB e foi apagado (anexo do FST tem no maximo 10 MB).")
                            } else {
                                format!(
                                    "{nome} nao foi baixado. Tente de novo; nenhum arquivo vazio/parcial ficou {onde}.")
                            })
                            .show()
                    };
                    if let Err(e) = resultado {
                        log_diag(&handle_dl, &format!(
                            "FALHA ao avisar fim do download: {e}"));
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
    if !cfg.window_maximized && !simples {
        if let (Some(px), Some(py), Some(pw), Some(ph)) = (
            cfg.window_phys_x, cfg.window_phys_y,
            cfg.window_phys_w, cfg.window_phys_h,
        ) {
            // Item 32: fisico pequeno tambem e legitimo
            // (minimo adaptado em escala alta); posicao e
            // tamanho ajustados juntos a mesma area.
            if (200..=15360).contains(&pw) && (150..=8640).contains(&ph) {
                // Item 14: fisico salvo e o retangulo EXTERNO;
                // set_size pede o INTERNO — desconta a moldura
                // real da janela criada (externo - interno).
                let (delta_w, delta_h) = match (
                    janela.outer_size(), janela.inner_size(),
                ) {
                    (Ok(externo), Ok(interno)) => (
                        externo.width.saturating_sub(interno.width)
                            as f64,
                        externo.height.saturating_sub(interno.height)
                            as f64,
                    ),
                    _ => (16.0, 40.0),
                };
                if let Some((ax, ay, aw, ah, _area)) =
                    geometria_ajustada_moldura(
                        px as f64, py as f64,
                        (pw as f64 - delta_w).max(1.0),
                        (ph as f64 - delta_h).max(1.0),
                        &areas_fisicas, delta_w, delta_h,
                        (delta_w / 2.0).max(0.0))
                {
                    if let Err(e) = janela.set_position(
                        tauri::PhysicalPosition::new(
                            ax.round() as i32, ay.round() as i32))
                    {
                        log_diag(app, &format!(
                            "geometria fisica: posicao falhou: {e}"));
                    }
                    if let Err(e) = janela.set_size(
                        tauri::PhysicalSize::new(
                            aw.round().max(1.0) as u32,
                            ah.round().max(1.0) as u32))
                    {
                        log_diag(app, &format!(
                            "geometria fisica: tamanho falhou: {e}"));
                    }
                }
            }
        }
    }
    if simples {
        JANELA_PRINCIPAL_DEGRADADA.store(
            true, std::sync::atomic::Ordering::SeqCst);
        log_diag(app,
            "janela principal reserva em uso (sem tamanho/posicao salvos; handlers de navegacao/download aplicados)");
    }
    // Item 19: toda principal criada registra o HWND na hora
    // (setup, show_main e connect passam por aqui) — a
    // recriacao no show_main nao registrava e a supressao do
    // Mouse2 comparava com HWND velho/zero.
    #[cfg(windows)]
    registrar_hwnds(app);
    invalidar_minimo_aplicado("main");
    ajustar_minimo_janela(&janela);
    Ok(janela)
}

fn open_config_window(app: &AppHandle) -> Result<(), String> {
    // Instância única: clicar de novo só traz a mesma janela para a
    // frente (mostra, desminimiza e foca) — nunca abre outra.
    if let Some(window) = app.get_webview_window("config") {
        #[cfg(windows)]
        registrar_hwnds(app);
        // Item 7 (frente B): idem principal — configuracoes
        // existentes fora da tela (monitor saiu) reposicionam
        // antes de mostrar.
        let na_tela = garantir_janela_na_tela(app, &window);
        // Item 26: conferir show/foco — falha nao vira Ok
        // silencioso nem dispara pendente atras do jogo.
        let mut falha: Option<String> = None;
        for (passo, resultado) in [
            ("desminimizar", window.unminimize()),
            ("mostrar", window.show()),
            ("focar", window.set_focus()),
        ] {
            if let Err(e) = resultado {
                falha = Some(format!("{passo}: {e}"));
            }
        }
        let visivel = na_tela
            && janela_na_tela(app, &window)
            && window.is_visible().unwrap_or(false)
            && !window.is_minimized().unwrap_or(false);
        if !visivel {
            return Err(format!(
                "não consegui trazer as configurações para a frente{}",
                falha.map(|f| format!(" ({f})")).unwrap_or_default()));
        }
        if let Some(falha) = falha {
            log_diag(app, &format!(
                "configuracoes visiveis, mas um passo falhou: {falha}"));
        }
        // Abriu janela visivel: atualizacao adiada pode
        // aparecer agora (item 29).
        disparar_atualizacao_pendente(app);
        return Ok(());
    }
    // Item 21 (frente B): janela nova nao herda confirmacao
    // de descarte de uma anterior.
    CONFIG_FECHAR_CONFIRMADO.store(
        false, std::sync::atomic::Ordering::SeqCst);
    let handle_nav = app.clone();
    let handle_dl_cfg = app.clone();
    let (areas_logicas, _, work_principal) = areas_monitores(app);
    // Item 35 (frente B): geometria salva das configuracoes
    // restaurada com clamp na work area atual (monitor que
    // saiu nao deixa a janela fora; sem salvo, centro do
    // monitor principal como antes).
    let cfg_salva = config_do_app(app);
    let geometria_salva = match (
        cfg_salva.config_x, cfg_salva.config_y,
        cfg_salva.config_width, cfg_salva.config_height,
    ) {
        (Some(x), Some(y), Some(w), Some(h))
            if (280.0..=7680.0).contains(&w)
                && (200.0..=4320.0).contains(&h) =>
        {
            geometria_ajustada_moldura(
                x, y, w, h, &areas_logicas, 16.0, 40.0, 8.0)
                .map(|(ax, ay, aw, ah, area)| (ax, ay, aw, ah, area))
        }
        _ => None,
    };
    let work_janela = geometria_salva
        .map(|(_, _, _, _, area)| (area.2, area.3))
        .unwrap_or(work_principal);
    let (cfg_min_w, cfg_min_h) = tamanho_minimo_adaptado(
        420.0, 520.0, work_janela.0, work_janela.1);
    let (cfg_w, cfg_h) = tamanho_inicial_adaptado(
        geometria_salva.map(|(_, _, w, _, _)| w).unwrap_or(560.0),
        geometria_salva.map(|(_, _, _, h, _)| h).unwrap_or(760.0),
        420.0, 520.0,
        work_janela.0, work_janela.1);
    let mut builder_config =
        WebviewWindowBuilder::new(app, "config", WebviewUrl::App("index.html".into()))
        .title("FST — Configurações do aplicativo")
        .initialization_script(shim_tauri())
        .zoom_hotkeys_enabled(true)
        .additional_browser_args(
            "--disable-features=AutofillServerCommunication,PasswordManagerOnboarding --autoplay-policy=document-user-activation-required")
        // Tela local nao pede mic/camera/localizacao: tudo
        // negado explicitamente (item 16).
        .on_permission_request(|_webview, _kind| {
            PermissionResponse::Deny
        })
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
        .background_color(tauri::window::Color(0x1e, 0x1f, 0x22, 0xff))
        .inner_size(cfg_w, cfg_h)
        .min_inner_size(cfg_min_w, cfg_min_h)
        .resizable(true);
    builder_config = match geometria_salva {
        Some((pos_x, pos_y, _, _, _)) => {
            builder_config.position(pos_x, pos_y)
        }
        None => builder_config.center(),
    };
    if cfg_salva.config_maximized {
        builder_config = builder_config.maximized(true);
    }
    // 2.40.0 itens 16/29: perfil WebView2 separado p/ a
    // tela local (nao mistura com origens do servidor).
    if let Ok(dir) = app.path().app_config_dir() {
        builder_config = builder_config
            .data_directory(dir.join("webview-config"));
    }
    builder_config
        .build()
        .map_err(|e| format!("não consegui abrir as configurações: {e}"))?;
    #[cfg(windows)]
    registrar_hwnds(app);
    invalidar_minimo_aplicado("config");
    if let Some(config) = app.get_webview_window("config") {
        ajustar_minimo_janela(&config);
    }
    // Item 26: nasceu visivel de verdade? Sem isso, pendente
    // nao dispara e quem chamou recebe o erro.
    let visivel = app.get_webview_window("config")
        .map(|w| w.is_visible().unwrap_or(false)
            && !w.is_minimized().unwrap_or(false))
        .unwrap_or(false);
    if !visivel {
        return Err(
            "as configurações foram criadas, mas não apareceram".into());
    }
    disparar_atualizacao_pendente(app);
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

/// Entradas de autostart no registro do Windows (item 9 +
/// item 17): TODAS as entradas Run conhecidas (2 nomes x 2
/// hives), nao so a primeira de cada hive. O plugin
/// (auto-launch, modo Dynamic) grava em HKLM quando o app
/// roda ELEVADO e em HKCU sem elevacao; disable() sem
/// elevacao ignora o erro de acesso ao HKLM e devolve Ok — a
/// tela dizia desligado e o app seguia abrindo no boot pela
/// entrada do HKLM. E entrada VELHA na outra hive/com nome
/// antigo (caminho de instalacao anterior) abria a versao
/// antiga no boot mesmo com a atual certa, sem aviso nenhum:
/// a leitura completa diz onde sobrou e se e a atual.
#[derive(Clone)]
struct EntradaAutostart {
    hive: &'static str,
    nome: &'static str,
    comando: String,
    /// Tipo do valor no registro (frente C item 30):
    /// 1 = REG_SZ (o que o plugin grava), 2 =
    /// REG_EXPAND_SZ (manual, com %VAR%), outro = nao e
    /// texto. Entrada que nao e REG_SZ nao foi criada pelo
    /// app: expande p/ conferir se e a atual e NUNCA e
    /// apagada como velha.
    tipo: u32,
}
const REG_SZ_TIPO: u32 = 1;
const REG_EXPAND_SZ_TIPO: u32 = 2;
impl EntradaAutostart {
    fn manual(&self) -> bool {
        self.tipo != REG_SZ_TIPO
    }
    /// Comando com %VAR% expandido se for EXPAND_SZ.
    fn comando_efetivo(&self) -> String {
        if self.tipo == REG_EXPAND_SZ_TIPO {
            expandir_variaveis_ambiente(&self.comando, |nome| {
                std::env::var(nome).ok()
            })
        } else {
            self.comando.clone()
        }
    }
    fn atual(&self, exe: &str) -> bool {
        entrada_autostart_atual(&self.comando_efetivo(), exe)
    }
}
/// Expande %VAR% (sintaxe do REG_EXPAND_SZ). Variavel
/// desconhecida fica como esta. Pura p/ teste.
fn expandir_variaveis_ambiente(
    texto: &str,
    buscar: impl Fn(&str) -> Option<String>,
) -> String {
    let mut saida = String::with_capacity(texto.len());
    let mut resto = texto;
    while let Some(inicio) = resto.find('%') {
        saida.push_str(&resto[..inicio]);
        let depois = &resto[inicio + 1..];
        match depois.find('%') {
            Some(fim) if fim > 0 => {
                let nome = &depois[..fim];
                match buscar(nome) {
                    Some(valor) => saida.push_str(&valor),
                    None => {
                        saida.push('%');
                        saida.push_str(nome);
                        saida.push('%');
                    }
                }
                resto = &depois[fim + 1..];
            }
            _ => {
                saida.push('%');
                resto = depois;
            }
        }
    }
    saida.push_str(resto);
    saida
}
#[derive(Clone, Default)]
struct EntradasAutostart {
    lista: Vec<EntradaAutostart>,
}
impl EntradasAutostart {
    /// Entrada canonica (2.38.6): HKCU/FST atual. So ela
    /// conta como "ligado certo" -- HKLM atual sozinho e
    /// orfao de sessao elevada e nome antigo sozinho e
    /// sobra; os dois passavam como sucesso.
    fn tem_canonica(&self, exe: &str) -> bool {
        self.lista.iter().any(|e| {
            e.hive == "HKCU" && e.nome == "FST" && e.atual(exe)
        })
    }
    fn alguma(&self) -> bool {
        !self.lista.is_empty()
    }
    fn tem_hkcu(&self) -> bool {
        self.lista.iter().any(|e| e.hive == "HKCU")
    }
    fn tem_hklm(&self) -> bool {
        self.lista.iter().any(|e| e.hive == "HKLM")
    }
    fn tem_atual(&self, exe: &str) -> bool {
        self.lista.iter().any(|e| e.atual(exe))
    }
    /// Entradas DO APP (REG_SZ) que nao sao este exe com
    /// --minimized: so essas sao apagaveis como velhas.
    /// 2.38.4: atual no HKLM COM atual no HKCU tambem e
    /// sobra (duplicada de todos os usuarios; a canonica
    /// e a do HKCU) — entra p/ a pos-conferencia avisar
    /// se a limpeza nao conseguiu apagar sem elevacao.
    fn velhas(&self, exe: &str) -> Vec<&EntradaAutostart> {
        let canonica = self.tem_canonica(exe);
        self.lista
            .iter()
            .filter(|e| {
                !e.manual()
                    && (!e.atual(exe)
                        || (canonica
                            && !(e.hive == "HKCU"
                                && e.nome == "FST")))
            })
            .collect()
    }
    /// Entradas manuais (nao REG_SZ) que nao sao a atual:
    /// preservadas, com aviso (item 30).
    fn manuais_nao_atuais(&self, exe: &str) -> Vec<&EntradaAutostart> {
        self.lista
            .iter()
            .filter(|e| e.manual() && !e.atual(exe))
            .collect()
    }
}

#[cfg(windows)]
fn ler_entradas_autostart() -> EntradasAutostart {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_READ,
    };
    // Nome do valor = productName ("FST", pinado no
    // publicador); o nome do crate entra como candidato p/
    // entrada de versao antiga.
    let nomes: [&'static str; 2] = ["FST", "fst-desktop"];
    let subchave: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let mut lista = Vec::new();
    for (hive, raiz) in [("HKCU", HKEY_CURRENT_USER), ("HKLM", HKEY_LOCAL_MACHINE)] {
        unsafe {
            let mut chave: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
            if RegOpenKeyExW(raiz, subchave.as_ptr(), 0, KEY_READ, &mut chave) != 0 {
                continue;
            }
            for nome in nomes {
                let nome_w: Vec<u16> = format!("{nome}\0").encode_utf16().collect();
                let mut tipo: u32 = 0;
                let mut tamanho: u32 = 0;
                if RegQueryValueExW(
                    chave,
                    nome_w.as_ptr(),
                    std::ptr::null(),
                    &mut tipo,
                    std::ptr::null_mut(),
                    &mut tamanho,
                ) != 0
                    || tamanho == 0
                    || tamanho > 8192
                {
                    continue;
                }
                let mut buf = vec![0u8; tamanho as usize];
                if RegQueryValueExW(
                    chave,
                    nome_w.as_ptr(),
                    std::ptr::null(),
                    &mut tipo,
                    buf.as_mut_ptr(),
                    &mut tamanho,
                ) != 0
                {
                    continue;
                }
                buf.truncate(tamanho as usize);
                // Item 30: tipo manda. REG_SZ/EXPAND_SZ sao
                // texto UTF-16; outro tipo nao e comando
                // nosso — entra como manual sem texto p/
                // nao ser apagado nem contado como atual.
                let texto = if matches!(tipo,
                    REG_SZ_TIPO | REG_EXPAND_SZ_TIPO)
                {
                    let unidades: Vec<u16> = buf
                        .chunks_exact(2)
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .collect();
                    String::from_utf16_lossy(&unidades)
                        .trim_end_matches('\0')
                        .trim()
                        .to_string()
                } else {
                    String::new()
                };
                if !texto.is_empty() || tipo != REG_SZ_TIPO {
                    lista.push(EntradaAutostart {
                        hive,
                        nome,
                        comando: texto,
                        tipo,
                    });
                }
            }
            RegCloseKey(chave);
        }
    }
    EntradasAutostart { lista }
}
#[cfg(not(windows))]
fn ler_entradas_autostart() -> EntradasAutostart {
    EntradasAutostart::default()
}

/// Apaga uma entrada Run direto no registro (item 17): o
/// plugin so mexe no nome dele e ignora erro de HKLM sem
/// elevacao. HKCU velha apaga sem administrador; HKLM so
/// elevado — quem chama confere relendo e avisa se sobrou.
#[cfg(windows)]
fn apagar_entrada_autostart(entrada: &EntradaAutostart) -> bool {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_SET_VALUE,
    };
    let raiz = if entrada.hive == "HKLM" {
        HKEY_LOCAL_MACHINE
    } else {
        HKEY_CURRENT_USER
    };
    let subchave: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run\0"
        .encode_utf16()
        .collect();
    let nome_w: Vec<u16> = format!("{}\0", entrada.nome).encode_utf16().collect();
    unsafe {
        let mut chave: windows_sys::Win32::System::Registry::HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(raiz, subchave.as_ptr(), 0, KEY_SET_VALUE, &mut chave) != 0 {
            return false;
        }
        let ok = RegDeleteValueW(chave, nome_w.as_ptr()) == 0;
        RegCloseKey(chave);
        ok
    }
}
#[cfg(not(windows))]
fn apagar_entrada_autostart(_entrada: &EntradaAutostart) -> bool {
    false
}

/// Grava a entrada de autostart SEMPRE no HKCU (2.38.4):
/// o plugin (auto-launch Dynamic) grava no HKLM quando o
/// processo roda elevado — instalacao currentUser com
/// entrada de todos os usuarios: desinstalar nao remove
/// (orfao no boot) e desligar sem elevacao nao apaga. O
/// smoke da 2.38.3 pegou isso no runner (elevado): entrada
/// so no HKLM. Aqui a gravacao e direta no HKCU, com o
/// StartupApproved ligado igual ao plugin (so se a chave
/// ja existe; sem ela o Windows trata como ligado).
#[cfg(windows)]
fn gravar_autostart_hkcu(exe: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyW, RegOpenKeyExW,
        RegSetValueExW, HKEY_CURRENT_USER, KEY_SET_VALUE,
        REG_BINARY, REG_SZ,
    };
    let comando: Vec<u16> = format!("\"{exe}\" --minimized\0")
        .encode_utf16()
        .collect();
    let nome_w: Vec<u16> = "FST\0".encode_utf16().collect();
    let subchave: Vec<u16> =
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Run\0"
            .encode_utf16()
            .collect();
    unsafe {
        let mut chave: windows_sys::Win32::System::Registry::HKEY =
            std::ptr::null_mut();
        // 2.38.6: CRIA a chave Run se faltar (perfil novo
        // nem sempre tem HKCU\\...\\Run; abrir so
        // devolvia erro 2 e o autostart nao ligava).
        let r = RegCreateKeyW(
            HKEY_CURRENT_USER,
            subchave.as_ptr(),
            &mut chave,
        );
        if r != 0 {
            return Err(format!("abrir Run do HKCU falhou ({r})"));
        }
        let r = RegSetValueExW(
            chave,
            nome_w.as_ptr(),
            0,
            REG_SZ,
            comando.as_ptr() as *const u8,
            (comando.len() * 2) as u32,
        );
        RegCloseKey(chave);
        if r != 0 {
            return Err(format!("gravar Run do HKCU falhou ({r})"));
        }
        // StartupApproved ligado (mesmo valor do plugin):
        // religar explicito vence o desligado no Gerenciador
        // de Tarefas. Chave ausente = ligado por padrao.
        let aprovada: Vec<u16> = concat!(
            "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\",
            "Explorer\\StartupApproved\\Run\0"
        )
        .encode_utf16()
        .collect();
        let mut chave2: windows_sys::Win32::System::Registry::HKEY =
            std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            aprovada.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut chave2,
        ) == 0
        {
            let ligado: [u8; 12] =
                [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            let _ = RegSetValueExW(
                chave2,
                nome_w.as_ptr(),
                0,
                REG_BINARY,
                ligado.as_ptr(),
                ligado.len() as u32,
            );
            RegCloseKey(chave2);
        }
    }
    Ok(())
}
#[cfg(not(windows))]
fn gravar_autostart_hkcu(_exe: &str) -> Result<(), String> {
    Err("autostart HKCU so no Windows".to_string())
}

/// Limpa entradas velhas (item 17) depois de enable/disable:
/// desejado ligado, sai tudo que nao e este exe; desligado,
/// sai qualquer sobra. Falha (HKLM sem elevacao) fica p/ a
/// pos-conferencia avisar — nunca afirmada como limpa.
fn limpar_entradas_autostart_velhas(app: &AppHandle, exe: &str, desejado: bool) {
    let entradas = ler_entradas_autostart();
    for entrada in &entradas.lista {
        // Item 30: entrada manual (EXPAND_SZ/outro tipo)
        // nunca e apagada — nao foi o app que criou.
        if entrada.manual() {
            continue;
        }
        // 2.38.4: so a atual do HKCU fica. Atual no HKLM
        // (sessao elevada antiga/plugin Dynamic) e duplicada
        // de todos os usuarios: sai junto (elevado apaga;
        // sem elevacao a pos-conferencia avisa a sobra).
        if desejado && entrada.hive == "HKCU"
            && entrada.nome == "FST" && entrada.atual(exe) {
            continue;
        }
        if apagar_entrada_autostart(entrada) {
            log_diag(
                app,
                &format!(
                    "autostart: entrada velha {}/{} apagada",
                    entrada.hive, entrada.nome
                ),
            );
        } else {
            log_diag(app, &format!(
                "autostart: nao consegui apagar entrada {}/{}                  (sem permissao na hive?)",
                entrada.hive, entrada.nome));
        }
    }
}

/// O comando gravado ja e o deste exe com --minimized?
/// (item 23: se ja e, o boot nao reescreve o registro; se e
/// caminho velho/sem o argumento, re-registra — item 75.)
/// Item 17: o exe e o PRIMEIRO token exato (com ou sem
/// aspas), nao substring — "C:\\Apps\\FST.exe.evil" ou
/// argumento contendo o caminho nao contam como atual.
fn entrada_autostart_atual(comando: &str, exe: &str) -> bool {
    if exe.trim().is_empty() {
        return false;
    }
    let comando = comando.trim();
    let (programa, resto) = if let Some(sem_aspas) = comando.strip_prefix('"') {
        match sem_aspas.split_once('"') {
            Some((prog, resto)) => (prog, resto),
            None => return false,
        }
    } else {
        match comando.split_once(char::is_whitespace) {
            Some((prog, resto)) => (prog, resto),
            None => (comando, ""),
        }
    };
    programa.eq_ignore_ascii_case(exe.trim().trim_matches('"'))
        && resto
            .split_whitespace()
            .any(|a| a.trim_matches('"') == "--minimized")
}

/// Divergencia depois de aplicar (item 9 + 17), pura p/
/// teste: devolve o aviso p/ tela/log, ou None se o estado
/// real bate com o desejado. `registrado` = is_enabled do
/// plugin (None = nao deu p/ conferir).
fn divergencia_autostart(
    desejado: bool,
    registrado: Option<bool>,
    entradas: &EntradasAutostart,
    exe: &str,
) -> Option<String> {
    let velhas = entradas.velhas(exe);
    // Item 30: manual nao-atual preservada vira aviso
    // proprio (nao some nem e afirmada apagada).
    let manuais = entradas.manuais_nao_atuais(exe);
    if !manuais.is_empty() && velhas.is_empty() {
        let onde = manuais.iter()
            .map(|e| format!("{}/{}", e.hive, e.nome))
            .collect::<Vec<_>>().join(", ");
        return Some(format!(
            "sobrou uma entrada manual de iniciar com o Windows ({onde}) que nao foi criada pelo FST (tipo diferente no registro); preservei ela sem apagar. Se ela apontar p/ uma versao antiga, remova em Configuracoes do Windows > Aplicativos > Inicializacao"));
    }
    let aviso_velha = |contexto: &str| -> String {
        let onde = velhas
            .iter()
            .map(|e| format!("{}/{}", e.hive, e.nome))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "{contexto}: sobrou entrada antiga de iniciar com o              Windows ({onde}) apontando p/ caminho velho, que              pode abrir uma versao antiga no boot. Abra o FST              como administrador uma vez e salve as              configuracoes, ou remova o FST antigo em              Configuracoes do Windows > Aplicativos > Inicializacao")
    };
    if desejado {
        match registrado {
            // 2.38.6: ligado certo exige a canonica
            // HKCU/FST atual; so HKLM/nome antigo nao passa.
            Some(true) if velhas.is_empty()
                && entradas.tem_canonica(exe) => None,
            Some(true) if velhas.is_empty() => Some(
                "iniciar com o Windows ficou registrado fora do lugar certo (sem a entrada do seu usuario); ele pode nao abrir no boot ou abrir p/ todos os usuarios. Salve as configuracoes de novo ou remova o FST em Configuracoes do Windows > Aplicativos > Inicializacao"
                    .to_string()),
            Some(true) => Some(aviso_velha(
                "iniciar com o Windows esta ligado")),
            Some(false) if entradas.alguma() => Some(
                "iniciar com o Windows esta registrado, mas desativado no Gerenciador de Tarefas (Inicializacao); ative o FST la ou ele nao abre no boot"
                    .to_string()),
            Some(false) => Some(
                "iniciar com o Windows nao ficou registrado; o app pode nao abrir sozinho no proximo boot"
                    .to_string()),
            None => Some(
                "nao consegui conferir o iniciar com o Windows depois de aplicar"
                    .to_string()),
        }
    } else if registrado == Some(true) || entradas.alguma() {
        if entradas.tem_hklm() && !entradas.tem_hkcu() {
            Some(
                "nao consegui desligar o iniciar com o Windows: sobrou a entrada de todos os usuarios (HKLM), criada quando o app rodou como administrador. Abra o FST como administrador uma vez e desligue a opcao, ou remova o FST em Configuracoes do Windows > Aplicativos > Inicializacao; ate la ele continua abrindo no boot"
                    .to_string())
        } else if !velhas.is_empty() && velhas.len() == entradas.lista.len() {
            Some(aviso_velha("iniciar com o Windows esta desligado"))
        } else {
            Some(
                "nao consegui desligar o iniciar com o Windows; ele pode continuar abrindo no boot"
                    .to_string(),
            )
        }
    } else if registrado.is_none() {
        Some("nao consegui conferir o iniciar com o Windows depois de aplicar".to_string())
    } else {
        None
    }
}

/// Aplica "iniciar com o Windows" no plugin oficial. A entrada de
/// autostart sempre leva o argumento --minimized (registrado na
/// inicialização do plugin); se a janela abre escondida ou não quem
/// decide é cfg.autostart_minimized na abertura — assim ligar/desligar
/// "minimizado" não precisa re-registrar nada. Erro aqui não bloqueia
/// salvar, mas VOLTA como aviso p/ a tela mostrar (item 28: so no
/// log, o usuario achava que tinha ligado e o app nao abria no boot).
/// Pos-conferencia (pos-2.35.2 item 9): depois de enable/disable
/// o estado REAL e relido (is_enabled do plugin, que le HKCU+HKLM
/// + StartupApproved, e a entrada Run das duas hives) — disable
/// sem elevacao nao apaga HKLM e devolvia Ok em silencio.
/// Item 23: estado ja certo nao reescreve o registro a cada boot.
fn aplicar_autostart(
    app: &AppHandle, cfg: &Config, explicito: bool,
) -> Option<String> {
    let autolaunch = app.autolaunch();
    let exe = std::env::current_exe()
        .map(|p| p.display().to_string()).unwrap_or_default();
    let mut religou_explicito = false;
    // Item 30: entrada manual no HKCU com o nosso nome nao
    // e sobrescrita/apagada pelo plugin — avisa e preserva.
    {
        let entradas = ler_entradas_autostart();
        let manual_hkcu = entradas.lista.iter().any(|e| {
            e.hive == "HKCU" && e.manual() && !e.atual(&exe)
        });
        if manual_hkcu {
            log_diag(app,
                "autostart: entrada manual no HKCU preservada sem sobrescrever");
            return Some(
                "ha uma entrada manual de iniciar com o Windows criada fora do FST; preservei ela sem sobrescrever. Remova em Configuracoes do Windows > Aplicativos > Inicializacao se quiser que o FST gerencie isso"
                    .to_string());
        }
    }
    if cfg.autostart {
        let entradas = ler_entradas_autostart();
        let ja_atual = entradas.tem_atual(&exe);
        // Re-registra so se falta/diverge (caminho velho, sem
        // --minimized, ou so HKLM de sessao elevada antiga —
        // nesse caso enable sem elevacao cria o HKCU e o
        // desligar futuro funciona sem administrador).
        // is_enabled false com entrada presente =
        // StartupApproved desligado no Gerenciador de
        // Tarefas (pos-2.37.0 item 38): na ABERTURA isso e
        // escolha do usuario no Windows — nao religa em
        // silencio; respeita e avisa. Salvando nas
        // configuracoes (explicito), religa e avisa que
        // religou. Antes todo boot reescrevia o override.
        let desativado_no_windows = ja_atual
            && autolaunch.is_enabled().ok() == Some(false);
        if desativado_no_windows && !explicito {
            log_diag(app,
                "autostart desativado no Gerenciador de Tarefas (Inicializacao); respeitado na abertura, sem religar");
            return Some(
                "iniciar com o Windows esta registrado, mas desativado no Gerenciador de Tarefas (Inicializacao) — respeitei e nao religuei. Ative o FST la, ou salve as configuracoes do app p/ religar"
                    .to_string());
        }
        // 2.38.6: precisa da canonica HKCU/FST; nome
        // antigo/HKLM atual nao bastam (deadlock: nunca
        // criava a canonica e acusava Gerenciador).
        let precisa = !entradas.tem_canonica(&exe)
            || autolaunch.is_enabled().ok() == Some(false);
        if desativado_no_windows && explicito {
            religou_explicito = true;
            log_diag(app,
                "autostart estava desativado no Gerenciador de Tarefas; religado pelo salvamento explicito");
        }
        #[cfg(not(windows))]
        let precisa = true;
        if precisa {
            // 2.38.4: no Windows grava direto no HKCU (o
            // enable() do plugin, modo Dynamic, grava no
            // HKLM se o processo estiver elevado — smoke
            // 2.38.3). Fora do Windows, plugin como antes.
            #[cfg(windows)]
            let resultado = gravar_autostart_hkcu(&exe);
            #[cfg(not(windows))]
            let resultado =
                autolaunch.enable().map_err(|e| e.to_string());
            if let Err(e) = resultado {
                log_diag(app, &format!("autostart não aplicado: {e}"));
                return Some(format!(
                    "iniciar com o Windows não foi aplicado ({e}); a opção ficou salva, mas o app pode não abrir sozinho no próximo boot"));
            }
        }
    } else {
        let entradas = ler_entradas_autostart();
        let tem_entrada = entradas.alguma();
        let registrado_antes = autolaunch.is_enabled().ok();
        if tem_entrada || registrado_antes == Some(true)
            || registrado_antes.is_none()
        {
            if let Err(e) = autolaunch.disable() {
                log_diag(app, &format!("autostart não aplicado: {e}"));
                return Some(format!(
                    "não consegui desligar o iniciar com o Windows ({e}); ele pode continuar abrindo no boot"));
            }
        }
    }
    // Item 17: entrada velha na outra hive/com nome antigo
    // sai (ou fica p/ o aviso da pos-conferencia).
    limpar_entradas_autostart_velhas(app, &exe, cfg.autostart);
    // Pos-conferencia: o que vale e o registro, nao o Ok do plugin.
    let registrado = match autolaunch.is_enabled() {
        Ok(v) => Some(v),
        Err(e) => {
            log_diag(app, &format!("autostart não conferido: {e}"));
            None
        }
    };
    let entradas = ler_entradas_autostart();
    let aviso = divergencia_autostart(
        cfg.autostart, registrado, &entradas, &exe);
    let aviso = match aviso {
        None if religou_explicito => Some(
            "iniciar com o Windows estava desativado no Gerenciador de Tarefas (Inicializacao) e foi religado porque voce salvou as configuracoes"
                .to_string()),
        outro => outro,
    };
    if let Some(aviso) = &aviso {
        log_diag(app, &format!(
            "autostart divergente (desejado={}, registrado={registrado:?}, hkcu={}, hklm={}): {aviso}",
            cfg.autostart, entradas.tem_hkcu(),
            entradas.tem_hklm()));
    }
    aviso
}

/// Tela local viva de verdade (pos-2.37.1 item 3): o smoke
/// so provava janela+pixel -- main.js morto (erro de sintaxe/
/// IPC) renderizava a tela estatica e passava. Agora, depois
/// de preencher o rotulo de versao, a tela chama get_config
/// com versaoTela e o Rust grava UMA linha por janela no log
/// ("tela local inicializou (janela main, versao X)"); o
/// smoke exige a linha com a versao do instalador. Versao
/// divergente tambem loga (uma vez) com o nome do problema.
static TELA_LOCAL_SINALIZADA_MAIN: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static TELA_LOCAL_SINALIZADA_CONFIG: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
fn get_config(
    state: State<'_, AppState>,
    window: WebviewWindow,
    versao_tela: Option<String>,
    request: tauri::ipc::Request<'_>,
) -> Result<Config, String> {
    somente_tela_local(&window, &request)?;
    if let Some(versao_tela) = versao_tela {
        let sinalizada = if window.label() == "config" {
            &TELA_LOCAL_SINALIZADA_CONFIG
        } else {
            &TELA_LOCAL_SINALIZADA_MAIN
        };
        if !sinalizada.swap(true, std::sync::atomic::Ordering::SeqCst) {
            // Versao do conf compilado (package_info), nao a
            // do Cargo.toml: e a mesma fonte do getVersion da
            // tela e do DisplayVersion do instalador.
            let versao_app = window.app_handle().package_info().version.to_string();
            if versao_tela == versao_app {
                log_diag(window.app_handle(), &format!(
                    "tela local inicializou (janela {}, versao {})",
                    window.label(), versao_tela));
            } else {
                log_diag(window.app_handle(), &format!(
                    "tela local inicializou com versao divergente (janela {}, tela {}, app {})",
                    window.label(), versao_tela, versao_app));
            }
        }
    }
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
    // FLUXO serializa com sincronizar/suspender/restaurar;
    // CONFIG so na leitura/escrita abaixo (item 2: registrar
    // atalho despacha p/ a thread principal e nao pode segurar
    // a trava que fechar/geometria esperam).
    let _fluxo = travar_fluxo_atalhos();
    let (antigo, config) = {
    let _escrita = travar_escrita_config();
    // Item 8: atalho mexido na janelinha e a mudanca mais nova;
    // pendente antigo da pagina nao sobrescreve ao acordar.
    let atalhos_mexidos = config.ptt_shortcut.is_some()
        || config.ptt_mouse.is_some()
        || config.mute_shortcut.is_some()
        || config.deafen_shortcut.is_some();
    if atalhos_mexidos {
        invalidar_atalhos_pendentes();
    }
    let antigo = config_do_app(&app);
    let mut config = mesclar_config_janela(&antigo, &config);
    if atalhos_mexidos {
        // 2.40.0 item 7: fonte manual ate captura na pagina.
        config.atalhos_manuais = true;
    }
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
    // Item 20 (frente B): duplicado entre funcoes barra
    // ANTES de gravar (nada aplicado), em vez de gravar e a
    // segunda funcao ficar morta. So quando atalho foi
    // mexido nesta janela: salvar so o endereco nao trava
    // por duplicado pre-existente sincronizado da pagina.
    if atalhos_mexidos {
        if let Some((nome_a, nome_b, tecla)) = atalho_duplicado(
            &config.ptt_shortcut, &config.mute_shortcut,
            &config.deafen_shortcut)
        {
            return Err(format!(
                "A tecla \"{tecla}\" está repetida em {nome_a} e {nome_b}. Escolha teclas diferentes — nada foi salvo."));
        }
    }
    // Trocou a tecla/botão do PTT: solta SO a fonte trocada
    // antes de aplicar (item 18 frente B — a outra segurada
    // mantem falando), para não ficar preso se o antigo
    // estava apertado. Salvar sem trocar o PTT não mexe.
    if antigo.ptt_shortcut.trim() != config.ptt_shortcut.trim() {
        soltar_ptt_preventivo_fonte(
            &app, "troca de tecla do PTT na janelinha", FontePtt::Tecla);
    }
    if antigo.ptt_mouse.trim() != config.ptt_mouse.trim() {
        soltar_ptt_preventivo_fonte(
            &app, "troca de botão do PTT na janelinha", FontePtt::Mouse);
    }
    // Salva primeiro: se o disco falhar, nada foi aplicado e o estado
    // continua o antigo (antes os atalhos mudavam e o arquivo não).
    save_config_file(&app, &config)?;
    guardar_config_app(&app, config.clone());
    (antigo, config)
    };
    let (efetiva, resultado) = register_shortcuts(&app, &config, Some(&antigo));
    let aviso_atalhos = resultado.err().unwrap_or_default();
    // item 37: atalho novo ocupado manteve o antigo — a config que
    // vale (e fica gravada) e a efetiva, nao a pedida
    let mut aviso_efetiva = String::new();
    let config = if atalhos_diferem(&efetiva, &config) {
        if let Err(e) = gravar_efetiva_atalhos(&app, &config, &efetiva) {
            log_diag(&app, &format!("config efetiva nao gravada: {e}"));
            aviso_efetiva = format!(
                "o atalho antigo foi mantido nesta sessão, mas não \
                 consegui gravar isso no disco ({e}); ao reabrir o \
                 app ele pode voltar ao atalho pedido, que não \
                 registrou");
        }
        efetiva
    } else {
        config
    };
    let trocou_endereco =
        antigo.server_url.trim() != config.server_url.trim();
    if trocou_endereco {
        invalidar_probe_navegacao();
        // Item 9: a pagina do endereco antigo nao prova mais
        // voz (comandos dela param de valer p/ o salvo novo);
        // sem zerar, o "em voz" preso adiava a atualizacao
        // ate o TTL de 12h.
        zerar_estado_voz("endereço do servidor trocado/apagado");
    }
    let desligou_adiamento =
        antigo.update_defer_voice && !config.update_defer_voice;
    let aviso_autostart = aplicar_autostart(&app, &config, true);
    aplicar_ptt_mouse(&config.ptt_mouse, config.ptt_ativo);
    if let Ok(url) = config.server_url.trim().parse::<tauri::Url>() {
        registrar_capability_servidor(&app, &url);
    }
    log_diag(
        &app,
        &format!("configuração salva (mesclada); PTT mouse = {:?}", config.ptt_mouse),
    );
    // Item 9: pendente reage na hora (thread propria, fora
    // da trava de escrita — ver reagir_atualizacao_apos_config).
    let mut aviso_atualizacao = String::new();
    if desligou_adiamento || trocou_endereco {
        let tem_pendente = !ATUALIZACAO_PENDENTE
            .lock().unwrap_or_else(|e| e.into_inner()).is_empty()
            || INSTALACAO_PENDENTE
                .lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if tem_pendente {
            aviso_atualizacao =
                "havia uma atualização pendente: ela vai ser                  oferecida/instalada agora".to_string();
        }
        reagir_atualizacao_apos_config(&app, if desligou_adiamento {
            "desligar o adiamento em voz"
        } else {
            "trocar/apagar o endereço do servidor"
        });
    }
    Ok([aviso_atalhos, aviso_efetiva,
        aviso_autostart.unwrap_or_default(), aviso_atualizacao]
        .into_iter().filter(|a| !a.is_empty())
        .collect::<Vec<_>>().join("; "))
}

/// Resultado da analise da resposta do /api/health (item 27).
#[derive(Debug, PartialEq, Eq)]
enum RespostaHealth {
    Ok,
    Incompleta,
    Invalida,
    Redirecionar(String),
}

/// Analisa a resposta HTTP da prova (item 27): status 200
/// EXATO e corpo exato sem espacos — 200 de qualquer servico
/// nao basta (27/11). O parser antigo so aceitava
/// "headers\r\n\r\ncorpo" cru: health atras de proxy com
/// Transfer-Encoding: chunked, resposta 1xx intermediaria ou
/// redirect p/ o mesmo /api/health condenava servidor vivo; e
/// header duplicado/ambiguo (dois Content-Length diferentes,
/// chunked+CL, obs-fold) passava sem conferencia. Agora:
/// chunked decodifica (extensao/trailer ok), CL confere o
/// corpo exato, 1xx e pulado, redirect devolve o Location p/
/// quem chama seguir SO p/ o mesmo host/caminho, e ambiguidade
/// de framing e Invalida. `fim` = EOF: sem CL/chunked o corpo
/// so fecha no EOF (antes disso e Incompleta, p/ nao esperar
/// o prazo inteiro com keep-alive que ignora o close).
fn analisar_resposta_health(texto: &str, fim: bool) -> RespostaHealth {
    // Linhas com offset, aceitando CRLF ou LF.
    fn proxima_linha<'a>(texto: &'a str, pos: &mut usize)
        -> Option<&'a str>
    {
        if *pos >= texto.len() {
            return None;
        }
        let resto = &texto[*pos..];
        match resto.find('\n') {
            Some(i) => {
                let linha = resto[..i].trim_end_matches('\r');
                *pos += i + 1;
                Some(linha)
            }
            None => None,
        }
    }
    let mut pos = 0usize;
    loop {
        // Linha de status estrita: HTTP/1.0|1.1 SP codigo SP razao?
        let Some(status) = proxima_linha(texto, &mut pos) else {
            return if fim {
                RespostaHealth::Invalida
            } else {
                RespostaHealth::Incompleta
            };
        };
        let mut partes = status.splitn(3, ' ');
        let versao = partes.next().unwrap_or("");
        let codigo_txt = partes.next().unwrap_or("");
        if !matches!(versao, "HTTP/1.0" | "HTTP/1.1")
            || codigo_txt.len() != 3
            || !codigo_txt.chars().all(|c| c.is_ascii_digit())
            || status.chars().any(|c| c.is_control())
        {
            return RespostaHealth::Invalida;
        }
        let codigo: u32 = codigo_txt.parse().unwrap_or(0);
        // Headers ate a linha vazia.
        let mut content_lengths: Vec<u64> = Vec::new();
        let mut transfer_encoding: Vec<String> = Vec::new();
        let mut locations: Vec<String> = Vec::new();
        loop {
            let Some(linha) = proxima_linha(texto, &mut pos) else {
                return if fim {
                    RespostaHealth::Invalida
                } else {
                    RespostaHealth::Incompleta
                };
            };
            if linha.is_empty() {
                break;
            }
            // Obs-fold e header sem ':'/com espaco no nome:
            // framing ambiguo nao prova nada.
            if linha.starts_with([' ', '\t']) {
                return RespostaHealth::Invalida;
            }
            let Some((nome, valor)) = linha.split_once(':') else {
                return RespostaHealth::Invalida;
            };
            if nome.is_empty()
                || !nome.chars().all(|c| c.is_ascii_alphanumeric()
                    || "!#$%&'*+-.^_`|~".contains(c))
                || valor.chars().any(|c| c.is_control() && c != '\t')
            {
                return RespostaHealth::Invalida;
            }
            let valor = valor.trim();
            match nome.to_ascii_lowercase().as_str() {
                "content-length" => {
                    // CL com virgula/lista ou nao-digito: invalido.
                    if valor.is_empty()
                        || !valor.chars().all(|c| c.is_ascii_digit())
                    {
                        return RespostaHealth::Invalida;
                    }
                    match valor.parse::<u64>() {
                        Ok(n) => content_lengths.push(n),
                        Err(_) => return RespostaHealth::Invalida,
                    }
                }
                "transfer-encoding" => {
                    for parte in valor.split(',') {
                        transfer_encoding.push(
                            parte.trim().to_ascii_lowercase());
                    }
                }
                "location" => locations.push(valor.to_string()),
                _ => {}
            }
        }
        // 1xx intermediario (100 Continue etc.): proximo bloco.
        if (100..200).contains(&codigo) && codigo != 101 {
            continue;
        }
        if matches!(codigo, 301 | 302 | 303 | 307 | 308) {
            if locations.len() != 1 || locations[0].is_empty() {
                return RespostaHealth::Invalida;
            }
            return RespostaHealth::Redirecionar(locations[0].clone());
        }
        if codigo != 200 {
            return RespostaHealth::Invalida;
        }
        // Framing sem ambiguidade.
        if content_lengths.iter().any(|n| *n != content_lengths[0]) {
            return RespostaHealth::Invalida;
        }
        let chunked = transfer_encoding.iter()
            .any(|t| t == "chunked");
        if !transfer_encoding.is_empty()
            && (!chunked
                || transfer_encoding.last().map(|t| t.as_str())
                    != Some("chunked")
                || !content_lengths.is_empty())
        {
            return RespostaHealth::Invalida;
        }
        let resto = &texto[pos..];
        let corpo: String = if chunked {
            // Decodifica chunks (tamanho hex; extensao apos ';'
            // ignorada; trailer apos o chunk 0 ate linha vazia).
            let mut corpo = String::new();
            let mut p = 0usize;
            loop {
                let Some(linha) = proxima_linha(resto, &mut p) else {
                    return if fim {
                        RespostaHealth::Invalida
                    } else {
                        RespostaHealth::Incompleta
                    };
                };
                let tamanho_txt = linha.split(';').next()
                    .unwrap_or("").trim();
                let Ok(tamanho) =
                    usize::from_str_radix(tamanho_txt, 16)
                else {
                    return RespostaHealth::Invalida;
                };
                if tamanho == 0 {
                    // Trailers ate a linha vazia (ou EOF).
                    loop {
                        match proxima_linha(resto, &mut p) {
                            Some("") => break,
                            Some(_) => continue,
                            None => {
                                return if fim {
                                    break
                                } else {
                                    RespostaHealth::Incompleta
                                };
                            }
                        }
                    }
                    break;
                }
                if resto.len() - p < tamanho {
                    return if fim {
                        RespostaHealth::Invalida
                    } else {
                        RespostaHealth::Incompleta
                    };
                }
                // Corte no meio de um caractere UTF-8 e
                // resposta invalida, nunca panic da prova.
                let Some(pedaco) = resto.get(p..p + tamanho) else {
                    return RespostaHealth::Invalida;
                };
                corpo.push_str(pedaco);
                p += tamanho;
                // CRLF (ou LF) depois dos dados do chunk.
                if resto[p..].starts_with("\r\n") {
                    p += 2;
                } else if resto[p..].starts_with('\n') {
                    p += 1;
                } else if p >= resto.len() && !fim {
                    return RespostaHealth::Incompleta;
                } else {
                    return RespostaHealth::Invalida;
                }
                if corpo.len() > 4096 {
                    return RespostaHealth::Invalida;
                }
            }
            corpo
        } else if let Some(&n) = content_lengths.first() {
            let n = n as usize;
            if resto.len() < n {
                return if fim {
                    RespostaHealth::Invalida
                } else {
                    RespostaHealth::Incompleta
                };
            }
            // Bytes alem do CL so podem ser espaco: resto e
            // resposta pipelined/lixo, nao o health.
            let (Some(corpo), Some(depois)) =
                (resto.get(..n), resto.get(n..))
            else {
                return RespostaHealth::Invalida;
            };
            if depois.chars().any(|c| !c.is_whitespace()) {
                return RespostaHealth::Invalida;
            }
            corpo.to_string()
        } else {
            if !fim {
                return RespostaHealth::Incompleta;
            }
            resto.to_string()
        };
        // Frente C item 45: parse JSON de verdade — tirar
        // todo espaco aceitava {"status":"o k"} como ok.
        // Vale so objeto com UMA chave, status == "ok".
        return if corpo_health_ok(&corpo) {
            RespostaHealth::Ok
        } else {
            RespostaHealth::Invalida
        };
    }
}

/// Corpo do /api/health e exatamente {"status":"ok"}?
/// Parse JSON real (item 45): espaco dentro da string,
/// chave extra ou tipo errado nao provam nada.
fn corpo_health_ok(corpo: &str) -> bool {
    let Ok(valor) = serde_json::from_str::<serde_json::Value>(corpo)
    else {
        return false;
    };
    let Some(objeto) = valor.as_object() else { return false };
    objeto.len() == 1
        && objeto.get("status").and_then(|v| v.as_str()) == Some("ok")
}

/// Compat: resposta completa e o health exato?
fn resposta_health_ok(texto: &str) -> bool {
    analisar_resposta_health(texto, true) == RespostaHealth::Ok
}

/// Redirect da prova vale seguir? (item 27) So p/ o MESMO
/// host/porta http e o MESMO caminho /api/health (query ok):
/// redirect p/ outro host/caminho nao prova este servidor e
/// nao vira SSRF da prova. Devolve o caminho a pedir.
fn caminho_redirect_health(
    location: &str, host: &str, porta: u16,
) -> Option<String> {
    let location = location.trim();
    if location.is_empty() || location.len() > 512
        || location.chars().any(|c| c.is_control() || c == ' ')
    {
        return None;
    }
    let caminho = if let Some(resto) = location.strip_prefix('/') {
        if resto.starts_with('/') {
            return None; // //outro-host/...
        }
        location.to_string()
    } else {
        let url: tauri::Url = location.parse().ok()?;
        if url.scheme() != "http" {
            return None;
        }
        let (scheme, h, p) = origem_de(&url)?;
        if scheme != "http" || h != host || p != porta {
            return None;
        }
        match url.query() {
            Some(q) => format!("{}?{q}", url.path()),
            None => url.path().to_string(),
        }
    };
    let sem_query = caminho.split('?').next().unwrap_or("");
    if sem_query == "/api/health" {
        Some(caminho)
    } else {
        None
    }
}

/// Cache de DNS da prova (item 28): host resolvido vale 5 min
/// — reprova/connect repetidos nao dependem do resolver a
/// cada vez. IP literal e localhost nem resolvem.
static DNS_CACHE: Mutex<Vec<(
    String, u16, Vec<std::net::SocketAddr>, std::time::Instant)>> =
    Mutex::new(Vec::new());

fn resolver_enderecos(
    host: &str, porta: u16, usar_cache: bool,
) -> Vec<std::net::SocketAddr> {
    use std::net::ToSocketAddrs;
    if let Ok(ip) = host.parse::<std::net::IpAddr>() {
        return vec![std::net::SocketAddr::new(ip, porta)];
    }
    if host.eq_ignore_ascii_case("localhost")
        || host.eq_ignore_ascii_case("localhost.")
    {
        return vec![
            std::net::SocketAddr::from(([127, 0, 0, 1], porta)),
            std::net::SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], porta)),
        ];
    }
    if usar_cache {
        let cache = DNS_CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, _, enderecos, quando)) = cache.iter()
            .find(|(h, p, _, _)| h == host && *p == porta)
        {
            if quando.elapsed() < std::time::Duration::from_secs(300) {
                return enderecos.clone();
            }
        }
    }
    let destino = if host.contains(':') {
        format!("[{host}]:{porta}")
    } else {
        format!("{host}:{porta}")
    };
    let enderecos: Vec<std::net::SocketAddr> = destino
        .to_socket_addrs()
        .map(|iter| iter.take(8).collect())
        .unwrap_or_default();
    if !enderecos.is_empty() {
        let mut cache = DNS_CACHE.lock()
            .unwrap_or_else(|e| e.into_inner());
        // Poda das vencidas junto (item 46): cache nao
        // guarda host morto p/ sempre.
        cache.retain(|(h, p, _, quando)| {
            !(h == host && *p == porta)
                && quando.elapsed()
                    < std::time::Duration::from_secs(300)
        });
        cache.push((host.to_string(), porta,
            enderecos.clone(), std::time::Instant::now()));
        if cache.len() > 16 {
            cache.remove(0);
        }
    }
    enderecos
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
    // Prazo TOTAL (item 6): timeout por leitura nao basta —
    // resposta gotejando 1 byte a cada 2,9s segurava a prova por
    // horas. DNS continua sem prazo proprio do std; quem chama
    // poem teto na thread inteira (connect/setup) e a guarda
    // tem lease (item 28, abaixo).
    let prazo = std::time::Instant::now()
        + std::time::Duration::from_secs(6);
    let resta = || prazo.saturating_duration_since(
        std::time::Instant::now());
    let Some((scheme, host, porta)) = origem_de(url) else {
        return false;
    };
    // Cache primeiro; se todos os cacheados falharem, resolve
    // fresco uma vez (IP do tunel pode ter mudado, item 28).
    for usar_cache in [true, false] {
        let enderecos = resolver_enderecos(&host, porta, usar_cache);
        if enderecos.is_empty() {
            continue;
        }
        // Item 78: tenta TODOS os enderecos resolvidos (IPv6
        // morto na frente nao condena um servidor no IPv4).
        for endereco in enderecos {
            if resta().is_zero() { return false; }
            let mut caminho = "/api/health".to_string();
            // Redirect mesmo-host/mesmo-caminho: ate 2 saltos.
            for _salto in 0..=2 {
                if resta().is_zero() { return false; }
                let Ok(mut fluxo) = std::net::TcpStream::connect_timeout(
                    &endereco,
                    resta().min(std::time::Duration::from_secs(3)))
                else {
                    break;
                };
                if scheme == "https" {
                    return true;
                }
                // Timeout zero nunca vai p/ o socket (18): no
                // Windows SO_RCVTIMEO=0 e espera infinita.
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
                    "GET {caminho} HTTP/1.0\r\nHost: {host_header}\r\nConnection: close\r\n\r\n");
                if fluxo.write_all(pedido.as_bytes()).is_err() {
                    break;
                }
                let mut resposta = Vec::new();
                let mut buf = [0u8; 1024];
                let mut resultado = RespostaHealth::Incompleta;
                loop {
                    let timeout = resta();
                    if timeout.is_zero() { return false; }
                    let _ = fluxo.set_read_timeout(Some(timeout));
                    match fluxo.read(&mut buf) {
                        Ok(0) => {
                            resultado = analisar_resposta_health(
                                &String::from_utf8_lossy(&resposta),
                                true);
                            break;
                        }
                        Ok(n) => {
                            resposta.extend_from_slice(&buf[..n]);
                            if resposta.len() > 16 * 1024 {
                                resultado = RespostaHealth::Invalida;
                                break;
                            }
                            resultado = analisar_resposta_health(
                                &String::from_utf8_lossy(&resposta),
                                false);
                            if resultado != RespostaHealth::Incompleta {
                                break;
                            }
                        }
                        Err(_) => {
                            resultado = analisar_resposta_health(
                                &String::from_utf8_lossy(&resposta),
                                true);
                            break;
                        }
                    }
                }
                match resultado {
                    RespostaHealth::Ok => return true,
                    RespostaHealth::Redirecionar(location) => {
                        match caminho_redirect_health(
                            &location, &host, porta)
                        {
                            Some(novo) if novo != caminho => {
                                caminho = novo;
                                continue;
                            }
                            _ => break,
                        }
                    }
                    _ => break,
                }
            }
        }
        if resta().is_zero() {
            return false;
        }
    }
    false
}

/// Guarda single-flight (18) com lease (item 28): um probe
/// por vez no app inteiro — sem ela, cada connect/reprova com
/// DNS morto spawnava outra thread presa no to_socket_addrs
/// (sem prazo no std). Mas guarda sem lease travava p/
/// sempre: UMA thread presa no DNS condenava toda prova
/// futura. Agora a guarda vence em 30s: probe novo rouba a
/// guarda (geracao sobe; a thread velha, quando acordar, nao
/// solta a guarda nova) — acumulo limitado a 1 thread presa
/// a cada 30s no pior caso, e a prova volta a funcionar.
static PROBE_EM_ANDAMENTO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static PROBE_INICIO: Mutex<Option<std::time::Instant>> =
    Mutex::new(None);
static PROBE_GERACAO: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static CONNECT_EM_ANDAMENTO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

struct GuardaAtomica(&'static std::sync::atomic::AtomicBool);
impl Drop for GuardaAtomica {
    fn drop(&mut self) {
        self.0.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}
struct GuardaProbe(u64);
impl Drop for GuardaProbe {
    fn drop(&mut self) {
        if PROBE_GERACAO.load(std::sync::atomic::Ordering::SeqCst)
            == self.0
        {
            PROBE_EM_ANDAMENTO.store(
                false, std::sync::atomic::Ordering::SeqCst);
            *PROBE_INICIO.lock().unwrap_or_else(|e| e.into_inner()) =
                None;
        }
    }
}

/// Probe com teto total (DNS incluso) e serializado pela
/// guarda: espera a vez dentro do mesmo teto; teto estourado
/// = false. Guarda vencida (>30s, DNS preso) e roubada.
fn servidor_responde_com_guarda(url: &tauri::Url, teto_secs: u64) -> bool {
    let prazo = std::time::Instant::now()
        + std::time::Duration::from_secs(teto_secs);
    let geracao = loop {
        if !PROBE_EM_ANDAMENTO.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let geracao = PROBE_GERACAO
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            *PROBE_INICIO.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(std::time::Instant::now());
            break geracao;
        }
        let vencida = PROBE_INICIO.lock()
            .unwrap_or_else(|e| e.into_inner())
            .map(|inicio| inicio.elapsed()
                >= std::time::Duration::from_secs(30))
            .unwrap_or(false);
        if vencida {
            let geracao = PROBE_GERACAO
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
            *PROBE_INICIO.lock().unwrap_or_else(|e| e.into_inner()) =
                Some(std::time::Instant::now());
            break geracao;
        }
        if std::time::Instant::now() >= prazo {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let url_probe = url.clone();
    // Guarda criada ANTES do spawn e movida p/ a thread: se o
    // spawn falhar, o Drop aqui solta em vez de travar.
    let guarda = GuardaProbe(geracao);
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
    // Item 3: titulo sujo das configuracoes NO INICIO do
    // conectar. O fluxo legitimo salva os outros campos antes
    // (save excluirServidor) e o sujo restante e o proprio
    // endereco, que este connect grava — fechar nao pode
    // pedir descarte dele. Sujo que APARECE durante a prova
    // e edicao nova: nao fecha nem descarta.
    let config_suja_inicio = window.label() == "config"
        && config_com_alteracoes_pendentes(&app);
    // Item 27: connect (manual ou reprova do JS) e a navegacao
    // mais nova — prova automatica anterior nao navega depois.
    invalidar_probe_navegacao();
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
    let endereco_anterior = config_atual(&state).server_url.clone();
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
    // Frente C item 32: endereco ja salvo, mas navegar/
    // recriar a janela falhou — reverte o salvo anterior
    // (se ninguem trocou no meio) e DIZ isso, em vez de
    // deixar o endereco novo salvo em silencio com a tela
    // no servidor antigo.
    let reverter_endereco = |app: &AppHandle| -> String {
        let _escrita = travar_escrita_config();
        let mut cfg = config_atual(&state);
        if cfg.server_url.trim() != url.trim() {
            return "o endereço salvo mudou no meio e foi mantido como esta".to_string();
        }
        cfg.server_url = endereco_anterior.clone();
        match save_config_file(app, &cfg) {
            Ok(()) => {
                guardar_config(&state, cfg);
                if endereco_anterior.trim().is_empty() {
                    "o endereço novo nao ficou salvo".to_string()
                } else {
                    "voltei p/ o endereço salvo anterior".to_string()
                }
            }
            Err(e) => format!(
                "o endereço novo CONTINUA salvo (nao consegui reverter: {e}); confira em Configurações"),
        }
    };
    // Item 12: principal destruida e recriada, nao erro morto
    let main = match app.get_webview_window("main") {
        Some(w) => w,
        None => match criar_janela_principal(&app) {
            Ok(w) => w,
            Err(e) => {
                let desfecho = reverter_endereco(&app);
                log_diag(&app, &format!(
                    "conectar: janela principal nao recriada ({e}); {desfecho}"));
                return Err(format!(
                    "O servidor respondeu, mas não consegui abrir a janela principal ({e}) — {desfecho}. Tente de novo."));
            }
        },
    };
    zerar_estado_voz("conectar em outro endereço");
    {
        // Item 27: navegar sob a mesma trava da prova.
        let _trava = NAVEGACAO_TRAVA
            .lock().unwrap_or_else(|e| e.into_inner());
        invalidar_probe_navegacao();
        if let Err(e) = main.navigate(parsed) {
            drop(_trava);
            let desfecho = reverter_endereco(&app);
            log_diag(&app, &format!(
                "conectar: navegar falhou ({e}); {desfecho}"));
            return Err(format!(
                "O servidor respondeu, mas não consegui abrir o endereço ({e}) — {desfecho}. Tente de novo."));
        }
    }
    // Conexão automática na abertura minimizada (autostart na bandeja)
    // não pipoca a janela ao ligar o PC; conectar pela janelinha ou já
    // com a janela aberta mostra/foca como sempre.
    if window.label() == "config"
        || !ABERTURA_MINIMIZADA.load(std::sync::atomic::Ordering::SeqCst)
    {
        show_main(&app);
    } else {
        // Item 38: navigate aceito nao e pagina carregada.
        log_diag(&app, "navegacao pedida na abertura minimizada (carregamento nao conferido); janela segue na bandeja");
    }
    // Se quem chamou foi a janelinha de configurações, ela
    // fecha — sem dialogo de descarte indevido (item 3): o
    // sujo do inicio era o endereco recem-gravado (limpa a
    // marca antes de fechar); sujo novo durante a prova
    // mantem a janela aberta p/ salvar/descartar na mao.
    if window.label() == "config" {
        match decidir_fechar_config_apos_conectar(
            config_suja_inicio,
            config_com_alteracoes_pendentes(&app),
        ) {
            FecharConfigAposConectar::Fechar => {
                if config_suja_inicio {
                    let _ = window.set_title(
                        "FST — Configurações do aplicativo");
                }
                let _ = window.close();
            }
            FecharConfigAposConectar::ManterAberta => {
                log_diag(&app,
                    "conectar: configuracoes ganharam alteracao nao salva durante a prova; janela mantida aberta");
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }
    }
    // Item 9: conectar em outro endereco tambem destrava a
    // pendente (a pagina nova pode nunca avisar o estado de
    // voz; sem isto so o TTL/foco soltava).
    reagir_atualizacao_apos_config(&app, "conectar em outro endereço");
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
    // 2.40.0 itens 5/6/13: reservadas (Tab/Enter/Espaco/
    // setas/Home/End/PageUp/PageDown/Insert/Escape),
    // CapsLock e NumpadEqual nao viram atalho global.
    let simples = [
        "Pause", "ScrollLock", "Delete",
        "Backspace", "NumLock", "PrintScreen",
        "NumpadAdd", "NumpadSubtract", "NumpadMultiply",
        "NumpadDivide", "NumpadDecimal",
    ];
    if simples.contains(&code)
        || (code.starts_with('F')
            && code[1..].parse::<u32>().map(|n| (1..=24).contains(&n)).unwrap_or(false))
    {
        return Some(code.to_string());
    }
    match code {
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
static ATALHOS_PENDENTES: Mutex<Option<(String, String, String, String, bool, bool)>> =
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
    // 2.40.0 itens 1/7: modo PTT da pagina + se a chamada
    // veio de captura explicita (limpa a fonte manual).
    // Option: pagina antiga sem os campos = VAD/sem captura.
    ptt_ativo: Option<bool>,
    origem_captura: Option<bool>,
) -> Result<(), String> {
    // Item 6: so a pagina do servidor SALVO sincroniza atalho global
    pagina_do_servidor_salvo(&app, &window, &request)?;
    renovar_prova_voz();
    if ptt.len() > 40 || mute.len() > 40 || deafen.len() > 40 {
        return Err("atalho longo demais".into());
    }
    // Orcamento global (item 12) antes do spawn_blocking:
    // estourado, o estado final coalesce no pendente em vez
    // de enfileirar thread por chamada em churn.
    if !orcamento_pagina_ok(3.0) {
        enfileirar_atalhos_pendentes(
            &app, ptt, mute, deafen,
            ptt_ativo.unwrap_or(false),
            origem_captura.unwrap_or(false));
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || {
        set_global_shortcuts_blocking(
            &app, ptt, mute, deafen,
            ptt_ativo.unwrap_or(false),
            origem_captura.unwrap_or(false))
    })
    .await
    .map_err(|e| format!("sincronizar atalhos falhou: {e}"))?
}

fn set_global_shortcuts_blocking(
    app: &AppHandle,
    ptt: String,
    mute: String,
    deafen: String,
    ptt_ativo: bool,
    origem_captura: bool,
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
        let mesmos = (mesmo_mouse
            || mesma_tecla
            || (ptt.trim().is_empty()
                && atual.ptt_mouse.is_empty()
                && atual.ptt_shortcut.is_empty()))
            && acelerador_de_codigo(mute.trim())
                .map(|a| a == atual.mute_shortcut.trim())
                .unwrap_or(mute.trim().is_empty() && atual.mute_shortcut.is_empty())
            && acelerador_de_codigo(deafen.trim())
                .map(|a| a == atual.deafen_shortcut.trim())
                .unwrap_or(deafen.trim().is_empty() && atual.deafen_shortcut.is_empty());
        if mesmos && atual.ptt_ativo == ptt_ativo
            && !(origem_captura && atual.atalhos_manuais)
        {
            // Estado mais novo ja e o valendo: pendente antigo
            // diferente nao pode aplicar depois (item 8).
            invalidar_atalhos_pendentes();
            return Ok(());
        }
    }
    if !comando_rate_ok("set_global_shortcuts", 1000) || !orcamento_escrita_ok() {
        // Estado final não é descartado (45 + item 12): aplica
        // quando o rate/orcamento de escrita liberar, se
        // nenhuma sincronização mais nova chegar antes.
        enfileirar_atalhos_pendentes(
            app, ptt, mute, deafen, ptt_ativo, origem_captura);
        return Ok(());
    }
    invalidar_atalhos_pendentes();
    let servidor = server_url_do_app(app);
    aplicar_global_shortcuts(
        app, ptt, mute, deafen, ptt_ativo, origem_captura,
        None, Some(&servidor))
}

/// Guarda o estado final de atalhos p/ aplicar quando o rate
/// limit/orcamento de escrita liberar (45 + item 12). Uma
/// thread so; pendente mais novo substitui o antigo.
fn enfileirar_atalhos_pendentes(
    app: &AppHandle, ptt: String, mute: String, deafen: String,
    ptt_ativo: bool, origem_captura: bool,
) {
    ATALHOS_GERACAO.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // Item 20: servidor salvo capturado — pendente de um
    // servidor nao aplica depois de conectar em outro.
    let servidor = server_url_do_app(app);
    *ATALHOS_PENDENTES.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((ptt, mute, deafen, servidor, ptt_ativo, origem_captura));
    if ATALHOS_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let app2 = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(std::time::Duration::from_millis(1100));
            let tem_pendente = ATALHOS_PENDENTES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .is_some();
            if tem_pendente && !orcamento_escrita_ok() {
                continue; // churn: espera a ficha, sem perder o final
            }
            let geracao_atual = ATALHOS_GERACAO.load(std::sync::atomic::Ordering::SeqCst);
            let pendente = ATALHOS_PENDENTES
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take();
            match pendente {
                Some((ptt, mute, deafen, servidor,
                      ptt_ativo, origem_captura)) => {
                    if let Err(e) = aplicar_global_shortcuts(
                        &app2, ptt, mute, deafen,
                        ptt_ativo, origem_captura,
                        Some(geracao_atual), Some(&servidor))
                    {
                        log_diag(&app2, &format!("atalhos pendentes não aplicados: {e}"));
                    }
                }
                None => {
                    ATALHOS_THREAD_ATIVA.store(false, std::sync::atomic::Ordering::SeqCst);
                    // Pendente que chegou entre o take e o
                    // store nao fica orfao: se houver, retoma.
                    if ATALHOS_PENDENTES
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .is_none()
                        || ATALHOS_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst)
                    {
                        return;
                    }
                }
            }
        }
    });
}

fn aplicar_global_shortcuts(
    app: &AppHandle,
    ptt: String,
    mute: String,
    deafen: String,
    ptt_ativo: bool,
    origem_captura: bool,
    geracao_esperada: Option<u64>,
    servidor_esperado: Option<&str>,
) -> Result<(), String> {
    // FLUXO serializa com salvar/suspender/restaurar (item 2);
    // CONFIG so na mescla/escrita abaixo, nunca durante o
    // registro no plugin (despacha p/ a thread principal).
    let _fluxo = travar_fluxo_atalhos();
    // Item 8: pendente que acordou depois de uma mudanca mais nova
    // (geracao trocou) nao aplica por cima dela.
    if let Some(geracao) = geracao_esperada {
        if ATALHOS_GERACAO.load(std::sync::atomic::Ordering::SeqCst)
            != geracao
        {
            return Ok(());
        }
    }
    // Item 20: servidor trocou desde o pedido — pendente da
    // pagina antiga nao sobrescreve o estado do novo.
    if let Some(servidor) = servidor_esperado {
        if server_url_do_app(app).trim() != servidor.trim() {
            log_diag(app,
                "atalhos pendentes descartados: servidor salvo trocou desde o pedido");
            return Ok(());
        }
    }
    let antigo = config_do_app(app);
    let mut cfg = antigo.clone();
    cfg.ptt_ativo = ptt_ativo;
    // 2.40.0 item 7: ajuste manual na janelinha nao e
    // revertido por sincronizacao comum/reconexao da
    // pagina; so o modo PTT atualiza. Captura explicita
    // na pagina volta a mandar e limpa a marca.
    if antigo.atalhos_manuais && !origem_captura {
        if antigo.ptt_ativo == ptt_ativo {
            return Ok(());
        }
        let cfg = {
            let _escrita = travar_escrita_config();
            let mut atual = config_do_app(app);
            atual.ptt_ativo = ptt_ativo;
            save_config_file(app, &atual)?;
            guardar_config_app(app, atual.clone());
            atual
        };
        if !ptt_ativo {
            soltar_ptt_preventivo(app, "modo PTT desligado (VAD)");
        }
        let _ = register_shortcuts(app, &cfg, Some(&antigo));
        aplicar_ptt_mouse(&cfg.ptt_mouse, cfg.ptt_ativo);
        return Ok(());
    }
    cfg.atalhos_manuais = false;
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
    // Item 20 (frente B): duplicado vindo da pagina nao
    // grava morto — a funcao repetida (mutar/ensurdecer,
    // nessa ordem) volta p/ o atalho anterior dela (ou
    // limpa, se o anterior tambem duplicava) e o aviso vai
    // p/ a pagina mostrar.
    for (nome, campo, anterior) in [
        ("mutar", 1usize, antigo.mute_shortcut.clone()),
        ("ensurdecer", 2usize, antigo.deafen_shortcut.clone()),
    ] {
        let duplicado = atalho_duplicado(
            &cfg.ptt_shortcut, &cfg.mute_shortcut,
            &cfg.deafen_shortcut);
        let Some((nome_a, nome_b, tecla)) = duplicado else {
            break;
        };
        if nome_a != nome && nome_b != nome {
            continue;
        }
        let revertido = {
            let (p, m, d) = match campo {
                1 => (cfg.ptt_shortcut.clone(), anterior.clone(),
                      cfg.deafen_shortcut.clone()),
                _ => (cfg.ptt_shortcut.clone(),
                      cfg.mute_shortcut.clone(), anterior.clone()),
            };
            if atalho_duplicado(&p, &m, &d).is_some() {
                String::new()
            } else {
                anterior.clone()
            }
        };
        invalidos.push(format!(
            "{nome} (\"{tecla}\") usa a mesma tecla de outra função; {}",
            if revertido.is_empty() {
                format!("{nome} ficou sem atalho em vez de gravado morto")
            } else {
                format!("mantido o atalho antigo \"{revertido}\"")
            }));
        match campo {
            1 => cfg.mute_shortcut = revertido,
            _ => cfg.deafen_shortcut = revertido,
        }
    }
    // Pendente que ja e o estado valendo (coalescido no
    // orcamento, item 12) nao reescreve config nem re-registra.
    if invalidos.is_empty()
        && cfg.ptt_ativo == antigo.ptt_ativo
        && cfg.atalhos_manuais == antigo.atalhos_manuais
        && cfg.ptt_shortcut == antigo.ptt_shortcut
        && cfg.ptt_mouse == antigo.ptt_mouse
        && cfg.mute_shortcut == antigo.mute_shortcut
        && cfg.deafen_shortcut == antigo.deafen_shortcut
    {
        return Ok(());
    }
    // Trocou a tecla/botão do PTT (talvez com ele apertado):
    // solta SO a fonte trocada antes de aplicar (item 18
    // frente B), para não ficar preso falando nem fechar a
    // outra fonte segurada.
    if antigo.ptt_shortcut.trim() != cfg.ptt_shortcut.trim() {
        soltar_ptt_preventivo_fonte(
            app, "troca de tecla do PTT sincronizada da página",
            FontePtt::Tecla);
    }
    if antigo.ptt_mouse.trim() != cfg.ptt_mouse.trim() {
        soltar_ptt_preventivo_fonte(
            app, "troca de botão do PTT sincronizada da página",
            FontePtt::Mouse);
    }
    // Salva (atômico) antes de aplicar: se o disco falhar, nada muda.
    // Depois registra mantendo os que funcionarem; se algum falhar
    // (tecla ocupada), aplica mesmo assim e só então devolve Err com a
    // lista do que falhou — o invoke rejeita e a página mostra o aviso.
    // Mescla so os atalhos sobre a config vigente sob CONFIG
    // breve: geometria/presenca gravadas durante a conversao
    // acima nao sao revertidas pela foto antiga (item 2).
    let cfg = {
        let _escrita = travar_escrita_config();
        let mut atual = config_do_app(app);
        atual.ptt_shortcut = cfg.ptt_shortcut.clone();
        atual.ptt_mouse = cfg.ptt_mouse.clone();
        atual.mute_shortcut = cfg.mute_shortcut.clone();
        atual.deafen_shortcut = cfg.deafen_shortcut.clone();
        atual.ptt_ativo = cfg.ptt_ativo;
        atual.atalhos_manuais = cfg.atalhos_manuais;
        save_config_file(app, &atual)?;
        guardar_config_app(app, atual.clone());
        atual
    };
    let (efetiva, resultado_atalhos) = register_shortcuts(app, &cfg, Some(&antigo));
    // item 37: grava a config efetiva (antigo mantido) se diferir
    let mut aviso_efetiva: Option<String> = None;
    let cfg = if atalhos_diferem(&efetiva, &cfg) {
        if let Err(e) = gravar_efetiva_atalhos(app, &cfg, &efetiva) {
            log_diag(app, &format!("config efetiva nao gravada: {e}"));
            aviso_efetiva = Some(format!(
                "o atalho antigo foi mantido nesta sessão, mas não \
                 consegui gravar isso no disco ({e}); ao reabrir o \
                 app ele pode voltar ao atalho pedido, que não \
                 registrou"));
        }
        efetiva
    } else {
        cfg
    };
    aplicar_ptt_mouse(&cfg.ptt_mouse, cfg.ptt_ativo);
    // Item 38: log nao afirma sincronizacao limpa quando
    // houve invalido/ocupado/config nao gravada.
    let limpo = invalidos.is_empty()
        && resultado_atalhos.is_ok() && aviso_efetiva.is_none();
    log_diag(
        &app,
        &format!(
            "atalhos da pagina {}: ptt_tecla={:?} ptt_mouse={:?} mutar={:?} ensurdecer={:?}",
            if limpo { "sincronizados" } else { "aplicados com avisos (ver retorno p/ a pagina)" },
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
/// Rate da rechecagem (pos-2.37.1 frente C item 15):
/// presenca identica repetida acordava a thread e spawnava
/// tasklist a cada chamada (~6,6/s no orcamento da pagina).
/// Rechecagem comum coalesce em 10s; mudanca de estado
/// (religar) forca, mas tambem marca o relogio.
static PRESENCA_ULTIMA_RECHECAGEM: Mutex<Option<std::time::Instant>> =
    Mutex::new(None);
const PRESENCA_RECHECAGEM_MIN_SECS: u64 = 10;
fn rechecagem_presenca_aceita(
    ultima: Option<std::time::Instant>,
    agora: std::time::Instant,
    forcada: bool,
) -> bool {
    forcada || ultima
        .map(|t| agora.duration_since(t)
            >= std::time::Duration::from_secs(
                PRESENCA_RECHECAGEM_MIN_SECS))
        .unwrap_or(true)
}
fn pedir_rechecagem_presenca() {
    pedir_rechecagem_presenca_com(false);
}
fn pedir_rechecagem_presenca_forcada() {
    pedir_rechecagem_presenca_com(true);
}
fn pedir_rechecagem_presenca_com(forcada: bool) {
    let agora = std::time::Instant::now();
    {
        let mut ultima = PRESENCA_ULTIMA_RECHECAGEM
            .lock().unwrap_or_else(|e| e.into_inner());
        if !rechecagem_presenca_aceita(*ultima, agora, forcada) {
            return;
        }
        *ultima = Some(agora);
    }
    *PRESENCA_RECHECAR.lock().unwrap_or_else(|e| e.into_inner()) = true;
    PRESENCA_ACORDAR.notify_all();
}

/// A página sincroniza a preferência de presença de jogo (desligada por
/// padrão nas configurações do FST). Guarda e acorda a thread para ela
/// rechecar/reenviar já, sem esperar o próximo ciclo dela.
/// Estado final de presença aguardando o rate limit (item 45):
/// rajada não descarta o último estado, ele é aplicado em seguida.
static PRESENCA_PENDENTE: Mutex<Option<(bool, Vec<GameDef>, String)>> =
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

/// Teto de payload IPC por comando (item 29): os tetos nos
/// comandos rodavam DEPOIS de o Tauri desserializar os
/// argumentos (String/Vec gigantes ja alocados/clonados).
/// O wrapper do invoke_handler confere o payload JSON bruto
/// (tamanho estimado sem serializar, profundidade e nos)
/// ANTES de despachar p/ a desserializacao dos argumentos.
/// Limite honesto: o JSON em si ja foi parseado pela camada
/// IPC do Tauri/WebView antes daqui — o que isto fecha e a
/// segunda desserializacao + clone/armazenamento sem teto.
/// Tetos com folga larga sobre o uso legitimo de cada um.
fn teto_payload_ipc(comando: &str) -> usize {
    // +128 do campo __fstToken (item 9).
    128 + match comando {
        "get_config" | "get_login_salvo" | "set_voice_state"
        | "verificar_atualizacao_agora"
        | "confirmar_ptt_pagina"
        | "registrar_gesto_usuario"
        | "suspender_atalhos_globais" => 1024,
        "set_global_shortcuts" => 1024,
        "connect" => 4096,
        "avisar_bandeja" => 4096,
        "save_config" => 8192,
        "save_login_salvo" => 4096,
        "set_game_presence" => 32 * 1024,
        _ => 4096,
    }
}
/// Tamanho estimado do JSON (bytes serializados) com teto:
/// None se passar do teto, de 32 niveis ou de 4096 nos.
/// Iterativo: payload aninhado nao estoura a pilha aqui.
fn tamanho_json_limitado(
    valor: &serde_json::Value, teto: usize,
) -> Option<usize> {
    let mut total = 0usize;
    let mut nos = 0usize;
    let mut pilha: Vec<(&serde_json::Value, usize)> = vec![(valor, 0)];
    while let Some((v, profundidade)) = pilha.pop() {
        if profundidade > 32 {
            return None;
        }
        nos += 1;
        if nos > 4096 {
            return None;
        }
        total += match v {
            serde_json::Value::Null => 4,
            serde_json::Value::Bool(_) => 5,
            serde_json::Value::Number(_) => 24,
            serde_json::Value::String(t) => t.len() + 2,
            serde_json::Value::Array(itens) => {
                for item in itens {
                    pilha.push((item, profundidade + 1));
                }
                itens.len() + 2
            }
            serde_json::Value::Object(mapa) => {
                let mut chaves = 0usize;
                for (chave, item) in mapa {
                    chaves += chave.len() + 3;
                    pilha.push((item, profundidade + 1));
                }
                chaves + 2
            }
        };
        if total > teto {
            return None;
        }
    }
    Some(total)
}
fn payload_ipc_ok(
    comando: &str, corpo: &tauri::ipc::InvokeBody,
) -> bool {
    let teto = teto_payload_ipc(comando);
    match corpo {
        tauri::ipc::InvokeBody::Json(valor) => {
            tamanho_json_limitado(valor, teto).is_some()
        }
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.len() <= teto,
    }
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
    renovar_prova_voz();
    if !payload_extra_valido(&extra) {
        return Err("payload de presenca grande demais".into());
    }
    // Identica a valendo: no-op sem spawn_blocking (frente
    // C item 15 — churn identico nao ocupa thread nem
    // acorda tasklist fora do rate da rechecagem).
    if presenca_identica(&app, enabled, &extra) {
        invalidar_presenca_pendente();
        pedir_rechecagem_presenca();
        return Ok(());
    }
    // Orcamento global (item 12) antes do spawn_blocking.
    if !orcamento_pagina_ok(3.0) {
        enfileirar_presenca_pendente(&app, enabled, extra);
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || set_game_presence_blocking(&app, enabled, extra))
        .await
        .map_err(|e| format!("sincronizar presenca falhou: {e}"))?
}

fn presenca_identica(app: &AppHandle, enabled: bool, extra: &[GameDef])
    -> bool
{
    let atual = config_do_app(app);
    let limpos = sanitizar_jogos_extra(extra.to_vec());
    atual.game_presence == enabled
        && atual.game_extra.len() == limpos.len()
        && atual.game_extra.iter().zip(limpos.iter())
            .all(|(a, b)| a.name == b.name && a.process == b.process)
}

fn set_game_presence_blocking(
    app: &AppHandle,
    enabled: bool,
    extra: Vec<GameDef>,
) -> Result<(), String> {
    if !payload_extra_valido(&extra) {
        return Err("payload de presenca grande demais".into());
    }
    // Identico ao valendo e no-op sem custo de orcamento
    // (item 12): a pagina sincroniza na abertura/reconexao.
    if presenca_identica(app, enabled, &extra) {
        invalidar_presenca_pendente();
        pedir_rechecagem_presenca();
        return Ok(());
    }
    if !comando_rate_ok("set_game_presence", 250) || !orcamento_escrita_ok() {
        enfileirar_presenca_pendente(app, enabled, extra);
        return Ok(());
    }
    invalidar_presenca_pendente();
    let servidor = server_url_do_app(app);
    aplicar_game_presence(app, enabled, extra, None, Some(&servidor))
}

/// Guarda o estado final de presenca p/ aplicar quando o
/// rate/orcamento de escrita liberar (45 + item 12).
fn enfileirar_presenca_pendente(app: &AppHandle, enabled: bool, extra: Vec<GameDef>) {
    PRESENCA_GERACAO.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    // Item 20: idem atalhos — servidor capturado no pedido.
    let servidor = server_url_do_app(app);
    *PRESENCA_PENDENTE.lock().unwrap_or_else(|e| e.into_inner()) =
        Some((enabled, extra, servidor));
    if PRESENCA_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    let app2 = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_millis(300));
        let tem_pendente = PRESENCA_PENDENTE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_some();
        if tem_pendente && !orcamento_escrita_ok() {
            continue;
        }
        let geracao_atual = PRESENCA_GERACAO.load(std::sync::atomic::Ordering::SeqCst);
        let pendente = PRESENCA_PENDENTE
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        match pendente {
            Some((enabled, extra, servidor)) => {
                if let Err(e) = aplicar_game_presence(
                    &app2, enabled, extra, Some(geracao_atual),
                    Some(&servidor)) {
                    log_diag(&app2, &format!("presença pendente não aplicada: {e}"));
                }
            }
            None => {
                PRESENCA_THREAD_ATIVA.store(false, std::sync::atomic::Ordering::SeqCst);
                if PRESENCA_PENDENTE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .is_none()
                    || PRESENCA_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst)
                {
                    return;
                }
            }
        }
    });
}

fn aplicar_game_presence(
    app: &AppHandle,
    enabled: bool,
    extra: Vec<GameDef>,
    geracao_esperada: Option<u64>,
    servidor_esperado: Option<&str>,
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
    // Item 20: reconfere o servidor salvo sob a trava.
    if let Some(servidor) = servidor_esperado {
        if server_url_do_app(app).trim() != servidor.trim() {
            log_diag(app,
                "presenca pendente descartada: servidor salvo trocou desde o pedido");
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
    // Mudanca de estado forca (item 15): rate e so p/ identica.
    pedir_rechecagem_presenca_forcada();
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
            // Item 34: nome sem bidi/controle (presenca nao
            // forja identidade na tela do grupo).
            name: sanitizar_texto_exibicao(&g.name, 40),
            process: g.process.trim().to_lowercase(),
        })
        .collect()
}

/// Nomes de processo abertos agora (minúsculos). Windows: tasklist do
/// sistema, sem janela. Fora do Windows: lista vazia (sem detecção).
/// None = FALHA da coleta (pos-2.35.2 item 12: spawn erro,
/// timeout, saida nao-zero ou vazia) — diferente de "nenhum
/// jogo": quem chama mantem o ultimo estado conhecido em vez
/// de apagar a presenca por erro transitorio.
/// Campos de uma linha CSV do tasklist (aspas com virgula
/// e "" escapado dentro). Pura p/ teste.
fn campos_csv_tasklist(linha: &str) -> Vec<String> {
    let mut campos = Vec::new();
    let mut atual = String::new();
    let mut entre_aspas = false;
    let mut chars = linha.chars().peekable();
    while let Some(c) = chars.next() {
        if entre_aspas {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    atual.push('"');
                    chars.next();
                } else {
                    entre_aspas = false;
                }
            } else {
                atual.push(c);
            }
        } else if c == '"' && atual.is_empty() {
            entre_aspas = true;
        } else if c == ',' {
            campos.push(std::mem::take(&mut atual));
        } else {
            atual.push(c);
        }
    }
    campos.push(atual);
    campos
}
/// Processos .exe da sessao dada na saida /v do tasklist:
/// campo 0 = imagem, campo 3 = numero da sessao. Linha sem
/// sessao legivel nao entra (item 41). Pura p/ teste.
fn processos_da_sessao(saida: &str, sessao: u32) -> Vec<String> {
    saida.lines()
        .filter_map(|linha| {
            let campos = campos_csv_tasklist(linha);
            let nome = campos.first()?.trim().to_lowercase();
            let sessao_linha: u32 =
                campos.get(3)?.trim().parse().ok()?;
            if sessao_linha == sessao && nome.ends_with(".exe") {
                Some(nome)
            } else {
                None
            }
        })
        .collect()
}
/// Ha consumidor da presenca? (frente C item 41) So a
/// pagina do servidor salvo na janela principal recebe
/// fst-game-presence; desconectado/tela local nao coleta
/// processo nenhum.
fn presenca_tem_consumidor(app: &AppHandle) -> bool {
    let Some(salvo) = servidor_salvo_parseado(app) else {
        return false;
    };
    app.get_webview_window("main")
        .and_then(|janela| janela.url().ok())
        .map(|atual| mesma_origem(&atual, &salvo))
        .unwrap_or(false)
}

fn processos_abertos() -> Option<Vec<String>> {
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
        // Frente C item 41: /v traz o numero da sessao de
        // cada processo — presenca so enxerga a sessao
        // DESTE usuario, nao a de outra sessao do Windows
        // (jogo de outro usuario nao vaza p/ o grupo).
        let sessao_propria = {
            use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
            let mut sessao: u32 = 0;
            let ok = unsafe {
                ProcessIdToSessionId(std::process::id(), &mut sessao)
            };
            if ok == 0 {
                return None;
            }
            sessao
        };
        // 2.40.0 item 18: filtro de sessao no proprio
        // tasklist e sem /v — nao coleta titulo de janela
        // nem usuario de sessao nenhuma.
        let filtro_sessao = format!("SESSION eq {sessao_propria}");
        let mut filho = match std::process::Command::new(&exe)
            .args(["/fo", "csv", "/nh", "/fi", &filtro_sessao])
            .creation_flags(CREATE_NO_WINDOW)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
        {
            Ok(f) => f,
            Err(_) => return None,
        };
        // Teto de espera (33): tasklist travado nao congela a
        // thread de presenca p/ sempre; mata e tenta no proximo ciclo.
        let mut saida = filho.stdout.take();
        // Item 34: leitura com teto (tasklist legitimo tem
        // KBs; saida gigante nao enche a memoria) e entrega
        // por canal p/ o join ter prazo — pipe segurado por
        // processo filho nao prende a thread de presenca.
        let (tx_leitor, rx_leitor) =
            std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(stdout) = saida.take() {
                let _ = stdout
                    .take(4 * 1024 * 1024 + 1)
                    .read_to_end(&mut buf);
            }
            let _ = tx_leitor.send(buf);
        });
        let limite = std::time::Instant::now()
            + std::time::Duration::from_secs(5);
        let status = loop {
            match filho.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if std::time::Instant::now() < limite => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                _ => {
                    let _ = filho.kill();
                    let _ = filho.wait();
                    return None;
                }
            }
        };
        if !status.success() {
            return None;
        }
        let bytes = match rx_leitor.recv_timeout(
            std::time::Duration::from_secs(2))
        {
            Ok(bytes) if bytes.len() <= 4 * 1024 * 1024 => bytes,
            _ => return None,
        };
        if bytes.is_empty() {
            // tasklist de verdade sempre lista processos;
            // saida vazia e falha, nao "nenhum jogo".
            return None;
        }
        return Some(processos_da_sessao(
            &String::from_utf8_lossy(&bytes), sessao_propria));
    }
    #[cfg(not(windows))]
    {
        Some(Vec::new())
    }
}

/// Decisao da presenca quando a coleta falha (item 12),
/// pura p/ teste: mantem o ultimo jogo por ate 5 min de
/// falha continua (depois limpa, p/ nao mentir p/ sempre) e
/// espaça as tentativas (15/30/60/120s) em vez de spawnar
/// tasklist a cada ciclo com o sistema doente.
/// Devolve (manter_ultimo, espera_secs).
fn presenca_apos_falha(falhas_seguidas: u32, falhando_ha_secs: u64)
    -> (bool, u64)
{
    let manter = falhando_ha_secs < 5 * 60;
    let espera = match falhas_seguidas {
        0 | 1 => 15,
        2 => 30,
        3 => 60,
        _ => 120,
    };
    (manter, espera)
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
        let mut falhas_coleta = 0u32;
        let mut falhando_desde: Option<std::time::Instant> = None;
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
                falhas_coleta = 0;
                falhando_desde = None;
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
            // Item 41: sem pagina do servidor salvo nao ha
            // quem receba a presenca — nao roda tasklist
            // desconectado. Ao conectar, a pagina sincroniza
            // a presenca e a rechecagem acorda a thread.
            if !presenca_tem_consumidor(&app) {
                espera_secs = 60;
                ultimo = String::new();
                continue;
            }
            avisou_desligado = false;
            let abertos = match processos_abertos() {
                Some(abertos) => {
                    falhas_coleta = 0;
                    falhando_desde = None;
                    abertos
                }
                None => {
                    // Falha transitoria nao apaga a presenca
                    // (item 12): mantem o ultimo jogo, com
                    // prazo e backoff; rechecagem pedida
                    // (religou/pagina recarregou) reenvia o
                    // ultimo conhecido em vez de limpar.
                    falhas_coleta += 1;
                    let desde = *falhando_desde
                        .get_or_insert_with(std::time::Instant::now);
                    let (manter, espera) = presenca_apos_falha(
                        falhas_coleta,
                        desde.elapsed().as_secs());
                    espera_secs = espera;
                    if falhas_coleta == 1 {
                        log_diag(&app,
                            "presenca de jogo: coleta de processos falhou; mantendo o ultimo estado e espacando as tentativas");
                    }
                    if manter {
                        if forcar_reenvio && !ultimo.is_empty() {
                            let detail = serde_json::json!(
                                { "game": ultimo }).to_string();
                            dispatch_to_page(&app, &format!(
                                "window.dispatchEvent(new CustomEvent('fst-game-presence', {{ detail: {detail} }}))"));
                        }
                        continue;
                    }
                    log_diag(&app,
                        "presenca de jogo: coleta falhando ha 5 min; limpando a presenca ate a coleta voltar");
                    Vec::new()
                }
            };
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
/// Texto de exibicao vindo da pagina (pos-2.37.0 itens
/// 33/34): titulo/texto de mencao e nome de jogo sem
/// controle, bidi/isolates nem zero-width — nao inverte a
/// leitura da notificacao nem forja linha/identidade — com
/// espacos colapsados e teto de chars. Pura p/ teste.
fn sanitizar_texto_exibicao(texto: &str, max_chars: usize) -> String {
    let limpo: String = texto
        .chars()
        .map(|c| {
            if c.is_control()
                || matches!(c, '\u{202a}'..='\u{202e}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{200b}'..='\u{200f}'
                    | '\u{feff}' | '\u{061c}')
            {
                ' '
            } else {
                c
            }
        })
        .collect();
    limpo.split_whitespace().collect::<Vec<_>>().join(" ")
        .chars().take(max_chars).collect::<String>()
        .trim().to_string()
}

/// Backoff das notificacoes de mencao (item 13): janela fixa
/// de 3s virava notificacao a cada 3s para sempre numa rajada
/// sustentada (grupo agitado/spam). Agora o intervalo entre
/// exibicoes dobra a cada exibicao seguida — 3/6/12/24/48/60s
/// — e as suprimidas viram UM resumo ao fim do intervalo.
/// Quietude de 3 min ou focar a janela (limpar_aviso_bandeja)
/// zera o nivel: mencao isolada continua imediata.
struct MencoesBackoff {
    ultima_exibicao: Option<std::time::Instant>,
    nivel: u32,
    suprimidas: u32,
    resumo_agendado: bool,
    geracao: u64,
}
static MENCOES_BACKOFF: Mutex<MencoesBackoff> = Mutex::new(MencoesBackoff {
    ultima_exibicao: None,
    nivel: 0,
    suprimidas: 0,
    resumo_agendado: false,
    geracao: 0,
});
/// Intervalo apos `nivel` exibicoes seguidas (pura p/ teste).
fn intervalo_mencao_secs(nivel: u32) -> u64 {
    match nivel {
        0 | 1 => 3,
        2 => 6,
        3 => 12,
        4 => 24,
        5 => 48,
        _ => 60,
    }
}
enum DecisaoMencao {
    Exibir,
    Suprimir {
        espera_secs: u64,
        agendar_resumo: bool,
    },
}
/// Decide exibir agora ou suprimir p/ o resumo (pura sobre o
/// estado, testavel com Instants fabricados).
fn decidir_mencao(estado: &mut MencoesBackoff, agora: std::time::Instant) -> DecisaoMencao {
    let decorrido = estado.ultima_exibicao.map(|u| agora.duration_since(u));
    match decorrido {
        None => {
            estado.nivel = 1;
            estado.ultima_exibicao = Some(agora);
            // Item 33: exibicao dobra as suprimidas e cancela
            // o resumo agendado — resumo depois duplicava o
            // aviso da mesma rajada.
            estado.suprimidas = 0;
            estado.resumo_agendado = false;
            estado.geracao += 1;
            DecisaoMencao::Exibir
        }
        Some(d) if d >= std::time::Duration::from_secs(180) => {
            estado.nivel = 1;
            estado.ultima_exibicao = Some(agora);
            estado.suprimidas = 0;
            estado.resumo_agendado = false;
            estado.geracao += 1;
            DecisaoMencao::Exibir
        }
        Some(d) if d >= std::time::Duration::from_secs(intervalo_mencao_secs(estado.nivel)) => {
            estado.nivel = (estado.nivel + 1).min(6);
            estado.ultima_exibicao = Some(agora);
            estado.suprimidas = 0;
            estado.resumo_agendado = false;
            estado.geracao += 1;
            DecisaoMencao::Exibir
        }
        Some(d) => {
            estado.suprimidas = (estado.suprimidas + 1).min(99);
            let espera = intervalo_mencao_secs(estado.nivel)
                .saturating_sub(d.as_secs())
                .max(1);
            let agendar = !estado.resumo_agendado;
            if agendar {
                estado.resumo_agendado = true;
            }
            DecisaoMencao::Suprimir {
                espera_secs: espera,
                agendar_resumo: agendar,
            }
        }
    }
}
fn resetar_backoff_mencoes() {
    let mut estado = MENCOES_BACKOFF.lock().unwrap_or_else(|e| e.into_inner());
    estado.ultima_exibicao = None;
    estado.nivel = 0;
    estado.suprimidas = 0;
    estado.geracao += 1;
    // Item 33: libera o agendamento — a thread velha acorda,
    // ve a geracao trocada e nao dispara nem segura a vaga
    // do resumo da rajada nova.
    estado.resumo_agendado = false;
}
fn somar_avisos_pendentes() {
    AVISOS_PENDENTES
        .fetch_update(
            std::sync::atomic::Ordering::Relaxed,
            std::sync::atomic::Ordering::Relaxed,
            |n| Some((n + 1).min(99)),
        )
        .ok();
}
/// Agenda o resumo das suprimidas (item 13). Geracao captura
/// o reset por foco: resumo velho nao dispara; se ja houver
/// suprimida nova, reagenda com a espera cheia do nivel.
fn agendar_resumo_mencoes(app: &AppHandle, espera_secs: u64) {
    let geracao = MENCOES_BACKOFF
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .geracao;
    let app2 = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(espera_secs));
        let (n, reagendar) = {
            let mut estado = MENCOES_BACKOFF.lock().unwrap_or_else(|e| e.into_inner());
            if estado.geracao != geracao {
                // Rajada velha cancelada (foco/exibicao): nao
                // dispara, nao limpa a vaga da nova e so
                // reagenda se a nova tem suprimida SEM resumo
                // agendado (item 33).
                let reagendar = estado.suprimidas > 0
                    && !estado.resumo_agendado;
                if reagendar {
                    estado.resumo_agendado = true;
                }
                (0, reagendar)
            } else {
                estado.resumo_agendado = false;
                let n = estado.suprimidas;
                estado.suprimidas = 0;
                if n > 0 {
                    estado.nivel = (estado.nivel + 1).min(6);
                    estado.ultima_exibicao = Some(std::time::Instant::now());
                }
                (n, false)
            }
        };
        if reagendar {
            agendar_resumo_mencoes(&app2, intervalo_mencao_secs(1));
            return;
        }
        if n == 0 {
            return;
        }
        let focada = app2
            .get_webview_window("main")
            .map(|w| {
                w.is_visible().unwrap_or(false)
                    && !w.is_minimized().unwrap_or(false)
                    && w.is_focused().unwrap_or(false)
            })
            .unwrap_or(false);
        if focada {
            limpar_aviso_bandeja(&app2);
            return;
        }
        aplicar_tooltip_bandeja(&app2);
        use tauri_plugin_notification::NotificationExt;
        match app2.notification().builder()
            .title("FST — menções novas")
            .body(format!("Você tem {n} menção(ões) nova(s) no FST."))
            .show()
        {
            Ok(()) => log_diag(&app2, &format!(
                "resumo de {n} mencao(oes) aceito pelo sistema                  (exibicao nao conferida)")),
            Err(e) => log_diag(&app2, &format!(
                "FALHA no resumo de mencoes: {e}")),
        }
    });
}
/// Mencao suprimida sem passar pelo blocking (orcamento
/// global estourado, item 12): conta pendente/tooltip e
/// garante o resumo, igual a suprimida do backoff.
fn registrar_mencao_suprimida(app: &AppHandle) {
    let (espera, agendar) = {
        let mut estado = MENCOES_BACKOFF.lock().unwrap_or_else(|e| e.into_inner());
        estado.suprimidas = (estado.suprimidas + 1).min(99);
        let espera = estado
            .ultima_exibicao
            .map(|u| {
                intervalo_mencao_secs(estado.nivel)
                    .saturating_sub(u.elapsed().as_secs())
                    .max(1)
            })
            .unwrap_or(3);
        let agendar = !estado.resumo_agendado;
        if agendar {
            estado.resumo_agendado = true;
        }
        (espera, agendar)
    };
    somar_avisos_pendentes();
    // Item 36 (frente B): coalescido + dedupe — orcamento
    // estourado nao vira set_tooltip por chamada.
    agendar_aplicar_tooltip_bandeja(app);
    if agendar {
        agendar_resumo_mencoes(app, espera);
    }
}

#[tauri::command]
async fn avisar_bandeja(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    titulo: String,
    texto: String,
) -> Result<(), String> {
    pagina_do_servidor_salvo(&app, &window, &request)?;
    renovar_prova_voz();
    if titulo.len() > IPC_TITULO_MAX_BYTES || texto.len() > IPC_TEXTO_MAX_BYTES {
        return Err("payload de aviso grande demais".into());
    }
    // Foco antes do orcamento (pos-2.28.0 item 24): mencao
    // com a janela em foco e no-op e nao consome nada.
    let em_foco = window.is_visible().unwrap_or(false)
        && !window.is_minimized().unwrap_or(false)
        && window.is_focused().unwrap_or(false);
    if em_foco {
        return Ok(());
    }
    // Orcamento global (item 12) antes do spawn_blocking:
    // estourado, a mencao entra no resumo sem enfileirar.
    if !orcamento_pagina_ok(2.0) {
        registrar_mencao_suprimida(&app);
        return Ok(());
    }
    tauri::async_runtime::spawn_blocking(move || avisar_bandeja_blocking(&app, titulo, texto))
        .await
        .map_err(|e| format!("aviso de mencao falhou: {e}"))?
}

fn avisar_bandeja_blocking(app: &AppHandle, titulo: String, texto: String) -> Result<(), String> {
    if titulo.len() > IPC_TITULO_MAX_BYTES || texto.len() > IPC_TEXTO_MAX_BYTES {
        return Err("payload de aviso grande demais".into());
    }
    let window = app
        .get_webview_window("main")
        .ok_or("janela principal não encontrada")?;
    let visivel = window.is_visible().unwrap_or(false);
    let minimizada = window.is_minimized().unwrap_or(false);
    let em_foco = window.is_focused().unwrap_or(false);
    if visivel && !minimizada && em_foco {
        return Ok(()); // já está olhando: não avisa nem consome limite
    }
    // Backoff (item 13): rajada sustentada espaça as
    // exibicoes; suprimida vira resumo, nunca some.
    let decisao = {
        let mut estado = MENCOES_BACKOFF.lock().unwrap_or_else(|e| e.into_inner());
        decidir_mencao(&mut estado, std::time::Instant::now())
    };
    if let DecisaoMencao::Suprimir {
        espera_secs,
        agendar_resumo,
    } = decisao
    {
        somar_avisos_pendentes();
        // Item 15: suprimida tambem e mencao pendente — o
        // tooltip acompanha na hora, nao so no resumo.
        aplicar_tooltip_bandeja(app);
        if agendar_resumo {
            agendar_resumo_mencoes(app, espera_secs);
        }
        return Ok(());
    }
    use tauri_plugin_notification::NotificationExt;
    // Título/texto vêm da página remota: limita o tamanho por segurança.
    let titulo = sanitizar_texto_exibicao(&titulo, 80);
    let titulo = if titulo.is_empty() {
        "FST".to_string()
    } else {
        titulo
    };
    let texto = sanitizar_texto_exibicao(&texto, 200);
    let texto = if texto.is_empty() {
        "Você foi mencionado no FST.".to_string()
    } else {
        texto
    };

    somar_avisos_pendentes();
    aplicar_tooltip_bandeja(app);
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
        // Item 31/38: titulo da pagina nao vai p/ o log, e o
        // Ok do plugin e aceite do sistema, nao exibicao vista.
        Ok(()) => log_diag(app, &format!(
            "aviso de mencao aceito pelo sistema (titulo de {}              chars; exibicao nao conferida)",
            titulo.chars().count())),
        Err(e) => log_diag(app, &format!("FALHA na notificação de menção: {e}")),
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

/// Versão que o usuário adiou clicando "Depois" e quando
/// (pos-2.36.0 item 35). Antes o "Depois" calava a versao a
/// SESSAO inteira — app na bandeja por dias nunca reoferecia,
/// sem rastro nenhum. Agora: a checagem automatica nao
/// reprompta por DEPOIS_REOFERTA_SECS; passado o prazo, volta
/// a oferecer (respeitando voz/janela escondida) e o tooltip
/// da bandeja mostra a versao esperando no meio tempo.
/// Verificacao manual sempre oferece na hora; versao mais
/// nova prompta normalmente; fechar e abrir limpa.
static ATUALIZACAO_ADIADA: Mutex<Option<(String, std::time::Instant)>> =
    Mutex::new(None);
const DEPOIS_REOFERTA_SECS: u64 = 4 * 60 * 60;

/// "Depois" ainda calando esta versao? Pura p/ teste.
fn depois_ainda_cala(
    adiada: Option<(&str, u64)>, versao: &str,
) -> bool {
    match adiada {
        Some((v, decorrido_secs)) => {
            v == versao && decorrido_secs < DEPOIS_REOFERTA_SECS
        }
        None => false,
    }
}

/// Notas da release p/ o dialogo (item 35): texto limpo e
/// cortado — notes gigante/markdown cru nao estoura o
/// dialogo nem esconde os botoes. Vazio = sem notas.
fn notas_atualizacao_resumo(body: Option<&str>) -> String {
    let Some(body) = body else { return String::new() };
    let limpo: String = body
        .lines()
        .map(|l| l.trim().trim_start_matches('#').trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let limpo = limpo.split_whitespace().collect::<Vec<_>>().join(" ");
    if limpo.chars().count() <= 400 {
        return limpo;
    }
    let cortado: String = limpo.chars().take(397).collect();
    format!("{}…", cortado.trim_end())
}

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

/// Resultado de tentar instalar a baixada (pos-2.37.1
/// itens 5/23): bool escondia o motivo e a tela dizia
/// "pendente" p/ tudo. Quem chama traduz p/ status honesto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ResultadoInstalarPendente {
    Instalando,
    SemPendente,
    AguardandoVoz,
    AguardandoDescarte,
    Falha,
}

/// Marcador persistente de tentativa de instalacao
/// (2.40.0 item 4): NSIS abortando depois do app fechar
/// era invisivel — proxima abertura reoferecia sem dizer
/// que falhou. Grava versao alvo+hora antes de instalar;
/// ao abrir na antiga com marcador, avisa; na nova, limpa.
fn caminho_marcador_atualizacao(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok()
        .map(|d| d.join("atualizacao-tentativa.json"))
}
fn gravar_marcador_atualizacao(app: &AppHandle, versao: &str) {
    if let Some(caminho) = caminho_marcador_atualizacao(app) {
        let texto = serde_json::json!({
            "versao": versao,
            "quando": agora_unix_secs(),
        }).to_string();
        if let Err(e) = escrever_atomico(&caminho, &texto) {
            log_diag(app, &format!(
                "updater: nao consegui gravar marcador de tentativa: {e}"));
        }
    }
}
fn limpar_marcador_atualizacao(app: &AppHandle) {
    if let Some(caminho) = caminho_marcador_atualizacao(app) {
        let _ = std::fs::remove_file(caminho);
    }
}
/// Confere o marcador na abertura. Devolve a versao que
/// falhou, se o app segue na antiga.
fn conferir_marcador_atualizacao(app: &AppHandle) -> Option<String> {
    let caminho = caminho_marcador_atualizacao(app)?;
    let texto = std::fs::read_to_string(&caminho).ok()?;
    let valor: serde_json::Value =
        serde_json::from_str(&texto).ok()?;
    let alvo = valor.get("versao")?.as_str()?.to_string();
    let atual = app.package_info().version.to_string();
    if versao_maior_que(&alvo, &atual) == Some(true) {
        Some(alvo)
    } else {
        let _ = std::fs::remove_file(&caminho);
        limpar_cache_atualizacao(app);
        None
    }
}

/// Cache do instalador baixado (2.40.0 item 33): fechar
/// antes de sair da voz nao baixa tudo de novo. Bytes +
/// meta (versao/tamanho/hash) na pasta de config; a
/// assinatura continua conferida pelo install do plugin
/// e a versao precisa casar com a anunciada no check.
fn caminho_cache_atualizacao(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok()
        .map(|d| d.join("atualizacao-baixada.bin"))
}
fn salvar_cache_atualizacao(
    app: &AppHandle, versao: &str, bytes: &[u8],
) {
    let Some(caminho) = caminho_cache_atualizacao(app) else {
        return;
    };
    let meta = caminho.with_extension("json");
    let tmp = caminho.with_extension("bin.tmp");
    if std::fs::write(&tmp, bytes).is_ok()
        && std::fs::rename(&tmp, &caminho).is_ok()
    {
        let texto = serde_json::json!({
            "versao": versao,
            "tamanho": bytes.len(),
            "hash": hash_bytes_download(bytes),
        }).to_string();
        let _ = escrever_atomico(&meta, &texto);
    }
}
fn ler_cache_atualizacao(
    app: &AppHandle, versao: &str,
) -> Option<Vec<u8>> {
    let caminho = caminho_cache_atualizacao(app)?;
    let meta_texto =
        std::fs::read_to_string(caminho.with_extension("json"))
            .ok()?;
    let meta: serde_json::Value =
        serde_json::from_str(&meta_texto).ok()?;
    if meta.get("versao")?.as_str()? != versao {
        return None;
    }
    let bytes = std::fs::read(&caminho).ok()?;
    if meta.get("tamanho")?.as_u64()? != bytes.len() as u64
        || meta.get("hash")?.as_u64()?
            != hash_bytes_download(&bytes)
        || bytes.len() as u64 > 512 * 1024 * 1024
    {
        return None;
    }
    Some(bytes)
}
fn limpar_cache_atualizacao(app: &AppHandle) {
    if let Some(caminho) = caminho_cache_atualizacao(app) {
        let _ = std::fs::remove_file(caminho.with_extension("json"));
        let _ = std::fs::remove_file(caminho);
    }
}

/// Limpeza pre-saida p/ instalar (2.40.0 item 11): o
/// install() do plugin lanca o instalador e sai com
/// exit(0) sem ExitRequested — solta PTT/atalhos e grava
/// geometria ANTES, sem depender da limpeza do SO.
fn preparar_saida_para_instalar(app: &AppHandle, versao: &str) {
    gravar_marcador_atualizacao(app, versao);
    salvar_geometria_janela(app);
    soltar_ptt_preventivo(app, "instalando atualizacao");
    log_diag(app, &format!(
        "updater: instalando a {versao} (instalador abre, app fecha e reabre ao terminar)"));
}

/// Instala a atualização pendente (baixada em voz), se houver.
/// Windows: install() encerra o app e o instalador reabre na
/// versão nova. Fora do Windows: instala e reinicia aqui.
fn instalar_pendente(app: &AppHandle) -> ResultadoInstalarPendente {
    let pendente = INSTALACAO_PENDENTE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    let Some((update, bytes)) = pendente else {
        return ResultadoInstalarPendente::SemPendente;
    };
    // Reconferencia final (pos-2.35.2 itens 28/25): entrou
    // em voz entre a conferencia de quem chamou e o install
    // (que fecha o app no Windows) = volta p/ pendente, nao
    // corta a call. Versao anunciada <= atual nunca instala
    // (defesa alem do comparador do plugin/requireSignedVersion).
    if config_do_app(app).update_defer_voice
        && em_voz() == Some(true)
    {
        log_diag(app,
            "updater: entrou em voz antes de instalar; instalacao segue adiada");
        *INSTALACAO_PENDENTE
            .lock().unwrap_or_else(|e| e.into_inner()) =
            Some((update, bytes));
        return ResultadoInstalarPendente::AguardandoVoz;
    }
    if versao_maior_que(&update.version, &update.current_version)
        != Some(true)
    {
        log_diag(app, &format!(
            "updater: versao anunciada {} nao e maior que a atual {}; nao instala",
            update.version, update.current_version));
        *ATUALIZACAO_PENDENTE
            .lock().unwrap_or_else(|e| e.into_inner()) = String::new();
        return ResultadoInstalarPendente::Falha;
    }
    // Descarte antes do install (pos-2.37.1 item 5):
    // instalar fecha o app e descartava alteracao nao salva
    // das Configuracoes em silencio. Consulta o mesmo
    // contrato do fechar (titulo sujo): confirmar descarta
    // e instala; voltar/sem resposta mantem a baixada
    // pendente e a instalacao espera salvar/descartar.
    if !confirmar_descartar_para_instalar(app, &update.version) {
        log_diag(app,
            "updater: instalacao adiada p/ nao descartar alteracoes nao salvas");
        definir_aviso_atualizacao_tooltip(app, &format!(
            "atualização {} baixada; salve as configurações p/ instalar",
            update.version));
        *INSTALACAO_PENDENTE
            .lock().unwrap_or_else(|e| e.into_inner()) =
            Some((update, bytes));
        return ResultadoInstalarPendente::AguardandoDescarte;
    }
    // Geometria gravada antes de o instalador fechar o app
    // (item 22: install no Windows encerra sem ExitRequested).
    preparar_saida_para_instalar(app, &update.version);
    match update.install(&bytes) {
        Ok(()) => {
            #[cfg(not(windows))]
            app.restart();
            ResultadoInstalarPendente::Instalando
        }
        Err(e) => {
            limpar_marcador_atualizacao(app);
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
            definir_aviso_atualizacao_tooltip(app, &format!(
                "atualização {} disponível (não instalou; verifique de novo)",
                update.version));
            ResultadoInstalarPendente::Falha
        }
    }
}

fn em_voz() -> Option<bool> {
    let estado = *EM_VOZ.lock().unwrap_or_else(|e| e.into_inner());
    // Item 3: "em voz" sem prova ha mais que o TTL maior e
    // estado preso (aviso de saida perdido e heartbeat morto),
    // nao call — volta p/ desconhecido em vez de adiar a
    // atualizacao p/ sempre. O vigia faz o mesmo com log e
    // dispara a pendencia; aqui e a rede de seguranca se ele
    // nao estiver rodando.
    if estado == Some(true)
        && voz_prova_expirada(
            EM_VOZ_ULTIMA_PROVA_SECS
                .load(std::sync::atomic::Ordering::SeqCst),
            agora_unix_secs(),
            VOZ_UPDATE_TTL_SECS,
        )
    {
        zerar_estado_voz("TTL de voz expirado sem prova");
        return None;
    }
    estado
}

/// Heartbeat sintetizado (item 3): a pagina nao reavisa o
/// estado de voz periodicamente (so nas transicoes), entao o
/// Rust pede p/ ela reavisar lendo o palco de voz do DOM —
/// #voice-stage escondido <=> fora de voz (unico toggle em
/// web/app.js updateLayout). Sem o elemento (pagina mudou/
/// tela local), o script nao faz nada e valem os TTLs. So
/// injeta na pagina do servidor salvo, nunca em pagina alheia.
const SCRIPT_REAVISO_VOZ: &str = r#"
(() => {
  const palco = document.getElementById('voice-stage');
  const invoke = window.__TAURI__ && window.__TAURI__.core
    && window.__TAURI__.core.invoke;
  if (!palco || !invoke) return;
  invoke('set_voice_state', {
    inVoice: !palco.classList.contains('hidden'),
  }).catch(() => {});
})();
"#;

fn pedir_reaviso_voz(app: &AppHandle) {
    let Some(main) = app.get_webview_window("main") else { return };
    let Ok(atual) = main.url() else { return };
    if url_local_do_app(&atual) {
        return;
    }
    let salvo = server_url_do_app(app);
    let Ok(salvo_url) = salvo.trim().parse::<tauri::Url>() else { return };
    if !mesma_origem(&atual, &salvo_url) {
        return;
    }
    let _ = main.eval(SCRIPT_REAVISO_VOZ);
}

/// Vigia do estado de voz (item 3): a cada minuto, com a
/// pagina dizendo "em voz", pede o reaviso (heartbeat) e
/// confere os TTLs. Mouse2 expirado so loga (a supressao ja
/// nao vale pelo TTL no hook); update expirado zera o estado,
/// solta o PTT e libera a atualizacao adiada.
fn iniciar_vigia_voz(app: AppHandle) {
    static INICIADO: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    if INICIADO.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(move || {
        let mut mouse2_expirado_logado = false;
        loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
            let estado = *EM_VOZ.lock().unwrap_or_else(|e| e.into_inner());
            if estado != Some(true) {
                mouse2_expirado_logado = false;
                continue;
            }
            pedir_reaviso_voz(&app);
            let prova = EM_VOZ_ULTIMA_PROVA_SECS
                .load(std::sync::atomic::Ordering::SeqCst);
            let agora = agora_unix_secs();
            if voz_prova_expirada(prova, agora, VOZ_MOUSE2_TTL_SECS) {
                if !mouse2_expirado_logado {
                    mouse2_expirado_logado = true;
                    log_diag(&app,
                        "em voz sem prova ha 1h: supressao do Mouse2 liberada (adiamento de atualizacao segue ate o TTL maior)");
                }
            } else {
                mouse2_expirado_logado = false;
            }
            if voz_prova_expirada(prova, agora, VOZ_UPDATE_TTL_SECS) {
                log_diag(&app,
                    "em voz sem prova ha 12h: estado zerado (aviso de saida perdido?)");
                zerar_estado_voz("TTL de voz expirado sem prova");
                soltar_ptt_preventivo(&app, "TTL de voz expirado");
                if instalar_pendente(&app)
                    != ResultadoInstalarPendente::Instalando
                {
                    disparar_atualizacao_pendente(&app);
                }
            }
        }
    });
}

/// Item 71: página principal navegou/recarregou — o estado "em voz"
/// da página antiga não vale mais. Volta p/ None (desconhecido) até a
/// página nova avisar; sem isto, recarregar durante a call adiava a
/// atualização para sempre. Não dispara nada aqui: quem decide é o
/// próximo set_voice_state da página nova (ou a regra da janela).
fn zerar_estado_voz(motivo: &str) {
    EM_VOZ_ATOMICO.store(false, std::sync::atomic::Ordering::SeqCst);
    EM_VOZ_ULTIMA_PROVA_SECS.store(0, std::sync::atomic::Ordering::SeqCst);
    let anterior = {
        let mut estado = EM_VOZ.lock().unwrap_or_else(|e| e.into_inner());
        let anterior = *estado;
        *estado = None;
        anterior
    };
    if anterior.is_some() {
        // Item 37: navegacao/recarregamento em rajada zerava
        // (e logava com open/close) a cada Started. O estado
        // zera sempre; o LOG e limitado a 1/min com o resumo
        // das suprimidas, pelo handle compartilhado.
        static ULTIMO_LOG: Mutex<Option<std::time::Instant>> =
            Mutex::new(None);
        static SUPRIMIDOS: std::sync::atomic::AtomicU32 =
            std::sync::atomic::AtomicU32::new(0);
        let agora = std::time::Instant::now();
        let pode = {
            let mut ultimo = ULTIMO_LOG
                .lock().unwrap_or_else(|e| e.into_inner());
            let pode = ultimo
                .map(|t| agora.duration_since(t)
                    >= std::time::Duration::from_secs(60))
                .unwrap_or(true);
            if pode {
                *ultimo = Some(agora);
            }
            pode
        };
        if pode {
            let suprimidos = SUPRIMIDOS.swap(
                0, std::sync::atomic::Ordering::SeqCst);
            let extra = if suprimidos > 0 {
                format!(" (+{suprimidos} zeramento(s) sem log)")
            } else {
                String::new()
            };
            escrever_log_sem_app(&format!(
                "[{}] estado de voz zerado ({motivo}){extra}",
                agora_unix_secs()));
        } else {
            SUPRIMIDOS.fetch_add(
                1, std::sync::atomic::Ordering::SeqCst);
        }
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
    disparar_atualizacao_pendente_com(app, false);
}

fn disparar_atualizacao_pendente_com(app: &AppHandle, forcar: bool) {
    // Item 36 + pos-2.35.2 item 29: throttle curto (30s, era
    // 5 min) — sair da voz/abrir janela (principal ou
    // configuracoes) mostra o aviso quase na hora, sem
    // martelar a rede a cada foco. Se cair no throttle,
    // agenda a tentativa p/ quando a janela abrir, em vez de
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
            let janela = std::time::Duration::from_secs(30);
            // Forcar = acao explicita (desligou o adiamento,
            // trocou/apagou o endereco): nao espera o throttle
            // de foco (item 9).
            if !forcar && decorrido < janela {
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

/// Pendente reage a mudanca explicita de configuracao
/// (pos-2.36.0 item 9): desligar o adiamento ou trocar/
/// apagar o endereco nao deixam a atualizacao esperando um
/// sair-da-voz/foco que talvez nunca venha — apagar o
/// endereco, alias, faz a pagina antiga parar de valer e o
/// "em voz" dela nunca mais e desmentido (so o TTL de 12h
/// soltava). Roda em thread com respiro: quem chama pode
/// estar segurando a trava de escrita da config e
/// instalar_pendente grava a geometria (mesma trava) —
/// chamar inline era deadlock (item 2).
/// - Adiamento desligado: instala a baixada / oferece a
///   pendente agora (foi a escolha explicita).
/// - Endereco trocado com adiamento ligado: nao instala no
///   escuro (pode ainda estar em call na pagina antiga);
///   a baixada volta a ser oferta e o dialogo pergunta.
fn reagir_atualizacao_apos_config(app: &AppHandle, motivo: &str) {
    let tem_pendente = !ATUALIZACAO_PENDENTE
        .lock().unwrap_or_else(|e| e.into_inner()).is_empty()
        || INSTALACAO_PENDENTE
            .lock().unwrap_or_else(|e| e.into_inner()).is_some();
    if !tem_pendente {
        return;
    }
    log_diag(app, &format!(
        "updater: atualizacao pendente reage a {motivo}"));
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(700));
        let baixada = INSTALACAO_PENDENTE
            .lock().unwrap_or_else(|e| e.into_inner()).is_some();
        if baixada && !config_do_app(&app).update_defer_voice {
            instalar_pendente(&app);
            return;
        }
        if baixada {
            let pendente = INSTALACAO_PENDENTE
                .lock().unwrap_or_else(|e| e.into_inner()).take();
            if let Some((update, _bytes)) = pendente {
                *ATUALIZACAO_PENDENTE
                    .lock().unwrap_or_else(|e| e.into_inner()) =
                    update.version.clone();
                definir_aviso_atualizacao_tooltip(&app, &format!(
                    "atualização {} disponível", update.version));
            }
        }
        disparar_atualizacao_pendente_com(&app, true);
    });
}

/// Confirmacao do PTT pela pagina (pos-2.37.1 frente B
/// item 9): a pagina confirma {pressed, seq} depois de
/// tratar o 'fst-global-ptt'. Sem confirmacao, o vigia
/// reenvia o desejado — "soltou" perdido nao deixa a
/// pagina falando em silencio.
#[tauri::command]
async fn confirmar_ptt_pagina(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    pressed: bool,
    seq: u64,
) -> Result<(), String> {
    pagina_do_servidor_salvo(&app, &window, &request)?;
    confirmar_ptt_pagina_estado(pressed, seq);
    Ok(())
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
async fn set_voice_state(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
    in_voice: bool,
    muted: Option<bool>,
    deafened: Option<bool>,
) -> Result<(), String> {
    // Item 21: async = fora da thread principal (comando
    // sincrono rodava nela, parse de origem incluso, a cada
    // heartbeat). Parse do salvo cacheado em
    // servidor_salvo_parseado.
    // Item 6: pagina alheia nao adia atualizacao nem solta PTT
    if pagina_do_servidor_salvo(&app, &window, &request).is_err() {
        return Ok(());
    }
    atualizar_rotulos_bandeja_voz(
        if in_voice { muted } else { None },
        if in_voice { deafened } else { None });
    aplicar_icone_bandeja_voz(&app,
        if in_voice { muted } else { None },
        if in_voice { deafened } else { None });
    // Item 3: aviso da pagina e a prova mais forte — renova
    // mesmo repetido/heartbeat, antes do dedupe abaixo.
    if in_voice {
        EM_VOZ_ULTIMA_PROVA_SECS.store(agora_unix_secs(), std::sync::atomic::Ordering::SeqCst);
    }
    // Orcamento global (item 12): heartbeat repetido e barato,
    // mas alternar em/fora de voz em rajada reprocessava
    // (log, soltar PTT, pendencias) sem teto. Transicao mais
    // rapida que 200ms ou sem ficha coalesce: vale o estado
    // FINAL, aplicado em ~250ms — sair de voz nunca se perde.
    static ULTIMA_TRANSICAO: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    static VOZ_PENDENTE: Mutex<Option<bool>> = Mutex::new(None);
    static VOZ_THREAD_ATIVA: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    let guardado = *EM_VOZ.lock().unwrap_or_else(|e| e.into_inner());
    if guardado == Some(in_voice) {
        // Mesmo estado: so a prova (acima) importa; pendente
        // contrario mais velho nao aplica por cima deste.
        *VOZ_PENDENTE.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // Item 9 (frente B): heartbeat prova pagina viva —
        // PTT desejado sem confirmacao reaplica aqui
        // (reconciliacao periodica em voz).
        reaplicar_ptt_pagina(&app, false);
        return Ok(());
    }
    let rapido_demais = {
        let mut ultima = ULTIMA_TRANSICAO.lock().unwrap_or_else(|e| e.into_inner());
        let rapido = ultima
            .map(|u| u.elapsed() < std::time::Duration::from_millis(200))
            .unwrap_or(false);
        if !rapido {
            *ultima = Some(std::time::Instant::now());
        }
        rapido
    };
    if rapido_demais || !orcamento_pagina_ok(1.0) {
        *VOZ_PENDENTE.lock().unwrap_or_else(|e| e.into_inner()) = Some(in_voice);
        if !VOZ_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst) {
            let app2 = app.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let pendente = VOZ_PENDENTE
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take();
                match pendente {
                    Some(estado) => {
                        *ULTIMA_TRANSICAO.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(std::time::Instant::now());
                        aplicar_estado_voz(&app2, estado);
                    }
                    None => {
                        VOZ_THREAD_ATIVA.store(false, std::sync::atomic::Ordering::SeqCst);
                        if VOZ_PENDENTE
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .is_none()
                            || VOZ_THREAD_ATIVA.swap(true, std::sync::atomic::Ordering::SeqCst)
                        {
                            // Tag #128: a closure devolve ();
                            // return Ok(()) quebrava a
                            // compilacao (E0282) no CI Windows.
                            return;
                        }
                    }
                }
            });
        }
        return Ok(());
    }
    *VOZ_PENDENTE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    aplicar_estado_voz(&app, in_voice);
    Ok(())
}

/// Aplica a transicao de voz ja decidida (item 12 separou a
/// decisao/coalescencia da aplicacao).
fn aplicar_estado_voz(app: &AppHandle, in_voice: bool) {
    if in_voice {
        EM_VOZ_ULTIMA_PROVA_SECS.store(agora_unix_secs(), std::sync::atomic::Ordering::SeqCst);
    }
    EM_VOZ_ATOMICO.store(in_voice, std::sync::atomic::Ordering::SeqCst);
    if !in_voice {
        EM_VOZ_ULTIMA_PROVA_SECS.store(0, std::sync::atomic::Ordering::SeqCst);
    }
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
    log_diag(app, "página avisou: fora de voz");
    soltar_ptt_preventivo(app, "saiu da voz");
    // Item 2: instalacao adiada durante a call acontece agora.
    if instalar_pendente(app)
        == ResultadoInstalarPendente::Instalando
    {
        return;
    }
    disparar_atualizacao_pendente(app);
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

/// Versao anunciada e maior que a atual? (pos-2.35.2
/// item 25, defesa no Rust alem do comparador do plugin e
/// do requireSignedVersion do conf.) None = alguma nao e
/// versao numerica legivel (quem chama recusa instalar).
/// Compara o nucleo x.y.z; pre-release (-algo) vale menos
/// que o mesmo nucleo sem pre-release.
fn versao_maior_que(anunciada: &str, atual: &str) -> Option<bool> {
    fn nucleo(v: &str) -> Option<((u64, u64, u64), bool)> {
        let v = v.trim().trim_start_matches('v');
        let (base, pre) = match v.split_once('-') {
            Some((b, _)) => (b, true),
            None => (v, false),
        };
        let base = base.split('+').next().unwrap_or(base);
        let mut partes = base.split('.');
        let mut nums = [0u64; 3];
        for slot in nums.iter_mut() {
            *slot = partes.next()?.parse().ok()?;
        }
        if partes.next().is_some() {
            return None;
        }
        Some(((nums[0], nums[1], nums[2]), pre))
    }
    let (a, a_pre) = nucleo(anunciada)?;
    let (b, b_pre) = nucleo(atual)?;
    Some(a > b || (a == b && b_pre && !a_pre))
}

/// Download do updater expirado? (pos-2.35.2 item 4)
/// Sem progresso ha 120s (conexao pendurada/gotejando sem
/// andar) ou teto total de 600s (instalador ~6 MB; a 1 Mbps
/// sao ~60s, folga larga p/ conexao lenta de verdade).
fn download_updater_expirado(
    decorrido_secs: u64, sem_progresso_secs: u64,
) -> bool {
    sem_progresso_secs >= 120 || decorrido_secs >= 600
}

/// Progresso do download em % (pos-2.37.1 item 14): total
/// anunciado menor que os bytes reais (redirect/CDN com
/// Content-Length errado) mostrava 130% no tooltip/log.
/// Clamp em 100; os bytes no log seguem os reais. Pura.
fn progresso_download_pct(baixado: u64, total: u64) -> u64 {
    if total == 0 {
        return 0;
    }
    (baixado.saturating_mul(100) / total).min(100)
}

/// Cancelamento do download pelo usuario (item 14): a API
/// do plugin nao cancela, mas a supervisao aborta a tarefa
/// (mesmo caminho do teto/expiracao). O item da bandeja so
/// fica habilitado durante o download.
static DOWNLOAD_EM_ANDAMENTO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static DOWNLOAD_CANCELAR: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static ITEM_CANCELAR_DOWNLOAD: Mutex<Option<MenuItem<tauri::Wry>>> =
    Mutex::new(None);

fn definir_item_cancelar_download(habilitado: bool) {
    let item = ITEM_CANCELAR_DOWNLOAD
        .lock().unwrap_or_else(|e| e.into_inner()).clone();
    if let Some(item) = item {
        let _ = item.set_enabled(habilitado);
    }
}

/// Pede p/ cancelar o download em andamento. False = nao
/// havia download (clique fora de hora nao arma cancelamento
/// p/ o proximo).
fn cancelar_download_atualizacao() -> bool {
    if !DOWNLOAD_EM_ANDAMENTO
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        return false;
    }
    DOWNLOAD_CANCELAR.store(true, std::sync::atomic::Ordering::SeqCst);
    true
}

/// Janela pai do dialogo de atualizacao (pos-2.35.2
/// item 10): a VISIVEL (principal, senao configuracoes).
/// Antes o pai era sempre a principal: so configuracoes
/// visivel + principal na bandeja = dialogo modal
/// invisivel segurando a trava de verificacao. Sem
/// nenhuma visivel, mostra a principal antes do dialogo.
fn janela_para_dialogo(app: &AppHandle) -> Option<WebviewWindow> {
    for label in ["main", "config"] {
        if let Some(w) = app.get_webview_window(label) {
            if w.is_visible().unwrap_or(false)
                && !w.is_minimized().unwrap_or(false)
            {
                return Some(w);
            }
        }
    }
    show_main(app);
    app.get_webview_window("main")
        .or_else(|| app.get_webview_window("config"))
}

/// O rotulo escolhido e o de aceitar? Pura p/ teste
/// (pos-2.36.0 item 4). Fechar/Esc/sem rotulo nunca aceita.
fn dialogo_aceitou(rotulo_escolhido: Option<&str>, rotulo_aceitar: &str) -> bool {
    rotulo_escolhido == Some(rotulo_aceitar)
}

/// Status honesto da verificacao (pos-2.37.0 item 30):
/// antes tudo virava bool e a tela dizia "ja tem verificacao
/// aberta" p/ rate limit, falha de rede e pendencia alike.
/// O codigo vai p/ a tela (verificar_atualizacao_agora).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StatusVerificacao {
    JaAberta,
    // Orcamento longo (pagina 10 min / automatico 5 min).
    RateLimit,
    // Rate limit curto da tela local (5s): a tela dizia
    // "alguns minutos" p/ uma espera de 5 segundos.
    RateLimitCurto,
    Falha,
    // Oferta adiada (voz/janela escondida): NADA baixado
    // ainda -- antes virava "pendente" e a tela afirmava
    // "ja baixada, aguardando para instalar".
    AguardandoAviso,
    Adiada,
    SemAtualizacao,
    // Baixada de verdade, instalacao esperando sair da voz.
    BaixadaAguardandoVoz,
    // Baixada de verdade, instalacao esperando outra coisa
    // (salvar/descartar configuracoes, item 5).
    BaixadaAguardando,
    Instalando,
}
impl StatusVerificacao {
    fn codigo(&self) -> &'static str {
        match self {
            StatusVerificacao::JaAberta => "ja-aberta",
            StatusVerificacao::RateLimit => "rate-limit",
            StatusVerificacao::RateLimitCurto => "rate-limit-curto",
            StatusVerificacao::Falha => "falha",
            StatusVerificacao::AguardandoAviso => "aguardando-aviso",
            StatusVerificacao::Adiada => "adiada",
            StatusVerificacao::SemAtualizacao => "sem-atualizacao",
            StatusVerificacao::BaixadaAguardandoVoz => {
                "baixada-aguardando-voz"
            }
            StatusVerificacao::BaixadaAguardando => {
                "baixada-aguardando"
            }
            StatusVerificacao::Instalando => "instalando",
        }
    }
}

/// Prazo dos dialogos (pos-2.37.0 item 29 + pos-2.37.1
/// item 6): dialogo esquecido nao segura a trava de
/// verificacao nem fica na tela p/ sempre. Vencido, o
/// vigia FECHA o dialogo nativo (WM_CLOSE no titulo, so
/// janela deste processo) -- antes o prazo so liberava a
/// trava e o dialogo ficava aberto, empilhando com o
/// proximo aviso e aceitando clique tardio visual.
const DIALOGO_ATUALIZACAO_PRAZO_SECS: u64 = 600;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecisaoDialogo {
    Aceitou,
    Recusou,
    Expirou,
}

/// Fecha dialogo nativo deste processo pelo titulo exato
/// (item 6). So Windows tem o problema (dialogo modal do
/// plugin); fora dele o prazo do recv continua valendo.
#[cfg(windows)]
fn fechar_dialogo_por_titulo(titulo: &str) {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId,
        PostMessageW, WM_CLOSE,
    };
    struct Alvo {
        titulo: Vec<u16>,
        pid: u32,
    }
    unsafe extern "system" fn enumerar(
        hwnd: HWND, lparam: LPARAM,
    ) -> BOOL {
        let alvo = &*(lparam as *const Alvo);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid != alvo.pid {
            return 1;
        }
        let mut buf = [0u16; 256];
        let n = GetWindowTextW(
            hwnd, buf.as_mut_ptr(), buf.len() as i32);
        if n > 0 && buf[..n as usize] == alvo.titulo[..] {
            PostMessageW(hwnd, WM_CLOSE, 0, 0);
        }
        1
    }
    let alvo = Alvo {
        titulo: titulo.encode_utf16().collect(),
        pid: std::process::id(),
    };
    unsafe {
        EnumWindows(
            Some(enumerar),
            &alvo as *const Alvo as LPARAM);
    }
}
#[cfg(not(windows))]
fn fechar_dialogo_por_titulo(_titulo: &str) {}

/// Janela visivel p/ pai de dialogo informativo (sem
/// mostrar janela escondida: informativo nao pipoca a
/// principal por cima do jogo; quem precisa mostrar e o
/// dialogo de decisao/manual, via janela_para_dialogo).
fn janela_visivel_para_dialogo(
    app: &AppHandle,
) -> Option<WebviewWindow> {
    for label in ["main", "config"] {
        if let Some(w) = app.get_webview_window(label) {
            if w.is_visible().unwrap_or(false)
                && !w.is_minimized().unwrap_or(false)
            {
                return Some(w);
            }
        }
    }
    None
}

/// Dialogos INFORMATIVOS coalescidos (pos-2.37.1 item 6):
/// antes cada aviso (falha de download, ja esta na mais
/// nova, autostart, capability...) era um blocking_show
/// proprio: segurava a trava de verificacao por ate
/// 10 min (o recv_timeout do updater) e empilhava janela
/// atras de janela se ninguem clicasse. Agora: um por vez,
/// quem chama NAO espera (trava livre na hora), aviso novo
/// com um aberto vira o pendente (so o mais recente fica;
/// o anterior e registrado no log) e o prazo fecha o
/// dialogo esquecido de verdade.
struct EstadoDialogoInfo {
    aberto: bool,
    geracao: u64,
    titulo_atual: String,
    pendente: Option<(String, String, bool)>,
}
static DIALOGO_INFO: Mutex<EstadoDialogoInfo> =
    Mutex::new(EstadoDialogoInfo {
        aberto: false,
        geracao: 0,
        titulo_atual: String::new(),
        pendente: None,
    });

fn mostrar_dialogo_informativo(
    app: &AppHandle, titulo: &str, texto: &str,
    mostrar_janela: bool,
) {
    let (geracao, atual) = {
        let mut estado = DIALOGO_INFO
            .lock().unwrap_or_else(|e| e.into_inner());
        if estado.aberto {
            let substituido = estado.pendente.replace((
                titulo.to_string(), texto.to_string(),
                mostrar_janela));
            drop(estado);
            log_diag(app, &format!(
                "dialogo informativo coalescido ({titulo}){}",
                if substituido.is_some() {
                    "; pendente anterior substituido"
                } else {
                    "; aparece quando o atual fechar"
                }));
            return;
        }
        estado.aberto = true;
        estado.geracao += 1;
        estado.titulo_atual = titulo.to_string();
        (estado.geracao, (
            titulo.to_string(), texto.to_string(),
            mostrar_janela))
    };
    let app = app.clone();
    std::thread::spawn(move || {
        use tauri_plugin_dialog::DialogExt;
        let mut geracao = geracao;
        let mut atual = atual;
        loop {
            // Vigia do prazo (item 6): fecha SO este dialogo
            // (geracao+titulo conferidos; dialogo novo com o
            // mesmo titulo nao e fechado pelo vigia velho).
            let titulo_vigia = atual.0.clone();
            let geracao_vigia = geracao;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(
                    DIALOGO_ATUALIZACAO_PRAZO_SECS));
                let fechar = {
                    let estado = DIALOGO_INFO
                        .lock().unwrap_or_else(|e| e.into_inner());
                    estado.aberto
                        && estado.geracao == geracao_vigia
                        && estado.titulo_atual == titulo_vigia
                };
                if fechar {
                    fechar_dialogo_por_titulo(&titulo_vigia);
                }
            });
            let mut dialogo = app.dialog()
                .message(atual.1.clone())
                .title(atual.0.clone());
            let pai = if atual.2 {
                janela_para_dialogo(&app)
            } else {
                janela_visivel_para_dialogo(&app)
            };
            if let Some(pai) = pai {
                dialogo = dialogo.parent(&pai);
            }
            dialogo.blocking_show();
            let proximo = {
                let mut estado = DIALOGO_INFO
                    .lock().unwrap_or_else(|e| e.into_inner());
                match estado.pendente.take() {
                    Some(pendente) => {
                        estado.geracao += 1;
                        estado.titulo_atual = pendente.0.clone();
                        Some((estado.geracao, pendente))
                    }
                    None => {
                        estado.aberto = false;
                        estado.titulo_atual.clear();
                        None
                    }
                }
            };
            match proximo {
                Some((nova_geracao, pendente)) => {
                    geracao = nova_geracao;
                    atual = pendente;
                }
                None => break,
            }
        }
    });
}

/// Aviso informativo do updater (nao segura a trava).
fn mostrar_dialogo_info_atualizacao(
    app: &AppHandle, texto: &str,
) {
    mostrar_dialogo_informativo(
        app, "FST — atualização", texto, true);
}

/// Dialogo de decisao tem prioridade (item 6): fecha o
/// informativo aberto (e descarta o pendente dele) antes
/// de mostrar, p/ nunca empilhar os dois -- inclusive
/// porque os dois usam o mesmo titulo no updater.
fn fechar_dialogo_informativo_para_decisao() {
    let titulo = {
        let mut estado = DIALOGO_INFO
            .lock().unwrap_or_else(|e| e.into_inner());
        estado.pendente = None;
        if estado.aberto {
            Some(estado.titulo_atual.clone())
        } else {
            None
        }
    };
    if let Some(titulo) = titulo {
        fechar_dialogo_por_titulo(&titulo);
        for _ in 0..20 {
            if !DIALOGO_INFO
                .lock().unwrap_or_else(|e| e.into_inner())
                .aberto
            {
                break;
            }
            std::thread::sleep(
                std::time::Duration::from_millis(100));
        }
    }
}

static DIALOGO_DECISAO: Mutex<(bool, u64)> =
    Mutex::new((false, 0));

/// Dialogo de DECISAO sempre com pai visivel (item 10).
/// Devolve a decisao; prazo vencido fecha o dialogo e
/// vale Expirou (clique tardio nao instala nada).
///
/// Item 4 (Enter nao aceita): o dialogo nativo poe o foco/
/// padrao no PRIMEIRO botao e o plugin nao expoe trocar o
/// padrao — com "Atualizar agora" primeiro, o dialogo
/// automatico roubava o foco de quem digitava no FST e o
/// Enter da mensagem aceitava, baixava e reiniciava o app.
/// Agora o botao SEGURO ("Depois") vai primeiro (Enter =
/// depois) e o resultado e lido pelo ROTULO
/// (blocking_show_with_result): Esc/X devolvem Cancel, que
/// nao e o rotulo de aceitar — inverter o bool do
/// blocking_show aceitaria no Esc, por isso nao e usado aqui.
fn mostrar_dialogo_atualizacao(
    app: &AppHandle, texto: &str, aceitar: &str, seguro: &str,
) -> DecisaoDialogo {
    fechar_dialogo_informativo_para_decisao();
    let geracao = {
        let mut estado = DIALOGO_DECISAO
            .lock().unwrap_or_else(|e| e.into_inner());
        estado.0 = true;
        estado.1 += 1;
        estado.1
    };
    let expirado = std::sync::Arc::new(
        std::sync::atomic::AtomicBool::new(false));
    {
        let expirado = expirado.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(
                DIALOGO_ATUALIZACAO_PRAZO_SECS));
            let fechar = {
                let estado = DIALOGO_DECISAO
                    .lock().unwrap_or_else(|e| e.into_inner());
                estado.0 && estado.1 == geracao
            };
            if fechar {
                expirado.store(
                    true, std::sync::atomic::Ordering::SeqCst);
                fechar_dialogo_por_titulo("FST — atualização");
            }
        });
    }
    let (tx, rx) = std::sync::mpsc::channel::<DecisaoDialogo>();
    let app2 = app.clone();
    let texto = texto.to_string();
    let aceitar = aceitar.to_string();
    let seguro = seguro.to_string();
    std::thread::spawn(move || {
        use tauri_plugin_dialog::{
            DialogExt, MessageDialogButtons, MessageDialogResult,
        };
        let mut dialogo = app2.dialog()
            .message(texto)
            .title("FST — atualização")
            .buttons(MessageDialogButtons::OkCancelCustom(
                seguro, aceitar.clone()));
        if let Some(pai) = janela_para_dialogo(&app2) {
            dialogo = dialogo.parent(&pai);
        }
        let decisao = match dialogo.blocking_show_with_result() {
            MessageDialogResult::Custom(rotulo) => {
                if dialogo_aceitou(Some(&rotulo), &aceitar) {
                    DecisaoDialogo::Aceitou
                } else {
                    DecisaoDialogo::Recusou
                }
            }
            _ => DecisaoDialogo::Recusou,
        };
        let _ = tx.send(decisao);
    });
    // Folga curta alem do prazo p/ o fechamento do vigia
    // devolver a decisao; expirado marcado = Expirou mesmo
    // se um clique entrou na corrida do fechamento.
    let decisao = match rx.recv_timeout(
        std::time::Duration::from_secs(
            DIALOGO_ATUALIZACAO_PRAZO_SECS + 10))
    {
        Ok(decisao) => decisao,
        Err(_) => DecisaoDialogo::Expirou,
    };
    {
        let mut estado = DIALOGO_DECISAO
            .lock().unwrap_or_else(|e| e.into_inner());
        if estado.1 == geracao {
            estado.0 = false;
        }
    }
    if expirado.load(std::sync::atomic::Ordering::SeqCst) {
        log_diag(app,
            "updater: dialogo sem resposta no prazo; fechado, adiado e trava liberada");
        return DecisaoDialogo::Expirou;
    }
    decisao
}

/// Descarte antes de instalar (pos-2.37.1 item 5): sem
/// alteracao pendente, instala direto. Com pendente,
/// pergunta com o botao seguro primeiro (Enter/Esc/prazo
/// = nao instala); confirmacao ja aberta (fechar config)
/// nao empilha outro dialogo -- adia a instalacao.
fn confirmar_descartar_para_instalar(
    app: &AppHandle, versao: &str,
) -> bool {
    if !alteracoes_pendentes_alguma_janela(app) {
        return true;
    }
    if CONFIG_CONFIRMACAO_ABERTA.swap(
        true, std::sync::atomic::Ordering::SeqCst)
    {
        log_diag(app,
            "updater: confirmacao de descarte ja aberta; instalacao adiada sem empilhar dialogo");
        return false;
    }
    let decisao = mostrar_dialogo_atualizacao(
        app,
        &format!(
            "Há alterações não salvas nas Configurações. Instalar a versão {versao} agora fecha o app e descarta essas alterações. Descartar e instalar, ou voltar e salvar primeiro?"),
        "Descartar e instalar", "Voltar e salvar");
    CONFIG_CONFIRMACAO_ABERTA.store(
        false, std::sync::atomic::Ordering::SeqCst);
    decisao == DecisaoDialogo::Aceitou
}

/// Espera assincrona sem tokio::time (nao e dependencia
/// direta), com UMA thread temporizadora reusada
/// (pos-2.35.2 item 29: antes cada dormir_async(100) da
/// supervisao do download spawnava uma thread nova).
/// NUNCA std::thread::sleep na supervisao — bloquearia um
/// worker do runtime e, em maquina de 1 nucleo, a tarefa
/// do download nunca rodaria.
async fn dormir_async(ms: u64) {
    type Pedido = (
        std::time::Instant,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
        std::task::Waker,
    );
    static TEMPORIZADOR: std::sync::OnceLock<
        std::sync::mpsc::Sender<Pedido>,
    > = std::sync::OnceLock::new();
    let tx = TEMPORIZADOR.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<Pedido>();
        std::thread::spawn(move || {
            let mut pendentes: Vec<Pedido> = Vec::new();
            loop {
                let espera = pendentes.iter()
                    .map(|(prazo, _, _)| {
                        prazo.saturating_duration_since(
                            std::time::Instant::now())
                    })
                    .min()
                    .unwrap_or(std::time::Duration::from_secs(3600));
                match rx.recv_timeout(espera) {
                    Ok(pedido) => pendentes.push(pedido),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                        return;
                    }
                }
                let agora = std::time::Instant::now();
                pendentes.retain(|(prazo, acordou, waker)| {
                    if *prazo <= agora {
                        acordou.store(true,
                            std::sync::atomic::Ordering::SeqCst);
                        waker.wake_by_ref();
                        false
                    } else {
                        true
                    }
                });
            }
        });
        tx
    });
    let acordou = std::sync::Arc::new(
        std::sync::atomic::AtomicBool::new(false));
    let mut agendado = false;
    let tx = tx.clone();
    std::future::poll_fn(move |cx| {
        if acordou.load(std::sync::atomic::Ordering::SeqCst) {
            return std::task::Poll::Ready(());
        }
        if !agendado {
            agendado = true;
            let _ = tx.send((
                std::time::Instant::now()
                    + std::time::Duration::from_millis(ms),
                acordou.clone(),
                cx.waker().clone(),
            ));
        }
        std::task::Poll::Pending
    }).await;
}

async fn executar_verificacao_atualizacao(app: AppHandle, manual: bool) -> StatusVerificacao {
    use tauri_plugin_updater::UpdaterExt;
    let _trava = match tentar_trava_atualizacao() {
        Some(t) => t,
        None => {
            log_diag(&app, "updater: verificação já aberta; clique ignorado");
            return StatusVerificacao::JaAberta;
        }
    };
    // Ja baixada esperando sair da voz: nao verifica/baixa de
    // novo; fora de voz, instala a pendente direto.
    if INSTALACAO_PENDENTE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .is_some()
    {
        if em_voz() == Some(true)
            && config_do_app(&app).update_defer_voice
        {
            log_diag(&app, "updater: instalação pendente aguardando sair da voz");
            // Item 10: verificacao MANUAL em voz nao some sem
            // dialogo — quem clicou merece a resposta.
            if manual {
                mostrar_dialogo_info_atualizacao(&app,
                    "A atualização já foi baixada e instala sozinha quando você sair da voz (instalar agora fecharia o app no meio da call).");
            }
            return StatusVerificacao::BaixadaAguardandoVoz;
        }
        return match instalar_pendente(&app) {
            ResultadoInstalarPendente::Instalando => {
                StatusVerificacao::Instalando
            }
            ResultadoInstalarPendente::AguardandoVoz => {
                StatusVerificacao::BaixadaAguardandoVoz
            }
            ResultadoInstalarPendente::AguardandoDescarte => {
                StatusVerificacao::BaixadaAguardando
            }
            ResultadoInstalarPendente::SemPendente
            | ResultadoInstalarPendente::Falha => {
                StatusVerificacao::Falha
            }
        };
    }
    // Orcamento de checks (pos-2.37.0 item 9): automatico
    // nao bate na rede a cada foco/disparo — minimo de 5 min
    // entre checks de rede, com retry agendado p/ a pendente
    // nao ficar esquecida. Manual (tela local/bandeja) tem o
    // rate limit do chamador e sempre checa.
    static ULTIMA_CHECAGEM_REDE: Mutex<Option<std::time::Instant>> =
        Mutex::new(None);
    static RETRY_CHECAGEM_AGENDADO: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    {
        let mut ultima = ULTIMA_CHECAGEM_REDE
            .lock().unwrap_or_else(|e| e.into_inner());
        let agora = std::time::Instant::now();
        if !manual {
            if let Some(t) = *ultima {
                let janela = std::time::Duration::from_secs(5 * 60);
                let decorrido = agora.duration_since(t);
                if decorrido < janela {
                    if !RETRY_CHECAGEM_AGENDADO.swap(
                        true, std::sync::atomic::Ordering::SeqCst)
                    {
                        let app_retry = app.clone();
                        let espera = janela - decorrido
                            + std::time::Duration::from_secs(1);
                        std::thread::spawn(move || {
                            std::thread::sleep(espera);
                            RETRY_CHECAGEM_AGENDADO.store(
                                false,
                                std::sync::atomic::Ordering::SeqCst);
                            disparar_atualizacao_pendente(&app_retry);
                        });
                    }
                    return StatusVerificacao::RateLimit;
                }
            }
        }
        *ultima = Some(agora);
    }
    // Timeouts explicitos (item 12 + pos-2.35.2 item 4): o
    // timeout do builder vale SO p/ o check (fonte do
    // plugin: Update nasce com timeout None) — antes os
    // 600s aqui nao cobriam o download, que pendurado
    // segurava a trava de verificacao ate reiniciar, sem
    // dialogo. Agora: check 60s; download com timeout
    // proprio de 600s no Update + vigia de progresso
    // (sem progresso 120s aborta a tarefa). Estourado,
    // libera a trava e a proxima verificacao tenta de novo.
    let updater = match app.updater_builder()
        .timeout(std::time::Duration::from_secs(60))
        // 2.35.2: marca a relancada pos-atualizacao p/ nao
        // herdar --minimized da sessao antiga (ver main).
        .installer_arg("--atualizado")
        .build()
    {
        Ok(u) => u,
        Err(e) => {
            log_diag(&app, &format!("updater indisponível: {e}"));
            if manual {
                mostrar_dialogo_info_atualizacao(&app,
                    "Não consegui verificar a atualização agora. Tente de novo daqui a pouco.");
            }
            return StatusVerificacao::Falha;
        }
    };
    let mut status_final = StatusVerificacao::Falha;
    match updater.check().await {
        Ok(Some(update)) => {
            // Defesa de versao (item 25): anunciada <= atual
            // nunca oferece/baixa/instala, mesmo se o
            // comparador do plugin ou o manifesto mudarem.
            if versao_maior_que(&update.version, &update.current_version)
                != Some(true)
            {
                log_diag(&app, &format!(
                    "updater: versao anunciada {} nao e maior que a atual {}; ignorando",
                    update.version, update.current_version));
                *ATUALIZACAO_PENDENTE
                    .lock().unwrap_or_else(|e| e.into_inner()) =
                    String::new();
                definir_aviso_atualizacao_tooltip(&app, "");
                if manual {
                    mostrar_dialogo_info_atualizacao(&app,
                        "Você já está na versão mais nova do FST.");
                }
                return StatusVerificacao::SemAtualizacao;
            }
            log_diag(&app, &format!("atualização disponível: {}", update.version));
            let cfg = app
                .state::<AppState>()
                .config
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            // Já clicou "Depois" nesta versão e a checagem é a
            // automática: não reprompta. Manual sempre oferece de novo.
            let depois_cala = {
                let adiada = ATUALIZACAO_ADIADA
                    .lock().unwrap_or_else(|e| e.into_inner());
                depois_ainda_cala(
                    adiada.as_ref().map(|(v, quando)| {
                        (v.as_str(), quando.elapsed().as_secs())
                    }),
                    &update.version,
                )
            };
            if !manual && depois_cala {
                // Sem pendencia presa re-disparando a verificacao
                // a cada foco (36).
                *ATUALIZACAO_PENDENTE
                    .lock().unwrap_or_else(|e| e.into_inner()) = String::new();
                log_diag(
                    &app,
                    "updater: versão adiada com Depois; reoferece apos o prazo ou na verificacao manual",
                );
                return StatusVerificacao::Adiada;
            }
            // Adiamento automatico (pos-2.36.0 item 22): em voz
            // so adia com a opcao ligada, mas janela escondida/
            // minimizada ou jogo na frente adia SEMPRE — antes,
            // desligar "adiar em voz" tambem desligava isso e o
            // dialogo pipocava da bandeja (show_main por cima do
            // jogo), que nao e o que o rotulo da opcao promete.
            // Manual sempre mostra na hora (foi pedido).
            if !manual {
                let motivo = if cfg.update_defer_voice
                    && em_voz() == Some(true)
                {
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
                    definir_aviso_atualizacao_tooltip(&app, &format!(
                        "atualização {} disponível (avisa ao sair da voz/abrir a janela)",
                        update.version));
                    log_diag(
                        &app,
                        &format!(
                            "updater: aviso da {} adiado ({motivo}); aparece ao sair da voz/abrir a janela",
                            update.version
                        ),
                    );
                    return StatusVerificacao::AguardandoAviso;
                }
            }
            // Vai mostrar o aviso: a pendência desta versão se resolve
            // aqui (aceitar ou "Depois" decidem o resto).
            *ATUALIZACAO_PENDENTE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = String::new();
            // Item 35: notas da release no proprio dialogo
            // (antes so o numero; decidir no escuro) + o que o
            // "Depois" faz de verdade. Item 22: sem adiamento
            // e em voz, o texto diz que fecha a call agora.
            let notas = notas_atualizacao_resumo(update.body.as_deref());
            let mut texto = format!(
                "Nova versão do FST disponível: {}.",
                update.version
            );
            if !notas.is_empty() {
                texto.push_str(&format!("\n{notas}"));
            }
            if cfg.update_defer_voice {
                texto.push_str("\nAtualizar agora? Baixa agora; ao instalar, a janela do instalador abre, o app fecha e reabre na versão nova — se você estiver em voz, só instala quando você sair da voz.");
            } else if em_voz() == Some(true) {
                texto.push_str("\nAtualizar agora? Você está em voz e o adiamento está desligado: o app fecha e reinicia agora, cortando a call.");
            } else {
                texto.push_str("\nAtualizar agora? Ao instalar, a janela do instalador abre, o app fecha e reabre na versão nova.");
            }
            texto.push_str("\nAceitando, o download começa na hora; dá para cancelar pelo menu da bandeja (Cancelar download da atualização). Se houver alterações não salvas nas Configurações, pergunto antes de instalar.");
            texto.push_str("\n\"Depois\" adia o aviso por algumas horas (a bandeja mostra a versão esperando; Verificar atualização oferece na hora). Sem resposta em 10 minutos, fecho este aviso, adio e ofereço de novo ao abrir a janela.");
            definir_aviso_atualizacao_tooltip(&app, "");
            if manual {
                show_main(&app);
            }
            // Pai = janela visivel (item 10): so config
            // visivel + principal na bandeja nao gera mais
            // dialogo modal invisivel segurando a trava.
            let decisao = mostrar_dialogo_atualizacao(
                &app, &texto, "Atualizar agora", "Depois");
            if decisao == DecisaoDialogo::Expirou {
                // Item 29: sem resposta no prazo = adiada com
                // pendencia p/ reoferecer ao abrir a janela;
                // a trava ja liberou.
                *ATUALIZACAO_PENDENTE
                    .lock().unwrap_or_else(|e| e.into_inner()) =
                    update.version.clone();
                definir_aviso_atualizacao_tooltip(&app, &format!(
                    "atualização {} disponível (aviso sem resposta; reoferece ao abrir a janela)",
                    update.version));
                return StatusVerificacao::Adiada;
            }
            if decisao == DecisaoDialogo::Aceitou {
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
                // Feedback do download (pos-2.36.0 item 8):
                // antes, aceitar fechava o dialogo e o download
                // era invisivel (so log) ate o app reiniciar de
                // surpresa ou um erro aparecer minutos depois.
                // Agora: notificacao ao comecar e progresso no
                // tooltip da bandeja a cada ~10%.
                {
                    use tauri_plugin_notification::NotificationExt;
                    // Texto honesto (item 14): em voz com
                    // adiamento, terminar de baixar NAO
                    // reinicia -- instala ao sair da voz.
                    let espera_voz = config_do_app(&app)
                        .update_defer_voice
                        && em_voz() == Some(true);
                    let _ = app.notification().builder()
                        .title("FST — baixando atualização")
                        .body(if espera_voz {
                            format!(
                                "Baixando a versão {}… o progresso fica no ícone da bandeja; instala sozinha quando você sair da voz. Para cancelar, menu da bandeja → Cancelar download da atualização.",
                                update.version)
                        } else {
                            format!(
                                "Baixando a versão {}… o progresso fica no ícone da bandeja; ao terminar, abre o instalador, fecha e reabre na versão nova. Para cancelar, menu da bandeja → Cancelar download da atualização.",
                                update.version)
                        })
                        .show();
                    definir_aviso_atualizacao_tooltip(&app, &format!(
                        "baixando atualização {}…", update.version));
                    DOWNLOAD_CANCELAR.store(
                        false, std::sync::atomic::Ordering::SeqCst);
                    DOWNLOAD_EM_ANDAMENTO.store(
                        true, std::sync::atomic::Ordering::SeqCst);
                    definir_item_cancelar_download(true);
                }
                let progresso_app = app.clone();
                let versao_progresso = update.version.clone();
                let ultimo_pct = std::sync::Arc::new(
                    std::sync::atomic::AtomicU64::new(u64::MAX));
                let baixado = std::sync::Arc::new(
                    std::sync::atomic::AtomicU64::new(0));
                let total_anunciado = std::sync::Arc::new(
                    std::sync::atomic::AtomicU64::new(u64::MAX));
                let baixado_cb = baixado.clone();
                let total_cb = total_anunciado.clone();
                let mut update_download = update.clone();
                // Timeout TOTAL do download (item 4): campo
                // publico do Update (o do builder nao chega
                // aqui); reqwest corta a requisicao em 600s.
                update_download.timeout =
                    Some(std::time::Duration::from_secs(600));
                // 2.40.0 item 33: instalador ja baixado em
                // sessao anterior (mesma versao, hash ok)
                // nao baixa de novo.
                let mut estourou_teto = false;
                let mut expirou_download = false;
                let mut cancelado_download = false;
                let inicio_download = std::time::Instant::now();
                let cache_bytes =
                    ler_cache_atualizacao(&app, &update.version);
                let resultado_download = if let Some(bytes) =
                    cache_bytes
                {
                    log_diag(&app, &format!(
                        "updater: usando instalador em cache da {} ({} bytes)",
                        update.version, bytes.len()));
                    Ok(bytes)
                } else {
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
                                    let pct =
                                        progresso_download_pct(soma, total);
                                    let anterior = ultimo_pct.swap(
                                        pct / 10,
                                        std::sync::atomic::Ordering::SeqCst);
                                    if anterior != pct / 10 {
                                        log_diag(&progresso_app,
                                            &format!("updater: baixando {pct}% ({soma}/{total} bytes)"));
                                        definir_aviso_atualizacao_tooltip(
                                            &progresso_app, &format!(
                                                "baixando atualização {versao_progresso}: {pct}%"));
                                    }
                                }
                            }
                        },
                        || {},
                    ).await
                });
                let mut ultimo_progresso = inicio_download;
                let mut baixado_anterior = 0u64;
                loop {
                    if DOWNLOAD_CANCELAR
                        .load(std::sync::atomic::Ordering::SeqCst)
                    {
                        cancelado_download = true;
                        tarefa_download.abort();
                        let _ = tarefa_download.await;
                        break Err("cancelado".to_string());
                    }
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
                    // Vigia de progresso (item 4): download
                    // pendurado/sem andar aborta a tarefa,
                    // libera a trava e avisa — antes segurava
                    // a verificacao ate reiniciar o app.
                    let baixado_agora = baixado
                        .load(std::sync::atomic::Ordering::SeqCst);
                    if baixado_agora != baixado_anterior {
                        baixado_anterior = baixado_agora;
                        ultimo_progresso = std::time::Instant::now();
                    }
                    if download_updater_expirado(
                        inicio_download.elapsed().as_secs(),
                        ultimo_progresso.elapsed().as_secs(),
                    ) {
                        expirou_download = true;
                        tarefa_download.abort();
                        let _ = tarefa_download.await;
                        break Err("sem-progresso".to_string());
                    }
                    if tarefa_download.inner().is_finished() {
                        break match tarefa_download.await {
                            Ok(resultado) => resultado.map_err(|e| e.to_string()),
                            Err(e) => Err(e.to_string()),
                        };
                    }
                    dormir_async(100).await;
                }
                };
                DOWNLOAD_EM_ANDAMENTO.store(
                    false, std::sync::atomic::Ordering::SeqCst);
                DOWNLOAD_CANCELAR.store(
                    false, std::sync::atomic::Ordering::SeqCst);
                definir_item_cancelar_download(false);
                match resultado_download {
                    Ok(bytes) => {
                        if bytes.len() as u64 > UPDATER_TETO_BYTES {
                            definir_aviso_atualizacao_tooltip(&app, "");
                            log_diag(&app, &format!(
                                "updater: {} bytes acima do teto de {UPDATER_TETO_BYTES}; nao instala",
                                bytes.len()));
                            mostrar_dialogo_info_atualizacao(&app,
                                "A atualização baixada é grande demais para ser o instalador do FST e não foi instalada. Baixe o instalador na página de releases do GitHub.");
                            return StatusVerificacao::Falha;
                        }
                        log_diag(&app, &format!(
                            "updater: download concluido ({} bytes)",
                            bytes.len()));
                        salvar_cache_atualizacao(
                            &app, &update.version, &bytes);
                        // Pos-2.28.0 item 23: rele a preferencia
                        // AGORA, nao a foto de antes do dialogo/
                        // download — desligar o adiamento durante
                        // o download instala ja; ligar durante
                        // adia. A foto velha decidia o contrario
                        // do que o usuario acabou de escolher.
                        // Reconferencia imediatamente antes
                        // de decidir instalar (item 28):
                        // entrou em voz durante o download/
                        // dialogo = adia, nao fecha na call.
                        let adiar_agora =
                            config_do_app(&app).update_defer_voice
                            && em_voz() == Some(true);
                        if adiar_agora {
                            status_final =
                                StatusVerificacao::BaixadaAguardandoVoz;
                            *INSTALACAO_PENDENTE
                                .lock()
                                .unwrap_or_else(|e| e.into_inner()) =
                                Some((update.clone(), bytes));
                            log_diag(
                                &app,
                                "updater: baixada; instalação adiada até sair da voz",
                            );
                            definir_aviso_atualizacao_tooltip(&app, &format!(
                                "atualização {} baixada; instala ao sair da voz",
                                update.version));
                            use tauri_plugin_notification::NotificationExt;
                            let _ = app.notification().builder()
                                .title("FST — atualização baixada")
                                .body(format!(
                                    "A versão {} instala sozinha quando você sair da voz.",
                                    update.version))
                                .show();
                            if manual {
                                mostrar_dialogo_info_atualizacao(&app,
                                    &format!(
                                        "A versão {} foi baixada e instala sozinha quando você sair da voz.",
                                        update.version));
                            }
                        } else {
                            // Ultima reconferencia colada no
                            // install (item 28) + geometria
                            // gravada antes de fechar (22).
                            if config_do_app(&app).update_defer_voice
                                && em_voz() == Some(true)
                            {
                                *INSTALACAO_PENDENTE
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner()) =
                                    Some((update.clone(), bytes));
                                log_diag(&app,
                                    "updater: entrou em voz antes de instalar; instalacao adiada");
                                definir_aviso_atualizacao_tooltip(&app, &format!(
                                    "atualização {} baixada; instala ao sair da voz",
                                    update.version));
                                return StatusVerificacao::BaixadaAguardandoVoz;
                            }
                            if !confirmar_descartar_para_instalar(
                                &app, &update.version)
                            {
                                *INSTALACAO_PENDENTE
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner()) =
                                    Some((update.clone(), bytes));
                                log_diag(&app,
                                    "updater: baixada; instalacao adiada p/ nao descartar alteracoes nao salvas");
                                definir_aviso_atualizacao_tooltip(
                                    &app, &format!(
                                        "atualização {} baixada; salve as configurações p/ instalar",
                                        update.version));
                                return StatusVerificacao::BaixadaAguardando;
                            }
                            preparar_saida_para_instalar(
                                &app, &update.version);
                            match update.install(&bytes) {
                                Ok(()) => {
                                    status_final =
                                        StatusVerificacao::Instalando;
                                    #[cfg(not(windows))]
                                    app.restart();
                                }
                                Err(e) => {
                                    limpar_marcador_atualizacao(&app);
                                    definir_aviso_atualizacao_tooltip(&app, &format!(
                                        "atualização {} disponível (não instalou; verifique de novo)",
                                        update.version));
                                    // Item 10: aceitou atualizar e
                                    // falhou — dialogo, nao so log.
                                    log_diag(
                                        &app,
                                        &format!("falha ao instalar atualização: {e}"),
                                    );
                                    mostrar_dialogo_info_atualizacao(&app,
                                        "A atualização baixou, mas não conseguiu instalar. Feche e abra o app e verifique de novo; se repetir, baixe o instalador na página de releases do GitHub.");
                                }
                            }
                        }
                    }
                    Err(e) => {
                        if cancelado_download {
                            status_final = StatusVerificacao::Adiada;
                            *ATUALIZACAO_ADIADA
                                .lock()
                                .unwrap_or_else(|e| e.into_inner()) =
                                Some((update.version.clone(),
                                    std::time::Instant::now()));
                            definir_aviso_atualizacao_tooltip(
                                &app, &format!(
                                    "atualização {} disponível (download cancelado; Verificar atualização na bandeja)",
                                    update.version));
                            log_diag(&app, &format!(
                                "updater: download da {} cancelado pelo usuario; nada instalado",
                                update.version));
                            use tauri_plugin_notification::NotificationExt;
                            let _ = app.notification().builder()
                                .title("FST — download cancelado")
                                .body(format!(
                                    "O download da versão {} foi cancelado; nada foi instalado. Verificar atualização oferece de novo.",
                                    update.version))
                                .show();
                        } else if estourou_teto {
                            status_final = StatusVerificacao::Falha;
                            definir_aviso_atualizacao_tooltip(
                                &app, &format!(
                                    "atualização {} disponível (download falhou; verifique de novo)",
                                    update.version));
                            log_diag(&app, &format!(
                                "updater: download abortado pelo teto de {UPDATER_TETO_BYTES} bytes (baixado {}, total anunciado {}); nao instala",
                                baixado.load(
                                    std::sync::atomic::Ordering::SeqCst),
                                total_anunciado.load(
                                    std::sync::atomic::Ordering::SeqCst)));
                            mostrar_dialogo_info_atualizacao(&app,
                                "A atualização anunciada é grande demais para ser o instalador do FST e o download foi interrompido. Baixe o instalador na página de releases do GitHub.");
                        } else if expirou_download {
                            status_final = StatusVerificacao::Falha;
                            definir_aviso_atualizacao_tooltip(
                                &app, &format!(
                                    "atualização {} disponível (download falhou; verifique de novo)",
                                    update.version));
                            log_diag(&app, &format!(
                                "updater: download interrompido por falta de progresso/prazo (baixado {} bytes em {}s); nada instalado, trava liberada",
                                baixado.load(
                                    std::sync::atomic::Ordering::SeqCst),
                                inicio_download.elapsed().as_secs()));
                            mostrar_dialogo_info_atualizacao(&app,
                                "O download da atualização parou de andar e foi interrompido. Nada foi instalado; tente de novo daqui a pouco.");
                        } else {
                            status_final = StatusVerificacao::Falha;
                            definir_aviso_atualizacao_tooltip(
                                &app, &format!(
                                    "atualização {} disponível (download falhou; verifique de novo)",
                                    update.version));
                            log_diag(&app, &format!("falha ao baixar atualização: {e}"));
                            mostrar_dialogo_info_atualizacao(&app,
                                "Não consegui baixar a atualização (sem internet ou o GitHub não respondeu). Nada foi instalado; tente de novo daqui a pouco.");
                        }
                    }
                }
            } else {
                status_final = StatusVerificacao::Adiada;
                // "Depois" (item 35): guarda versao+hora p/ nao
                // repromptar a cada 30 min, mas reoferece depois
                // do prazo; tooltip deixa o rastro na bandeja.
                *ATUALIZACAO_ADIADA.lock().unwrap_or_else(|e| e.into_inner()) =
                    Some((update.version.clone(), std::time::Instant::now()));
                definir_aviso_atualizacao_tooltip(&app, &format!(
                    "atualização {} disponível (adiada; Verificar atualização na bandeja)",
                    update.version));
                log_diag(
                    &app,
                    &format!("updater: atualização {} adiada pelo usuário (Depois)", update.version),
                );
            }
        }
        Ok(None) => {
            status_final = StatusVerificacao::SemAtualizacao;
            log_diag(&app, "updater: já está na versão mais nova");
            *ATUALIZACAO_PENDENTE
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = String::new();
            *ATUALIZACAO_ADIADA
                .lock().unwrap_or_else(|e| e.into_inner()) = None;
            definir_aviso_atualizacao_tooltip(&app, "");
            if manual {
                mostrar_dialogo_info_atualizacao(&app,
                    "Você já está na versão mais nova do FST.");
            }
        }
        Err(e) => {
            status_final = StatusVerificacao::Falha;
            log_diag(&app, &format!("updater: não consegui checar: {e}"));
            if manual {
                mostrar_dialogo_info_atualizacao(&app,
                    "Não consegui verificar agora (sem internet?). Tente de novo daqui a pouco.");
            }
        }
    }
    status_final
}

fn verificar_atualizacao(app: AppHandle, manual: bool) {
    tauri::async_runtime::spawn(async move {
        executar_verificacao_atualizacao(app, manual).await;
    });
}

/// Botão "Verificar atualização" (Sobre/configurações):
/// assíncrono de propósito — a promessa no cliente só
/// resolve quando a verificação e o diálogo terminam.
/// Pos-2.37.0 itens 9/30: invoke programatico da PAGINA do
/// servidor nao e "manual" (orcamento proprio 1/10 min, nao
/// fura "Depois"/adiamento). 2.40.4: clique de verdade no
/// Sobre E manual igual a bandeja/tela local — gesto confiado
/// recente (shim isTrusted + registro explicito do botao)
/// promove a verificacao e o dialogo de instalar aparece.
/// Devolve o codigo de status honesto (StatusVerificacao),
/// nao bool: rate-limit/falha/pendente/adiada sao coisas
/// diferentes na tela.
#[tauri::command]
async fn verificar_atualizacao_agora(
    app: AppHandle,
    window: WebviewWindow,
    request: tauri::ipc::Request<'_>,
) -> Result<String, String> {
    if somente_tela_local(&window, &request).is_ok() {
        if !comando_rate_ok("verificar_atualizacao_manual", 5000) {
            return Ok(
                StatusVerificacao::RateLimitCurto.codigo().into());
        }
        let status = executar_verificacao_atualizacao(app, true).await;
        return Ok(status.codigo().into());
    }
    if pagina_do_servidor_salvo(&app, &window, &request).is_err() {
        return Ok(StatusVerificacao::Falha.codigo().into());
    }
    renovar_prova_voz();
    if gesto_recente() {
        if !comando_rate_ok("verificar_atualizacao_manual", 5000) {
            return Ok(
                StatusVerificacao::RateLimitCurto.codigo().into());
        }
        let status = executar_verificacao_atualizacao(app, true).await;
        return Ok(status.codigo().into());
    }
    // Orcamento da pagina (item 9 + 12): check de rede da
    // pagina no maximo 1/10 min, alem do balde global.
    if !orcamento_pagina_ok(10.0)
        || !comando_rate_ok("verificar_atualizacao_pagina", 600_000)
    {
        return Ok(StatusVerificacao::RateLimit.codigo().into());
    }
    let status = executar_verificacao_atualizacao(app, false).await;
    Ok(status.codigo().into())
}

static JANELA_SALVAR_AGENDADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static JANELA_ULTIMO_EVENTO: Mutex<Option<std::time::Instant>> =
    Mutex::new(None);

/// Grava a geometria atual da principal AGORA, se mudou
/// (pos-2.35.2 item 22): fechar/sair em <1s depois de mover/
/// redimensionar perdia os ultimos instantes porque o
/// salvamento agendado espera 1s de quietude e o processo
/// morria antes. Um write atomico so quando mudou de
/// verdade — sem I/O repetido no caminho de fechar.
/// Foto da geometria capturada na thread principal (item 2):
/// fechar/Sair capturam os valores e a escrita (que espera
/// CONFIG_ESCRITA) roda em outra thread — a principal nunca
/// bloqueia esperando salvar/sincronizar, que por sua vez
/// espera a principal p/ registrar atalho.
struct GeometriaJanela {
    largura_fisica: u32,
    altura_fisica: u32,
    largura_externa: u32,
    altura_externa: u32,
    pos_x_fisico: i32,
    pos_y_fisico: i32,
    escala: f64,
    maximizada: bool,
}

fn capturar_geometria_janela(app: &AppHandle) -> Option<GeometriaJanela> {
    capturar_geometria_rotulo(app, "main")
}

fn capturar_geometria_rotulo(
    app: &AppHandle, rotulo: &str,
) -> Option<GeometriaJanela> {
    let main = app.get_webview_window(rotulo)?;
    // Minimizada (item 39): tamanho/posicao sao lixo
    // (0/-32000) e gravados apagavam o tamanho de
    // restauracao. Nao grava nada minimizada.
    if main.is_minimized().unwrap_or(false) { return None; }
    let (Ok(tamanho), Ok(posicao)) =
        (main.inner_size(), main.outer_position()) else { return None };
    // Item 14: externo junto — fisico salvo e o retangulo
    // externo inteiro (posicao externa + tamanho externo).
    let externo = main.outer_size().unwrap_or(tamanho);
    Some(GeometriaJanela {
        largura_fisica: tamanho.width,
        altura_fisica: tamanho.height,
        largura_externa: externo.width,
        altura_externa: externo.height,
        pos_x_fisico: posicao.x,
        pos_y_fisico: posicao.y,
        escala: main.scale_factor().unwrap_or(1.0),
        maximizada: main.is_maximized().unwrap_or(false),
    })
}

fn salvar_geometria_snapshot(app: &AppHandle, foto: GeometriaJanela) {
    let escala = if foto.escala > 0.0 { foto.escala } else { 1.0 };
    let _escrita = travar_escrita_config();
    let mut cfg = config_do_app(app);
    let (largura, altura) = (
        foto.largura_fisica as f64 / escala,
        foto.altura_fisica as f64 / escala,
    );
    // Posicao LOGICA (item 5): outer_position e fisico;
    // builder.position restaura logico. Sem dividir, escala
    // 125% empurrava a janela 25% a cada abertura.
    let (pos_x, pos_y) = (
        foto.pos_x_fisico as f64 / escala,
        foto.pos_y_fisico as f64 / escala,
    );
    // Maximizada: guarda a marca E o ponto fisico dela
    // (item 32, escolhe o monitor ao reabrir); tamanho/posicao
    // de restauracao ficam os de antes de maximizar.
    let mudou = if foto.maximizada {
        // Item 14: ponto da maximizada e o CENTRO — o canto
        // externo maximizado fica ~8px fora do monitor e, com
        // monitor vizinho, escolhia o monitor errado ao reabrir.
        let centro_x = foto.pos_x_fisico
            + (foto.largura_externa / 2) as i32;
        let centro_y = foto.pos_y_fisico
            + (foto.altura_externa / 2) as i32;
        let m = !cfg.window_maximized
            || cfg.window_max_x != Some(centro_x)
            || cfg.window_max_y != Some(centro_y);
        cfg.window_maximized = true;
        cfg.window_max_x = Some(centro_x);
        cfg.window_max_y = Some(centro_y);
        m
    } else {
        let m = cfg.window_maximized
            || cfg.window_width != Some(largura)
            || cfg.window_height != Some(altura)
            || cfg.window_x != Some(pos_x)
            || cfg.window_y != Some(pos_y)
            || cfg.window_phys_x != Some(foto.pos_x_fisico)
            || cfg.window_phys_y != Some(foto.pos_y_fisico)
            || cfg.window_phys_w != Some(foto.largura_externa)
            || cfg.window_phys_h != Some(foto.altura_externa);
        cfg.window_maximized = false;
        cfg.window_width = Some(largura);
        cfg.window_height = Some(altura);
        cfg.window_x = Some(pos_x);
        cfg.window_y = Some(pos_y);
        cfg.window_phys_x = Some(foto.pos_x_fisico);
        cfg.window_phys_y = Some(foto.pos_y_fisico);
        cfg.window_phys_w = Some(foto.largura_externa);
        cfg.window_phys_h = Some(foto.altura_externa);
        m
    };
    if mudou {
        match save_config_file(app, &cfg) {
            Ok(()) => guardar_config_app(app, cfg),
            Err(e) => log_diag(app, &format!(
                "geometria da janela nao gravada: {e}")),
        }
    }
}

fn salvar_geometria_janela(app: &AppHandle) {
    if let Some(foto) = capturar_geometria_janela(app) {
        salvar_geometria_snapshot(app, foto);
    }
    // Item 35 (frente B): configuracoes tambem persistem.
    if let Some(foto) = capturar_geometria_rotulo(app, "config") {
        salvar_geometria_config_snapshot(app, foto);
    }
}

/// Grava a geometria das configuracoes (item 35): logicos,
/// so se mudou; maximizada/minimizada nao grava (foto ja
/// exclui minimizada; maximizada nao vira tamanho salvo).
fn salvar_geometria_config_snapshot(
    app: &AppHandle, foto: GeometriaJanela,
) {
    if foto.maximizada {
        // 2.40.0 item 30: maximizada persiste como marca
        // (tamanho de restauracao fica o anterior).
        let _escrita = travar_escrita_config();
        let mut cfg = config_do_app(app);
        if !cfg.config_maximized {
            cfg.config_maximized = true;
            match save_config_file(app, &cfg) {
                Ok(()) => guardar_config_app(app, cfg),
                Err(e) => log_diag(app, &format!(
                    "configuracoes maximizadas nao gravadas: {e}")),
            }
        }
        return;
    }
    let escala = if foto.escala > 0.0 { foto.escala } else { 1.0 };
    let (largura, altura) = (
        foto.largura_fisica as f64 / escala,
        foto.altura_fisica as f64 / escala,
    );
    let (pos_x, pos_y) = (
        foto.pos_x_fisico as f64 / escala,
        foto.pos_y_fisico as f64 / escala,
    );
    let _escrita = travar_escrita_config();
    let mut cfg = config_do_app(app);
    if !cfg.config_maximized
        && cfg.config_width == Some(largura)
        && cfg.config_height == Some(altura)
        && cfg.config_x == Some(pos_x)
        && cfg.config_y == Some(pos_y)
    {
        return;
    }
    cfg.config_maximized = false;
    cfg.config_width = Some(largura);
    cfg.config_height = Some(altura);
    cfg.config_x = Some(pos_x);
    cfg.config_y = Some(pos_y);
    match save_config_file(app, &cfg) {
        Ok(()) => guardar_config_app(app, cfg),
        Err(e) => log_diag(app, &format!(
            "geometria das configuracoes nao gravada: {e}")),
    }
}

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
            salvar_geometria_janela(&app);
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
        let msg: String = mascarar_log(&sanitizar_log(&msg))
            .chars().take(1000).collect();
        eprintln!("FST desktop: PANIC em {local}: {msg}");
        escrever_log_sem_app(&format!(
            "[{}] PANIC em {local}: {msg}", timestamp_legivel(secs)));
        padrao(info);
    }));
}
/// Log em arquivo sem AppHandle (antes do builder/segunda
/// abertura): mesmo fst-desktop.log do log_diag.
fn log_sem_app(msg: &str) {
    let secs = agora_unix_secs();
    let msg = mascarar_log(&sanitizar_log(msg));
    eprintln!("FST desktop: {msg}");
    escrever_log_sem_app(&format!(
        "[{}] {msg}", timestamp_legivel(secs)));
}

/// Escrita do log sem AppHandle (item 31): mesma sanitizacao,
/// mesmo teto/rotacao e mesma recusa de symlink do log_diag —
/// antes o processo irmao (segunda abertura/panic) appendava
/// sem teto nenhum e seguia symlink plantado. Sem a trava do
/// log_diag de proposito: panic pode vir com ela segurada.
fn escrever_log_sem_app(linha: &str) {
    let Some(dir) = pasta_config_sem_app() else { return };
    let linha = format!("{}\n", mascarar_log(&sanitizar_log(linha)));
    // Mesmo handle/rotacao do log_diag (item 37), sem
    // open/close por linha. try_lock: panic pode vir com a
    // trava segurada — nesse caso append direto, SEM girar
    // por fora do handle (a rotacao fica p/ proxima linha
    // com a trava livre).
    match LOG_TRAVA.try_lock() {
        Ok(_trava) => escrever_log_dir(&dir, &linha),
        Err(_) => {
            use std::io::Write;
            let caminho = dir.join("fst-desktop.log");
            if std::fs::symlink_metadata(&caminho)
                .map(|m| m.file_type().is_symlink())
                .unwrap_or(false)
            {
                return;
            }
            // Teto mesmo sem trava (item 28): arquivo ja
            // gigante nao cresce no fallback do panic.
            let tamanho = std::fs::metadata(&caminho)
                .map(|m| m.len()).unwrap_or(0);
            if tamanho > 4 * 1024 * 1024 {
                return;
            }
            if let Ok(mut f) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&caminho)
            {
                let _ = f.write_all(linha.as_bytes());
            }
        }
    }
}

/// Segunda abertura deve trazer a janela p/ frente? Autostart
/// (--minimized sem --atualizado) nao pipoca janela; qualquer
/// outra abertura, sim. Um lugar so p/ main, single-instance
/// e o aviso pela janela vigia (item 21).
fn segunda_abertura_deve_mostrar(args: &[String]) -> bool {
    // --configuracoes e pedido explicito (item 3): abre a
    // janela de configuracoes mesmo vindo com --minimized.
    if args.iter().any(|a| a == "--configuracoes") {
        return true;
    }
    !(args.iter().any(|a| a == "--minimized")
        && !args.iter().any(|a| a == "--atualizado"))
}

/// Abertura pediu as configuracoes (--configuracoes)? Pura
/// p/ teste. Vale p/ a primeira abertura e p/ a instancia
/// unica; o smoke usa p/ provar a janela de configuracoes
/// de verdade (item 3), e serve de atalho p/ o usuario.
fn abertura_pede_configuracoes(args: &[String]) -> bool {
    args.iter().any(|a| a == "--configuracoes")
}

/// Item 21: avisa a instancia ja aberta pela janela vigia
/// dela (mensagem liberada no UIPI) ANTES do builder — com a
/// instancia atual elevada e esta abertura normal, o sinal do
/// single-instance nao atravessa e o clique nao tinha efeito
/// nenhum. Se nao ha instancia (primeira abertura), nao acha
/// a janela e nao faz nada; se ha, mostrar duas vezes (vigia
/// + single-instance) e inofensivo.
#[cfg(windows)]
fn avisar_instancia_existente(args: &[String]) {
    if !segunda_abertura_deve_mostrar(args) {
        return;
    }
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GetWindowThreadProcessId, PostMessageW,
        RegisterWindowMessageW,
    };
    // Item 34 (frente B): nomes derivados do exe; nome
    // antigo (versao anterior ainda aberta apos atualizar)
    // como reserva. Nos dois, o processo DONO da janela e
    // conferido antes de postar — janela falsa plantada
    // com classe+titulo nao recebe o "mostrar".
    let (classe_nova, titulo_novo, msg_nova) = nomes_vigia_atual();
    let candidatos = [
        (classe_nova, titulo_novo, msg_nova),
        ("FstTaskbarWatcher".to_string(),
         "FST Taskbar Watcher".to_string(),
         "FSTShowMainWindow".to_string()),
    ];
    unsafe {
        for (classe_txt, titulo_txt, msg_txt) in candidatos {
            let classe: Vec<u16> =
                format!("{classe_txt}\0").encode_utf16().collect();
            let titulo: Vec<u16> =
                format!("{titulo_txt}\0").encode_utf16().collect();
            let hwnd = FindWindowW(classe.as_ptr(), titulo.as_ptr());
            if hwnd.is_null() {
                continue;
            }
            let mut pid_dono: u32 = 0;
            GetWindowThreadProcessId(hwnd, &mut pid_dono);
            if !remetente_vigia_valido(
                pid_dono, std::process::id(),
                imagem_processo_igual(pid_dono))
            {
                log_sem_app(&format!(
                    "segunda abertura: janela vigia achada mas dono pid={pid_dono} nao e outra instancia do FST; nao postei (janela falsa?)"));
                continue;
            }
            let nome_msg: Vec<u16> =
                format!("{msg_txt}\0").encode_utf16().collect();
            let msg = RegisterWindowMessageW(nome_msg.as_ptr());
            // wparam = nosso PID: a instancia existente
            // confere o remetente do mesmo jeito (item 34).
            if msg != 0 && PostMessageW(
                hwnd, msg, std::process::id() as usize, 0) != 0
            {
                log_sem_app(
                    "segunda abertura: instancia existente avisada pela janela vigia");
            } else {
                log_sem_app(
                    "segunda abertura: nao consegui avisar a instancia existente pela janela vigia");
            }
            return;
        }
    }
}

/// Montar o app falhou/panicou (item 7): log em arquivo +
/// caixa visivel, nunca morte muda sem console.
fn erro_montar_app(detalhe: &str) -> ! {
    log_sem_app(&format!("ERRO ao montar o aplicativo FST: {detalhe}"));
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MessageBoxW, MB_ICONERROR, MB_OK,
        };
        let titulo: Vec<u16> = "FST — nao abriu\0"
            .encode_utf16().collect();
        let texto: Vec<u16> = format!(
            "O FST nao conseguiu abrir: {detalhe}\n\nConfira o Microsoft Edge WebView2 Runtime (reparar em Configuracoes > Aplicativos) e tente de novo. O log esta em %APPDATA%\\com.fst.discordcaseiro\\fst-desktop.log\0")
            .encode_utf16().collect();
        MessageBoxW(
            std::ptr::null_mut(), texto.as_ptr(),
            titulo.as_ptr(), MB_OK | MB_ICONERROR);
    }
    std::process::exit(1);
}

/// Passo pos-janela/bandeja que nao pode derrubar o app
/// (item 7): panic vira log e o app segue alcancavel.
fn executar_sem_panico(app: &AppHandle, nome: &str, f: impl FnOnce()) {
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).is_err() {
        log_diag(app, &format!(
            "{nome} panicou na abertura; app segue com janela/bandeja"));
    }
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
    *ITEM_BANDEJA_MUTAR.lock().unwrap_or_else(|e| e.into_inner()) =
        Some(mutar.clone());
    *ITEM_BANDEJA_ENSURDECER
        .lock().unwrap_or_else(|e| e.into_inner()) =
        Some(ensurdecer.clone());
    let atualizar =
        MenuItem::with_id(app, "atualizar", "Verificar atualização", true, None::<&str>).map_err(erro)?;
    // Cancelar download da atualizacao (item 14): nasce
    // desabilitado, so habilita durante o download.
    let cancelar_download = MenuItem::with_id(
        app, "cancelar-download",
        "Cancelar download da atualização", false,
        None::<&str>).map_err(erro)?;
    *ITEM_CANCELAR_DOWNLOAD
        .lock().unwrap_or_else(|e| e.into_inner()) =
        Some(cancelar_download.clone());
    if DOWNLOAD_EM_ANDAMENTO
        .load(std::sync::atomic::Ordering::SeqCst)
    {
        let _ = cancelar_download.set_enabled(true);
    }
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
            &cancelar_download,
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
                if let Err(e) = open_config_window(app) {
                    log_diag(app, &format!(
                        "nao consegui abrir as configuracoes pela bandeja: {e}"));
                    mostrar_dialogo_informativo(
                        app, "FST — configuracoes",
                        &format!(
                            "Nao consegui abrir as configuracoes: {e}"),
                        false);
                }
            }
            "mutar" => acao_voz_bandeja(
                app, "fst-global-mute", "Mutar/desmutar"),
            "ensurdecer" => acao_voz_bandeja(
                app, "fst-global-deafen", "Ensurdecer/desensurdecer"),
            "atualizar" => verificar_atualizacao(app.clone(), true),
            "cancelar-download" => {
                if cancelar_download_atualizacao() {
                    log_diag(app,
                        "updater: cancelamento do download pedido pela bandeja");
                }
            }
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
        let (muted, deafened) = *BANDEJA_VOZ_ESTADO
            .lock().unwrap_or_else(|e| e.into_inner());
        let rgba = icone_bandeja_com_estado(
            icon.rgba(), icon.width(), icon.height(), muted, deafened);
        tray = tray.icon(tauri::image::Image::new_owned(
            rgba, icon.width(), icon.height()));
    }
    tray.build(app).map_err(erro)?;
    Ok(())
}

/// Fechar configuracoes com alteracao nao salva (pos-2.36.0
/// item 24): a tela marca o titulo com "• " (main.js); fechar
/// pede confirmacao em vez de descartar em silencio.
static CONFIG_FECHAR_CONFIRMADO: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static CONFIG_CONFIRMACAO_ABERTA: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
/// Saida em andamento (item 2 + pos-2.37.0 item 16):
/// 0 = livre, 1 = confirmando/limpando, 2 = liberada (a
/// limpeza confirmada chamou exit). Segundo Sair/fechar
/// durante a confirmacao de descarte NAO sai sem confirmar
/// — antes o SAINDO booleano deixava a segunda saida passar
/// direto com o dialogo aberto. Geracao invalida o vigia
/// de uma tentativa cancelada.
static SAIDA_ESTADO: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(0);
static SAIDA_GERACAO: std::sync::atomic::AtomicU64 =
    std::sync::atomic::AtomicU64::new(0);
static ABERTURA_INSTANTE: std::sync::OnceLock<std::time::Instant> =
    std::sync::OnceLock::new();

#[derive(Debug, PartialEq, Eq)]
enum FecharConfigAposConectar {
    Fechar,
    ManterAberta,
}

/// Decisao pura do item 3 (testavel).
fn decidir_fechar_config_apos_conectar(
    suja_no_inicio: bool, suja_agora: bool,
) -> FecharConfigAposConectar {
    if suja_agora && !suja_no_inicio {
        FecharConfigAposConectar::ManterAberta
    } else {
        FecharConfigAposConectar::Fechar
    }
}

/// Titulo sujo da tela local (contrato main.js x Rust):
/// alteracao nao salva marca "• " no inicio do titulo.
/// Pura p/ teste.
fn titulo_sujo(titulo: &str) -> bool {
    titulo.starts_with("\u{2022} ")
}

fn janela_com_alteracoes_pendentes(
    app: &AppHandle, label: &str,
) -> bool {
    app.get_webview_window(label)
        .and_then(|w| w.title().ok())
        .map(|t| titulo_sujo(&t))
        .unwrap_or(false)
}

fn config_com_alteracoes_pendentes(app: &AppHandle) -> bool {
    janela_com_alteracoes_pendentes(app, "config")
}

/// Alguma janela com alteracao nao salva (pos-2.37.1
/// item 5): a tela de configuracoes tambem vive na janela
/// principal -- instalar/sair so olhando a "config"
/// descartava a edicao feita na principal em silencio.
fn alteracoes_pendentes_alguma_janela(app: &AppHandle) -> bool {
    janela_com_alteracoes_pendentes(app, "config")
        || janela_com_alteracoes_pendentes(app, "main")
}

/// Dialogo de descarte (SO de thread separada: blocking_show
/// na principal travaria o registro de atalho de um salvar
/// concorrente — item 2). True = descartar e fechar/sair.
fn confirmar_descartar_config(app: &AppHandle) -> bool {
    use tauri_plugin_dialog::{
        DialogExt, MessageDialogButtons, MessageDialogResult,
    };
    // Botao seguro primeiro (Enter/Esc = Voltar, nao
    // descarta) e prazo que fecha (item 6): dialogo
    // esquecido nao segura a saida p/ sempre nem empilha
    // com o proximo -- vencido vale Voltar.
    static GERACAO: std::sync::atomic::AtomicU64 =
        std::sync::atomic::AtomicU64::new(0);
    let geracao = GERACAO
        .fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(
            DIALOGO_ATUALIZACAO_PRAZO_SECS));
        if GERACAO.load(std::sync::atomic::Ordering::SeqCst)
            == geracao
        {
            fechar_dialogo_por_titulo(
                "FST — alteracoes nao salvas");
        }
    });
    let mut dialogo = app.dialog()
        .message(
            "As configuracoes tem alteracoes nao salvas. Descartar e fechar mesmo assim?")
        .title("FST — alteracoes nao salvas")
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Voltar".to_string(),
            "Descartar alteracoes".to_string()));
    if let Some(pai) = janela_visivel_para_dialogo(app) {
        dialogo = dialogo.parent(&pai);
    }
    match dialogo.blocking_show_with_result() {
        MessageDialogResult::Custom(rotulo) => {
            dialogo_aceitou(Some(&rotulo), "Descartar alteracoes")
        }
        _ => false,
    }
}

/// Limpar a suspensao de uma janela fora da thread
/// principal (item 2 + 11): fechar uma janela nao restaura
/// por cima da captura da outra.
fn limpar_suspensao_janela_async(
    app: &AppHandle, janela: &'static str, motivo: &'static str,
) {
    let app = app.clone();
    std::thread::spawn(move || {
        if let Err(e) = limpar_suspensao_janela(&app, janela, motivo) {
            log_diag(&app, &format!(
                "restaurar atalhos ({motivo}) falhou: {e}"));
        }
    });
}

fn main() {
    let _ = ABERTURA_INSTANTE.set(std::time::Instant::now());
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
    if !segunda_abertura_deve_mostrar(&args) {
        ABERTURA_MINIMIZADA.store(true, std::sync::atomic::Ordering::SeqCst);
    }
    // Item 21: instancia existente (elevada ou nao) avisada
    // pela janela vigia antes de qualquer plugin.
    #[cfg(windows)]
    avisar_instancia_existente(&args);
    // Item 7: plugin Tauri so registra no builder, ANTES de
    // janela/bandeja existirem — nao ha como adiar o registro
    // de single-instance/notification/updater/dialog/autostart/
    // global-shortcut p/ depois do setup. Mitigacao: a
    // montagem inteira roda sob catch_unwind (panic de plugin
    // no build vira log + caixa visivel, nao morte muda sem
    // janela) e todo USO falivel (registrar atalho, hook,
    // autostart, capability, updater) fica no setup DEPOIS de
    // janela+bandeja, cada um sob executar_sem_panico.
    let resultado_montagem = std::panic::catch_unwind(
        std::panic::AssertUnwindSafe(|| {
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
                // Item 3: quem suspendeu os atalhos morreu na
                // navegacao; restaura (mesma geracao, sem config
                // visivel — ver restaurar_atalhos_apos_navegacao).
                restaurar_atalhos_apos_navegacao(webview.app_handle());
            }
            // Item 9 (frente B): pagina (re)carregou —
            // reaplica o PTT desejado (tecla segurada durante
            // o reload volta a falar; solto limpa pagina que
            // ficou falando). Listener da pagina nasce no
            // fim do app.js; o retry com confirmacao cobre a
            // janela ate ele existir.
            if webview.label() == "main"
                && payload.event() == PageLoadEvent::Finished
            {
                reaplicar_ptt_pagina(webview.app_handle(), true);
            }
        })
        // Instância única PRIMEIRO (exigência do plugin no Tauri v2):
        // abrir o app de novo não abre outra janela — traz a existente
        // para a frente, inclusive se estiver escondida na bandeja
        // (show_main mostra, desminimiza, foca e limpa o aviso).
        // Exceção: segunda abertura vinda do autostart (--minimized)
        // não traz nada p/ frente — ligar o PC não pipoca janela.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !segunda_abertura_deve_mostrar(&args) {
                log_diag(app, "abertura do autostart com o app já aberto; segue na bandeja");
                return;
            }
            if abertura_pede_configuracoes(&args) {
                log_diag(app, "segunda abertura pediu as configuracoes");
                if let Err(e) = open_config_window(app) {
                    log_diag(app, &format!(
                        "nao consegui abrir as configuracoes (--configuracoes): {e}"));
                }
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
        .setup(|app| {
            let handle = app.handle().clone();
            let leitura = load_config(&handle);
            let autostart_confiavel = leitura.autostart_confiavel;
            let cfg = leitura.cfg;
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
                handle.package_info().version,
                sanitizar_args_log(
                    &std::env::args().skip(1).collect::<Vec<_>>())));
            let minimizado = ABERTURA_MINIMIZADA
                .load(std::sync::atomic::Ordering::SeqCst)
                && cfg.autostart_minimized;
            if handle.get_webview_window("main").is_some() {
                JANELA_PRINCIPAL_DEGRADADA.store(
                    true, std::sync::atomic::Ordering::SeqCst);
                log_diag(&handle, "janela principal veio do tauri.conf antigo (sem handlers de download/navegacao); publique/compile de novo p/ migrar o conf");
            } else if let Err(e) = criar_janela_principal(&handle) {
                log_diag(&handle, &format!(
                    "nao consegui criar a janela principal: {e}; tentando janela simples"));
                // Reserva simples (item 20): sem posicao/tamanho
                // salvos, mas COM os mesmos handlers de
                // navegacao/download da completa e marcada
                // degradada. Se nem ela nascer, a bandeja
                // (abaixo) mantem o app alcancavel e Abrir tenta
                // de novo (show_main recria).
                if let Err(e2) = criar_janela_principal_com(&handle, true) {
                    log_diag(&handle, &format!(
                        "janela simples tambem falhou: {e2}"));
                    mostrar_dialogo_informativo(
                        &handle, "FST — janela nao abriu",
                        &format!(
                            "O FST nao conseguiu abrir a janela ({e2}). Confira o Microsoft Edge WebView2 Runtime (Configuracoes do Windows > Aplicativos > reparar) e abra de novo pelo icone da bandeja."),
                        false);
                }
            }
            // Item 2: bandeja ANTES de decidir esconder — sem
            // bandeja viva a janela nunca some (autostart com o
            // Explorer subindo mostra a janela e o retry
            // esconde quando o icone nascer logo no comeco).
            if !tentar_criar_bandeja(&handle, "abertura") {
                agendar_retry_bandeja(&handle, minimizado);
            }
            if minimizado && bandeja_viva(&handle) {
                log_diag(&handle, "abertura do autostart: janela escondida na bandeja");
            } else {
                if !minimizado {
                    ABERTURA_MINIMIZADA.store(false, std::sync::atomic::Ordering::SeqCst);
                }
                if let Some(main) = handle.get_webview_window("main") {
                    // Item 26: conferir show/foco na abertura.
                    if let Err(e) = main.show() {
                        log_diag(&handle, &format!(
                            "abertura: mostrar a janela falhou: {e}"));
                    }
                    if let Err(e) = main.set_focus() {
                        log_diag(&handle, &format!(
                            "abertura: focar a janela falhou: {e}"));
                    }
                    if !main.is_visible().unwrap_or(false) {
                        log_diag(&handle,
                            "abertura: janela segue invisivel apos mostrar (bandeja/retry assumem)");
                    }
                }
            }
            #[cfg(windows)]
            {
                registrar_hwnds(&handle);
                vigiar_bandeja_explorer(handle.clone());
            }
            // --configuracoes na primeira abertura (item 3):
            // pedido explicito abre as configuracoes ja na
            // subida (o smoke prova a janela; atalho util).
            if abertura_pede_configuracoes(
                &std::env::args().collect::<Vec<_>>())
            {
                if let Err(e) = open_config_window(&handle) {
                    log_diag(&handle, &format!(
                        "nao consegui abrir as configuracoes (--configuracoes): {e}"));
                }
            }
            // Item 3: vigia/heartbeat do estado de voz.
            iniciar_vigia_voz(handle.clone());
            // 2.40.0 item 4: instalacao anterior falhou
            // depois do app fechar? Avisa e reoferece.
            if let Some(alvo) =
                conferir_marcador_atualizacao(&handle)
            {
                log_diag(&handle, &format!(
                    "updater: tentativa anterior de instalar a {alvo} nao concluiu (app segue na antiga)"));
                *ATUALIZACAO_PENDENTE
                    .lock().unwrap_or_else(|e| e.into_inner()) =
                    alvo.clone();
                definir_aviso_atualizacao_tooltip(&handle,
                    &format!(
                        "atualização {alvo} não instalou da última vez; Verificar atualização tenta de novo"));
                use tauri_plugin_notification::NotificationExt;
                let _ = handle.notification().builder()
                    .title("FST — atualização não instalou")
                    .body(format!(
                        "A instalação da versão {alvo} não concluiu da última vez. Use Verificar atualização (bandeja ou Configurações) para tentar de novo."))
                    .show();
            }
            // Item 7: daqui p/ frente, nada derruba o app —
            // janela+bandeja ja existem e cada passo falivel
            // roda sob catch_unwind com log.
            executar_sem_panico(&handle, "registro de atalhos", || {
                if let Err(e) = register_shortcuts(&handle, &cfg, None).1 {
                    log_diag(&handle, &format!("registro de atalhos no início falhou: {e}"));
                    eprintln!("FST desktop: {e}");
                    // Item 20 (frente B): atalho gravado que
                    // nao registrou na abertura (ocupado) nao
                    // morre em silencio — aviso visivel
                    // (notificacao se minimizado, dialogo se
                    // janela na frente), config mantida p/
                    // tentar de novo no proximo boot.
                    let minimizada = ABERTURA_MINIMIZADA
                        .load(std::sync::atomic::Ordering::SeqCst)
                        && bandeja_viva(&handle);
                    if minimizada {
                        use tauri_plugin_notification::NotificationExt;
                        let _ = handle.notification().builder()
                            .title("FST — atalho não registrou")
                            .body(format!(
                                "{e} Confira em Configurações e escolha outra tecla se precisar."))
                            .show();
                    } else {
                        mostrar_dialogo_informativo(
                            &handle, "FST — atalho não registrou",
                            &format!(
                                "{e} Confira em Configurações e escolha outra tecla se precisar."),
                            false);
                    }
                }
            });
            executar_sem_panico(&handle, "PTT de mouse/hook", || {
                aplicar_ptt_mouse(&cfg.ptt_mouse, cfg.ptt_ativo);
                #[cfg(windows)]
                iniciar_hook_mouse(&handle);
            });
            executar_sem_panico(&handle, "presenca de jogo", || {
                iniciar_presenca_jogo(handle.clone());
            });
            executar_sem_panico(&handle, "autostart", || {
                // Item 8: config ilegivel nao desliga o
                // autostart no registro; so sincroniza com
                // leitura valida (ou mudanca explicita na tela).
                if !autostart_confiavel {
                    log_diag(&handle,
                        "autostart nao sincronizado na abertura: config ilegivel (registro mantido como esta)");
                } else if let Some(aviso) = aplicar_autostart(&handle, &cfg, false) {
                    // Item 26: abertura minimizada na bandeja
                    // nao pipoca dialogo sem dono — notificacao
                    // + log; dialogo so com janela visivel, e
                    // com pai nela.
                    let minimizada = ABERTURA_MINIMIZADA
                        .load(std::sync::atomic::Ordering::SeqCst)
                        && bandeja_viva(&handle);
                    let handle_aviso = handle.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(
                            std::time::Duration::from_millis(1500));
                        if minimizada {
                            use tauri_plugin_notification::NotificationExt;
                            let _ = handle_aviso.notification()
                                .builder()
                                .title("FST — iniciar com o Windows")
                                .body(format!(
                                    "Aviso: {aviso}. Confira em Configurações (iniciar com o Windows)."))
                                .show();
                            log_diag(&handle_aviso, &format!(
                                "autostart (abertura minimizada, sem dialogo): {aviso}"));
                            return;
                        }
                        mostrar_dialogo_informativo(
                            &handle_aviso,
                            "FST — iniciar com o Windows",
                            &format!(
                                "Aviso: {aviso}. Confira em Configurações (iniciar com o Windows) ou abra o app manualmente no próximo boot."),
                            false);
                    });
                }
            });
            // Ja tem servidor salvo: conecta direto na abertura —
            // exceto link de tunel (muda a cada ligacao: a pagina
            // local detecta o link atual e conecta sozinha).
            // Capability da origem salva antes de navegar
            // (item 6); navegacao com prova compartilhada com o
            // show_main (itens 19/27: https quem prova e a tela
            // local, http prova /api/health exato em thread).
            executar_sem_panico(&handle, "capability/navegacao inicial", || {
                if let Ok(url) = cfg.server_url.trim().parse::<tauri::Url>() {
                    registrar_capability_servidor(&handle, &url);
                }
                navegar_servidor_salvo_com_prova(&handle);
            });
            executar_sem_panico(&handle, "updater", || {
                verificar_atualizacao(handle.clone(), false);
                let handle_periodico = handle.clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(std::time::Duration::from_secs(30 * 60));
                    verificar_atualizacao(handle_periodico.clone(), false);
                });
            });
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
            if let WindowEvent::Destroyed = event {
                invalidar_minimo_aplicado(window.label());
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
                // Item 6: mover/redimensionar depois da abertura
                // (graca p/ os eventos da criacao) e uso — o
                // retry da bandeja nao reesconde.
                if ABERTURA_MINIMIZADA
                    .load(std::sync::atomic::Ordering::SeqCst)
                    && ABERTURA_INSTANTE.get()
                        .map(|t| t.elapsed()
                            > std::time::Duration::from_secs(5))
                        .unwrap_or(false)
                {
                    ABERTURA_USUARIO_USOU.store(
                        true, std::sync::atomic::Ordering::SeqCst);
                }
            }
            // Item 35 (frente B): geometria das configuracoes
            // persiste igual a principal (agenda 1s quieto).
            if window.label() == "config"
                && matches!(event, WindowEvent::Resized(_)
                    | WindowEvent::Moved(_)
                    | WindowEvent::ScaleFactorChanged { .. })
            {
                agendar_salvar_janela(window.app_handle());
            }
            // Item 21: minimo acompanha o monitor (principal e
            // configuracoes) ao mover/trocar de escala.
            if matches!(event, WindowEvent::Moved(_)
                | WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. })
            {
                // Tag #128: on_window_event entrega &Window,
                // nao &WebviewWindow (E0308 quebrava o cargo
                // test no CI). Busca a WebviewWindow pelo
                // rotulo e ajusta nela.
                if let Some(webview) = window
                    .app_handle()
                    .get_webview_window(window.label())
                {
                    ajustar_minimo_janela(&webview);
                }
            }
            // Fechar as configuracoes encerra qualquer captura:
            // atalhos restaurados no Destroyed, fora da thread
            // principal (itens 2/6 — restaurar aqui esperava o
            // FLUXO de um salvar que esperava esta thread).
            // Com alteracao nao salva (item 24), fechar pede
            // confirmacao em vez de descartar em silencio.
            if window.label() == "config" {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    // Item 21 (frente B): confirmacao de descarte
                    // vale p/ UM fechamento so — consumida aqui,
                    // em todo caminho. Antes a flag vazava p/ o
                    // proximo fechamento se o close() confirmado
                    // falhasse/nao achasse a janela (fechava sem
                    // confirmar com edicao nova pendente).
                    let fechar_confirmado = CONFIG_FECHAR_CONFIRMADO
                        .swap(false, std::sync::atomic::Ordering::SeqCst);
                    // Item 35 (frente B): geometria dos ultimos
                    // instantes gravada ja (foto aqui, escrita
                    // fora da principal, igual a principal).
                    let foto_config = capturar_geometria_rotulo(
                        window.app_handle(), "config");
                    if let Some(foto_config) = foto_config {
                        let app_config = window.app_handle().clone();
                        std::thread::spawn(move || {
                            salvar_geometria_config_snapshot(
                                &app_config, foto_config);
                        });
                    }
                    if config_com_alteracoes_pendentes(
                        window.app_handle())
                        && !fechar_confirmado
                    {
                        api.prevent_close();
                        if !CONFIG_CONFIRMACAO_ABERTA.swap(
                            true, std::sync::atomic::Ordering::SeqCst)
                        {
                            let app = window.app_handle().clone();
                            std::thread::spawn(move || {
                                let descartar =
                                    confirmar_descartar_config(&app);
                                CONFIG_CONFIRMACAO_ABERTA.store(
                                    false,
                                    std::sync::atomic::Ordering::SeqCst);
                                if descartar {
                                    CONFIG_FECHAR_CONFIRMADO.store(
                                        true,
                                        std::sync::atomic::Ordering::SeqCst);
                                    // Item 21 (frente B): close()
                                    // que falha/nao acha a janela
                                    // limpa a flag — ela nao vaza
                                    // p/ o proximo fechamento.
                                    match app.get_webview_window("config") {
                                        Some(config) => {
                                            if let Err(e) = config.close() {
                                                CONFIG_FECHAR_CONFIRMADO.store(
                                                    false,
                                                    std::sync::atomic::Ordering::SeqCst);
                                                log_diag(&app, &format!(
                                                    "fechar configuracoes apos confirmar descarte falhou: {e}"));
                                            }
                                        }
                                        None => {
                                            CONFIG_FECHAR_CONFIRMADO.store(
                                                false,
                                                std::sync::atomic::Ordering::SeqCst);
                                        }
                                    }
                                }
                            });
                        }
                    }
                }
                if let WindowEvent::Destroyed = event {
                    CONFIG_FECHAR_CONFIRMADO.store(
                        false, std::sync::atomic::Ordering::SeqCst);
                    limpar_suspensao_janela_async(
                        window.app_handle(), "config",
                        "configuracoes fecharam");
                }
            }
            // Fechar a janela principal esconde na bandeja (se configurado);
            // sair de verdade é pelo menu da bandeja.
            if window.label() == "main" {
                // Voltou para a janela: some o aviso de menção (tooltip
                // da bandeja e piscar da barra de tarefas).
                if let WindowEvent::Focused(false) = event {
                    if ABERTURA_MINIMIZADA
                        .load(std::sync::atomic::Ordering::SeqCst)
                    {
                        JANELA_DESFOCADA_NA_ABERTURA.store(
                            true, std::sync::atomic::Ordering::SeqCst);
                    }
                }
                if let WindowEvent::Focused(true) = event {
                    // Item 6: foco que VOLTA na abertura
                    // minimizada e uso; o retry da bandeja nao
                    // reesconde a janela.
                    if ABERTURA_MINIMIZADA
                        .load(std::sync::atomic::Ordering::SeqCst)
                        && (JANELA_DESFOCADA_NA_ABERTURA
                            .load(std::sync::atomic::Ordering::SeqCst)
                            // Item 33 (frente B): foco que chega
                            // depois da graca da criacao (clique
                            // na janela que apareceu) tambem e
                            // uso, mesmo sem desfocar antes.
                            || ABERTURA_INSTANTE.get()
                                .map(|t| t.elapsed()
                                    > std::time::Duration::from_secs(5))
                                .unwrap_or(false))
                    {
                        ABERTURA_USUARIO_USOU.store(
                            true, std::sync::atomic::Ordering::SeqCst);
                        ABERTURA_MINIMIZADA.store(
                            false, std::sync::atomic::Ordering::SeqCst);
                    }
                    // Item 7 (frente B): foco fora da tela
                    // (Alt-Tab com monitor que saiu) reposiciona
                    // e so limpa a mencao se ficou visivel.
                    if let Some(main) = window
                        .app_handle().get_webview_window("main")
                    {
                        if garantir_janela_na_tela(
                            window.app_handle(), &main)
                        {
                            limpar_aviso_bandeja(window.app_handle());
                        }
                    }
                    // Voltou p/ a janela (inclusive restaurar da barra
                    // de tarefas, sem passar pelo show_main): aviso de
                    // atualização adiado pode aparecer agora — se
                    // ainda estiver em voz, adia de novo sozinho (71).
                    disparar_atualizacao_pendente(window.app_handle());
                }
                if let WindowEvent::CloseRequested { api, .. } = event {
                    // Item 22: geometria dos ultimos instantes
                    // gravada ja (esconder/minimizar/encerrar);
                    // item 6: captura nao sobrevive ao fechar.
                    // Item 2: foto capturada aqui, escrita e
                    // restauracao em outra thread — esta (a
                    // principal) nunca espera CONFIG/FLUXO de um
                    // salvar que espera ela p/ registrar atalho.
                    let foto = capturar_geometria_janela(
                        window.app_handle());
                    let app = window.app_handle().clone();
                    std::thread::spawn(move || {
                        if let Some(foto) = foto {
                            salvar_geometria_snapshot(&app, foto);
                        }
                        if let Err(e) = limpar_suspensao_janela(
                            &app, "main", "janela principal fechou")
                        {
                            log_diag(&app, &format!(
                                "restaurar atalhos ao fechar falhou: {e}"));
                        }
                    });
                    let para_bandeja = window
                        .app_handle()
                        .state::<AppState>()
                        .config
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .minimize_to_tray;
                    // Item 2: fechar tenta criar a bandeja antes
                    // de decidir; sem bandeja viva nunca esconde.
                    if para_bandeja && !bandeja_viva(window.app_handle()) {
                        tentar_criar_bandeja(
                            window.app_handle(), "fechar janela");
                        agendar_retry_bandeja(window.app_handle(), false);
                    }
                    match decidir_fechamento(
                        para_bandeja, bandeja_viva(window.app_handle()))
                    {
                        FechamentoPrincipal::EsconderBandeja => {
                            api.prevent_close();
                            // Item 21 (frente B): hide() conferido
                            // — falhando, minimiza p/ a barra
                            // (alcancavel) em vez de fingir que
                            // escondeu; minimizando tambem falha,
                            // janela fica visivel e o log diz.
                            if let Err(e) = window.hide() {
                                log_diag(window.app_handle(), &format!(
                                    "fechar p/ bandeja: esconder falhou: {e}; minimizando"));
                                if let Err(e2) = window.minimize() {
                                    log_diag(window.app_handle(), &format!(
                                        "fechar p/ bandeja: minimizar tambem falhou: {e2}; janela segue visivel"));
                                }
                            }
                        }
                        FechamentoPrincipal::MinimizarBarra => {
                            api.prevent_close();
                            if let Err(e) = window.minimize() {
                                log_diag(window.app_handle(), &format!(
                                    "fechar sem bandeja: minimizar falhou: {e}; janela segue visivel"));
                            }
                            log_diag(window.app_handle(),
                                "fechar sem bandeja viva: janela minimizada p/ a barra de tarefas");
                            use tauri_plugin_notification::NotificationExt;
                            let _ = window.app_handle().notification()
                                .builder()
                                .title("FST — bandeja indisponivel")
                                .body("Nao consegui criar o icone da bandeja; a janela ficou minimizada na barra de tarefas em vez de sumir.")
                                .show();
                        }
                        FechamentoPrincipal::Encerrar => {
                        // Item 12: fechar a principal SEM bandeja
                        // encerra o app de verdade, mesmo com a
                        // janela de configuracoes aberta (antes ela
                        // segurava o processo vivo com Abrir/Mutar
                        // mortos). A saida passa pelo
                        // ExitRequested (itens 2/24: limpeza fora
                        // da principal e confirmacao se as
                        // configuracoes tem alteracao nao salva;
                        // cancelar mantem o app aberto).
                        api.prevent_close();
                        window.app_handle().exit(0);
                        }
                    }
                }
                if let WindowEvent::Destroyed = event {
                    // Item 4/11: principal destruida cancela o
                    // pendente/contribuicao dela.
                    limpar_suspensao_janela_async(
                        window.app_handle(), "main",
                        "janela principal destruida");
                    // Fora da principal (item 2): soltar espera a
                    // trava de dispatch do mouse/salvar.
                    let app = window.app_handle().clone();
                    std::thread::spawn(move || {
                        soltar_ptt_preventivo(
                            &app, "janela principal destruida");
                    });
                }
            }
        })
        .invoke_handler({
            // Item 29: teto de payload antes de desserializar
            // os argumentos de qualquer comando.
            // Tag #128: sem a anotacao, o generate_handler
            // nao inferia o Runtime (E0282) e o cargo test
            // do Windows nao compilava.
            let handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool =
                tauri::generate_handler![
                get_config,
                save_config,
                connect,
                set_global_shortcuts,
                set_game_presence,
                set_voice_state,
                verificar_atualizacao_agora,
                avisar_bandeja,
                suspender_atalhos_globais,
                confirmar_ptt_pagina,
                registrar_gesto_usuario,
                get_login_salvo,
                save_login_salvo,
                ler_log_diagnostico
            ];
            move |invoke| {
                // 2.40.0 item 9: sem token do frame
                // principal, comando nao despacha (iframe
                // de origem antiga com capability velha).
                if !token_ipc_ok(
                    invoke.message.payload(), token_sessao())
                {
                    invoke.resolver.reject(
                        "comando sem token da janela principal");
                    return true;
                }
                if !payload_ipc_ok(
                    invoke.message.command(),
                    invoke.message.payload(),
                ) {
                    invoke.resolver.reject("payload grande demais");
                    return true;
                }
                // Item 44: teto conjunto de TODOS os
                // comandos no Rust, mesmo via
                // __TAURI_INTERNALS__ direto.
                if !orcamento_comando_ok(invoke.message.command()) {
                    invoke.resolver.reject(
                        "orcamento de comandos do aplicativo esgotado; tente em alguns segundos");
                    return true;
                }
                handler(invoke)
            }
        })
        .build(tauri::generate_context!())
        }));
    let app = match resultado_montagem {
        Ok(Ok(app)) => app,
        Ok(Err(e)) => erro_montar_app(&e.to_string()),
        Err(_) => erro_montar_app(
            "panic durante a montagem (plugin/setup)"),
    };
    app
        .run(|app, event| {
            // Encerrando (Sair da bandeja, fechar sem bandeja,
            // reinicio p/ atualizar): solta o PTT antes de sair,
            // p/ nunca deixar o estado apertado preso na pagina.
            // Item 2: a limpeza NAO roda nesta thread (a
            // principal): salvar geometria esperava CONFIG de um
            // salvar/sincronizar que esperava a principal p/
            // registrar atalho — deadlock no Sair. Saida normal
            // e prevenida uma vez, a limpeza roda em outra
            // thread (com confirmacao de alteracao nao salva
            // nas configuracoes, item 24) e so entao exit.
            // Restart do updater ignora prevent_exit: la e
            // best-effort em thread (a geometria ja foi gravada
            // pelo caminho da atualizacao/agendada).
            if let RunEvent::ExitRequested { api, code, .. } = event {
                let foto = capturar_geometria_janela(app);
                if code == Some(tauri::RESTART_EXIT_CODE) {
                    let app = app.clone();
                    std::thread::spawn(move || {
                        if let Some(foto) = foto {
                            salvar_geometria_snapshot(&app, foto);
                        }
                        soltar_ptt_preventivo(&app, "app reiniciando");
                    });
                    return;
                }
                // Item 16: liberada = a propria limpeza
                // confirmada pediu; confirmando/limpando =
                // segundo Sair nao atropela a confirmacao.
                match SAIDA_ESTADO.load(
                    std::sync::atomic::Ordering::SeqCst)
                {
                    2 => return,
                    1 => {
                        api.prevent_exit();
                        log_diag(app,
                            "segunda saida durante confirmacao/limpeza ignorada (aguardando a decisao)");
                        return;
                    }
                    _ => {}
                }
                if SAIDA_ESTADO.compare_exchange(
                    0, 1,
                    std::sync::atomic::Ordering::SeqCst,
                    std::sync::atomic::Ordering::SeqCst,
                ).is_err() {
                    api.prevent_exit();
                    return;
                }
                let geracao = SAIDA_GERACAO.fetch_add(
                    1, std::sync::atomic::Ordering::SeqCst) + 1;
                api.prevent_exit();
                let app = app.clone();
                let codigo = code.unwrap_or(0);
                std::thread::spawn(move || {
                    // Confirmacao de descarte: se o fechar das
                    // configuracoes ja abriu o dialogo, espera
                    // ele decidir em vez de abrir outro (item
                    // 16); se ainda sujo depois, confirma aqui.
                    loop {
                        if !alteracoes_pendentes_alguma_janela(&app) {
                            break;
                        }
                        if CONFIG_CONFIRMACAO_ABERTA.load(
                            std::sync::atomic::Ordering::SeqCst)
                        {
                            std::thread::sleep(
                                std::time::Duration::from_millis(250));
                            continue;
                        }
                        if CONFIG_CONFIRMACAO_ABERTA.swap(
                            true, std::sync::atomic::Ordering::SeqCst)
                        {
                            continue;
                        }
                        let descartar =
                            confirmar_descartar_config(&app);
                        CONFIG_CONFIRMACAO_ABERTA.store(
                            false, std::sync::atomic::Ordering::SeqCst);
                        if descartar {
                            break;
                        }
                        // Cancelou: app segue aberto, configuracoes
                        // na frente p/ salvar.
                        SAIDA_GERACAO.fetch_add(
                            1, std::sync::atomic::Ordering::SeqCst);
                        SAIDA_ESTADO.store(
                            0, std::sync::atomic::Ordering::SeqCst);
                        let app2 = app.clone();
                        let _ = app.run_on_main_thread(move || {
                            if let Err(e) = open_config_window(&app2) {
                                log_diag(&app2, &format!(
                                    "nao consegui reabrir as configuracoes apos cancelar a saida: {e}"));
                            }
                        });
                        return;
                    }
                    // Vigia da limpeza: se algo travar alem do
                    // teto, sai mesmo assim (nunca processo
                    // zumbi segurando a bandeja). So vale p/
                    // esta geracao confirmada.
                    let app_vigia = app.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(
                            std::time::Duration::from_secs(5));
                        if SAIDA_GERACAO.load(
                                std::sync::atomic::Ordering::SeqCst)
                                == geracao
                            && SAIDA_ESTADO.load(
                                std::sync::atomic::Ordering::SeqCst)
                                == 1
                        {
                            log_diag(&app_vigia,
                                "limpeza de saida passou do teto; encerrando mesmo assim");
                            SAIDA_ESTADO.store(
                                2, std::sync::atomic::Ordering::SeqCst);
                            app_vigia.exit(codigo);
                        }
                    });
                    if let Some(foto) = foto {
                        salvar_geometria_snapshot(&app, foto);
                    }
                    soltar_ptt_preventivo(&app, "app encerrando");
                    SAIDA_ESTADO.store(
                        2, std::sync::atomic::Ordering::SeqCst);
                    app.exit(codigo);
                });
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
            window_max_x: None,
            window_max_y: None,
            config_width: None,
            config_height: None,
            config_x: None,
            config_y: None,
            ptt_ativo: false,
            atalhos_manuais: false,
            config_maximized: false,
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
    fn login_salvo_mescla_e_nao_carrega_p_outro_servidor() {
        let chave_a = "A".repeat(87);
        let chave_b = "B".repeat(87);
        let vazio = LoginSalvo::default();
        let salvo = mesclar_login_salvo(&vazio, &chave_a,
            Some("rfl".into()), Some("senha1".into()),
            Some("dono1".into()), Some("1234".into())).unwrap();
        assert_eq!(salvo.nick, "rfl");
        assert_eq!(salvo.dono_senha, "dono1");
        // campo ausente nao mexe; presente vazio limpa (revogada)
        let limpo = mesclar_login_salvo(&salvo, &chave_a,
            None, Some(String::new()), None, None).unwrap();
        assert_eq!(limpo.senha, "");
        assert_eq!(limpo.nick, "rfl");
        assert_eq!(limpo.dono_senha, "dono1");
        // outro servidor: registro novo, nada do antigo carrega
        let outro = mesclar_login_salvo(&salvo, &chave_b,
            Some("bia".into()), None, None, None).unwrap();
        assert_eq!(outro.nick, "bia");
        assert_eq!(outro.senha, "");
        assert_eq!(outro.dono_senha, "");
        // chave lixo / campo gigante / controle recusam
        assert!(mesclar_login_salvo(&vazio, "curta",
            None, None, None, None).is_err());
        assert!(mesclar_login_salvo(&vazio, &chave_a,
            Some("x".repeat(65)), None, None, None).is_err());
        assert!(mesclar_login_salvo(&vazio, &chave_a,
            None, Some("a\nb".into()), None, None).is_err());
        // apelido vazio limpa credenciais junto
        let zerado = mesclar_login_salvo(&salvo, &chave_a,
            Some(String::new()), None, None, None).unwrap();
        assert_eq!(zerado.nick, "");
        assert_eq!(zerado.senha, "");
        assert_eq!(zerado.dono_senha, "");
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
        // 2.40.0: combo nao e atalho (nunca rouba Ctrl+V).
        assert!(!atalho_acelerador_valido("Ctrl+Shift+M"));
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
        assert!(url_eh_tunel("https://abc-1-2-3-4.a.free.pinggy.link"));
        assert!(url_eh_tunel("https://abc123.lhr.life"));
        assert!(!url_eh_tunel("https://pinggy.link.evil.example"));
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

    #[test]
    fn mouse2_suprimido_soltar_sempre_consume() {
        // item 1 (pos-2.35.2): apertar em voz suprime e arma;
        // soltar em voz suprime E limpa; proximo soltar fora
        // de voz e normal (antes era suprimido uma vez).
        let (sup, pend) = decidir_supressao_mouse2(true, true, false);
        assert!(sup && pend);
        let (sup, pend) = decidir_supressao_mouse2(true, false, pend);
        assert!(sup && !pend);
        let (sup, pend) = decidir_supressao_mouse2(false, false, pend);
        assert!(!sup && !pend);
        // apertar fora de voz nao arma; soltar com pendente
        // (saiu da voz segurando) suprime uma vez e limpa.
        let (sup, pend) = decidir_supressao_mouse2(false, true, false);
        assert!(!sup && !pend);
        let (sup, pend) = decidir_supressao_mouse2(false, false, true);
        assert!(sup && !pend);
    }

    #[test]
    fn voz_ttl_expira_sem_prova() {
        // item 3: sem prova expira; dentro do TTL nao; relogio
        // p/ tras nao expira; Mouse2 expira antes do update.
        assert!(voz_prova_expirada(0, 1_000_000, VOZ_MOUSE2_TTL_SECS));
        assert!(!voz_prova_expirada(1_000, 1_000, VOZ_MOUSE2_TTL_SECS));
        assert!(!voz_prova_expirada(
            1_000, 1_000 + VOZ_MOUSE2_TTL_SECS, VOZ_MOUSE2_TTL_SECS));
        assert!(voz_prova_expirada(
            1_000, 1_001 + VOZ_MOUSE2_TTL_SECS, VOZ_MOUSE2_TTL_SECS));
        assert!(!voz_prova_expirada(
            1_000, 1_001 + VOZ_MOUSE2_TTL_SECS, VOZ_UPDATE_TTL_SECS));
        assert!(!voz_prova_expirada(2_000, 1_000, VOZ_MOUSE2_TTL_SECS));
    }

    #[test]
    fn vigia_ptt_fisico_solto() {
        // item 5: apertado + fisico solto apos carencia solta;
        // fisico apertado/ilegivel nao; sem estado apertado nao.
        assert!(vigia_deve_soltar_ptt(true, 2, Some(false)));
        assert!(vigia_deve_soltar_ptt(true, 600, Some(false)));
        assert!(!vigia_deve_soltar_ptt(true, 1, Some(false)));
        assert!(!vigia_deve_soltar_ptt(true, 600, Some(true)));
        assert!(!vigia_deve_soltar_ptt(true, 600, None));
        assert!(!vigia_deve_soltar_ptt(false, 600, Some(false)));
        assert_eq!(vk_do_botao_mouse(1), Some(0x04));
        assert_eq!(vk_do_botao_mouse(2), Some(0x02));
        assert_eq!(vk_do_botao_mouse(3), Some(0x05));
        assert_eq!(vk_do_botao_mouse(4), Some(0x06));
        assert_eq!(vk_do_botao_mouse(0), None);
    }

    #[test]
    fn hook_so_com_botao_configurado() {
        // item 11
        assert!(!hook_necessario(0));
        for btn in 1..=4 {
            assert!(hook_necessario(btn));
        }
    }

    #[test]
    fn hook_dblclick_e_nao_cliente_15() {
        // pos-2.36.0 item 15: DBLCLK e apertar; nao-cliente
        // (titulo/borda) apertar e soltar contam.
        assert_eq!(mapear_mensagem_mouse(0x0209, 0), (1, true));
        assert_eq!(mapear_mensagem_mouse(0x00A7, 0), (1, true));
        assert_eq!(mapear_mensagem_mouse(0x00A8, 0), (1, false));
        assert_eq!(mapear_mensagem_mouse(0x0206, 0), (2, true));
        assert_eq!(mapear_mensagem_mouse(0x00A6, 0), (2, true));
        assert_eq!(mapear_mensagem_mouse(0x00A5, 0), (2, false));
        assert_eq!(mapear_mensagem_mouse(0x020D, 1), (3, true));
        assert_eq!(mapear_mensagem_mouse(0x00AD, 2), (4, true));
        assert_eq!(mapear_mensagem_mouse(0x00AB, 1), (3, true));
        assert_eq!(mapear_mensagem_mouse(0x00AC, 2), (4, false));
        assert_eq!(mapear_mensagem_mouse(0x020B, 9), (0, true));
        assert_eq!(mapear_mensagem_mouse(0x0200, 0), (0, false));
    }

    #[test]
    fn ptt_tecla_vk_e_geracao_7() {
        // pos-2.36.0 item 7: VK da tecla p/ o vigia fisico.
        assert_eq!(vk_do_codigo_tecla("KeyV"), Some(0x56));
        assert_eq!(vk_do_codigo_tecla("Digit5"), Some(0x35));
        assert_eq!(vk_do_codigo_tecla("F9"), Some(0x78));
        assert_eq!(vk_do_codigo_tecla("F24"), Some(0x87));
        assert_eq!(vk_do_codigo_tecla("Numpad0"), Some(0x60));
        assert_eq!(vk_do_codigo_tecla("Space"), Some(0x20));
        assert_eq!(vk_do_codigo_tecla("CapsLock"), Some(0x14));
        assert_eq!(vk_do_codigo_tecla("Backquote"), Some(0xC0));
        assert_eq!(vk_do_codigo_tecla("Fn"), None);
        assert_eq!(vk_do_codigo_tecla("Key"), None);
    }

    #[test]
    fn retry_bandeja_nao_reesconde_usando_6() {
        // pos-2.36.0 item 6
        assert!(decidir_reesconder_retry(0, true, true, true, false));
        assert!(decidir_reesconder_retry(2, true, true, true, false));
        assert!(!decidir_reesconder_retry(3, true, true, true, false));
        assert!(!decidir_reesconder_retry(0, true, true, true, true));
        assert!(!decidir_reesconder_retry(0, false, true, true, false));
        assert!(!decidir_reesconder_retry(0, true, false, true, false));
        assert!(!decidir_reesconder_retry(0, true, true, false, false));
    }

    #[test]
    fn vigia_explorer_respawn_espera_18() {
        // pos-2.36.0 item 18: espera crescente com teto.
        assert_eq!(espera_respawn_vigia(0), 1);
        assert_eq!(espera_respawn_vigia(1), 2);
        assert_eq!(espera_respawn_vigia(4), 60);
        assert_eq!(espera_respawn_vigia(99), 60);
    }

    #[test]
    fn geometria_ajustada_clamp_e_tamanho_32() {
        // pos-2.36.0 item 32: posicao e tamanho na mesma area
        // (maior intersecao), tamanho cortado p/ a area e
        // posicao clampada p/ caber inteira.
        let areas = [(0.0, 0.0, 1920.0, 1040.0),
                     (1920.0, 0.0, 1280.0, 720.0)];
        // Maior intersecao no monitor menor: tamanho nao
        // transborda dele.
        let (x, y, w, h, area) = geometria_ajustada(
            2400.0, 100.0, 1600.0, 900.0, &areas).unwrap();
        assert_eq!(area, areas[1]);
        assert_eq!((w, h), (1280.0, 720.0));
        assert_eq!((x, y), (1920.0, 0.0));
        // Perto da borda: clamp p/ dentro.
        let (x, y, w, h, _) = geometria_ajustada(
            1700.0, 900.0, 800.0, 560.0, &areas[..1]).unwrap();
        assert_eq!((x, y, w, h), (1120.0, 480.0, 800.0, 560.0));
        // Monitor que saiu: intersecao pequena = padrao.
        assert!(geometria_ajustada(
            5000.0, 100.0, 800.0, 560.0, &areas).is_none());
        assert!(geometria_ajustada(
            f64::NAN, 0.0, 800.0, 560.0, &areas).is_none());
        // Segundo monitor a esquerda (coordenada negativa).
        let areas_esq = [(-1280.0, 0.0, 1280.0, 720.0),
                         (0.0, 0.0, 1920.0, 1040.0)];
        let (x, _, _, _, area) = geometria_ajustada(
            -1200.0, 50.0, 800.0, 560.0, &areas_esq).unwrap();
        assert_eq!(area, areas_esq[0]);
        assert_eq!(x, -1200.0);
    }

    #[test]
    fn fechar_sem_bandeja_nao_esconde() {
        // item 2
        assert_eq!(decidir_fechamento(true, true),
            FechamentoPrincipal::EsconderBandeja);
        assert_eq!(decidir_fechamento(true, false),
            FechamentoPrincipal::MinimizarBarra);
        assert_eq!(decidir_fechamento(false, true),
            FechamentoPrincipal::Encerrar);
        assert_eq!(decidir_fechamento(false, false),
            FechamentoPrincipal::Encerrar);
    }

    #[test]
    fn tooltip_mencoes_pendentes() {
        // item 15
        assert_eq!(tooltip_mencoes(0), TOOLTIP_BANDEJA);
        assert!(tooltip_mencoes(1).ends_with("menção nova"));
        assert!(tooltip_mencoes(3).ends_with("3 menções novas"));
        assert!(tooltip_mencoes(99).ends_with("99+ menções novas"));
    }

    #[test]
    fn dialogo_update_enter_e_esc_nao_aceitam() {
        // pos-2.36.0 item 4: so o rotulo de aceitar aceita;
        // "Depois" (padrao/Enter) e fechar/Esc (sem rotulo) nao.
        assert!(dialogo_aceitou(Some("Atualizar agora"), "Atualizar agora"));
        assert!(!dialogo_aceitou(Some("Depois"), "Atualizar agora"));
        assert!(!dialogo_aceitou(None, "Atualizar agora"));
    }

    #[test]
    fn depois_reoferece_apos_prazo_e_tooltip_mostra() {
        // pos-2.36.0 itens 35/8: Depois cala so ate o prazo,
        // versao nova nao e calada, tooltip combina mencao+aviso.
        assert!(depois_ainda_cala(Some(("2.37.0", 60)), "2.37.0"));
        assert!(!depois_ainda_cala(
            Some(("2.37.0", DEPOIS_REOFERTA_SECS)), "2.37.0"));
        assert!(!depois_ainda_cala(Some(("2.37.0", 60)), "2.38.0"));
        assert!(!depois_ainda_cala(None, "2.37.0"));
        assert_eq!(tooltip_bandeja(0, "atualização 2.37.0 disponível"),
            format!("{TOOLTIP_BANDEJA} — atualização 2.37.0 disponível"));
        assert!(tooltip_bandeja(2, "baixando atualização 2.37.0: 40%")
            .contains("2 menções novas — baixando atualização 2.37.0: 40%"));
        assert_eq!(tooltip_bandeja(0, ""), TOOLTIP_BANDEJA);
    }

    #[test]
    fn notas_atualizacao_resumo_limpa_e_corta() {
        // pos-2.36.0 item 35
        assert_eq!(notas_atualizacao_resumo(None), "");
        assert_eq!(notas_atualizacao_resumo(Some("  \n \n")), "");
        assert_eq!(
            notas_atualizacao_resumo(Some("## Novidades\n\n- correções  gerais\n")),
            "Novidades - correções gerais");
        let longa = "palavra ".repeat(200);
        let resumo = notas_atualizacao_resumo(Some(&longa));
        assert!(resumo.chars().count() <= 400 && resumo.ends_with('…'));
    }

    #[test]
    fn capability_teto_lote_inteiro() {
        // item 16
        assert!(capability_cabe(0, 4, CAPABILITY_MAX_ORIGENS));
        assert!(capability_cabe(62, 2, CAPABILITY_MAX_ORIGENS));
        assert!(!capability_cabe(63, 2, CAPABILITY_MAX_ORIGENS));
        assert!(!capability_cabe(64, 1, CAPABILITY_MAX_ORIGENS));
    }

    #[test]
    fn probe_velho_nao_navega() {
        // item 27: geracao trocou (connect JS/manual) ou a
        // janela saiu da tela local ou o salvo mudou: nao navega.
        assert!(probe_pode_navegar(3, 3, true, true));
        assert!(!probe_pode_navegar(3, 4, true, true));
        assert!(!probe_pode_navegar(3, 3, false, true));
        assert!(!probe_pode_navegar(3, 3, true, false));
    }

    #[test]
    fn segunda_abertura_mostrar() {
        // item 21: autostart nao pipoca; atualizado vence.
        let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(segunda_abertura_deve_mostrar(&v(&[])));
        assert!(!segunda_abertura_deve_mostrar(&v(&["--minimized"])));
        assert!(segunda_abertura_deve_mostrar(
            &v(&["--minimized", "--atualizado"])));
    }

    #[test]
    fn config_campo_errado_nao_zera_o_resto_8() {
        // Item 8: tipo errado cai no padrao SO naquele campo.
        let valor: serde_json::Value = serde_json::json!({
            "server_url": "https://exemplo.trycloudflare.com",
            "ptt_shortcut": "F9",
            "autostart": "sim",
            "minimize_to_tray": false,
            "window_width": "largo",
            "window_height": 700.0,
            "window_phys_x": -100,
            "window_phys_w": -5,
            "game_extra": [
                {"name": "Jogo", "process": "jogo.exe"},
                {"name": 42, "process": "ruim.exe"},
                "lixo"
            ]
        });
        let (cfg, invalidos) = config_de_json(&valor);
        assert_eq!(cfg.server_url,
            "https://exemplo.trycloudflare.com");
        assert_eq!(cfg.ptt_shortcut, "F9");
        assert!(!cfg.autostart);
        assert!(invalidos.contains(&"autostart"));
        assert!(!cfg.minimize_to_tray);
        assert_eq!(cfg.window_width, None);
        assert_eq!(cfg.window_height, Some(700.0));
        assert_eq!(cfg.window_phys_x, Some(-100));
        assert_eq!(cfg.window_phys_w, None);
        assert_eq!(cfg.game_extra.len(), 1);
        assert!(invalidos.contains(&"window_width"));
        assert!(invalidos.contains(&"game_extra(item)"));
        // Raiz nao-objeto e config vazia.
        let (cfg, invalidos) =
            config_de_json(&serde_json::json!([1, 2]));
        assert!(!invalidos.is_empty());
        assert_eq!(cfg.server_url, "");
        let (cfg, invalidos) =
            config_de_json(&serde_json::json!({}));
        assert!(invalidos.is_empty());
        assert!(cfg.autostart_minimized);
        assert!(cfg.update_defer_voice);
    }

    #[test]
    fn autostart_divergencia_hklm_9() {
        // Item 9: desligar sem elevacao com HKLM sobrando avisa.
        let entrada = |hive: &'static str, nome: &'static str,
                       comando: &str| EntradaAutostart {
            hive, nome, comando: comando.into(), tipo: REG_SZ_TIPO,
        };
        let so_hklm = EntradasAutostart { lista: vec![
            entrada("HKLM", "FST", "\"C:\\FST\\fst.exe\" --minimized"),
        ]};
        let aviso = divergencia_autostart(
            false, Some(true), &so_hklm, "C:\\FST\\fst.exe")
            .expect("divergencia");
        assert!(aviso.contains("HKLM"));
        assert!(aviso.contains("administrador"));
        // Desligado de verdade: sem aviso.
        assert!(divergencia_autostart(
            false, Some(false), &EntradasAutostart::default(),
            "C:\\FST\\fst.exe").is_none());
        // 2.38.6: ligado so no HKLM NAO e sucesso (orfao
        // de sessao elevada); canonica HKCU/FST e.
        assert!(divergencia_autostart(
            true, Some(true), &so_hklm, "C:\\FST\\fst.exe").is_some());
        let canonica = EntradasAutostart { lista: vec![
            entrada("HKCU", "FST",
                "\"C:\\FST\\fst.exe\" --minimized"),
        ]};
        assert!(divergencia_autostart(
            true, Some(true), &canonica,
            "C:\\FST\\fst.exe").is_none());
        // Item 17: atual no HKCU + velha no HKLM com nome
        // antigo: ligado, mas avisa a sobra (antes passava).
        let com_velha = EntradasAutostart { lista: vec![
            entrada("HKCU", "FST",
                "\"C:\\Apps\\FST.exe\" --minimized"),
            entrada("HKLM", "fst-desktop",
                "\"C:\\Velho\\fst.exe\" --minimized"),
        ]};
        let aviso = divergencia_autostart(
            true, Some(true), &com_velha, "C:\\Apps\\FST.exe")
            .expect("divergencia velha");
        assert!(aviso.contains("HKLM/fst-desktop"), "{aviso}");
        // 2.38.4 (tag #141): atual nas DUAS hives = duplicada
        // de todos os usuarios sobrando (limpeza sem elevacao
        // nao apagou o HKLM): avisa, nao passa em silencio.
        let duplicada = EntradasAutostart { lista: vec![
            entrada("HKCU", "FST",
                "\"C:\\Apps\\FST.exe\" --minimized"),
            entrada("HKLM", "FST",
                "\"C:\\Apps\\FST.exe\" --minimized"),
        ]};
        let aviso = divergencia_autostart(
            true, Some(true), &duplicada, "C:\\Apps\\FST.exe")
            .expect("divergencia duplicada");
        assert!(aviso.contains("HKLM/FST"), "{aviso}");
        // Ligado, entrada existe mas StartupApproved desligou.
        let aviso = divergencia_autostart(
            true, Some(false), &so_hklm, "C:\\FST\\fst.exe")
            .expect("divergencia");
        assert!(aviso.contains("Gerenciador de Tarefas"));
        // Comando atual x velho (item 23: nao reescreve a toa).
        assert!(entrada_autostart_atual(
            "\"C:\\Apps\\FST.exe\" --minimized", "C:\\Apps\\FST.exe"));
        assert!(!entrada_autostart_atual(
            "\"C:\\Velho\\FST.exe\" --minimized", "C:\\Apps\\FST.exe"));
        assert!(!entrada_autostart_atual(
            "\"C:\\Apps\\FST.exe\"", "C:\\Apps\\FST.exe"));
        // Item 17: substring nao e atual (exe.evil / argumento).
        assert!(!entrada_autostart_atual(
            "\"C:\\Apps\\FST.exe.evil\" --minimized",
            "C:\\Apps\\FST.exe"));
        assert!(!entrada_autostart_atual(
            "\"C:\\Outro\\x.exe\" C:\\Apps\\FST.exe --minimized",
            "C:\\Apps\\FST.exe"));
    }

    #[test]
    fn presenca_falha_mantem_e_espaca_12() {
        // Item 12: mantem ate 5 min, backoff crescente.
        assert_eq!(presenca_apos_falha(1, 0), (true, 15));
        assert_eq!(presenca_apos_falha(2, 30), (true, 30));
        assert_eq!(presenca_apos_falha(3, 90), (true, 60));
        assert_eq!(presenca_apos_falha(9, 299), (true, 120));
        assert_eq!(presenca_apos_falha(9, 300), (false, 120));
    }

    #[test]
    fn minimo_cabe_em_tela_pequena_escala_alta_14() {
        // 1366x768 a 200%: work logica ~683x344.
        let (min_w, min_h) =
            tamanho_minimo_adaptado(800.0, 560.0, 683.0, 344.0);
        assert!(min_w <= 683.0 && min_h <= 344.0);
        assert_eq!((min_w, min_h), (675.0, 336.0));
        // Tela grande: minimo original intacto.
        assert_eq!(
            tamanho_minimo_adaptado(800.0, 560.0, 1920.0, 1040.0),
            (800.0, 560.0));
        // Config 560x760 nasce cabendo; salvo maior idem.
        let (w, h) = tamanho_inicial_adaptado(
            560.0, 760.0, 420.0, 520.0, 683.0, 344.0);
        assert_eq!((w, h), (560.0, 344.0));
        let (w, h) = tamanho_inicial_adaptado(
            1280.0, 800.0, 800.0, 560.0, 683.0, 344.0);
        assert_eq!((w, h), (683.0, 344.0));
        // Sem monitor legivel: comportamento antigo.
        assert_eq!(
            tamanho_minimo_adaptado(800.0, 560.0, 0.0, 0.0),
            (800.0, 560.0));
    }

    #[test]
    fn versao_anunciada_maior_25() {
        // Item 25: downgrade/igual nunca instala.
        assert_eq!(versao_maior_que("2.36.0", "2.35.2"), Some(true));
        assert_eq!(versao_maior_que("2.35.2", "2.35.2"), Some(false));
        assert_eq!(versao_maior_que("2.35.1", "2.35.2"), Some(false));
        assert_eq!(versao_maior_que("v2.36.0", "2.35.2"), Some(true));
        assert_eq!(versao_maior_que("2.36.0", "2.36.0-beta"),
            Some(true));
        assert_eq!(versao_maior_que("2.36.0-beta", "2.36.0"),
            Some(false));
        assert_eq!(versao_maior_que("lixo", "2.35.2"), None);
        assert_eq!(versao_maior_que("2.36", "2.35.2"), None);
    }

    #[test]
    fn download_updater_expira_sem_progresso_4() {
        // Item 4: pendurado 120s ou teto total 600s.
        assert!(!download_updater_expirado(60, 60));
        assert!(!download_updater_expirado(599, 119));
        assert!(download_updater_expirado(130, 120));
        assert!(download_updater_expirado(600, 0));
    }

    #[test]
    fn orcamento_pagina_balde_12() {
        // Item 12: rajada cabe na capacidade, churn fica no
        // refill, ficha volta com o tempo.
        assert_eq!(balde_consumir(120.0, 0, 3.0, 120.0, 20.0),
            Some(117.0));
        assert_eq!(balde_consumir(2.0, 0, 3.0, 120.0, 20.0), None);
        // 1s depois: +20 fichas (teto na capacidade).
        assert_eq!(balde_consumir(2.0, 1000, 3.0, 120.0, 20.0),
            Some(19.0));
        assert_eq!(balde_consumir(119.0, 60_000, 3.0, 120.0, 20.0),
            Some(117.0));
        // Orcamento de escrita: 12 de rajada, 1 a cada 5s.
        assert_eq!(balde_consumir(0.0, 5000, 1.0, 12.0, 0.2),
            Some(0.0));
        assert_eq!(balde_consumir(0.0, 4999, 1.0, 12.0, 0.2), None);
    }

    #[test]
    fn mencao_backoff_dobra_13() {
        // Item 13: intervalo dobra a cada exibicao seguida.
        assert_eq!(intervalo_mencao_secs(1), 3);
        assert_eq!(intervalo_mencao_secs(2), 6);
        assert_eq!(intervalo_mencao_secs(3), 12);
        assert_eq!(intervalo_mencao_secs(4), 24);
        assert_eq!(intervalo_mencao_secs(5), 48);
        assert_eq!(intervalo_mencao_secs(9), 60);
        let t0 = std::time::Instant::now();
        let mut estado = MencoesBackoff {
            ultima_exibicao: None, nivel: 0, suprimidas: 0,
            resumo_agendado: false, geracao: 0,
        };
        // Primeira imediata; 1s depois suprime p/ resumo.
        assert!(matches!(decidir_mencao(&mut estado, t0),
            DecisaoMencao::Exibir));
        assert!(matches!(
            decidir_mencao(&mut estado,
                t0 + std::time::Duration::from_secs(1)),
            DecisaoMencao::Suprimir { agendar_resumo: true, .. }));
        assert_eq!(estado.suprimidas, 1);
        // Apos o intervalo exibe e o nivel sobe (proxima
        // janela e 6s, nao 3s).
        assert!(matches!(
            decidir_mencao(&mut estado,
                t0 + std::time::Duration::from_secs(3)),
            DecisaoMencao::Exibir));
        assert_eq!(estado.nivel, 2);
        assert!(matches!(
            decidir_mencao(&mut estado,
                t0 + std::time::Duration::from_secs(7)),
            DecisaoMencao::Suprimir { .. }));
        // Quietude de 3 min zera o nivel: imediata de novo.
        assert!(matches!(
            decidir_mencao(&mut estado,
                t0 + std::time::Duration::from_secs(400)),
            DecisaoMencao::Exibir));
        assert_eq!(estado.nivel, 1);
    }

    #[test]
    fn probe_health_chunked_redirect_headers_27() {
        // Chunked (proxy) com extensao e trailer.
        assert!(resposta_health_ok(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
             f;ext=1\r\n{\"status\":\"ok\"}\r\n0\r\nX-T: 1\r\n\r\n"));
        // Content-Length exato; incompleto nao decide ainda.
        let cl = "HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\r\n\
                  {\"status\":\"ok\"}";
        assert!(resposta_health_ok(cl));
        assert_eq!(analisar_resposta_health(&cl[..cl.len() - 3], false),
            RespostaHealth::Incompleta);
        // CL duplicado divergente / chunked+CL / obs-fold:
        // framing ambiguo nao prova.
        assert!(!resposta_health_ok(
            "HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\
             Content-Length: 16\r\n\r\n{\"status\":\"ok\"}"));
        assert!(!resposta_health_ok(
            "HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\
             Transfer-Encoding: chunked\r\n\r\n\
             f\r\n{\"status\":\"ok\"}\r\n0\r\n\r\n"));
        assert!(!resposta_health_ok(
            "HTTP/1.1 200 OK\r\nX-A: 1\r\n 2\r\n\r\n{\"status\":\"ok\"}"));
        // Bytes alem do CL nao sao o health.
        assert!(!resposta_health_ok(
            "HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\r\n\
             {\"status\":\"ok\"}lixo"));
        // 1xx intermediario antes do 200.
        assert!(resposta_health_ok(
            "HTTP/1.1 100 Continue\r\n\r\n\
             HTTP/1.1 200 OK\r\nContent-Length: 15\r\n\r\n\
             {\"status\":\"ok\"}"));
        // Redirect devolve Location; so mesmo host/caminho segue.
        assert_eq!(analisar_resposta_health(
            "HTTP/1.1 302 Found\r\nLocation: /api/health\r\n\
             Content-Length: 0\r\n\r\n", true),
            RespostaHealth::Redirecionar("/api/health".into()));
        assert_eq!(caminho_redirect_health(
            "/api/health?x=1", "exemplo.com", 80).as_deref(),
            Some("/api/health?x=1"));
        assert_eq!(caminho_redirect_health(
            "http://exemplo.com/api/health", "exemplo.com", 80)
            .as_deref(), Some("/api/health"));
        assert_eq!(caminho_redirect_health(
            "http://outro.com/api/health", "exemplo.com", 80), None);
        assert_eq!(caminho_redirect_health(
            "//outro.com/api/health", "exemplo.com", 80), None);
        assert_eq!(caminho_redirect_health(
            "/login", "exemplo.com", 80), None);
        assert_eq!(caminho_redirect_health(
            "https://exemplo.com/api/health", "exemplo.com", 80),
            None);
    }

    #[test]
    fn download_identidade_hash_nome_30() {
        // Hash cobre o meio da URL (antes so comeco/fim).
        let a = format!("data:application/json;base64,{}A{}",
            "QUJD".repeat(2000), "REVG".repeat(2000));
        let b = format!("data:application/json;base64,{}B{}",
            "QUJD".repeat(2000), "REVG".repeat(2000));
        assert_ne!(hash_bytes_download(a.as_bytes()),
            hash_bytes_download(b.as_bytes()));
        assert_eq!(hash_bytes_download(a.as_bytes()),
            hash_bytes_download(a.as_bytes()));
        // Casamento: caminho exato vence nome igual de outro;
        // hash+nome pedido casa caminho normalizado; caminho
        // estranho nao casa.
        let registro = |id: u64, destino: &str, nome: &str, hash: u64| {
            RegistroDownload {
                id, destino: PathBuf::from(destino),
                destino_final: PathBuf::from(destino),
                nome_pedido: nome.into(), hash_url: hash,
                inicio: std::time::Instant::now(),
                vaga_ocupada: true,
                pasta_tipo: "downloads",
                reserva_bytes: 0,
                placeholder_modificado: None,
            }
        };
        let registros = vec![
            registro(1, "/dl/foto.png", "foto.png", 10),
            registro(2, "/dl/foto (1).png", "foto.png", 20),
        ];
        assert_eq!(escolher_registro_download(&registros, 20,
            Some(std::path::Path::new("/dl/foto (1).png"))), Some(1));
        // 2.40.0 item 21: caminho estranho com nome/hash
        // iguais NAO casa mais — so o reservado exato.
        assert_eq!(escolher_registro_download(&registros, 20,
            Some(std::path::Path::new("/outra/foto.png"))), None);
        assert_eq!(escolher_registro_download(&registros, 99,
            Some(std::path::Path::new("/dl/outra.png"))), None);
        assert_eq!(escolher_registro_download(&registros, 10, None),
            Some(0));
    }

    #[test]
    fn log_sanitiza_forja_e_ansi_31() {
        // Item 31: newline/ANSI/bidi nao forjam linha nem
        // invertem leitura; teto por linha continua.
        let limpo = sanitizar_log("oi\n[123] forjado\r\u{1b}[31m\u{202e}x");
        assert!(!limpo.contains('\n'));
        assert!(!limpo.contains('\u{1b}'));
        assert!(!limpo.contains('\u{202e}'));
        assert!(sanitizar_log(&"a".repeat(5000)).chars().count()
            <= 2015);
    }

    #[test]
    fn payload_ipc_teto_por_comando_29() {
        // Item 29: teto por comando, profundidade e nos.
        // 2.40.0 item 9: +128 pelo campo do token de sessao.
        assert_eq!(teto_payload_ipc("set_voice_state"), 1152);
        assert_eq!(teto_payload_ipc("set_game_presence"),
            32 * 1024 + 128);
        let pequeno = serde_json::json!({"inVoice": true});
        assert!(tamanho_json_limitado(&pequeno, 1024).is_some());
        let gigante = serde_json::json!({"titulo": "x".repeat(5000)});
        assert!(tamanho_json_limitado(&gigante, 4096).is_none());
        let mut fundo = serde_json::json!(1);
        for _ in 0..40 {
            fundo = serde_json::json!([fundo]);
        }
        assert!(tamanho_json_limitado(&fundo, 1_000_000).is_none());
        assert!(!payload_ipc_ok("avisar_bandeja",
            &tauri::ipc::InvokeBody::Raw(vec![0u8; 5000])));
        assert!(payload_ipc_ok("avisar_bandeja",
            &tauri::ipc::InvokeBody::Json(pequeno)));
    }

    #[test]
    fn conectar_config_suja_3() {
        // Sujo do inicio (endereco recem-gravado) fecha sem
        // descarte; sujo novo durante a prova mantem aberta.
        assert_eq!(decidir_fechar_config_apos_conectar(true, true),
            FecharConfigAposConectar::Fechar);
        assert_eq!(decidir_fechar_config_apos_conectar(false, false),
            FecharConfigAposConectar::Fechar);
        assert_eq!(decidir_fechar_config_apos_conectar(false, true),
            FecharConfigAposConectar::ManterAberta);
    }

    #[test]
    fn args_log_sanitizados_37() {
        let args: Vec<String> = [
            "--minimized", "--token=segredo", "C:\\Users\\x\\f.txt",
            "--atualizado",
        ].into_iter().map(|a| a.to_string()).collect();
        let limpo = sanitizar_args_log(&args);
        assert!(limpo.contains("--minimized"));
        assert!(limpo.contains("--atualizado"));
        assert!(!limpo.contains("segredo"));
        assert!(!limpo.contains("C:\\"));
    }

    #[test]
    fn geometria_moldura_snap_14() {
        let areas = [(0.0, 0.0, 1920.0, 1040.0)];
        // Snap metade esquerda: externo x=-8, interno 944
        // (externo 960) nao desloca nem encolhe.
        let (x, y, w, h, _) = geometria_ajustada_moldura(
            -8.0, 0.0, 944.0, 1000.0, &areas, 16.0, 40.0, 8.0)
            .unwrap();
        assert_eq!((x, y, w, h), (-8.0, 0.0, 944.0, 1000.0));
        // Interno do tamanho da work area: externo nao cabe,
        // interno encolhe pela moldura (menos tolerancia).
        let (x, _, w, _, _) = geometria_ajustada_moldura(
            0.0, 0.0, 1920.0, 800.0, &areas, 16.0, 40.0, 8.0)
            .unwrap();
        assert!(x + w + 16.0 <= 1920.0 + 8.0);
        // Moldura invisivel passa 8px de cada lado (snap):
        // interno cheio com x=-8 e o encaixe correto.
        assert_eq!((x, w), (-8.0, 1920.0));
    }

    #[test]
    fn reconciliacao_mouse_fila_cheia_23() {
        // Apertado sem relogio: liga relogio e sincroniza.
        assert_eq!(decidir_reconciliacao_mouse(true, false, Some(true)),
            (true, true));
        // Fisico solto: relogio p/ vigia, sem apertou falso.
        assert_eq!(decidir_reconciliacao_mouse(true, false, Some(false)),
            (true, false));
        // Solto com relogio: sincroniza o soltar perdido.
        assert_eq!(decidir_reconciliacao_mouse(false, true, Some(false)),
            (false, true));
        assert_eq!(decidir_reconciliacao_mouse(true, true, Some(true)),
            (false, false));
    }

    #[test]
    fn mencao_exibir_cancela_resumo_33() {
        let t0 = std::time::Instant::now();
        let mut estado = MencoesBackoff {
            ultima_exibicao: Some(t0),
            nivel: 1,
            suprimidas: 3,
            resumo_agendado: true,
            geracao: 7,
        };
        // Intervalo vencido: exibe, dobra suprimidas e cancela
        // o resumo (geracao troca p/ thread velha nao disparar).
        let depois = t0 + std::time::Duration::from_secs(10);
        assert!(matches!(decidir_mencao(&mut estado, depois),
            DecisaoMencao::Exibir));
        assert_eq!(estado.suprimidas, 0);
        assert!(!estado.resumo_agendado);
        assert_eq!(estado.geracao, 8);
    }

    #[test]
    fn texto_exibicao_sem_bidi_33_34() {
        assert_eq!(
            sanitizar_texto_exibicao("oi\u{202e}gnp\n\u{200b} mundo", 80),
            "oi gnp mundo");
        assert_eq!(sanitizar_texto_exibicao("\u{2066}\u{1b}[31m", 80),
            "[31m");
    }

    #[test]
    fn status_verificacao_codigos_30() {
        assert_eq!(StatusVerificacao::RateLimit.codigo(), "rate-limit");
        assert_eq!(StatusVerificacao::Falha.codigo(), "falha");
        assert_eq!(StatusVerificacao::Adiada.codigo(), "adiada");
        // Item 23 (2.38.0): codigos honestos -- o antigo
        // "pendente" misturava oferta adiada sem download com
        // baixada aguardando instalar, e o rate-limit de 5s
        // da tela local dizia "alguns minutos".
        assert_eq!(StatusVerificacao::RateLimitCurto.codigo(),
            "rate-limit-curto");
        assert_eq!(StatusVerificacao::AguardandoAviso.codigo(),
            "aguardando-aviso");
        assert_eq!(StatusVerificacao::BaixadaAguardando.codigo(),
            "baixada-aguardando");
        assert_eq!(StatusVerificacao::BaixadaAguardandoVoz.codigo(),
            "baixada-aguardando-voz");
        assert_eq!(StatusVerificacao::SemAtualizacao.codigo(),
            "sem-atualizacao");
        assert_eq!(StatusVerificacao::Instalando.codigo(),
            "instalando");
        assert_eq!(StatusVerificacao::JaAberta.codigo(),
            "ja-aberta");
    }

    #[test]
    fn progresso_download_clamp_e_cancelar_14() {
        // Item 14 (2.38.0): progresso nunca passa de 100%
        // (total menor que o baixado em redirect/resume) e
        // total desconhecido nao inventa porcentagem.
        assert_eq!(progresso_download_pct(0, 0), 0);
        assert_eq!(progresso_download_pct(50, 0), 0);
        assert_eq!(progresso_download_pct(0, 200), 0);
        assert_eq!(progresso_download_pct(50, 200), 25);
        assert_eq!(progresso_download_pct(200, 200), 100);
        assert_eq!(progresso_download_pct(300, 200), 100);
        assert_eq!(progresso_download_pct(u64::MAX, 200), 100);
        // Sem download em andamento, cancelar nao arma nada
        // (o proximo download nao nasce cancelado).
        assert!(!cancelar_download_atualizacao());
    }

    #[test]
    fn titulo_sujo_e_configuracoes_3_5() {
        // Item 5 (2.38.0): o contrato do descarte le o titulo;
        // so o prefixo exato marca alteracao pendente.
        assert!(titulo_sujo("• FST — Configurações do aplicativo"));
        assert!(!titulo_sujo("FST — Configurações do aplicativo"));
        assert!(!titulo_sujo("FST - Discord caseiro"));
        assert!(!titulo_sujo(""));
        // Item 3 (2.38.0): --configuracoes pede a janela de
        // Configuracoes e vence o --minimized na segunda
        // abertura (pedido explicito nao fica escondido).
        let v = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(abertura_pede_configuracoes(&v(&["--configuracoes"])));
        assert!(!abertura_pede_configuracoes(&v(&["--minimized"])));
        assert!(!abertura_pede_configuracoes(&v(&[])));
        assert!(segunda_abertura_deve_mostrar(
            &v(&["--minimized", "--configuracoes"])));
        // O sinal da tela local nao vaza segredo no log de args.
        let limpo = sanitizar_args_log(&v(&["--configuracoes"]));
        assert!(limpo.contains("--configuracoes"));
    }

    #[test]
    fn suspensao_contribuicao_por_janela_11() {
        let mut estado = EstadoSuspensao {
            suspenso: false,
            geracao: 0,
            main_ate: None,
            config_ate: None,
            main_desde: None,
            config_desde: None,
            main_bloqueado_ate: None,
            config_bloqueado_ate: None,
            pendente_main: None,
            pendente_config: Some((true, 5)),
            maior_gen_pedido: 5,
            aplicada_gen: 0,
            aplicando_gen: None,
            resultado: None,
            ultimo_aplicado: None,
            fichas: 20.0,
            fichas_ultimo: None,
            vigia_iniciado: false,
            trabalhador_iniciado: false,
        };
        let prazo = std::time::Instant::now()
            + std::time::Duration::from_secs(180);
        estado.definir_contribuicao("config", Some(prazo));
        assert!(estado.desejado_suspenso());
        // Limpar a main nao derruba a contribuicao da config.
        estado.definir_contribuicao("main", None);
        assert!(estado.desejado_suspenso());
        // Cancelar pendente marca aplicada (quem esperava
        // acorda) e ele nao aplica depois (item 4).
        estado.cancelar_pendente("config");
        assert_eq!(estado.pendente_config, None);
        assert_eq!(estado.aplicada_gen, 5);
    }

    #[test]
    fn frente_b_reposicao_fora_da_tela_7() {
        let areas = [(0.0, 0.0, 1920.0, 1040.0)];
        // Monitor que saiu: janela inteira fora -> centro da
        // area principal.
        let (x, y, w, h) = reposicao_janela_fora_da_tela(
            3000.0, 200.0, 800.0, 600.0, &areas).unwrap();
        assert_eq!((w, h), (800.0, 600.0));
        assert!(x >= 0.0 && x + w <= 1920.0);
        assert!(y >= 0.0 && y + h <= 1040.0);
        // Parcialmente fora com intersecao suficiente
        // (220x140 visiveis, acima do limiar 160x80): clamp
        // p/ caber inteira. Com 1800.0 so 120px ficavam
        // visiveis e o helper devolvia o centro — o teste
        // nasceu errado e derrubou a tag v2.38.0 (#131).
        let (x, y, _, _) = reposicao_janela_fora_da_tela(
            1700.0, 900.0, 800.0, 600.0, &areas).unwrap();
        assert_eq!((x, y), (1120.0, 440.0));
        // Intersecao pequena demais (120px): centro da area.
        let (x, y, _, _) = reposicao_janela_fora_da_tela(
            1800.0, 900.0, 800.0, 600.0, &areas).unwrap();
        assert_eq!((x, y), (560.0, 220.0));
        // Ja dentro: nao mexe.
        let (x, y, w, h) = reposicao_janela_fora_da_tela(
            100.0, 100.0, 800.0, 600.0, &areas).unwrap();
        assert_eq!((x, y, w, h), (100.0, 100.0, 800.0, 600.0));
        // Sem areas legiveis: nao condena.
        assert!(reposicao_janela_fora_da_tela(
            3000.0, 0.0, 800.0, 600.0, &[]).is_none());
    }

    #[test]
    fn frente_b_ptt_pagina_confirmacao_9_18() {
        // Confirmado igual: nao reenvia.
        assert!(!decidir_reenvio_ptt_pagina(
            false, Some(false), 0, None));
        // Desejado sem confirmacao: envia ja.
        assert!(decidir_reenvio_ptt_pagina(
            true, None, 0, None));
        // Soltou perdido (confirmado apertado, desejado
        // solto): reenvia apos a espera.
        assert!(!decidir_reenvio_ptt_pagina(
            false, Some(true), 1, Some(100)));
        assert!(decidir_reenvio_ptt_pagina(
            false, Some(true), 1, Some(10_000)));
        // Teto de tentativas: desiste ate reconciliar.
        assert!(!decidir_reenvio_ptt_pagina(
            false, Some(true), PTT_PAGINA_TETO_TENTATIVAS,
            Some(60_000)));
        // Espera dobra com teto.
        assert_eq!(espera_reenvio_ptt_pagina(0), 300);
        assert_eq!(espera_reenvio_ptt_pagina(1), 600);
        assert_eq!(espera_reenvio_ptt_pagina(99), 4800);
        // Combinado: soltar uma fonte mantem a outra (18).
        assert!(ptt_combinado(true, false));
        assert!(ptt_combinado(false, true));
        assert!(!ptt_combinado(false, false));
    }

    #[test]
    fn frente_b_atalho_reversao_e_duplicado_20() {
        // Novo ocupado sem fallback: reverte p/ anterior.
        assert_eq!(
            decidir_reversao_atalho("F9", "F10", Some(1), &[], true),
            Some("F10".to_string()));
        // Sem anterior: limpa em vez de gravar morto.
        assert_eq!(
            decidir_reversao_atalho("F9", "", None, &[], true),
            Some(String::new()));
        // Abertura (sem antigo): mantem p/ tentar de novo.
        assert_eq!(
            decidir_reversao_atalho("F9", "", None, &[], false),
            None);
        // Mesmo texto (restauracao): nao reverte.
        assert_eq!(
            decidir_reversao_atalho("F9", "F9", Some(1), &[], true),
            None);
        // Anterior ja pego por outra funcao: nao duplica.
        assert_eq!(
            decidir_reversao_atalho("F9", "F10", Some(1), &[1], true),
            None);
        // Duplicado detectado entre funcoes, vazio nao conta.
        assert!(atalho_duplicado("F9", "F9", "").is_some());
        assert!(atalho_duplicado("F9", "", "F10").is_none());
        assert!(atalho_duplicado("", "", "").is_none());
    }

    #[test]
    fn frente_b_numpad_equal_vk_31() {
        assert_eq!(vk_do_codigo_tecla("NumpadEqual"), Some(0x92));
    }

    #[test]
    fn frente_b_uso_na_abertura_33() {
        // Lendo focada sem input ha 16s/60s: uso, nao
        // reesconde.
        assert!(uso_na_abertura(false, false, true, Some(16)));
        assert!(uso_na_abertura(false, false, true, Some(60)));
        // Focada e idle alem de 120s: intocada, reesconde.
        assert!(!uso_na_abertura(false, false, true, Some(121)));
        // Input em outro programa sem foco: nao e uso dela.
        assert!(!uso_na_abertura(false, false, false, Some(5)));
        // Marcador/flag valem sozinhos.
        assert!(uso_na_abertura(false, true, false, None));
        assert!(uso_na_abertura(true, false, false, None));
    }

    #[test]
    fn frente_b_vigia_nomes_e_remetente_34() {
        let a = nomes_vigia("C:\\Apps\\FST\\fst-desktop.exe");
        let b = nomes_vigia("c:/apps/fst/fst-desktop.exe");
        assert_eq!(a, b);
        let c = nomes_vigia("C:\\Outro\\fst-desktop.exe");
        assert_ne!(a, c);
        assert!(a.0.starts_with("FstTaskbarWatcher-"));
        // Remetente: outra instancia do mesmo exe passa;
        // proprio/zero/outra imagem nao.
        assert!(remetente_vigia_valido(200, 100, Some(true)));
        assert!(!remetente_vigia_valido(100, 100, Some(true)));
        assert!(!remetente_vigia_valido(0, 100, Some(true)));
        assert!(!remetente_vigia_valido(200, 100, Some(false)));
        assert!(!remetente_vigia_valido(200, 100, None));
    }

    #[test]
    fn frente_c_download_bytes_e_gesto_10_11() {
        // Orcamento de bytes: minuto e sessao.
        let mib = 1024 * 1024;
        let eventos = vec![(1u64, 1000u64, 200 * mib)];
        assert!(download_bytes_cabe(&eventos, 200 * mib, 1000, 16 * mib));
        assert!(!download_bytes_cabe(&eventos, 200 * mib, 1000, 100 * mib));
        // Evento fora do minuto nao conta no minuto, mas a
        // sessao continua contando.
        assert!(download_bytes_cabe(&eventos, 200 * mib, 2000, 100 * mib));
        assert!(!download_bytes_cabe(
            &[], DOWNLOAD_BYTES_SESSAO, 1000, 1));
        // Reserva: data: pelo tamanho, blob/http estimativa.
        let data: tauri::Url =
            "data:text/plain;base64,QUJD".parse().unwrap();
        assert!(reserva_bytes_download(&data) <= 64);
        let blob: tauri::Url =
            "blob:https://exemplo.com/abc".parse().unwrap();
        assert_eq!(reserva_bytes_download(&blob),
            DOWNLOAD_RESERVA_ESTIMADA);
    }

    #[test]
    fn frente_c_externo_sem_gesto_17() {
        let mut estado = EstadoExternos {
            com_gesto: Vec::new(), sem_gesto: Vec::new(),
            sem_gesto_sessao: 0, bloqueado_ate: 0,
            recusas_seguidas: 0,
        };
        // Sem gesto: 2/min, depois backoff.
        assert!(externo_decidir(&mut estado, 1000, false));
        assert!(externo_decidir(&mut estado, 1001, false));
        assert!(!externo_decidir(&mut estado, 1002, false));
        assert!(estado.bloqueado_ate > 1002);
        // Com gesto nao e afetado pelo bloqueio sem gesto.
        assert!(externo_decidir(&mut estado, 1003, true));
        // Teto de sessao sem gesto.
        estado.bloqueado_ate = 0;
        estado.sem_gesto.clear();
        estado.sem_gesto_sessao = EXTERNO_SEM_GESTO_SESSAO;
        assert!(!externo_decidir(&mut estado, 5000, false));
    }

    #[test]
    fn frente_c_suspensao_teto_continuo_12() {
        let desde = std::time::Instant::now();
        let prazo = prazo_suspensao(desde, desde).unwrap();
        assert_eq!(prazo.duration_since(desde).as_secs(),
            ATALHOS_SUSPENSAO_TETO_SECS);
        // Perto do teto continuo, renovacao nao passa dele.
        let quase = desde + std::time::Duration::from_secs(
            SUSPENSAO_TETO_CONTINUO_SECS - 10);
        let prazo = prazo_suspensao(quase, desde).unwrap();
        assert_eq!(prazo.duration_since(desde).as_secs(),
            SUSPENSAO_TETO_CONTINUO_SECS);
        // No teto: sem prazo (vigia restaura + resfriamento).
        let no_teto = desde + std::time::Duration::from_secs(
            SUSPENSAO_TETO_CONTINUO_SECS);
        assert!(prazo_suspensao(no_teto, desde).is_none());
    }

    #[test]
    fn frente_c_presenca_sessao_e_rate_15_41() {
        let saida = "\"LostArk.exe\",\"100\",\"Console\",\"1\",\"1.000 K\",\"Running\",\"PC\\\\rafael\",\"0:00:01\",\"Lost Ark\"\n\
                     \"RustClient.exe\",\"200\",\"RDP-Tcp#1\",\"2\",\"1.000 K\",\"Running\",\"PC\\\\outro\",\"0:00:01\",\"Rust, o jogo\"\n\
                     \"dota2.exe\",\"300\",\"Console\",\"1\",\"1.000 K\",\"Running\",\"PC\\\\rafael\",\"0:00:01\",\"Dota\"\n\
                     \"sem-sessao.exe\",\"400\"";
        assert_eq!(processos_da_sessao(saida, 1),
            vec!["lostark.exe".to_string(), "dota2.exe".to_string()]);
        assert_eq!(processos_da_sessao(saida, 2),
            vec!["rustclient.exe".to_string()]);
        let agora = std::time::Instant::now();
        assert!(rechecagem_presenca_aceita(None, agora, false));
        assert!(!rechecagem_presenca_aceita(Some(agora), agora, false));
        assert!(rechecagem_presenca_aceita(Some(agora), agora, true));
        let depois = agora + std::time::Duration::from_secs(
            PRESENCA_RECHECAGEM_MIN_SECS);
        assert!(rechecagem_presenca_aceita(Some(agora), depois, false));
    }

    #[test]
    fn frente_c_autostart_tipo_30() {
        // Expansao %VAR% pura.
        assert_eq!(expandir_variaveis_ambiente(
            "\"%APPDATA%\\\\FST\\\\fst.exe\" --minimized",
            |n| (n == "APPDATA").then(|| "C:\\\\Users\\\\x".to_string())),
            "\"C:\\\\Users\\\\x\\\\FST\\\\fst.exe\" --minimized");
        assert_eq!(expandir_variaveis_ambiente("%NADA%\\\\a", |_| None),
            "%NADA%\\\\a");
        // Manual EXPAND_SZ atual nao e velha; manual nao-atual
        // nao e apagavel (vai p/ manuais_nao_atuais).
        let entradas = EntradasAutostart { lista: vec![
            EntradaAutostart { hive: "HKCU", nome: "FST",
                comando: "\"C:\\\\FST\\\\fst.exe\" --minimized".into(),
                tipo: REG_EXPAND_SZ_TIPO },
            EntradaAutostart { hive: "HKCU", nome: "fst-desktop",
                comando: "\"C:\\\\Velho\\\\fst.exe\" --minimized".into(),
                tipo: REG_EXPAND_SZ_TIPO },
            EntradaAutostart { hive: "HKLM", nome: "FST",
                comando: String::new(), tipo: 3 },
        ]};
        assert!(entradas.tem_atual("C:\\\\FST\\\\fst.exe"));
        assert!(entradas.velhas("C:\\\\FST\\\\fst.exe").is_empty());
        assert_eq!(
            entradas.manuais_nao_atuais("C:\\\\FST\\\\fst.exe").len(), 2);
        let aviso = divergencia_autostart(
            true, Some(true), &entradas, "C:\\\\FST\\\\fst.exe")
            .expect("aviso manual");
        assert!(aviso.contains("manual"));
        assert!(aviso.contains("preservei"));
    }

    #[test]
    fn frente_c_log_coalesce_e_mascara_37_38() {
        let agora = std::time::Instant::now();
        let mut estado = EstadoLogCoalescido {
            recentes: Vec::new(), fichas: 2.0,
            ultimo_refill: Some(agora), suprimidas_rate: 0,
        };
        assert!(decidir_linha_log(&mut estado, "entrou em voz", agora)
            .is_some());
        // Repetida e alternada dentro da janela: suprimidas.
        assert!(decidir_linha_log(&mut estado, "entrou em voz", agora)
            .is_none());
        assert!(decidir_linha_log(&mut estado, "saiu de voz", agora)
            .is_some());
        assert!(decidir_linha_log(&mut estado, "entrou em voz", agora)
            .is_none());
        // Linha distinta sem ficha: rate suprime com contagem.
        assert!(decidir_linha_log(&mut estado, "outra coisa", agora)
            .is_none());
        assert_eq!(estado.suprimidas_rate, 1);
        // Mascaras: tunel e caminho pessoal.
        let mascarado = mascarar_log(
            "capability p/ https://palavra-secreta-abc.trycloudflare.com \
             destino C:\\\\Users\\\\rafael\\\\Downloads\\\\foto.png");
        assert!(!mascarado.contains("palavra-secreta"));
        assert!(mascarado.contains("***.trycloudflare.com"));
        assert!(!mascarado.contains("rafael"));
        assert!(mascarado.contains("Downloads"));
        // Caminho normal (barra simples) idem.
        let normal = mascarar_log(
            "destino C:\\Users\\rafael\\Downloads\\foto.png");
        assert!(!normal.contains("rafael"));
        assert!(normal.contains("Downloads"));
    }

    #[test]
    fn v24012_cauda_log_diagnostico_mascarada_com_teto() {
        let dir = std::env::temp_dir().join(format!(
            "fst-diag-log-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos()).unwrap_or(0)));
        std::fs::create_dir_all(&dir).unwrap();
        // Ausente = vazio, sem erro.
        assert_eq!(ler_cauda_log_dir(&dir), "");
        std::fs::write(dir.join("fst-desktop.log.1"),
            "linha antiga\n").unwrap();
        let mut atual = String::new();
        for i in 0..600 {
            atual.push_str(&format!(
                "linha {i} https://segredo-{i}.trycloudflare.com\n"));
        }
        std::fs::write(dir.join("fst-desktop.log"), atual).unwrap();
        let cauda = ler_cauda_log_dir(&dir);
        assert!(!cauda.contains("segredo-"));
        assert!(cauda.contains("***.trycloudflare.com"));
        assert!(cauda.lines().count() <= 400);
        assert!(cauda.contains("linha 599"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn frente_c_download_conferido_nome_pasta_39_40_42() {
        let t0 = std::time::SystemTime::UNIX_EPOCH;
        let t1 = t0 + std::time::Duration::from_secs(1);
        // Placeholder intacto nao e arquivo conferido.
        assert!(!arquivo_download_conferido(0, Some(t0), Some(t0)));
        assert!(!arquivo_download_conferido(0, None, Some(t0)));
        // Vazio reescrito e conteudo real passam.
        assert!(arquivo_download_conferido(0, Some(t1), Some(t0)));
        assert!(arquivo_download_conferido(10, Some(t0), Some(t0)));
        // Nome: zero-width/bidi fora, curto.
        let nome = nome_download_exibicao(
            "foto\u{200b}\u{202e}gnp.exe");
        assert!(!nome.contains('\u{200b}'));
        assert!(!nome.contains('\u{202e}'));
        let longo = nome_download_exibicao(&"a".repeat(500));
        assert!(longo.chars().count() <= 120);
        assert_eq!(texto_pasta_download("downloads"),
            "na pasta de downloads");
        assert!(texto_pasta_download("configuracao")
            .contains("configuração"));
        assert!(texto_pasta_download("atual").contains("atual"));
    }

    #[test]
    fn frente_c_health_json_e_custo_comando_44_45() {
        assert!(corpo_health_ok("{\"status\":\"ok\"}"));
        assert!(corpo_health_ok(" { \"status\" : \"ok\" } "));
        assert!(!corpo_health_ok("{\"status\":\"o k\"}"));
        assert!(!corpo_health_ok("{\"status\":\"ok\",\"x\":1}"));
        assert!(!corpo_health_ok("{\"status\":true}"));
        assert!(!corpo_health_ok("ok"));
        // Todo comando conhecido tem custo; escrita pesa mais.
        for comando in ["get_config", "save_config", "connect",
            "set_global_shortcuts", "set_game_presence",
            "set_voice_state", "verificar_atualizacao_agora",
            "avisar_bandeja", "suspender_atalhos_globais",
            "confirmar_ptt_pagina", "registrar_gesto_usuario"]
        {
            assert!(custo_comando_ipc(comando) > 0.0, "{comando}");
        }
        assert!(custo_comando_ipc("save_config")
            > custo_comando_ipc("get_config"));
    }

    #[test]
    fn v240_vk_acelerador_sem_combo_nem_reservada() {
        assert_eq!(vk_do_acelerador("V"), Some(0x56));
        assert_eq!(vk_do_acelerador("v"), Some(0x56));
        assert_eq!(vk_do_acelerador("F9"), Some(0x78));
        assert_eq!(vk_do_acelerador("Num1"), Some(0x61));
        assert_eq!(vk_do_acelerador("Delete"), Some(0x2E));
        for recusado in ["Ctrl+V", "Space", "Enter", "Tab",
            "Escape", "CapsLock", "NumpadEqual", "ArrowUp",
            "Home", "Insert", "F25", ""] {
            assert_eq!(vk_do_acelerador(recusado), None,
                "{recusado}");
        }
        // Enter x NumpadEnter colidem por VK (item 13).
        assert!(atalho_duplicado("Enter", "NumpadEnter", "")
            .is_some());
    }

    #[test]
    fn v240_timestamp_token_mascara() {
        assert_eq!(timestamp_legivel(0), "1970-01-01 00:00:00 UTC");
        assert_eq!(timestamp_legivel(1767225600),
            "2026-01-01 00:00:00 UTC");
        let token = token_sessao();
        assert_eq!(token.len(), 64);
        let corpo = tauri::ipc::InvokeBody::Json(
            serde_json::json!({ "__fstToken": token }));
        assert!(token_ipc_ok(&corpo, token));
        let sem = tauri::ipc::InvokeBody::Json(
            serde_json::json!({}));
        assert!(!token_ipc_ok(&sem, token));
        let errado = tauri::ipc::InvokeBody::Json(
            serde_json::json!({ "__fstToken": "errado" }));
        assert!(!token_ipc_ok(&errado, token));
        // Unicode que encolhe no lowercase nao vaza tunel.
        let mascarado = mascarar_log(
            "https://\u{130}abc-def-ghi.trycloudflare.com/x");
        assert!(!mascarado.contains("abc-def-ghi"), "{mascarado}");
    }

    #[test]
    fn v24010_icone_bandeja_mute_deafen() {
        let base = vec![10u8, 20, 30, 255].repeat(64 * 64);
        // Sem mute/deafen: intacto.
        assert_eq!(icone_bandeja_com_estado(
            &base, 64, 64, Some(false), Some(false)), base);
        assert_eq!(icone_bandeja_com_estado(
            &base, 64, 64, None, None), base);
        let px = |img: &[u8], x: usize, y: usize| {
            let i = (y * 64 + x) * 4;
            [img[i], img[i + 1], img[i + 2], img[i + 3]]
        };
        // Mutado: selo vermelho no canto inferior direito,
        // desenho/risco branco, resto do icone intacto.
        let mudo = icone_bandeja_com_estado(
            &base, 64, 64, Some(true), Some(false));
        assert_eq!(px(&mudo, 2, 2), [10, 20, 30, 255]);
        let vermelhos = mudo.chunks_exact(4)
            .filter(|p| *p == [237, 66, 69, 255]).count();
        let brancos = mudo.chunks_exact(4)
            .filter(|p| *p == [255, 255, 255, 255]).count();
        assert!(vermelhos > 200, "vermelhos={vermelhos}");
        assert!(brancos > 100, "brancos={brancos}");
        // Ensurdecido manda sobre mutado e difere do mudo.
        let surdo = icone_bandeja_com_estado(
            &base, 64, 64, Some(true), Some(true));
        assert_ne!(surdo, mudo);
        assert_eq!(surdo, icone_bandeja_com_estado(
            &base, 64, 64, Some(false), Some(true)));
        // Icone pequeno demais nao quebra nem altera.
        let mini = vec![1u8, 2, 3, 255].repeat(8 * 8);
        assert_eq!(icone_bandeja_com_estado(
            &mini, 8, 8, Some(true), None), mini);
    }
}
