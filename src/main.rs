//! FST v2 — Discord caseiro (Fracos e sem talento)
//!
//! Servidor em Rust (Axum + WebSocket):
//!   * interface web embutida no binário (web/index.html, app.js, style.css,
//!     logo.png, manifest/ícones/service worker do PWA instalável)
//!   * chat em tempo real com persistência atômica em data.json
//!   * presença, canais de texto/voz, sinalização WebRTC (malha P2P)
//!   * estado autoritativo do "YouTube juntos" (sincronizado para todos)
//!
//! Variáveis de ambiente (nenhuma é obrigatória):
//!   FST_PORT      porta (padrão 3000), escuta em 0.0.0.0
//!   FST_SENHA     senha do servidor (se definida, é exigida na entrada)
//!   FST_TURN_URL / FST_TURN_USER / FST_TURN_PASS   servidor TURN opcional
//!   FST_DATA_FILE caminho do data.json (padrão: data.json na pasta atual)
//!   FST_DONO_SENHA senha de dono (sem ela, ninguém é dono e nada muda)
//!   FST_UPLOADS_DIR pasta dos anexos/fotos (padrão: uploads/ ao lado do data.json)
//!
//! Rodar: `cargo run --release`  ->  http://localhost:3000

use axum::{
    body::Bytes,
    extract::{
        ws::{Message as WsMessage, WebSocket, WebSocketUpgrade},
        ConnectInfo, DefaultBodyLimit, Path, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    net::{IpAddr, SocketAddr},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{broadcast, mpsc, Mutex, Notify};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Constantes / limites
// ---------------------------------------------------------------------------

const MAX_NAME: usize = 32;
const MAX_MESSAGE: usize = 2000;
const MAX_CHANNEL_NAME: usize = 32;
const MAX_CHANNELS: usize = 50;
const MAX_HISTORY_PER_CHANNEL: usize = 500;
const MAX_WS_BYTES: usize = 256 * 1024;
const MAX_YT_QUEUE: usize = 50;
const MAX_REACTIONS_PER_MESSAGE: usize = 20;
const MAX_PINS_PER_CHANNEL: usize = 50;
const MAX_WATCHING: usize = 20;
const MAX_REPLY_QUOTE: usize = 140;
const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024; // anexo: 10 MB
const MAX_AVATAR_BYTES: usize = 1024 * 1024; // foto de perfil: 1 MB
const MAX_ACTIVITY: usize = 60;
const MAX_DM_PER_CONVERSATION: usize = 500;
const MAX_DM_CONVERSATIONS: usize = 500;
const MAX_UPLOADS_PER_MINUTE: usize = 20;
const SOUNDBOARD_COOLDOWN_MS: i64 = 2000;
const SOUNDBOARD_ROOM_MAX: usize = 12; // por sala, em 10 segundos
const SOUNDBOARD_IDS: [&str; 8] = [
    "buzina", "palmas", "vaia", "sininho", "erro", "tambor", "apito", "risada",
];
const MAX_OWNER_LOG: usize = 200; // teto do registro de ações do dono
const KICK_MINUTES: i64 = 30; // expulsão: tempo sem poder voltar
const MAX_BAN_REASON: usize = 200;
/// Janela em que erros de senha acumulam; erro mais velho que isso não
/// conta mais (quem erra a senha uma vez por semana nunca é bloqueado).
const AUTH_WINDOW_MS: i64 = 15 * 60 * 1000;
/// Código pessoal por apelido (opcional): tamanho aceito e custo do hash.
const MIN_PIN_LEN: usize = 4;
const MAX_PIN_LEN: usize = 64;
const PIN_HASH_ITERATIONS: u32 = 20_000;
/// Painel do admin: aviso geral, senhas trocadas pela tela e backup.
const MAX_ANNOUNCEMENT: usize = 500;
const MIN_PANEL_PASSWORD: usize = 6;
const MAX_PANEL_PASSWORD: usize = 128;
const BACKUP_TOKEN_TTL_MS: i64 = 5 * 60 * 1000;
/// Cargos (só visual/organização, sem permissões) e identidade do servidor.
const MAX_ROLES: usize = 50;
const MAX_ROLE_NAME: usize = 24;
const MAX_SERVER_NAME: usize = 48;
const MAX_SERVER_SUBTITLE: usize = 80;
const MAX_WELCOME_MESSAGE: usize = 500;
const DEFAULT_WELCOME_MESSAGE: &str =
    "👋 {nome} entrou no FST pela primeira vez. Seja bem-vindo(a)!";
const DEFAULT_AFK_MINUTES: i64 = 60; // pedido do Rafael: mudo por 1 hora
/// Pacote 2.1.0: categorias, regras, perfil completo e prévia de live.
const MAX_CATEGORIES: usize = 30;
const MAX_CATEGORY_NAME: usize = 32;
const MAX_TOPIC: usize = 200;
const MAX_BIO: usize = 300;
const MAX_RULES: usize = 4000;
/// Prévia da transmissão: miniatura JPEG (data URL) pequena, no máximo
/// ~90 KB por quadro e um quadro a cada poucos segundos por transmissor.
const MAX_PREVIEW_BYTES: usize = 90 * 1024;
const PREVIEW_MIN_INTERVAL_MS: i64 = 2500;
const MIN_AFK_MINUTES: i64 = 1;
const MAX_AFK_MINUTES: i64 = 24 * 60;

// ---------------------------------------------------------------------------
// Modelos persistidos (data.json)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Channel {
    pub id: String,
    pub name: String,
    /// "text" ou "voice"
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub topic: String,
    /// sala de voz AFK (quem fica mudo tempo demais cai aqui)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub afk: bool,
    /// categoria onde o canal mora (None = sem categoria, como antes)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_id: Option<String>,
    /// ordem dentro da lista/categoria (menor primeiro; data antigo = 0
    /// para todos e a ordem atual é preservada na primeira subida)
    #[serde(default)]
    pub position: i64,
}

/// Categoria de canais (agrupa texto/voz na barra lateral; só o dono
/// cria/move/reordena). Data antigo abre sem nenhuma categoria.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ChannelCategory {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub position: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Reaction {
    pub emoji: String,
    #[serde(default)]
    pub users: Vec<String>, // user_ids estáveis
}

/// Citação da mensagem respondida (snapshot: sobrevive a edição/remoção
/// da original; o clique tenta rolar até ela se ainda existir).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplyRef {
    pub id: String,
    pub author: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub id: String,
    pub channel_id: String,
    pub author: String,
    /// id estável do autor (guardado no navegador dele) — permite editar/apagar
    #[serde(default)]
    pub author_id: String,
    pub content: String,
    /// epoch em milissegundos
    pub timestamp: i64,
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    /// mensagem que esta responde (campo novo; data.json antigo abre sem ele)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<ReplyRef>,
    /// anexo enviado junto (campo novo; data.json antigo abre sem ele)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<Attachment>,
    /// mensagem do sistema/servidor (boas-vindas): não é uma pessoa
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub system: bool,
}

/// Anexo de uma mensagem (snapshot dos metadados; o arquivo em si fica em
/// uploads/ com nome gerado pelo servidor — nunca o nome do cliente).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Attachment {
    pub id: String,
    pub name: String, // nome original (só para mostrar/baixar, escapado no cliente)
    pub size: u64,
    pub mime: String,
    /// "image" (mostra inline) ou "file" (cartão de download)
    pub kind: String,
    pub url: String, // /uploads/<id>
}

/// Registro de um arquivo guardado em uploads/ (persiste no data.json para
/// o anexo continuar servível depois de reiniciar o servidor).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadMeta {
    pub id: String,
    pub disk_name: String, // nome gerado: <uuid>.<ext> (avatars/ p/ foto)
    pub original_name: String,
    pub size: u64,
    pub mime: String,
    pub kind: String, // "image" | "file" | "avatar"
    #[serde(default)]
    pub uploader: String,
    #[serde(default)]
    pub created_at: i64,
}

/// Perfil por apelido (identidade é o apelido, sem conta — documentado).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar: Option<String>, // /uploads/<id>
    #[serde(default = "default_status")]
    pub status: String, // online | away | busy | invisible
    #[serde(default)]
    pub activity: String,
    /// Código pessoal do apelido (opcional): só o hash com salt, no
    /// formato v1$iterações$salt_hex$hash_hex — nunca o código em texto.
    /// NUNCA sai do servidor: profile_for_others apaga antes de enviar
    /// (welcome, profile_updated); quem precisa saber só recebe has_pin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_hash: Option<String>,
    /// banner do cartão de perfil (/uploads/<id>; None = fundo padrão)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub banner: Option<String>,
    /// bio curta do cartão de perfil
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub bio: String,
}
impl Default for Profile {
    fn default() -> Self {
        Profile {
            avatar: None,
            status: default_status(),
            activity: String::new(),
            pin_hash: None,
            banner: None,
            bio: String::new(),
        }
    }
}
fn default_status() -> String {
    "online".to_string()
}

/// Mensagem direta 1x1 (identidade por apelido: quem entrar com o apelido
/// vê a conversa — privacidade de conveniência, não segurança).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DmMessage {
    pub id: String,
    pub from: String,
    #[serde(default)]
    pub from_id: String,
    pub to: String,
    pub content: String,
    pub timestamp: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<Attachment>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DmConversation {
    /// apelidos dos dois lados (como foram digitados)
    #[serde(default)]
    pub participants: Vec<String>,
    #[serde(default)]
    pub messages: Vec<DmMessage>,
}

/// Banimento persistido: vale para o par apelido (sem caixa) + user_id.
/// Identidade continua sendo conveniência: trocar de apelido ou limpar
/// os dados do navegador (novo user_id) contorna — documentado no README.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BanRecord {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub banned_by: String, // apelido do dono que baniu
    #[serde(default)]
    pub banned_at: i64, // epoch em milissegundos
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
}

/// Uma ação do dono no registro (só o dono recebe; teto MAX_OWNER_LOG).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OwnerLogEntry {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub timestamp: i64, // epoch em milissegundos
    #[serde(default)]
    pub actor: String, // apelido do dono
    #[serde(default)]
    pub actor_user_id: String,
    /// kick | ban | unban | server_mute | ... (a action do owner_action)
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub target_name: String,
    #[serde(default)]
    pub target_user_id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String, // motivo do ban, canal, sessões desconectadas...
}

/// Pessoa conhecida pelo servidor (entrou alguma vez). Alimenta a aba
/// Pessoas do painel do admin, inclusive para quem está offline.
/// Chave no mapa: apelido em minúsculas + "\n" + user_id.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct KnownUser {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub user_id: String,
    #[serde(default)]
    pub first_seen_at: i64,
    #[serde(default)]
    pub last_seen_at: i64,
}

/// Cargo: nome + cor, só visual/organização (NÃO é permissão).
/// Uma pessoa tem no máximo um cargo (user_roles: apelido minúsculo -> id).
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Role {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String, // #rrggbb validado no servidor
}

fn default_server_name() -> String { "FST".to_string() }
fn default_server_subtitle() -> String { "Fracos e sem talento".to_string() }
fn default_welcome_message() -> String { DEFAULT_WELCOME_MESSAGE.to_string() }
fn default_true() -> bool { true }
fn default_afk_minutes() -> i64 { DEFAULT_AFK_MINUTES }
fn default_rules_version() -> i64 { 1 }

/// Identidade e regras do servidor, editáveis no painel do admin.
/// Data.json antigo abre com os padrões (nome/ícone de sempre, boas-vindas
/// ligadas, AFK ligado em 60 minutos).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerSettings {
    #[serde(default = "default_server_name")]
    pub name: String,
    #[serde(default = "default_server_subtitle")]
    pub subtitle: String,
    /// /uploads/<id> do ícone enviado pelo dono (None = logo embutida)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default = "default_true")]
    pub welcome_enabled: bool,
    #[serde(default = "default_welcome_message")]
    pub welcome_message: String,
    /// canal de texto das boas-vindas (None = primeiro/#geral)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub welcome_channel_id: Option<String>,
    #[serde(default = "default_true")]
    pub afk_enabled: bool,
    #[serde(default = "default_afk_minutes")]
    pub afk_minutes: i64,
    /// sala de voz AFK (None = servidor cria/marca a sala "AFK")
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub afk_channel_id: Option<String>,
    /// regras do servidor (tela de aceite na primeira entrada)
    #[serde(default)]
    pub rules_enabled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rules_text: String,
    /// versão das regras: editar pedindo novo aceite sobe a versão e
    /// todo mundo (menos o dono) aceita de novo na próxima entrada
    #[serde(default = "default_rules_version")]
    pub rules_version: i64,
}
impl Default for ServerSettings {
    fn default() -> Self {
        ServerSettings {
            name: default_server_name(),
            subtitle: default_server_subtitle(),
            icon: None,
            welcome_enabled: true,
            welcome_message: default_welcome_message(),
            welcome_channel_id: None,
            afk_enabled: true,
            afk_minutes: DEFAULT_AFK_MINUTES,
            afk_channel_id: None,
            rules_enabled: false,
            rules_text: String::new(),
            rules_version: default_rules_version(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedData {
    #[serde(default)]
    channels: Vec<Channel>,
    #[serde(default)]
    messages: HashMap<String, Vec<ChatMessage>>,
    /// channel_id -> ids das mensagens fixadas, na ordem em que foram fixadas
    #[serde(default)]
    pins: HashMap<String, Vec<String>>,
    /// apelido (minúsculas) -> perfil (foto/status/atividade)
    #[serde(default)]
    profiles: HashMap<String, Profile>,
    /// chave do par ordenado (dm_key) -> conversa privada
    #[serde(default)]
    dms: HashMap<String, DmConversation>,
    /// id do upload -> metadados do arquivo em uploads/
    #[serde(default)]
    uploads: HashMap<String, UploadMeta>,
    /// banidos pelo dono (campo novo; data.json antigo abre sem ele)
    #[serde(default)]
    bans: Vec<BanRecord>,
    /// registro de ações do dono (campo novo; data.json antigo idem)
    #[serde(default)]
    owner_log: Vec<OwnerLogEntry>,
    /// pessoas que já entraram (painel do admin; data.json antigo abre
    /// sem ele e a lista é reconstruída de perfis/mensagens/banidos)
    #[serde(default)]
    known_users: HashMap<String, KnownUser>,
    /// senha de entrada definida no painel do admin: só hash com salt
    /// (mesmo formato do código pessoal). Se FST_SENHA estiver definida
    /// no .bat, ela manda na inicialização e este campo é ignorado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    server_password_hash: Option<String>,
    /// senha de dono definida no painel: idem, FST_DONO_SENHA manda.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    owner_password_hash: Option<String>,
    /// cargos criados pelo dono (só visual; data antigo abre sem)
    #[serde(default)]
    roles: Vec<Role>,
    /// apelido (minúsculas) -> id do cargo (um cargo por pessoa)
    #[serde(default)]
    user_roles: HashMap<String, String>,
    /// nome/ícone/boas-vindas/AFK editáveis no painel
    #[serde(default)]
    server: ServerSettings,
    /// categorias de canais (data antigo abre sem; lista plana como antes)
    #[serde(default)]
    categories: Vec<ChannelCategory>,
    /// apelido (minúsculas) -> versão das regras que a pessoa aceitou
    #[serde(default)]
    rules_accepted: HashMap<String, i64>,
}

// ---------------------------------------------------------------------------
// Estado em memória (presença, voz, YouTube)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct Presence {
    id: String,      // client_id da sessão (peerId no WebRTC)
    user_id: String, // id estável do navegador
    name: String,
    voice_channel: Option<String>,
    muted: bool,
    deafened: bool,
    camera: bool,
    screen: bool,
    /// client_ids de quem esta pessoa está assistindo (tela); o contador
    /// "AO VIVO" de cada transmissão é quantos têm o id dela aqui
    #[serde(default)]
    watching: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    avatar: Option<String>,
    #[serde(default = "default_status")]
    status: String,
    #[serde(default)]
    activity: String,
    #[serde(default)]
    is_owner: bool,
    /// mutado/ensurdecido pelo dono: o alvo não desfaz sozinho
    #[serde(default)]
    server_muted: bool,
    #[serde(default)]
    server_deafened: bool,
    /// cargo visual da pessoa (id em roles), se tiver
    #[serde(default, skip_serializing_if = "Option::is_none")]
    role_id: Option<String>,
    /// transmissor permite a miniatura de prévia da tela (padrão: sim;
    /// ele desliga nas configurações de tela se não quiser)
    #[serde(default = "default_true")]
    screen_preview: bool,
    /// primeira entrada conhecida deste apelido (cartão de perfil)
    #[serde(default)]
    member_since: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct YtItem {
    id: String, // id do item na fila
    video_id: String,
    added_by: String,
}

/// Estado autoritativo do YouTube juntos.
/// A posição "de verdade" é calculada a partir de position_secs + tempo
/// decorrido desde updated_at_ms quando playing=true.
#[derive(Debug, Clone, Serialize, Default)]
struct YtState {
    current: Option<YtItem>,
    queue: Vec<YtItem>,
    playing: bool,
    position_secs: f64,
    updated_at_ms: i64,
}

impl YtState {
    fn position_now(&self, now_ms: i64) -> f64 {
        if self.current.is_none() {
            return 0.0;
        }
        if self.playing {
            let elapsed = ((now_ms - self.updated_at_ms).max(0) as f64) / 1000.0;
            (self.position_secs + elapsed).max(0.0)
        } else {
            self.position_secs.max(0.0)
        }
    }

    /// JSON enviado aos clientes (posição já calculada + relógio do servidor).
    fn to_json(&self, now_ms: i64) -> serde_json::Value {
        serde_json::json!({
            "event": "yt_state",
            "current": self.current,
            "queue": self.queue,
            "playing": self.playing,
            "position_secs": self.position_now(now_ms),
            "server_time_ms": now_ms,
        })
    }

    fn set_current(&mut self, item: YtItem, start_secs: f64, now_ms: i64) {
        self.current = Some(item);
        self.playing = true;
        self.position_secs = start_secs.max(0.0);
        self.updated_at_ms = now_ms;
    }

    /// Avança para o próximo da fila (ou para, se a fila estiver vazia).
    fn advance(&mut self, now_ms: i64) {
        if self.queue.is_empty() {
            self.current = None;
            self.playing = false;
            self.position_secs = 0.0;
        } else {
            let next = self.queue.remove(0);
            self.current = Some(next);
            self.playing = true;
            self.position_secs = 0.0;
        }
        self.updated_at_ms = now_ms;
    }
}

struct ClientHandle {
    tx: mpsc::UnboundedSender<String>,
    presence: Presence,
    /// desde quando está mudo continuamente em voz (relógio do AFK);
    /// None = não está contando (desmutado, fora de voz ou já no AFK)
    muted_since_ms: Option<i64>,
    /// o dono expulsa/bane: a tarefa de envio acorda aqui e fecha o socket
    force_close: Arc<Notify>,
}

/// Credencial vigente (senha de entrada ou de dono). A origem importa:
/// "env" = veio do .bat (FST_SENHA/FST_DONO_SENHA) e manda na
/// inicialização — o painel avisa e não troca por cima; "panel" = foi
/// definida no painel do admin e fica guardada só como hash no
/// data.json. Sem credencial nenhuma, o comportamento é o de sempre.
#[derive(Debug, Clone)]
struct Credential {
    /// texto puro (só quando veio do ambiente) ou hash v1$... (painel)
    value: String,
    from_env: bool,
}
impl Credential {
    fn from_env(plain: String) -> Self {
        Credential { value: plain, from_env: true }
    }
    fn from_panel_hash(hash: String) -> Self {
        Credential { value: hash, from_env: false }
    }
    fn verify(&self, given: &str) -> bool {
        if self.from_env {
            const_time_eq(given, &self.value)
        } else {
            verify_pin_hash(&self.value, given)
        }
    }
    fn source(&self) -> &'static str {
        if self.from_env { "env" } else { "panel" }
    }
}

/// Escolhe a credencial vigente: ambiente manda; sem ambiente, vale o
/// hash salvo pelo painel; sem nenhum dos dois, não há credencial.
fn resolve_credential(env_plain: Option<String>, saved_hash: Option<String>) -> Option<Credential> {
    match env_plain.filter(|s| !s.is_empty()) {
        Some(plain) => Some(Credential::from_env(plain)),
        None => saved_hash
            .filter(|h| !h.is_empty())
            .map(Credential::from_panel_hash),
    }
}

fn valid_panel_password(raw: &str) -> bool {
    let n = raw.chars().count();
    (MIN_PANEL_PASSWORD..=MAX_PANEL_PASSWORD).contains(&n)
        && !raw.chars().any(|c| c.is_control())
}

fn sanitize_announcement(raw: &str) -> Option<String> {
    let text: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(MAX_ANNOUNCEMENT)
        .collect();
    let text = text.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

struct AppState {
    data: Mutex<PersistedData>,
    data_file: String,
    senha: Mutex<Option<Credential>>,
    dono_senha: Mutex<Option<Credential>>,
    started_at_ms: i64,
    /// tokens de backup de uso único (só dono gera; expiram em minutos)
    backup_tokens: std::sync::Mutex<HashMap<String, i64>>,
    uploads_dir: std::path::PathBuf,
    /// anti-spam de upload: chave (user_id ou apelido) -> instantes
    upload_log: Mutex<HashMap<String, Vec<i64>>>,
    /// cooldown do soundboard por client_id + teto por sala de voz
    soundboard_log: Mutex<HashMap<String, Vec<i64>>>,
    /// limite de tentativas de senha: chave escopo|IP|apelido -> erros
    /// (Mutex comum: seção curtíssima, nunca segurada através de await)
    auth_attempts: std::sync::Mutex<HashMap<String, AuthAttempts>>,
    /// expulsões temporárias (30 min, só em memória: reiniciar limpa)
    kicked: std::sync::Mutex<HashMap<String, KickRecord>>,
    /// sessões expulsas/banidas: qualquer evento delas fecha a conexão
    revoked_clients: std::sync::Mutex<HashSet<String>>,
    ice_servers: serde_json::Value,
    tx: broadcast::Sender<String>,
    clients: Mutex<HashMap<String, ClientHandle>>,
    yt: Mutex<YtState>,
}

type SharedState = Arc<AppState>;

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Validação / parsing (funções puras, testadas)
// ---------------------------------------------------------------------------

fn sanitize_name(raw: &str) -> Option<String> {
    let name: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    let name = name.trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn sanitize_channel_name(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .trim()
        .trim_start_matches('#')
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else if c.is_whitespace() {
                '-'
            } else {
                '\0'
            }
        })
        .filter(|c| *c != '\0')
        .take(MAX_CHANNEL_NAME)
        .collect();
    let cleaned = cleaned.trim_matches('-').to_string();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn valid_message_content(raw: &str) -> Option<String> {
    let content = raw.trim().to_string();
    if content.is_empty() || content.chars().count() > MAX_MESSAGE {
        None
    } else {
        Some(content)
    }
}

fn valid_user_id(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= 64
        && raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

fn valid_video_id(s: &str) -> bool {
    s.len() == 11
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// Extrai (video_id, posição inicial em segundos) de um link do YouTube.
/// Aceita: youtube.com/watch?v=, youtu.be/, /shorts/, /live/, /embed/,
/// music.youtube.com, com t=/start= (ex.: t=90, t=1m30s, t=1h2m3s)
/// e também o id puro de 11 caracteres.
fn parse_youtube_url(raw: &str) -> Option<(String, f64)> {
    let s = raw.trim();
    if valid_video_id(s) {
        return Some((s.to_string(), 0.0));
    }
    // posição inicial (?t=, &t=, ?start=)
    let mut start = 0.0f64;
    for key in ["?t=", "&t=", "#t=", "?start=", "&start="] {
        if let Some(pos) = s.find(key) {
            let rest = &s[pos + key.len()..];
            let token: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric())
                .collect();
            if let Some(secs) = parse_timestamp(&token) {
                start = secs;
                break;
            }
        }
    }
    // v= (watch)
    let vpos = s.find("?v=").or_else(|| s.find("&v="));
    if let Some(pos) = vpos {
        let rest = &s[pos + 3..];
        let id: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        if valid_video_id(&id) && (s.contains("youtube") || s.contains("youtu.be")) {
            return Some((id, start));
        }
    }
    // caminhos: youtu.be/ID, /shorts/ID, /live/ID, /embed/ID, /v/ID
    for marker in ["youtu.be/", "/shorts/", "/live/", "/embed/", "/v/"] {
        if let Some(pos) = s.find(marker) {
            let rest = &s[pos + marker.len()..];
            let id: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if valid_video_id(&id) {
                return Some((id, start));
            }
        }
    }
    None
}

/// "90" -> 90, "1m30s" -> 90, "1h2m3s" -> 3723, "2m" -> 120
fn parse_timestamp(token: &str) -> Option<f64> {
    if token.is_empty() {
        return None;
    }
    if let Ok(n) = token.parse::<f64>() {
        return if n >= 0.0 && n.is_finite() { Some(n) } else { None };
    }
    let mut total = 0.0f64;
    let mut num = String::new();
    let mut any = false;
    for c in token.chars() {
        if c.is_ascii_digit() {
            num.push(c);
        } else {
            let mult = match c {
                'h' => 3600.0,
                'm' => 60.0,
                's' => 1.0,
                _ => return None,
            };
            let v: f64 = num.parse().ok()?;
            total += v * mult;
            num.clear();
            any = true;
        }
    }
    if !num.is_empty() {
        // número solto no fim sem unidade: trata como segundos
        total += num.parse::<f64>().ok()?;
        any = true;
    }
    if any && total.is_finite() {
        Some(total)
    } else {
        None
    }
}

fn clamp_position(v: f64) -> Option<f64> {
    if v.is_finite() && (0.0..=86400.0).contains(&v) {
        Some(v)
    } else {
        None
    }
}

/// Monta a citação de resposta a partir da mensagem original (trecho cortado).
fn make_reply_ref(original: &ChatMessage) -> ReplyRef {
    let base = if original.content.is_empty() {
        match &original.attachment {
            Some(a) => format!("[anexo: {}]", a.name),
            None => String::new(),
        }
    } else {
        original.content.clone()
    };
    let mut content: String = base.chars().take(MAX_REPLY_QUOTE).collect();
    if base.chars().count() > MAX_REPLY_QUOTE {
        content.push('…');
    }
    ReplyRef {
        id: original.id.clone(),
        author: original.author.clone(),
        content,
    }
}

/// Fixa/desafixa: retorna true se mudou. Fixar de novo não duplica e
/// respeita o teto por canal.
fn toggle_pin(pins: &mut Vec<String>, message_id: &str, pin: bool) -> bool {
    if pin {
        if pins.iter().any(|id| id == message_id) || pins.len() >= MAX_PINS_PER_CHANNEL {
            return false;
        }
        pins.push(message_id.to_string());
        true
    } else {
        let before = pins.len();
        pins.retain(|id| id != message_id);
        pins.len() != before
    }
}

/// Remove dos pins do canal ids cuja mensagem não existe mais (apagada ou
/// fora do histórico guardado). Retorna true se mudou.
fn prune_pins(data: &mut PersistedData, channel_id: &str) -> bool {
    let existing: std::collections::HashSet<&str> = data
        .messages
        .get(channel_id)
        .map(|l| l.iter().map(|m| m.id.as_str()).collect())
        .unwrap_or_default();
    match data.pins.get_mut(channel_id) {
        Some(pins) => {
            let before = pins.len();
            pins.retain(|id| existing.contains(id.as_str()));
            pins.len() != before
        }
        None => false,
    }
}

// ---------------------------------------------------------------------------
// Uploads / perfil / DM / dono / soundboard (funções puras, testadas)
// ---------------------------------------------------------------------------

/// Extensão -> (mime canônico, kind). Só estes tipos entram, ponto final.
fn upload_type(ext: &str) -> Option<(&'static str, &'static str)> {
    Some(match ext {
        "png" => ("image/png", "image"),
        "jpg" | "jpeg" => ("image/jpeg", "image"),
        "gif" => ("image/gif", "image"),
        "webp" => ("image/webp", "image"),
        "pdf" => ("application/pdf", "file"),
        "zip" => ("application/zip", "file"),
        "txt" => ("text/plain", "file"),
        "mp3" => ("audio/mpeg", "file"),
        "mp4" => ("video/mp4", "file"),
        _ => return None,
    })
}

/// Content-Types aceitos por extensão (o navegador varia em zip/txt/mp3).
fn content_type_ok(ext: &str, given: &str) -> bool {
    let given = given.split(';').next().unwrap_or("").trim().to_lowercase();
    let accepted: &[&str] = match ext {
        "png" => &["image/png"],
        "jpg" | "jpeg" => &["image/jpeg", "image/jpg"],
        "gif" => &["image/gif"],
        "webp" => &["image/webp"],
        "pdf" => &["application/pdf"],
        "zip" => &["application/zip", "application/x-zip-compressed", "application/octet-stream"],
        "txt" => &["text/plain", "application/octet-stream"],
        "mp3" => &["audio/mpeg", "audio/mp3", "application/octet-stream"],
        "mp4" => &["video/mp4", "application/octet-stream"],
        _ => return false,
    };
    accepted.contains(&given.as_str())
}

/// Assinatura (magic bytes) confere com a extensão? Impede renomear um
/// executável para .png. txt: texto sem NUL.
fn magic_ok(ext: &str, b: &[u8]) -> bool {
    match ext {
        "png" => b.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
        "jpg" | "jpeg" => b.starts_with(&[0xFF, 0xD8, 0xFF]),
        "gif" => b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a"),
        "webp" => b.len() >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP",
        "pdf" => b.starts_with(b"%PDF-"),
        "zip" => b.starts_with(b"PK\x03\x04") || b.starts_with(b"PK\x05\x06") || b.starts_with(b"PK\x07\x08"),
        "mp3" => b.starts_with(b"ID3") || (b.len() >= 2 && b[0] == 0xFF && (b[1] & 0xE0) == 0xE0),
        "mp4" => b.len() >= 8 && &b[4..8] == b"ftyp",
        "txt" => !b.contains(&0),
        _ => false,
    }
}

fn file_extension(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").trim().to_lowercase()
}

/// Nome original só para exibição/download: sem caminho, sem controle,
/// com teto. NUNCA vira caminho no disco.
fn sanitize_original_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("arquivo");
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control())
        .take(120)
        .collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_string();
    if cleaned.is_empty() { "arquivo".to_string() } else { cleaned }
}

/// Valida um upload inteiro. Devolve (extensão, mime, kind) ou o erro
/// amigável para mostrar no cliente.
fn validate_upload(
    original_name: &str,
    content_type: &str,
    bytes: &[u8],
    avatar: bool,
) -> Result<(String, &'static str, &'static str), String> {
    let ext = file_extension(original_name);
    let (mime, kind) = upload_type(&ext).ok_or_else(|| {
        "Tipo de arquivo não permitido. Aceito: imagens (png, jpg, gif, webp), pdf, zip, txt, mp3 e mp4.".to_string()
    })?;
    if avatar && kind != "image" {
        return Err("A foto de perfil precisa ser uma imagem (png, jpg ou webp).".to_string());
    }
    if avatar && ext == "gif" {
        return Err("Foto de perfil não pode ser gif. Use png, jpg ou webp.".to_string());
    }
    let max = if avatar { MAX_AVATAR_BYTES } else { MAX_UPLOAD_BYTES };
    if bytes.is_empty() {
        return Err("Arquivo vazio.".to_string());
    }
    if bytes.len() > max {
        return Err(if avatar {
            "Foto muito grande (limite de 1 MB depois do recorte).".to_string()
        } else {
            "Arquivo muito grande (limite de 10 MB).".to_string()
        });
    }
    if !content_type_ok(&ext, content_type) {
        return Err("O tipo declarado não bate com a extensão do arquivo.".to_string());
    }
    if !magic_ok(&ext, bytes) {
        return Err("O conteúdo do arquivo não bate com a extensão dele.".to_string());
    }
    Ok((ext, mime, if avatar { "avatar" } else { kind }))
}

fn valid_status(s: &str) -> bool {
    matches!(s, "online" | "away" | "busy" | "invisible")
}

fn sanitize_activity(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_ACTIVITY)
        .collect::<String>()
        .trim()
        .to_string()
}

/// Chave da conversa DM: par de apelidos ordenado, sem caixa.
fn dm_key(a: &str, b: &str) -> String {
    let (a, b) = (a.trim().to_lowercase(), b.trim().to_lowercase());
    if a <= b { format!("{}\n{}", a, b) } else { format!("{}\n{}", b, a) }
}

/// Reação válida: o logo do FST ("fst-logo") ou um emoji curto, sem
/// espaços/HTML/controle (sequências ZWJ e tons de pele cabem em 16).
fn valid_reaction(emoji: &str) -> bool {
    if emoji == "fst-logo" {
        return true;
    }
    !emoji.is_empty()
        && emoji.chars().count() <= 16
        && emoji
            .chars()
            .all(|c| !c.is_control() && !c.is_whitespace() && c != '<' && c != '>' && c != '&' && c != '"' && c != '\'')
}

/// Comparação de senha sem vazar pelo tempo (o bastante para uso caseiro).
fn const_time_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = (a.len() ^ b.len()) as u8;
    for i in 0..a.len().max(b.len()) {
        diff |= a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0);
    }
    diff == 0
}

// ---------------------------------------------------------------------------
// Código pessoal por apelido (opcional)
//
// Quem define um código em Configurações -> Meu perfil passa a precisar
// dele para entrar com aquele apelido (hello e upload de foto/anexo).
// Apelido sem código continua entrando como sempre — ninguém é obrigado.
// Guardado só como hash com salt aleatório e muitas iterações de SHA-256
// (implementação própria abaixo: o projeto não tem crate de hash e não
// vale adicionar dependência só para isso; conferido contra os vetores
// oficiais do SHA-256 nos testes). Formato: v1$iterações$salt_hex$hash_hex.
// O dono pode remover o código de um apelido (resgate de quem esqueceu),
// com registro no log do dono.
// ---------------------------------------------------------------------------

fn valid_pin_code(code: &str) -> bool {
    let n = code.chars().count();
    (MIN_PIN_LEN..=MAX_PIN_LEN).contains(&n) && !code.chars().any(|c| c.is_control())
}

fn hex_encode(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

fn hex_decode(text: &str) -> Option<Vec<u8>> {
    if text.len() % 2 != 0 {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok())
        .collect()
}

/// SHA-256 (FIPS 180-4), implementação direta e testada por vetores.
fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_be_bytes());
    }
    out
}

fn pin_digest(salt: &[u8], code: &str, iterations: u32) -> [u8; 32] {
    let mut buf = Vec::with_capacity(salt.len() + code.len());
    buf.extend_from_slice(salt);
    buf.extend_from_slice(code.as_bytes());
    let mut digest = sha256(&buf);
    for _ in 1..iterations.max(1) {
        let mut next = Vec::with_capacity(salt.len() + digest.len());
        next.extend_from_slice(salt);
        next.extend_from_slice(&digest);
        digest = sha256(&next);
    }
    digest
}

/// Gera o registro guardado (salt novo a cada definição/troca).
fn make_pin_hash(code: &str) -> String {
    let salt = Uuid::new_v4().as_bytes().to_vec();
    let digest = pin_digest(&salt, code, PIN_HASH_ITERATIONS);
    format!(
        "v1${}${}${}",
        PIN_HASH_ITERATIONS,
        hex_encode(&salt),
        hex_encode(&digest)
    )
}

/// Confere o código contra o registro, em tempo constante no digest.
fn verify_pin_hash(stored: &str, code: &str) -> bool {
    let parts: Vec<&str> = stored.split('$').collect();
    if parts.len() != 4 || parts[0] != "v1" {
        return false;
    }
    let iterations: u32 = match parts[1].parse() {
        Ok(n) if n >= 1 && n <= 1_000_000 => n,
        _ => return false,
    };
    let (salt, expected) = match (hex_decode(parts[2]), hex_decode(parts[3])) {
        (Some(s), Some(e)) if !s.is_empty() && e.len() == 32 => (s, e),
        _ => return false,
    };
    let digest = pin_digest(&salt, code, iterations);
    const_time_eq(&hex_encode(&digest), &hex_encode(&expected))
}

/// Apelidos que têm código pessoal (só a lista de nomes, p/ o dono
/// poder resgatar quem esqueceu; hash nunca entra aqui).
fn pin_nicknames(data: &PersistedData) -> Vec<String> {
    let mut names: Vec<String> = data
        .profiles
        .iter()
        .filter(|(_, p)| p.pin_hash.is_some())
        .map(|(k, _)| k.clone())
        .collect();
    names.sort();
    names
}

/// O dono pode agir sobre o alvo? Nunca sobre outro dono nem sobre si.
fn owner_can_act(actor_is_owner: bool, target_is_owner: bool, same_person: bool) -> bool {
    actor_is_owner && !target_is_owner && !same_person
}

// ---------------------------------------------------------------------------
// Limite de tentativas de senha (servidor e dono)
//
// Escolha de desenho, por causa do túnel Cloudflare: atrás dele o IP
// remoto pode ser o mesmo para todo mundo (o cloudflared conecta de
// 127.0.0.1 e o IP real só vem no cabeçalho Cf-Connecting-Ip — ver
// client_ip). Bloquear só por IP trancaria os amigos legítimos junto
// com o atacante. Por isso a chave é combinada (escopo + IP + apelido
// tentado) e o bloqueio é curto e progressivo, nunca permanente:
//   erros 1-4: sem espera · 5º: 5s · 6º: 15s · 7º em diante: 60s (teto)
// Tentativa durante o bloqueio é recusada sem conferir a senha e SEM
// prorrogar a espera (senão o atacante manteria o dono trancado para
// sempre repetindo o apelido dele). Acertar limpa os erros da chave e
// erros fora da janela de 15 min não acumulam. Na prática: força bruta
// cai para no máximo ~1 tentativa/min por apelido, e um amigo que só
// digitou errado espera no máximo 60s — e só ele, não o grupo todo.
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct AuthAttempts {
    failures: u32,
    blocked_until_ms: i64,
    last_failure_ms: i64,
}

fn auth_key(scope: &str, ip: &str, name: &str) -> String {
    format!("{}|{}|{}", scope, ip, profile_key(name))
}

/// Espera após o n-ésimo erro seguido (teto de 60s, nunca permanente).
fn auth_block_delay_secs(failures: u32) -> i64 {
    match failures {
        0..=4 => 0,
        5 => 5,
        6 => 15,
        _ => 60,
    }
}

/// Segundos que ainda faltam de bloqueio para a chave (None = livre).
fn auth_retry_after(
    map: &HashMap<String, AuthAttempts>,
    key: &str,
    now: i64,
) -> Option<i64> {
    map.get(key).and_then(|a| {
        if a.blocked_until_ms > now {
            Some((a.blocked_until_ms - now + 999) / 1000)
        } else {
            None
        }
    })
}

/// Registra um erro e devolve a espera que ele disparou, se disparou.
fn register_auth_failure(
    map: &mut HashMap<String, AuthAttempts>,
    key: &str,
    now: i64,
) -> Option<i64> {
    // poda: erro fora da janela (e sem bloqueio vigente) não conta mais;
    // também mantém o mapa pequeno mesmo com apelidos inventados em série
    map.retain(|_, a| now - a.last_failure_ms < AUTH_WINDOW_MS || a.blocked_until_ms > now);
    let entry = map.entry(key.to_string()).or_default();
    if now - entry.last_failure_ms >= AUTH_WINDOW_MS {
        entry.failures = 0;
        entry.blocked_until_ms = 0;
    }
    entry.failures += 1;
    entry.last_failure_ms = now;
    let delay = auth_block_delay_secs(entry.failures);
    if delay > 0 {
        entry.blocked_until_ms = now + delay * 1000;
        Some(delay)
    } else {
        entry.blocked_until_ms = 0;
        None
    }
}

fn clear_auth_failures(map: &mut HashMap<String, AuthAttempts>, key: &str) {
    map.remove(key);
}

fn lock_std<'a, T>(m: &'a std::sync::Mutex<T>) -> std::sync::MutexGuard<'a, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn auth_blocked_for(state: &SharedState, key: &str, now: i64) -> Option<i64> {
    auth_retry_after(&lock_std(&state.auth_attempts), key, now)
}

fn auth_failed(state: &SharedState, key: &str, now: i64) -> Option<i64> {
    register_auth_failure(&mut lock_std(&state.auth_attempts), key, now)
}

fn auth_succeeded(state: &SharedState, key: &str) {
    clear_auth_failures(&mut lock_std(&state.auth_attempts), key);
}

/// IP de quem conectou. Atrás do túnel Cloudflare o peer é o cloudflared
/// local (loopback) e o IP real vem em Cf-Connecting-Ip (ou no primeiro
/// X-Forwarded-For); só nesse caso os cabeçalhos são confiáveis. Em
/// conexão direta (rede local/internet) eles são ignorados, porque
/// qualquer um poderia forjá-los para fugir do limite de tentativas.
fn client_ip(
    peer: IpAddr,
    cf_connecting_ip: Option<&str>,
    x_forwarded_for: Option<&str>,
) -> String {
    if peer.is_loopback() {
        let forwarded_first = x_forwarded_for.map(|x| x.split(',').next().unwrap_or(""));
        for candidate in [cf_connecting_ip, forwarded_first] {
            if let Some(raw) = candidate {
                if let Ok(ip) = raw.trim().parse::<IpAddr>() {
                    return ip.to_string();
                }
            }
        }
    }
    peer.to_string()
}

// ---------------------------------------------------------------------------
// Expulsar / banir / registro do dono (funções puras)
// ---------------------------------------------------------------------------

/// Expulsão temporária em memória (não persiste: reiniciar o servidor
/// libera; banimento é que persiste no data.json).
#[derive(Debug, Clone)]
#[allow(dead_code)] // name/user_id/kicked_by: depuração e futura lista de expulsos
struct KickRecord {
    name: String,
    user_id: String,
    until_ms: i64,
    kicked_by: String,
}

fn kick_key(name: &str, user_id: &str) -> String {
    format!("{}\n{}", profile_key(name), user_id)
}

/// Segundos restantes de expulsão para o par apelido+user_id, se houver.
/// Aproveita e limpa as expulsões vencidas do mapa.
fn active_kick(
    map: &mut HashMap<String, KickRecord>,
    name: &str,
    user_id: &str,
    now: i64,
) -> Option<i64> {
    map.retain(|_, k| k.until_ms > now);
    map.get(&kick_key(name, user_id))
        .map(|k| (k.until_ms - now + 999) / 1000)
}

/// O par apelido (sem caixa) + user_id casa com o registro?
fn identity_matches(record_name: &str, record_user_id: &str, name: &str, user_id: &str) -> bool {
    !record_user_id.is_empty()
        && record_user_id == user_id
        && profile_key(record_name) == profile_key(name)
}

fn find_ban<'a>(data: &'a PersistedData, name: &str, user_id: &str) -> Option<&'a BanRecord> {
    data.bans
        .iter()
        .find(|b| identity_matches(&b.name, &b.user_id, name, user_id))
}

/// Insere ou atualiza o banimento do par (nunca duplica).
/// Devolve true se era um banimento novo.
fn upsert_ban(data: &mut PersistedData, record: BanRecord) -> bool {
    if let Some(existing) = data
        .bans
        .iter_mut()
        .find(|b| identity_matches(&b.name, &b.user_id, &record.name, &record.user_id))
    {
        *existing = record;
        false
    } else {
        data.bans.push(record);
        true
    }
}

fn remove_ban(data: &mut PersistedData, name: &str, user_id: &str) -> Option<BanRecord> {
    let pos = data
        .bans
        .iter()
        .position(|b| identity_matches(&b.name, &b.user_id, name, user_id))?;
    Some(data.bans.remove(pos))
}

/// Acrescenta ao registro do dono, respeitando o teto (sai o mais velho).
fn push_owner_log(data: &mut PersistedData, entry: OwnerLogEntry) {
    data.owner_log.push(entry);
    if data.owner_log.len() > MAX_OWNER_LOG {
        let excess = data.owner_log.len() - MAX_OWNER_LOG;
        data.owner_log.drain(0..excess);
    }
}

fn sanitize_ban_reason(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_BAN_REASON)
        .collect::<String>()
        .trim()
        .to_string()
}

fn profile_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Perfil como os outros veem: invisível vira "offline" para os outros.
fn profile_for_others(p: &Profile, is_self: bool) -> Profile {
    let mut p = p.clone();
    p.pin_hash = None; // hash do código pessoal nunca sai do servidor
    if p.status == "invisible" && !is_self {
        p.status = "offline".to_string();
    }
    p
}


// ---------------------------------------------------------------------------
// Cargos, identidade do servidor, boas-vindas e AFK (funções puras)
// ---------------------------------------------------------------------------

/// Nome de cargo válido: texto curto sem controle (sanitize_name corta).
fn sanitize_role_name(raw: &str) -> Option<String> {
    let name: String = raw.trim().chars().filter(|c| !c.is_control())
        .take(MAX_ROLE_NAME).collect();
    let name = name.trim().to_string();
    if name.is_empty() { None } else { Some(name) }
}
/// Cor de cargo: só #rrggbb (vai para style= no cliente; nada além disso).
fn valid_role_color(raw: &str) -> Option<String> {
    let s = raw.trim().to_lowercase();
    let hex = s.strip_prefix('#')?;
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", hex))
    } else { None }
}
fn sanitize_server_text(raw: &str, max: usize) -> Option<String> {
    let s: String = raw.trim().chars().filter(|c| !c.is_control())
        .take(max).collect();
    let s = s.trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}
fn sanitize_welcome_message(raw: &str) -> Option<String> {
    let s: String = raw.trim().chars()
        .filter(|c| !c.is_control() || *c == '\n')
        .take(MAX_WELCOME_MESSAGE).collect();
    let s = s.trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}
/// Monta o texto de boas-vindas trocando {nome} (e {name}) pelo apelido.
fn welcome_text(template: &str, name: &str) -> String {
    template.replace("{nome}", name).replace("{name}", name)
}
/// Canal de texto das boas-vindas: o configurado, senão #geral, senão o
/// primeiro canal de texto. None se não houver canal de texto.
fn welcome_channel_id(data: &PersistedData) -> Option<String> {
    if let Some(id) = &data.server.welcome_channel_id {
        if data.channels.iter().any(|c| &c.id == id && c.kind == "text") {
            return Some(id.clone());
        }
    }
    data.channels.iter()
        .find(|c| c.kind == "text" && (c.id == "geral" || c.name.eq_ignore_ascii_case("geral")))
        .or_else(|| data.channels.iter().find(|c| c.kind == "text"))
        .map(|c| c.id.clone())
}
/// Apelido já conhecido? (known_users, perfil ou autor de mensagem antiga —
/// assim quem já usava o FST antes desta versão não ganha boas-vindas.)
fn nickname_already_known(data: &PersistedData, name: &str) -> bool {
    let key = profile_key(name);
    data.known_users.values().any(|u| profile_key(&u.name) == key)
        || data.profiles.contains_key(&key)
        || data.messages.values().flatten()
            .any(|m| !m.system && profile_key(&m.author) == key)
}
/// Garante a sala AFK: usa a configurada/marcada, senão uma voz chamada
/// "AFK", senão cria. Marca só ela como afk e guarda o id nas settings.
/// Devolve (id, mudou_algo).
fn ensure_afk_channel(data: &mut PersistedData) -> (String, bool) {
    let mut changed = false;
    let existing = data.server.afk_channel_id.clone()
        .filter(|id| data.channels.iter().any(|c| &c.id == id && c.kind == "voice"))
        .or_else(|| data.channels.iter().find(|c| c.kind == "voice" && c.afk).map(|c| c.id.clone()))
        .or_else(|| data.channels.iter()
            .find(|c| c.kind == "voice" && c.name.eq_ignore_ascii_case("afk"))
            .map(|c| c.id.clone()));
    let id = match existing {
        Some(id) => id,
        None => {
            let id = if data.channels.iter().any(|c| c.id == "voz-afk") {
                Uuid::new_v4().to_string()
            } else { "voz-afk".to_string() };
            let position = next_channel_position(data, "voice", None);
            data.channels.push(Channel {
                id: id.clone(), name: "AFK".into(), kind: "voice".into(),
                topic: String::new(), afk: true,
                category_id: None, position,
            });
            changed = true;
            id
        }
    };
    for c in data.channels.iter_mut() {
        let want = c.id == id;
        if c.afk != want { c.afk = want; changed = true; }
    }
    if data.server.afk_channel_id.as_deref() != Some(id.as_str()) {
        data.server.afk_channel_id = Some(id.clone());
        changed = true;
    }
    (id, changed)
}
/// Relógio do AFK de uma sessão: conta só mudo (ou ensurdecido) contínuo
/// dentro de voz e fora da sala AFK. Desmutar/sair/entrar no AFK zera.
fn refresh_muted_since(handle: &mut ClientHandle, afk_channel_id: Option<&str>, now: i64) {
    let p = &handle.presence;
    let counting = p.voice_channel.is_some()
        && p.voice_channel.as_deref() != afk_channel_id
        && (p.muted || p.deafened || p.server_muted || p.server_deafened);
    if counting {
        if handle.muted_since_ms.is_none() {
            handle.muted_since_ms = Some(now);
        }
    } else {
        handle.muted_since_ms = None;
    }
}
/// Chegou a hora de cair para o AFK? (relógio injetável p/ teste)
fn afk_due(muted_since_ms: Option<i64>, now: i64, minutes: i64, enabled: bool) -> bool {
    enabled && minutes > 0 && muted_since_ms
        .map(|since| now - since >= minutes * 60_000)
        .unwrap_or(false)
}
fn afk_minutes_label(minutes: i64) -> String {
    if minutes == 60 { "1 hora".to_string() }
    else if minutes % 60 == 0 { format!("{} horas", minutes / 60) }
    else { format!("{} minutos", minutes) }
}
/// Identidade pública do servidor (welcome/config/broadcast; sem segredo).
fn server_public_json(data: &PersistedData) -> serde_json::Value {
    serde_json::json!({
        "name": data.server.name,
        "subtitle": data.server.subtitle,
        "icon": data.server.icon,
        "afk_enabled": data.server.afk_enabled,
        "afk_minutes": data.server.afk_minutes,
        "afk_channel_id": data.server.afk_channel_id,
        "rules_enabled": data.server.rules_enabled,
        "rules_text": data.server.rules_text,
        "rules_version": data.server.rules_version,
    })
}
/// Apaga um cargo e limpa quem tinha ele. Devolve o cargo removido.
fn delete_role(data: &mut PersistedData, role_id: &str) -> Option<Role> {
    let pos = data.roles.iter().position(|r| r.id == role_id)?;
    let role = data.roles.remove(pos);
    data.user_roles.retain(|_, id| id != role_id);
    Some(role)
}

// --- pacote 2.1.0: categorias / regras / perfil / comandos / prévia -------
fn sanitize_category_name(raw: &str) -> Option<String> {
    let name: String = raw.trim().chars().filter(|c| !c.is_control())
        .take(MAX_CATEGORY_NAME).collect();
    let name = name.trim().to_string();
    if name.is_empty() { None } else { Some(name) }
}
fn sanitize_topic(raw: &str) -> String {
    raw.trim().chars().filter(|c| !c.is_control()).take(MAX_TOPIC)
        .collect::<String>().trim().to_string()
}
fn sanitize_bio(raw: &str) -> String {
    raw.trim().chars().filter(|c| !c.is_control() || *c == '\n')
        .take(MAX_BIO).collect::<String>().trim().to_string()
}
fn sanitize_rules(raw: &str) -> String {
    raw.trim().chars().filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .take(MAX_RULES).collect::<String>().trim().to_string()
}
/// Próxima posição livre no fim de um grupo (tipo + categoria).
fn next_channel_position(data: &PersistedData, kind: &str, category_id: Option<&str>) -> i64 {
    data.channels.iter()
        .filter(|c| c.kind == kind && c.category_id.as_deref() == category_id)
        .map(|c| c.position).max().map(|m| m + 1).unwrap_or(0)
}
fn next_category_position(data: &PersistedData) -> i64 {
    data.categories.iter().map(|c| c.position).max().map(|m| m + 1).unwrap_or(0)
}
/// Data antigo: todo canal com position 0. Na primeira subida, grava a
/// ordem atual como posição (por tipo), sem mudar nada na tela.
/// Categoria apontando para categoria apagada/inexistente vira "sem
/// categoria". Devolve true se mexeu (para salvar).
fn normalize_channel_layout(data: &mut PersistedData) -> bool {
    let mut changed = false;
    let cat_ids: HashSet<&str> = data.categories.iter().map(|c| c.id.as_str()).collect();
    for c in data.channels.iter_mut() {
        if let Some(cat) = &c.category_id {
            if !cat_ids.contains(cat.as_str()) {
                c.category_id = None;
                changed = true;
            }
        }
    }
    for kind in ["text", "voice"] {
        let positions: Vec<i64> = data.channels.iter()
            .filter(|c| c.kind == kind).map(|c| c.position).collect();
        let all_zero = positions.len() > 1 && positions.iter().all(|p| *p == 0);
        if all_zero {
            let mut next = 0i64;
            for c in data.channels.iter_mut().filter(|c| c.kind == kind) {
                c.position = next;
                next += 1;
            }
            changed = true;
        }
    }
    changed
}
/// Canais na ordem de exibição (categoria, posição, nome) — o cliente
/// também ordena, mas o welcome já vai certo.
fn sorted_channels(data: &PersistedData) -> Vec<Channel> {
    let mut list = data.channels.clone();
    list.sort_by(|a, b| {
        a.kind.cmp(&b.kind)
            .then(a.category_id.cmp(&b.category_id))
            .then(a.position.cmp(&b.position))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    list
}
fn sorted_categories(data: &PersistedData) -> Vec<ChannelCategory> {
    let mut list = data.categories.clone();
    list.sort_by(|a, b| a.position.cmp(&b.position)
        .then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    list
}
/// Apaga a categoria: os canais dela voltam para "sem categoria"
/// (no fim do grupo), nenhum canal some junto.
fn delete_category(data: &mut PersistedData, category_id: &str) -> Option<ChannelCategory> {
    let pos = data.categories.iter().position(|c| c.id == category_id)?;
    let cat = data.categories.remove(pos);
    for kind in ["text", "voice"] {
        let mut next = next_channel_position(data, kind, None);
        // coleta ids primeiro p/ não brigar com o borrow
        let ids: Vec<String> = data.channels.iter()
            .filter(|c| c.kind == kind && c.category_id.as_deref() == Some(category_id))
            .map(|c| c.id.clone()).collect();
        for id in ids {
            if let Some(c) = data.channels.iter_mut().find(|c| c.id == id) {
                c.category_id = None;
                c.position = next;
                next += 1;
            }
        }
    }
    Some(cat)
}
/// Move um canal para uma categoria (ou nenhuma) numa posição da lista
/// daquele grupo, renumerando o grupo de origem e o de destino.
fn move_channel(data: &mut PersistedData, channel_id: &str,
                category_id: Option<&str>, index: usize) -> bool {
    let Some(chan) = data.channels.iter().find(|c| c.id == channel_id).cloned()
    else { return false };
    if let Some(cat) = category_id {
        if !data.categories.iter().any(|c| c.id == cat) { return false; }
    }
    // grupo de destino sem o canal, na ordem atual
    let mut dest: Vec<String> = data.channels.iter()
        .filter(|c| c.kind == chan.kind && c.id != channel_id
            && c.category_id.as_deref() == category_id)
        .map(|c| c.id.clone()).collect();
    dest.sort_by_key(|id| data.channels.iter().find(|c| &c.id == id)
        .map(|c| c.position).unwrap_or(0));
    let at = index.min(dest.len());
    dest.insert(at, channel_id.to_string());
    for (i, id) in dest.iter().enumerate() {
        if let Some(c) = data.channels.iter_mut().find(|c| &c.id == id) {
            c.category_id = category_id.map(|s| s.to_string());
            c.position = i as i64;
        }
    }
    // renumera o grupo de origem (se era outro) para não deixar buraco
    if chan.category_id.as_deref() != category_id {
        let mut origin: Vec<String> = data.channels.iter()
            .filter(|c| c.kind == chan.kind
                && c.category_id.as_deref() == chan.category_id.as_deref())
            .map(|c| c.id.clone()).collect();
        origin.sort_by_key(|id| data.channels.iter().find(|c| &c.id == id)
            .map(|c| c.position).unwrap_or(0));
        for (i, id) in origin.iter().enumerate() {
            if let Some(c) = data.channels.iter_mut().find(|c| &c.id == id) {
                c.position = i as i64;
            }
        }
    }
    true
}
/// Reordena categorias conforme a lista de ids (ids desconhecidos são
/// ignorados; categoria fora da lista vai para o fim, na ordem atual).
fn reorder_categories(data: &mut PersistedData, ids: &[String]) -> bool {
    let mut ordered: Vec<String> = Vec::new();
    for id in ids {
        if data.categories.iter().any(|c| &c.id == id) && !ordered.contains(id) {
            ordered.push(id.clone());
        }
    }
    let mut rest: Vec<String> = data.categories.iter()
        .filter(|c| !ordered.contains(&c.id)).map(|c| c.id.clone()).collect();
    rest.sort_by_key(|id| data.categories.iter().find(|c| &c.id == id)
        .map(|c| c.position).unwrap_or(0));
    ordered.extend(rest);
    let mut changed = false;
    for (i, id) in ordered.iter().enumerate() {
        if let Some(c) = data.categories.iter_mut().find(|c| &c.id == id) {
            if c.position != i as i64 { c.position = i as i64; changed = true; }
        }
    }
    changed
}
/// A pessoa precisa aceitar as regras atuais? Dono nunca é travado;
/// regras desligadas ou sem texto não travam ninguém.
fn rules_required(data: &PersistedData, name: &str, is_owner: bool) -> bool {
    if is_owner || !data.server.rules_enabled || data.server.rules_text.trim().is_empty() {
        return false;
    }
    data.rules_accepted.get(&profile_key(name)).copied().unwrap_or(0)
        < data.server.rules_version
}
/// Primeira entrada conhecida por apelido (minúsculas -> epoch ms),
/// para o "no servidor desde" do cartão de perfil.
fn member_since_map(data: &PersistedData) -> HashMap<String, i64> {
    let mut out: HashMap<String, i64> = HashMap::new();
    for u in data.known_users.values() {
        if u.first_seen_at > 0 {
            let key = profile_key(&u.name);
            let slot = out.entry(key).or_insert(u.first_seen_at);
            if u.first_seen_at < *slot { *slot = u.first_seen_at; }
        }
    }
    out
}
/// Comandos da casa que o servidor resolve (resultado como mensagem do
/// sistema, nunca forjado como se a pessoa tivesse digitado).
/// Devolve o texto da mensagem do sistema, se for comando conhecido.
fn house_command(content: &str, name: &str, roll: &dyn Fn(i64) -> i64) -> Option<String> {
    let text = content.trim();
    let mut parts = text.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("").to_lowercase();
    let arg = parts.next().unwrap_or("").trim();
    match cmd.as_str() {
        "/dado" => {
            let sides: i64 = if arg.is_empty() { 6 }
                else { arg.parse::<i64>().ok().filter(|n| (2..=1000).contains(n))? };
            let value = roll(sides).clamp(1, sides);
            Some(format!("🎲 {} rolou um dado de {} lados: **{}**", name, sides, value))
        }
        "/moeda" | "/flip" => {
            let side = if roll(2) <= 1 { "cara" } else { "coroa" };
            Some(format!("🪙 {} jogou a moeda: **{}**", name, side))
        }
        _ => None,
    }
}
/// /shrug e /me viram mensagem normal da própria pessoa (transformada).
fn transform_house_message(content: &str, name: &str) -> Option<String> {
    let text = content.trim();
    let mut parts = text.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("").to_lowercase();
    let arg = parts.next().unwrap_or("").trim();
    match cmd.as_str() {
        "/shrug" => Some(if arg.is_empty() {
            "¯\\_(ツ)_/¯".to_string()
        } else {
            format!("{} ¯\\_(ツ)_/¯", arg)
        }),
        "/me" if !arg.is_empty() => Some(format!("_{} {}_", name, arg)),
        _ => None,
    }
}
/// Miniatura de prévia válida: data URL JPEG/PNG pequena, base64 limpo.
/// Nada de URL externa nem HTML: só imagem embutida com teto de tamanho.
fn valid_preview_image(raw: &str) -> bool {
    if raw.is_empty() || raw.len() > MAX_PREVIEW_BYTES { return false; }
    let Some(rest) = raw.strip_prefix("data:image/jpeg;base64,")
        .or_else(|| raw.strip_prefix("data:image/png;base64,"))
    else { return false };
    !rest.is_empty() && rest.len() % 4 == 0
        && rest.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
}

// ---------------------------------------------------------------------------
// Persistência atômica
// ---------------------------------------------------------------------------

fn default_data() -> PersistedData {
    let channels = vec![
        Channel { id: "geral".into(), name: "geral".into(), kind: "text".into(), topic: "Conversa geral do FST".into(), afk: false, category_id: None, position: 0 },
        Channel { id: "clips".into(), name: "clips".into(), kind: "text".into(), topic: "Os melhores (e piores) clips".into(), afk: false, category_id: None, position: 1 },
        Channel { id: "memes".into(), name: "memes".into(), kind: "text".into(), topic: "Só meme bom".into(), afk: false, category_id: None, position: 2 },
        Channel { id: "jogos".into(), name: "jogos".into(), kind: "text".into(), topic: "Partidas, lobby e rage".into(), afk: false, category_id: None, position: 3 },
        Channel { id: "voz-geral".into(), name: "Geral".into(), kind: "voice".into(), topic: String::new(), afk: false, category_id: None, position: 0 },
        Channel { id: "voz-afk".into(), name: "AFK".into(), kind: "voice".into(), topic: String::new(), afk: true, category_id: None, position: 1 },
        Channel { id: "voz-jogos".into(), name: "Jogos".into(), kind: "voice".into(), topic: String::new(), afk: false, category_id: None, position: 2 },
    ];
    let mut messages = HashMap::new();
    messages.insert(
        "geral".to_string(),
        vec![ChatMessage {
            id: Uuid::new_v4().to_string(),
            channel_id: "geral".into(),
            author: "FST Bot".into(),
            author_id: "fst-bot".into(),
            content: "Bem-vindo ao FST — Fracos e sem talento! Escolha um canal à esquerda, entre num canal de voz para conversar e use o botão do YouTube para assistir junto com a galera.".into(),
            timestamp: now_ms(),
            edited: false,
            reactions: vec![],
            reply_to: None,
            attachment: None,
            system: true,
        }],
    );
    PersistedData {
        channels,
        messages,
        pins: HashMap::new(),
        profiles: HashMap::new(),
        dms: HashMap::new(),
        uploads: HashMap::new(),
        bans: Vec::new(),
        owner_log: Vec::new(),
        known_users: HashMap::new(),
        server_password_hash: None,
        owner_password_hash: None,
        roles: Vec::new(),
        user_roles: HashMap::new(),
        server: ServerSettings {
            afk_channel_id: Some("voz-afk".to_string()),
            ..Default::default()
        },
        categories: Vec::new(),
        rules_accepted: HashMap::new(),
    }
}

fn load_data(path: &str) -> PersistedData {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_else(|_| default_data()),
        Err(_) => default_data(),
    }
}

/// Escrita atômica: grava em arquivo temporário e renomeia por cima.
/// Se o PC desligar no meio, o data.json antigo continua íntegro.
fn save_data(path: &str, data: &PersistedData) {
    if let Ok(text) = serde_json::to_string(data) {
        let tmp = format!("{}.tmp", path);
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, path);
        }
    }
}

// ---------------------------------------------------------------------------
// Broadcast helpers
// ---------------------------------------------------------------------------

/// Presença como um destinatário específico vê: invisível some da lista
/// dos outros (aparece offline), mas continua na sala de voz se estiver
/// nela — senão o WebRTC dos outros não saberia com quem conectar.
fn presence_for(users: &[Presence], viewer_id: &str) -> Vec<Presence> {
    users
        .iter()
        .filter(|u| !u.name.is_empty())
        .filter(|u| {
            u.id == viewer_id || u.status != "invisible" || u.voice_channel.is_some()
        })
        .map(|u| {
            let mut u = u.clone();
            if u.status == "invisible" && u.id != viewer_id {
                u.status = "offline".to_string();
                u.activity = String::new();
            }
            u
        })
        .collect()
}

async fn broadcast_presence(state: &SharedState) {
    let clients = state.clients.lock().await;
    let users: Vec<Presence> = clients.values().map(|c| c.presence.clone()).collect();
    for (id, c) in clients.iter() {
        if c.presence.name.is_empty() {
            continue;
        }
        let visible = presence_for(&users, id);
        let _ = c.tx.send(
            serde_json::json!({ "event": "presence", "users": visible }).to_string(),
        );
    }
}

/// Envia direto para todas as sessões de um apelido (DM, avisos do dono).
async fn send_to_name(state: &SharedState, name: &str, text: &str) {
    let key = profile_key(name);
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if profile_key(&c.presence.name) == key && !c.presence.name.is_empty() {
            let _ = c.tx.send(text.to_string());
        }
    }
}

async fn broadcast_yt(state: &SharedState) {
    let payload = {
        let yt = state.yt.lock().await;
        yt.to_json(now_ms()).to_string()
    };
    let _ = state.tx.send(payload);
}

fn send_direct(state: &SharedState, client_id: &str, text: String) {
    // fire-and-forget sem travar quem chama
    let state = state.clone();
    let client_id = client_id.to_string();
    tokio::spawn(async move {
        let clients = state.clients.lock().await;
        if let Some(c) = clients.get(&client_id) {
            let _ = c.tx.send(text);
        }
    });
}

/// Manda só para as sessões de dono online (banidos e registro são
/// informação do dono; amigo comum nunca recebe).
async fn send_to_owners(state: &SharedState, text: &str) {
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if c.presence.is_owner && !c.presence.name.is_empty() {
            let _ = c.tx.send(text.to_string());
        }
    }
}

async fn broadcast_bans(state: &SharedState) {
    let bans = { state.data.lock().await.bans.clone() };
    send_to_owners(
        state,
        &serde_json::json!({ "event": "owner_bans", "bans": bans }).to_string(),
    )
    .await;
}

/// Apelidos com código pessoal: só donos recebem (resgate de quem
/// esqueceu o código). Vai só o nome — hash nunca sai do servidor.
async fn broadcast_owner_pins(state: &SharedState) {
    let nicks = { pin_nicknames(&*state.data.lock().await) };
    send_to_owners(
        state,
        &serde_json::json!({ "event": "owner_pins", "nicks": nicks }).to_string(),
    )
    .await;
}

async fn broadcast_owner_log(state: &SharedState) {
    let entries = { state.data.lock().await.owner_log.clone() };
    send_to_owners(
        state,
        &serde_json::json!({ "event": "owner_log", "entries": entries }).to_string(),
    )
    .await;
}


/// Cargos para todo mundo (nome/cor no chat e na lista) + presença com
/// o role_id atualizado de quem está online.
async fn broadcast_roles(state: &SharedState) {
    let (roles, user_roles) = {
        let data = state.data.lock().await;
        (data.roles.clone(), data.user_roles.clone())
    };
    {
        let mut clients = state.clients.lock().await;
        for c in clients.values_mut() {
            if !c.presence.name.is_empty() {
                c.presence.role_id = user_roles
                    .get(&profile_key(&c.presence.name))
                    .cloned()
                    .filter(|id| roles.iter().any(|r| &r.id == id));
            }
        }
    }
    let _ = state.tx.send(serde_json::json!({
        "event": "roles_updated", "roles": roles, "user_roles": user_roles,
    }).to_string());
    broadcast_presence(state).await;
}

/// Identidade do servidor para todo mundo (nome/subtítulo/ícone/AFK).
async fn broadcast_server(state: &SharedState) {
    let payload = {
        let data = state.data.lock().await;
        serde_json::json!({
            "event": "server_updated",
            "server": server_public_json(&data),
            "channels": sorted_channels(&data),
            "categories": sorted_categories(&data),
        }).to_string()
    };
    let _ = state.tx.send(payload);
}

/// Categorias/ordem/tópicos para todo mundo (dono mexeu na lista).
async fn broadcast_channels(state: &SharedState) {
    let payload = {
        let data = state.data.lock().await;
        serde_json::json!({
            "event": "channels_updated",
            "channels": sorted_channels(&data),
            "categories": sorted_categories(&data),
        }).to_string()
    };
    let _ = state.tx.send(payload);
}

/// Vigia do AFK: a cada 30s, quem está mudo continuamente há tempo
/// demais (padrão 1 hora, configurável no painel) cai para a sala AFK.
/// O servidor move na presença, avisa a pessoa (o cliente refaz a parte
/// local igual ao "move" do dono) e registra no log do dono.
async fn afk_watch_loop(state: SharedState) {
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let now = now_ms();
        let (enabled, minutes, afk_id, afk_name) = {
            let mut data = state.data.lock().await;
            let (id, changed) = ensure_afk_channel(&mut data);
            if changed { save_data(&state.data_file, &data); }
            let name = data.channels.iter().find(|c| c.id == id)
                .map(|c| c.name.clone()).unwrap_or_else(|| "AFK".to_string());
            (data.server.afk_enabled, data.server.afk_minutes, id, name)
        };
        if !enabled { continue; }
        let mut moved: Vec<(String, String, String)> = Vec::new(); // client, apelido, user_id
        {
            let mut clients = state.clients.lock().await;
            for (id, c) in clients.iter_mut() {
                if c.presence.name.is_empty() { continue; }
                refresh_muted_since(c, Some(&afk_id), now);
                let in_voice = c.presence.voice_channel.is_some();
                let in_afk = c.presence.voice_channel.as_deref() == Some(afk_id.as_str());
                if in_voice && !in_afk && afk_due(c.muted_since_ms, now, minutes, enabled) {
                    c.presence.voice_channel = Some(afk_id.clone());
                    c.presence.watching.clear();
                    c.muted_since_ms = None;
                    moved.push((id.clone(), c.presence.name.clone(), c.presence.user_id.clone()));
                }
            }
            if !moved.is_empty() {
                let ids: HashSet<&String> = moved.iter().map(|(id, _, _)| id).collect();
                for c in clients.values_mut() {
                    c.presence.watching.retain(|w| !ids.contains(w));
                }
            }
        }
        if moved.is_empty() { continue; }
        for (client_id, name, user_id) in &moved {
            send_direct(&state, client_id, serde_json::json!({
                "event": "owner_notice",
                "action": "afk_move",
                "channel_id": afk_id,
                "message": format!(
                    "Você foi movido para {} por ficar mudo por {}. Desmute para voltar a conversar.",
                    afk_name, afk_minutes_label(minutes)),
            }).to_string());
            record_owner_action(&state, OwnerLogEntry {
                id: Uuid::new_v4().to_string(),
                timestamp: now,
                actor: "Sistema".to_string(),
                actor_user_id: String::new(),
                action: "afk_move".to_string(),
                target_name: name.clone(),
                target_user_id: user_id.clone(),
                detail: format!("mudo por {} -> {}", afk_minutes_label(minutes), afk_name),
            }).await;
        }
        broadcast_presence(&state).await;
    }
}

fn owner_log_entry(
    s: &Session,
    action: &str,
    target_name: &str,
    target_user_id: &str,
    detail: &str,
) -> OwnerLogEntry {
    OwnerLogEntry {
        id: Uuid::new_v4().to_string(),
        timestamp: now_ms(),
        actor: s.name.clone(),
        actor_user_id: s.user_id.clone(),
        action: action.to_string(),
        target_name: target_name.to_string(),
        target_user_id: target_user_id.to_string(),
        detail: detail.to_string(),
    }
}

/// Grava a ação no registro (persistido) e manda a lista nova aos donos.
async fn record_owner_action(state: &SharedState, entry: OwnerLogEntry) {
    {
        let mut data = state.data.lock().await;
        push_owner_log(&mut data, entry);
        save_data(&state.data_file, &data);
    }
    broadcast_owner_log(state).await;
}


// ---------------------------------------------------------------------------
// Painel do admin (só dono): snapshot, senhas pela tela, aviso e backup
//
// Tudo aqui é montado no servidor e só enviado para sessão de dono
// validada (owner_action já exige s.is_owner). Quem não é dono não
// recebe nada disso no welcome nem na presença.
// ---------------------------------------------------------------------------

async fn current_senha(state: &SharedState) -> Option<Credential> {
    state.senha.lock().await.clone()
}
async fn current_dono_senha(state: &SharedState) -> Option<Credential> {
    state.dono_senha.lock().await.clone()
}

fn password_info(cred: &Option<Credential>, panel_saved: bool) -> serde_json::Value {
    match cred {
        Some(c) => serde_json::json!({
            "defined": true,
            "source": c.source(), // "env" (.bat manda) | "panel"
            "locked_by_env": c.from_env,
            // hash salvo pelo painel existe (vale quando o .bat sair)
            "panel_saved": panel_saved,
        }),
        None => serde_json::json!({
            "defined": false,
            "source": "none",
            "locked_by_env": false,
            "panel_saved": panel_saved,
        }),
    }
}

fn known_user_key(name: &str, user_id: &str) -> String {
    format!("{}\n{}", profile_key(name), user_id)
}

/// Registra/atualiza quem entrou (aba Pessoas do painel). Devolve true
/// se algo mudou e vale salvar o data.json.
fn remember_known_user(data: &mut PersistedData, name: &str, user_id: &str, now: i64) -> bool {
    if name.is_empty() || user_id.is_empty() {
        return false;
    }
    let key = known_user_key(name, user_id);
    match data.known_users.get_mut(&key) {
        Some(u) => {
            let changed = u.name != name || now - u.last_seen_at >= 60_000;
            u.name = name.to_string();
            u.last_seen_at = now;
            if u.first_seen_at == 0 {
                u.first_seen_at = now;
            }
            changed
        }
        None => {
            data.known_users.insert(
                key,
                KnownUser {
                    name: name.to_string(),
                    user_id: user_id.to_string(),
                    first_seen_at: now,
                    last_seen_at: now,
                },
            );
            true
        }
    }
}

/// Cópia do data.json para backup baixado pelo painel, SEM segredos:
/// hashes de código pessoal e das senhas (entrada/dono) são removidos.
/// O resto (canais, mensagens, DMs, perfis, banidos, registro) vai —
/// por isso a tela avisa que o arquivo contém conversas.
fn sanitized_backup(data: &PersistedData) -> serde_json::Value {
    let mut copy = data.clone();
    for profile in copy.profiles.values_mut() {
        profile.pin_hash = None;
    }
    copy.server_password_hash = None;
    copy.owner_password_hash = None;
    let mut value = serde_json::to_value(&copy).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            "_backup".to_string(),
            serde_json::json!({
                "app": "FST",
                "version": env!("CARGO_PKG_VERSION"),
                "exported_at_ms": now_ms(),
                "secrets_removed": true,
                "note": "Hashes de código pessoal e das senhas foram removidos desta cópia. Contém mensagens e DMs: guarde com cuidado.",
            }),
        );
    }
    value
}

/// Token de backup: uso único e curto. Gera, guarda e devolve o token;
/// o download confere e consome (ver consume_backup_token).
fn issue_backup_token(map: &mut HashMap<String, i64>, now: i64) -> String {
    map.retain(|_, until| *until > now);
    let token = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    map.insert(token.clone(), now + BACKUP_TOKEN_TTL_MS);
    token
}

fn consume_backup_token(map: &mut HashMap<String, i64>, token: &str, now: i64) -> bool {
    map.retain(|_, until| *until > now);
    match map.remove(token) {
        Some(until) => until > now,
        None => false,
    }
}

/// Contagem e tamanho de uma pasta (uploads), com teto de arquivos
/// varridos para o painel nunca travar numa pasta gigante.
fn dir_stats(dir: &std::path::Path) -> (u64, u64) {
    fn walk(dir: &std::path::Path, files: &mut u64, bytes: &mut u64, budget: &mut u32) {
        if *budget == 0 {
            return;
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return,
        };
        for entry in entries.flatten() {
            if *budget == 0 {
                return;
            }
            *budget -= 1;
            let path = entry.path();
            match entry.file_type() {
                Ok(ft) if ft.is_dir() => walk(&path, files, bytes, budget),
                Ok(ft) if ft.is_file() => {
                    *files += 1;
                    if let Ok(meta) = entry.metadata() {
                        *bytes += meta.len();
                    }
                }
                _ => {}
            }
        }
    }
    let (mut files, mut bytes, mut budget) = (0u64, 0u64, 20_000u32);
    walk(dir, &mut files, &mut bytes, &mut budget);
    (files, bytes)
}

/// Monta o snapshot completo do painel. Só deve ser chamado para sessão
/// de dono já validada — contém banidos, registro e quem tem código.
async fn build_admin_snapshot(state: &SharedState) -> serde_json::Value {
    let now = now_ms();
    let presences: Vec<Presence> = {
        let clients = state.clients.lock().await;
        clients
            .values()
            .map(|c| c.presence.clone())
            .filter(|u| !u.name.is_empty())
            .collect()
    };
    let kicked: Vec<KickRecord> = {
        let mut map = lock_std(&state.kicked);
        map.retain(|_, k| k.until_ms > now);
        map.values().cloned().collect()
    };
    let senha = current_senha(state).await;
    let dono = current_dono_senha(state).await;
    let data_file_bytes = std::fs::metadata(&state.data_file).map(|m| m.len()).unwrap_or(0);
    let (upload_files, upload_bytes) = dir_stats(&state.uploads_dir);

    let data = state.data.lock().await;

    // --- pessoas: conhecidos + perfis + banidos + online, sem duplicar
    #[derive(Default)]
    struct PersonRow {
        name: String,
        user_id: String,
        online: bool,
        sessions: Vec<String>,
        voice_channels: Vec<String>,
        server_muted: bool,
        server_deafened: bool,
        is_owner: bool,
        status: String,
        activity: String,
        avatar: Option<String>,
        has_pin: bool,
        banned: bool,
        ban_reason: String,
        kicked_until_ms: Option<i64>,
        first_seen_at: i64,
        last_seen_at: i64,
        role_id: Option<String>,
    }
    let mut people: HashMap<String, PersonRow> = HashMap::new();
    let row_for = |people: &mut HashMap<String, PersonRow>, name: &str, user_id: &str| {
        people
            .entry(known_user_key(name, user_id))
            .or_insert_with(|| PersonRow {
                name: name.to_string(),
                user_id: user_id.to_string(),
                status: "offline".to_string(),
                ..Default::default()
            });
    };
    for u in data.known_users.values() {
        row_for(&mut people, &u.name, &u.user_id);
        if let Some(row) = people.get_mut(&known_user_key(&u.name, &u.user_id)) {
            row.first_seen_at = u.first_seen_at;
            row.last_seen_at = u.last_seen_at;
        }
    }
    for ban in &data.bans {
        row_for(&mut people, &ban.name, &ban.user_id);
        if let Some(row) = people.get_mut(&known_user_key(&ban.name, &ban.user_id)) {
            row.banned = true;
            row.ban_reason = ban.reason.clone();
        }
    }
    for kick in &kicked {
        row_for(&mut people, &kick.name, &kick.user_id);
        if let Some(row) = people.get_mut(&known_user_key(&kick.name, &kick.user_id)) {
            row.kicked_until_ms = Some(kick.until_ms);
        }
    }
    for u in &presences {
        row_for(&mut people, &u.name, &u.user_id);
        if let Some(row) = people.get_mut(&known_user_key(&u.name, &u.user_id)) {
            row.online = true;
            row.sessions.push(u.id.clone());
            if let Some(vc) = &u.voice_channel {
                if !row.voice_channels.contains(vc) {
                    row.voice_channels.push(vc.clone());
                }
            }
            row.server_muted |= u.server_muted;
            row.server_deafened |= u.server_deafened;
            row.is_owner |= u.is_owner;
            row.status = u.status.clone();
            row.activity = u.activity.clone();
            if row.avatar.is_none() {
                row.avatar = u.avatar.clone();
            }
            row.last_seen_at = now;
        }
    }
    // perfis: código pessoal e foto; apelido só no perfil (data antigo)
    // vira linha própria se ainda não existe ninguém com esse apelido
    for (key, profile) in &data.profiles {
        let has_pin = profile.pin_hash.is_some();
        let mut matched = false;
        for row in people.values_mut() {
            if profile_key(&row.name) == *key {
                row.has_pin |= has_pin;
                if row.avatar.is_none() {
                    row.avatar = profile.avatar.clone();
                }
                matched = true;
            }
        }
        if !matched {
            let mut row = PersonRow {
                name: key.clone(),
                status: "offline".to_string(),
                has_pin,
                avatar: profile.avatar.clone(),
                ..Default::default()
            };
            row.activity = profile.activity.clone();
            people.insert(known_user_key(key, ""), row);
        }
    }
    // autores de mensagens antigas que não estão em nenhuma lista acima
    for list in data.messages.values() {
        for m in list {
            if m.author_id.is_empty() || m.author_id == "fst-bot" {
                continue;
            }
            let exists = people
                .values()
                .any(|r| profile_key(&r.name) == profile_key(&m.author));
            if !exists {
                row_for(&mut people, &m.author, &m.author_id);
            }
        }
    }
    for row in people.values_mut() {
        row.role_id = data.user_roles.get(&profile_key(&row.name)).cloned()
            .filter(|id| data.roles.iter().any(|r| &r.id == id));
    }
    let mut people_list: Vec<serde_json::Value> = people
        .into_values()
        .map(|r| {
            serde_json::json!({
                "name": r.name,
                "user_id": r.user_id,
                "online": r.online,
                "sessions": r.sessions,
                "voice_channels": r.voice_channels,
                "server_muted": r.server_muted,
                "server_deafened": r.server_deafened,
                "is_owner": r.is_owner,
                "status": r.status,
                "activity": r.activity,
                "avatar": r.avatar,
                "has_pin": r.has_pin,
                "banned": r.banned,
                "ban_reason": r.ban_reason,
                "kicked_until_ms": r.kicked_until_ms,
                "first_seen_at": r.first_seen_at,
                "last_seen_at": r.last_seen_at,
                "role_id": r.role_id,
            })
        })
        .collect();
    people_list.sort_by(|a, b| {
        let (ao, bo) = (
            a["online"].as_bool().unwrap_or(false),
            b["online"].as_bool().unwrap_or(false),
        );
        bo.cmp(&ao).then_with(|| {
            a["name"]
                .as_str()
                .unwrap_or("")
                .to_lowercase()
                .cmp(&b["name"].as_str().unwrap_or("").to_lowercase())
        })
    });

    // --- canais com contagens
    let channels: Vec<serde_json::Value> = data
        .channels
        .iter()
        .map(|c| {
            let messages = data.messages.get(&c.id).map(|l| l.len()).unwrap_or(0);
            let occupants: Vec<String> = presences
                .iter()
                .filter(|u| u.voice_channel.as_deref() == Some(c.id.as_str()))
                .map(|u| u.name.clone())
                .collect();
            serde_json::json!({
                "id": c.id,
                "name": c.name,
                "type": c.kind,
                "topic": c.topic,
                "messages": messages,
                "occupants": occupants,
                "afk": c.afk,
                "category_id": c.category_id,
                "position": c.position,
            })
        })
        .collect();

    let total_messages: usize = data.messages.values().map(|l| l.len()).sum();
    let total_dm_messages: usize = data.dms.values().map(|c| c.messages.len()).sum();
    let online_people: HashSet<String> = presences
        .iter()
        .map(|u| known_user_key(&u.name, &u.user_id))
        .collect();

    serde_json::json!({
        "event": "admin_snapshot",
        "generated_at_ms": now,
        "overview": {
            "version": env!("CARGO_PKG_VERSION"),
            "started_at_ms": state.started_at_ms,
            "uptime_ms": (now - state.started_at_ms).max(0),
            "online_sessions": presences.len(),
            "online_people": online_people.len(),
            "in_voice": presences.iter().filter(|u| u.voice_channel.is_some()).count(),
            "streaming": presences.iter().filter(|u| u.screen).count(),
            "cameras": presences.iter().filter(|u| u.camera).count(),
            "known_people": people_list.len(),
            "total_messages": total_messages,
            "total_dm_messages": total_dm_messages,
            "text_channels": data.channels.iter().filter(|c| c.kind == "text").count(),
            "voice_channels": data.channels.iter().filter(|c| c.kind == "voice").count(),
            "data_file_bytes": data_file_bytes,
            "upload_files": upload_files,
            "upload_bytes": upload_bytes,
            "banned": data.bans.len(),
            "kicked": kicked.len(),
        },
        "people": people_list,
        "channels": channels,
        "categories": sorted_categories(&data),
        "roles": data.roles,
        "user_roles": data.user_roles,
        "server": {
            "name": data.server.name,
            "subtitle": data.server.subtitle,
            "icon": data.server.icon,
            "welcome_enabled": data.server.welcome_enabled,
            "welcome_message": data.server.welcome_message,
            "welcome_channel_id": data.server.welcome_channel_id,
            "afk_enabled": data.server.afk_enabled,
            "afk_minutes": data.server.afk_minutes,
            "afk_channel_id": data.server.afk_channel_id,
            "rules_enabled": data.server.rules_enabled,
            "rules_text": data.server.rules_text,
            "rules_version": data.server.rules_version,
            "rules_accepted_count": data.rules_accepted.values()
                .filter(|v| **v >= data.server.rules_version).count(),
        },
        "bans": data.bans,
        "owner_log": data.owner_log,
        "passwords": {
            "server": password_info(&senha, data.server_password_hash.is_some()),
            "owner": password_info(&dono, data.owner_password_hash.is_some()),
        },
    })
}

/// Desconecta todas as sessões do par apelido+user_id (expulsar/banir):
/// avisa com o owner_notice, some da presença na hora, marca as sessões
/// como revogadas (qualquer evento novo delas fecha a conexão) e fecha
/// o socket ~300ms depois, tempo de o aviso chegar. Devolve quantas
/// sessões foram desconectadas.
async fn disconnect_identity(
    state: &SharedState,
    name: &str,
    user_id: &str,
    notice: String,
) -> usize {
    let mut targets: Vec<(String, mpsc::UnboundedSender<String>, Arc<Notify>)> = Vec::new();
    {
        let mut clients = state.clients.lock().await;
        for (id, c) in clients.iter_mut() {
            if !c.presence.name.is_empty()
                && identity_matches(&c.presence.name, &c.presence.user_id, name, user_id)
            {
                targets.push((id.clone(), c.tx.clone(), c.force_close.clone()));
                c.presence.voice_channel = None;
                c.presence.camera = false;
                c.presence.screen = false;
                c.presence.watching.clear();
                c.presence.name = String::new();
            }
        }
        let ids: HashSet<&String> = targets.iter().map(|(id, _, _)| id).collect();
        for c in clients.values_mut() {
            c.presence.watching.retain(|w| !ids.contains(w));
        }
    }
    if targets.is_empty() {
        return 0;
    }
    {
        let mut revoked = lock_std(&state.revoked_clients);
        for (id, _, _) in &targets {
            revoked.insert(id.clone());
        }
    }
    for (_, tx, _) in &targets {
        let _ = tx.send(notice.clone());
    }
    let closers: Vec<Arc<Notify>> = targets.iter().map(|(_, _, fc)| fc.clone()).collect();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        for fc in closers {
            fc.notify_one();
        }
    });
    broadcast_presence(state).await;
    targets.len()
}

/// Desconecta todas as sessões de um apelido (resgate do código pessoal
/// pelo dono: quem estiver dentro com aquele apelido cai e, para voltar,
/// já entra sem código — ou define um novo). Sessões de dono com o mesmo
/// apelido ficam (o dono resgatando o próprio código não se derruba).
async fn disconnect_name(state: &SharedState, name: &str, notice: String) -> usize {
    let key = profile_key(name);
    let mut targets: Vec<(String, mpsc::UnboundedSender<String>, Arc<Notify>)> = Vec::new();
    {
        let mut clients = state.clients.lock().await;
        for (id, c) in clients.iter_mut() {
            if !c.presence.name.is_empty()
                && profile_key(&c.presence.name) == key
                && !c.presence.is_owner
            {
                targets.push((id.clone(), c.tx.clone(), c.force_close.clone()));
                c.presence.voice_channel = None;
                c.presence.camera = false;
                c.presence.screen = false;
                c.presence.watching.clear();
                c.presence.name = String::new();
            }
        }
        let ids: HashSet<&String> = targets.iter().map(|(id, _, _)| id).collect();
        for c in clients.values_mut() {
            c.presence.watching.retain(|w| !ids.contains(w));
        }
    }
    if targets.is_empty() {
        return 0;
    }
    {
        let mut revoked = lock_std(&state.revoked_clients);
        for (id, _, _) in &targets {
            revoked.insert(id.clone());
        }
    }
    for (_, tx, _) in &targets {
        let _ = tx.send(notice.clone());
    }
    let closers: Vec<Arc<Notify>> = targets.iter().map(|(_, _, fc)| fc.clone()).collect();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        for fc in closers {
            fc.notify_one();
        }
    });
    broadcast_presence(state).await;
    targets.len()
}

/// Alvo de kick/ban/unban: target_id de uma sessão online (client_id da
/// presença, como nas outras ações do dono) OU name + user_id direto
/// (serve para quem está offline, ex.: desbanir). Devolve (apelido, user_id).
async fn resolve_owner_target(
    state: &SharedState,
    v: &serde_json::Value,
) -> Result<(String, String), String> {
    let target_id = v.get("target_id").and_then(|x| x.as_str()).unwrap_or("");
    if !target_id.is_empty() {
        let clients = state.clients.lock().await;
        return match clients.get(target_id) {
            Some(c) if !c.presence.name.is_empty() => {
                Ok((c.presence.name.clone(), c.presence.user_id.clone()))
            }
            _ => Err("Pessoa não encontrada (talvez tenha saído).".to_string()),
        };
    }
    let name = v
        .get("name")
        .and_then(|x| x.as_str())
        .and_then(sanitize_name)
        .or_else(|| v.get("nick").and_then(|x| x.as_str()).and_then(sanitize_name));
    let user_id = v.get("user_id").and_then(|x| x.as_str()).unwrap_or("");
    match name {
        Some(n) if valid_user_id(user_id) => Ok((n, user_id.to_string())),
        _ => Err(
            "Informe target_id (pessoa online) ou name + user_id para essa ação.".to_string(),
        ),
    }
}

/// Recusa de kick/ban: nunca contra si mesmo nem contra outro dono
/// online. (Dono offline não é reconhecível — mas quem prova a senha de
/// dono no hello não é barrado por ban/expulsão, então ninguém se tranca.)
async fn owner_target_refusal(
    state: &SharedState,
    s: &Session,
    target_name: &str,
    target_user_id: &str,
) -> Option<&'static str> {
    if identity_matches(target_name, target_user_id, &s.name, &s.user_id) {
        return Some("Não dá para fazer isso consigo mesmo.");
    }
    let clients = state.clients.lock().await;
    if clients.values().any(|c| {
        c.presence.is_owner
            && identity_matches(&c.presence.name, &c.presence.user_id, target_name, target_user_id)
    }) {
        return Some("Não dá para fazer isso com outro dono.");
    }
    None
}

/// Envia a recusa direto (sem spawn) e espera um instante para a
/// mensagem sair antes de a conexão fechar (quem chama retorna false).
async fn send_and_close(state: &SharedState, client_id: &str, payload: String) {
    {
        let clients = state.clients.lock().await;
        if let Some(c) = clients.get(client_id) {
            let _ = c.tx.send(payload);
        }
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "app": "FST", "version": env!("CARGO_PKG_VERSION") }))
}

async fn config(State(state): State<SharedState>) -> Json<serde_json::Value> {
    let server = { server_public_json(&*state.data.lock().await) };
    Json(serde_json::json!({
        "senha_required": current_senha(&state).await.is_some(),
        "dono_enabled": current_dono_senha(&state).await.is_some(),
        "ice_servers": state.ice_servers,
        "server_time_ms": now_ms(),
        "server": server,
    }))
}

// --- página e assets embutidos: página sempre nova -------------------------
// Depois de atualizar o servidor, ninguém pode ficar com a página velha
// em cache. A página e os assets vão com Cache-Control: no-cache (o
// navegador/App pode guardar, mas é OBRIGADO a revalidar antes de usar)
// + ETag derivado do conteúdo embutido: se nada mudou, o servidor
// responde 304 sem corpo (rápido); se o binário é novo, o ETag muda e
// a versão nova desce na hora. Vale atrás do túnel Cloudflare (cabeçalhos
// passam) e no app de PC (localhost/túnel). Uploads/avatares seguem com
// cache próprio (private, 1 dia) — arquivo de upload nunca muda.
fn asset_etag(bytes: &[u8]) -> String {
    // FNV-1a 64: suficiente para distinguir versões do conteúdo embutido
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("\"fst-{}-{:016x}\"", env!("CARGO_PKG_VERSION"), hash)
}

fn asset_response(
    headers: &HeaderMap,
    content_type: &'static str,
    bytes: &'static [u8],
) -> axum::response::Response {
    let etag = asset_etag(bytes);
    let if_none_match = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    // aceita lista e o prefixo fraco W/ que alguns proxies acrescentam
    let fresh = if_none_match
        .split(',')
        .any(|c| c.trim().trim_start_matches("W/") == etag);
    let base = [
        (header::CACHE_CONTROL, "no-cache, must-revalidate".to_string()),
        (header::ETAG, etag),
    ];
    if fresh {
        (StatusCode::NOT_MODIFIED, base).into_response()
    } else {
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, content_type.to_string())],
            base,
            bytes,
        )
            .into_response()
    }
}

async fn index(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "text/html; charset=utf-8",
        include_bytes!("../web/index.html"),
    )
}
async fn app_js(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "text/javascript; charset=utf-8",
        include_bytes!("../web/app.js"),
    )
}
async fn style_css(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "text/css; charset=utf-8",
        include_bytes!("../web/style.css"),
    )
}
async fn logo_png(headers: HeaderMap) -> axum::response::Response {
    asset_response(&headers, "image/png", include_bytes!("../web/logo.png"))
}
// PWA instalável no celular: manifest, service worker e ícones gerados
// da logo. O service worker NÃO cacheia a página (ver web/sw.js).
async fn manifest(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "application/manifest+json; charset=utf-8",
        include_bytes!("../web/manifest.webmanifest"),
    )
}
async fn service_worker(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "text/javascript; charset=utf-8",
        include_bytes!("../web/sw.js"),
    )
}
async fn icon_192(headers: HeaderMap) -> axum::response::Response {
    asset_response(&headers, "image/png", include_bytes!("../web/icon-192.png"))
}
async fn icon_512(headers: HeaderMap) -> axum::response::Response {
    asset_response(&headers, "image/png", include_bytes!("../web/icon-512.png"))
}
async fn icon_maskable(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "image/png",
        include_bytes!("../web/icon-maskable-512.png"),
    )
}
async fn apple_touch_icon(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "image/png",
        include_bytes!("../web/apple-touch-icon.png"),
    )
}

// ---------------------------------------------------------------------------
// HTTP: upload de anexo / foto de perfil e entrega dos arquivos
//
// Corpo bruto (sem multipart): os metadados vão em cabeçalhos.
//   POST /api/upload   (anexo de chat/DM, até 10 MB)
//   POST /api/avatar   (foto de perfil, imagem até 1 MB)
// Cabeçalhos: X-FST-Name (apelido, percent-encoded), X-FST-User-Id,
// X-FST-Filename (nome original, percent-encoded), X-FST-Senha (se o
// servidor tiver senha) e Content-Type do arquivo. O nome no disco é
// gerado pelo servidor (<uuid>.<ext> em uploads/, foto em uploads/avatars/);
// o nome do cliente nunca vira caminho. GET /uploads/<id> entrega o
// arquivo com o content-type certo e nosniff.
// ---------------------------------------------------------------------------

fn pct_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn header_str(headers: &HeaderMap, name: &str) -> String {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string()
}

fn json_error(status: StatusCode, msg: &str) -> (StatusCode, Json<serde_json::Value>) {
    (status, Json(serde_json::json!({ "error": msg })))
}

/// Identidade do upload: apelido válido + senha do servidor (se houver).
/// (Identidade continua sendo por apelido, como no resto do FST.)
/// A senha aqui passa pelo mesmo limite de tentativas do hello — sem
/// isso, o upload seria o desvio para testar senha sem limite. Banido
/// ou expulso também não sobe arquivo.
async fn upload_identity(
    state: &SharedState,
    headers: &HeaderMap,
    ip: &str,
) -> Result<(String, String), (StatusCode, Json<serde_json::Value>)> {
    let name = sanitize_name(&pct_decode(&header_str(headers, "x-fst-name")))
        .ok_or_else(|| json_error(StatusCode::BAD_REQUEST, "Apelido inválido."))?;
    let user_id = header_str(headers, "x-fst-user-id");
    let user_id = if valid_user_id(&user_id) { user_id } else { profile_key(&name) };
    if let Some(senha) = current_senha(state).await {
        let key = auth_key("servidor", ip, &name);
        if let Some(retry) = auth_blocked_for(state, &key, now_ms()) {
            return Err(json_error(
                StatusCode::TOO_MANY_REQUESTS,
                &format!("Muitas tentativas de senha. Aguarde {}s e tente de novo.", retry),
            ));
        }
        let given = pct_decode(&header_str(headers, "x-fst-senha"));
        if !senha.verify(&given) {
            let msg = match auth_failed(state, &key, now_ms()) {
                Some(secs) => format!(
                    "Senha do servidor incorreta. Muitas tentativas: aguarde {}s.",
                    secs
                ),
                None => "Senha do servidor incorreta.".to_string(),
            };
            return Err(json_error(StatusCode::UNAUTHORIZED, &msg));
        }
        auth_succeeded(state, &key);
    }
    // código pessoal do apelido (se tiver): mesmo limite de tentativas
    // do hello, chave codigo|IP|apelido
    let pin_hash = {
        let data = state.data.lock().await;
        data.profiles
            .get(&profile_key(&name))
            .and_then(|p| p.pin_hash.clone())
    };
    if let Some(stored) = pin_hash {
        let key = auth_key("codigo", ip, &name);
        if let Some(retry) = auth_blocked_for(state, &key, now_ms()) {
            return Err(json_error(
                StatusCode::TOO_MANY_REQUESTS,
                &format!(
                    "Muitas tentativas de código pessoal. Aguarde {}s e tente de novo.",
                    retry
                ),
            ));
        }
        let given = pct_decode(&header_str(headers, "x-fst-pin"));
        if !verify_pin_hash(&stored, &given) {
            let msg = match auth_failed(state, &key, now_ms()) {
                Some(secs) => format!(
                    "Código pessoal incorreto. Muitas tentativas: aguarde {}s.",
                    secs
                ),
                None => "Código pessoal incorreto.".to_string(),
            };
            return Err(json_error(StatusCode::UNAUTHORIZED, &msg));
        }
        auth_succeeded(state, &key);
    }
    {
        let data = state.data.lock().await;
        if find_ban(&data, &name, &user_id).is_some() {
            return Err(json_error(
                StatusCode::FORBIDDEN,
                "Você foi banido deste servidor pelo dono.",
            ));
        }
    }
    let kicked_retry = {
        let mut kicked = lock_std(&state.kicked);
        active_kick(&mut kicked, &name, &user_id, now_ms())
    };
    if kicked_retry.is_some() {
        return Err(json_error(
            StatusCode::FORBIDDEN,
            "Você foi expulso pelo dono e ainda não pode voltar.",
        ));
    }
    Ok((name, user_id))
}

async fn handle_upload(
    state: &SharedState,
    headers: &HeaderMap,
    ip: &str,
    body: Bytes,
    avatar: bool,
) -> (StatusCode, Json<serde_json::Value>) {
    handle_upload_kind(state, headers, ip, body, if avatar { "avatar" } else { "file" }).await
}

/// avatar = foto de perfil; banner = fundo do cartão de perfil.
/// Os dois: imagem até 1 MB validada igual, guardada em uploads/<tipo>/.
async fn handle_upload_kind(
    state: &SharedState,
    headers: &HeaderMap,
    ip: &str,
    body: Bytes,
    target: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    let avatar = target == "avatar";
    let banner = target == "banner";
    let (name, user_id) = match upload_identity(state, headers, ip).await {
        Ok(x) => x,
        Err(e) => return e,
    };
    // anti-spam: teto de uploads aceitos por minuto e por pessoa
    {
        let now = now_ms();
        let mut log = state.upload_log.lock().await;
        let entries = log.entry(user_id.clone()).or_default();
        entries.retain(|t| now - *t < 60_000);
        if entries.len() >= MAX_UPLOADS_PER_MINUTE {
            return json_error(
                StatusCode::TOO_MANY_REQUESTS,
                "Muitos arquivos seguidos. Espere um minuto e tente de novo.",
            );
        }
    }
    let original = sanitize_original_name(&pct_decode(&header_str(headers, "x-fst-filename")));
    let content_type = header_str(headers, header::CONTENT_TYPE.as_str());
    let (ext, mime, kind) = match validate_upload(&original, &content_type, &body, avatar || banner) {
        Ok(x) => x,
        Err(msg) => return json_error(StatusCode::BAD_REQUEST, &msg),
    };

    let id = Uuid::new_v4().to_string();
    let disk_name = if avatar {
        format!("avatars/{}.{}", id, ext)
    } else if banner {
        format!("banners/{}.{}", id, ext)
    } else {
        format!("{}.{}", id, ext)
    };
    let path = state.uploads_dir.join(&disk_name);
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Não consegui criar a pasta de uploads no servidor.");
        }
    }
    if std::fs::write(&path, &body).is_err() {
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Não consegui guardar o arquivo no servidor.");
    }
    let meta = UploadMeta {
        id: id.clone(),
        disk_name,
        original_name: original.clone(),
        size: body.len() as u64,
        mime: mime.to_string(),
        kind: if banner { "banner".to_string() } else { kind.to_string() },
        uploader: name.clone(),
        created_at: now_ms(),
    };
    let url = format!("/uploads/{}", id);
    {
        let mut data = state.data.lock().await;
        // foto nova substitui a antiga no perfil (a antiga fica órfã em
        // uploads/avatars/; apagar é manual — documentado no README)
        if avatar {
            let profile = data.profiles.entry(profile_key(&name)).or_default();
            profile.avatar = Some(url.clone());
        }
        if banner {
            let profile = data.profiles.entry(profile_key(&name)).or_default();
            profile.banner = Some(url.clone());
        }
        data.uploads.insert(id.clone(), meta);
        save_data(&state.data_file, &data);
    }
    {
        let mut log = state.upload_log.lock().await;
        log.entry(user_id).or_default().push(now_ms());
    }
    if avatar || banner {
        // presença + perfis de todo mundo já mostram a foto/banner novo
        let profile = {
            let data = state.data.lock().await;
            data.profiles.get(&profile_key(&name)).cloned().unwrap_or_default()
        };
        {
            let mut clients = state.clients.lock().await;
            for c in clients.values_mut() {
                if profile_key(&c.presence.name) == profile_key(&name) {
                    c.presence.avatar = profile.avatar.clone();
                }
            }
        }
        broadcast_profile(state, &name, &profile).await;
        broadcast_presence(state).await;
    }
    (
        StatusCode::OK,
        Json(serde_json::json!({
            "id": id,
            "name": original,
            "size": body.len(),
            "mime": mime,
            "kind": if avatar || banner { "image" } else { kind },
            "url": url,
        })),
    )
}

async fn upload_file(
    State(state): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
    );
    handle_upload(&state, &headers, &ip, body, false).await
}

async fn upload_banner(
    State(state): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
    );
    handle_upload_kind(&state, &headers, &ip, body, "banner").await
}

async fn upload_avatar(
    State(state): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
    );
    handle_upload(&state, &headers, &ip, body, true).await
}


/// Ícone do servidor (painel do admin): só dono, imagem validada igual
/// à foto de perfil (png/jpg/webp até 1 MB, magic bytes). Cabeçalhos de
/// identidade iguais ao upload + X-FST-Dono-Senha com a senha de dono
/// (mesmo limite de tentativas do hello).
async fn upload_server_icon(
    State(state): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
    );
    let (name, _user_id) = match upload_identity(&state, &headers, &ip).await {
        Ok(x) => x,
        Err(e) => return e,
    };
    let dono_cred = match current_dono_senha(&state).await {
        Some(c) => c,
        None => return json_error(StatusCode::FORBIDDEN,
            "Este servidor não tem senha de dono configurada."),
    };
    let key = auth_key("dono", &ip, &name);
    if let Some(retry) = auth_blocked_for(&state, &key, now_ms()) {
        return json_error(StatusCode::TOO_MANY_REQUESTS,
            &format!("Muitas tentativas de senha de dono. Aguarde {}s.", retry));
    }
    let given = pct_decode(&header_str(&headers, "x-fst-dono-senha"));
    if given.is_empty() || !dono_cred.verify(&given) {
        let msg = match auth_failed(&state, &key, now_ms()) {
            Some(secs) => format!(
                "Senha de dono incorreta. Muitas tentativas: aguarde {}s.", secs),
            None => "Senha de dono incorreta.".to_string(),
        };
        return json_error(StatusCode::UNAUTHORIZED, &msg);
    }
    auth_succeeded(&state, &key);
    let original = sanitize_original_name(&pct_decode(&header_str(&headers, "x-fst-filename")));
    let content_type = header_str(&headers, header::CONTENT_TYPE.as_str());
    let (ext, mime, _kind) = match validate_upload(&original, &content_type, &body, true) {
        Ok(x) => x,
        Err(msg) => return json_error(StatusCode::BAD_REQUEST, &msg),
    };
    let id = Uuid::new_v4().to_string();
    let disk_name = format!("server-icon/{}.{}", id, ext);
    let path = state.uploads_dir.join(&disk_name);
    if let Some(parent) = path.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            return json_error(StatusCode::INTERNAL_SERVER_ERROR,
                "Não consegui criar a pasta de uploads no servidor.");
        }
    }
    if std::fs::write(&path, &body).is_err() {
        return json_error(StatusCode::INTERNAL_SERVER_ERROR,
            "Não consegui guardar o ícone no servidor.");
    }
    let url = format!("/uploads/{}", id);
    {
        let mut data = state.data.lock().await;
        data.uploads.insert(id.clone(), UploadMeta {
            id: id.clone(),
            disk_name,
            original_name: original.clone(),
            size: body.len() as u64,
            mime: mime.to_string(),
            kind: "server_icon".to_string(),
            uploader: name.clone(),
            created_at: now_ms(),
        });
        data.server.icon = Some(url.clone());
        push_owner_log(&mut data, OwnerLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: now_ms(),
            actor: name.clone(),
            actor_user_id: String::new(),
            action: "set_server_icon".to_string(),
            target_name: String::new(),
            target_user_id: String::new(),
            detail: "ícone do servidor trocado pelo painel".to_string(),
        });
        save_data(&state.data_file, &data);
    }
    broadcast_server(&state).await;
    broadcast_owner_log(&state).await;
    (StatusCode::OK, Json(serde_json::json!({
        "id": id, "name": original, "size": body.len(),
        "mime": mime, "kind": "server_icon", "url": url,
    })))
}

/// Avisa todo mundo de um perfil novo (invisível mascarado p/ os outros).
async fn broadcast_profile(state: &SharedState, name: &str, profile: &Profile) {
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if c.presence.name.is_empty() {
            continue;
        }
        let is_self = profile_key(&c.presence.name) == profile_key(name);
        let shown = profile_for_others(profile, is_self);
        let _ = c.tx.send(
            serde_json::json!({
                "event": "profile_updated",
                "name": name,
                "profile": shown,
            })
            .to_string(),
        );
    }
}

/// Entrega um arquivo de uploads/ pelo id. O id precisa existir no
/// registro: caminho do cliente nunca é usado (sem path traversal).
async fn serve_upload(
    State(state): State<SharedState>,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let not_found = || {
        (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            Vec::new(),
        )
            .into_response()
    };
    if id.is_empty() || id.len() > 64 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return not_found();
    }
    let meta = {
        let data = state.data.lock().await;
        data.uploads.get(&id).cloned()
    };
    let meta = match meta {
        Some(m) => m,
        None => return not_found(),
    };
    // disk_name é gerado pelo servidor; mesmo assim, confere o formato
    let disk_ok = meta
        .disk_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '/'))
        && !meta.disk_name.contains("..");
    if !disk_ok {
        return not_found();
    }
    let bytes = match std::fs::read(state.uploads_dir.join(&meta.disk_name)) {
        Ok(b) => b,
        Err(_) => return not_found(),
    };
    // imagem/foto mostra inline; o resto baixa com o nome original
    let disposition = if meta.kind == "image" || meta.kind == "avatar" || meta.kind == "banner" || meta.kind == "server_icon" {
        "inline".to_string()
    } else {
        let safe: String = meta
            .original_name
            .chars()
            .filter(|c| !c.is_control() && *c != '"' && *c != '\\')
            .collect();
        format!(
            "attachment; filename=\"{}\"; filename*=UTF-8''{}",
            safe.chars().filter(|c| c.is_ascii()).collect::<String>(),
            pct_encode(&safe)
        )
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, meta.mime.clone()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, "private, max-age=86400".to_string()),
        ],
        bytes,
    )
        .into_response()
}

fn pct_encode(raw: &str) -> String {
    let mut out = String::new();
    for b in raw.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Download do backup do painel: exige o token de uso único que só uma
/// sessão de dono gera (owner_action backup_token). Sem token válido,
/// 401 e nada vaza. A cópia vai sem hashes (ver sanitized_backup).
async fn admin_backup(
    State(state): State<SharedState>,
    headers: HeaderMap,
) -> axum::response::Response {
    let token = header_str(&headers, "x-fst-backup-token");
    let valid = {
        let mut map = lock_std(&state.backup_tokens);
        !token.is_empty() && consume_backup_token(&mut map, &token, now_ms())
    };
    if !valid {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
            serde_json::json!({ "error": "Token de backup inválido ou vencido. Gere outro no painel do admin." })
                .to_string(),
        )
            .into_response();
    }
    let body = {
        let data = state.data.lock().await;
        serde_json::to_string_pretty(&sanitized_backup(&data))
            .unwrap_or_else(|_| "{}".to_string())
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"fst-backup.json\"".to_string(),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        ],
        body,
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// WebSocket
// ---------------------------------------------------------------------------

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> impl IntoResponse {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
    );
    ws.max_message_size(MAX_WS_BYTES)
        .max_frame_size(MAX_WS_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, state, ip))
}

struct Session {
    client_id: String,
    user_id: String,
    name: String,
    /// IP de quem conectou (real atrás do túnel; ver client_ip)
    ip: String,
    authed: bool,
    is_owner: bool,
    /// instantes das últimas mensagens de chat (anti-spam simples)
    recent_msgs: Vec<i64>,
    /// pedidos ao painel do admin / avisos gerais (limite por sessão)
    recent_admin: Vec<i64>,
    recent_announcements: Vec<i64>,
    /// regras pendentes de aceite: não fala/entra em voz até aceitar
    rules_pending: bool,
    /// última miniatura de prévia enviada (limite de frequência)
    last_preview_ms: i64,
}

async fn handle_socket(socket: WebSocket, state: SharedState, ip: String) {
    use futures_util::{SinkExt, StreamExt};

    let client_id = Uuid::new_v4().to_string();
    let force_close = Arc::new(Notify::new());
    let mut rx = state.tx.subscribe();
    let (direct_tx, mut direct_rx) = mpsc::unbounded_channel::<String>();
    {
        let mut clients = state.clients.lock().await;
        clients.insert(
            client_id.clone(),
            ClientHandle {
                tx: direct_tx.clone(),
                presence: Presence {
                    id: client_id.clone(),
                    ..Default::default()
                },
                muted_since_ms: None,
                force_close: force_close.clone(),
            },
        );
    }

    let (mut sender, mut receiver) = socket.split();

    // Tarefa de envio: broadcast + direto + ping de heartbeat.
    let mut send_task = tokio::spawn(async move {
        let mut ping = tokio::time::interval(Duration::from_secs(30));
        ping.tick().await; // primeiro tick é imediato; pula
        loop {
            tokio::select! {
                result = rx.recv() => match result {
                    Ok(text) => {
                        if sender.send(WsMessage::Text(text.into())).await.is_err() { break; }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                },
                maybe = direct_rx.recv() => match maybe {
                    Some(text) => {
                        if sender.send(WsMessage::Text(text.into())).await.is_err() { break; }
                    }
                    None => break,
                },
                _ = ping.tick() => {
                    if sender.send(WsMessage::Ping(Vec::new().into())).await.is_err() { break; }
                }
                // dono expulsou/baniu esta sessão: fecha o socket
                _ = force_close.notified() => break,
            }
        }
    });

    // Tarefa de recebimento.
    let state2 = state.clone();
    let cid2 = client_id.clone();
    let mut recv_task = tokio::spawn(async move {
        let mut session = Session {
            client_id: cid2.clone(),
            user_id: String::new(),
            name: String::new(),
            ip,
            authed: false,
            is_owner: false,
            recent_msgs: Vec::new(),
            recent_admin: Vec::new(),
            recent_announcements: Vec::new(),
            rules_pending: false,
            last_preview_ms: 0,
        };
        while let Some(Ok(msg)) = receiver.next().await {
            match msg {
                WsMessage::Text(text) => {
                    if text.len() > MAX_WS_BYTES {
                        continue;
                    }
                    let value: serde_json::Value = match serde_json::from_str(&text) {
                        Ok(v) => v,
                        Err(_) => continue, // entrada malformada: ignora, nunca quebra
                    };
                    let keep = handle_event(&state2, &mut session, &value).await;
                    if !keep {
                        break;
                    }
                }
                WsMessage::Close(_) => break,
                _ => {} // Ping/Pong/Binary: o navegador responde pong sozinho
            }
        }
    });

    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }

    // Desconexão: limpa presença/voz. O YouTube NÃO depende de quem colocou:
    // o estado é do servidor, então o vídeo continua para os outros.
    {
        let mut clients = state.clients.lock().await;
        clients.remove(&client_id);
    }
    lock_std(&state.revoked_clients).remove(&client_id);
    broadcast_presence(&state).await;
}

/// Processa um evento do cliente. Retorna false se a conexão deve fechar.
async fn handle_event(state: &SharedState, s: &mut Session, v: &serde_json::Value) -> bool {
    // sessão expulsa/banida pelo dono: qualquer evento fecha a conexão
    if lock_std(&state.revoked_clients).contains(&s.client_id) {
        return false;
    }
    let event = match v.get("event").and_then(|x| x.as_str()) {
        Some(e) => e,
        None => return true,
    };

    // --- entrada -----------------------------------------------------------
    if event == "hello" {
        let name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
        let name = match sanitize_name(name) {
            Some(n) => n,
            None => {
                send_direct(state, &s.client_id, err_json("Apelido inválido."));
                return true;
            }
        };
        let user_id_raw = v.get("user_id").and_then(|x| x.as_str()).unwrap_or("");
        let user_id = if valid_user_id(user_id_raw) {
            user_id_raw.to_string()
        } else {
            Uuid::new_v4().to_string()
        };
        let now = now_ms();

        // dono: só com FST_DONO_SENHA definida E a senha certa no hello.
        // Senha errada não derruba a entrada — só não vira dono — mas
        // conta no limite de tentativas (chave dono|IP|apelido); durante
        // o bloqueio nem a senha certa vira dono (espera de até 60s, e
        // o welcome avisa em owner_blocked_until_ms).
        let mut dono_blocked_until: Option<i64> = None;
        let dono_cred = current_dono_senha(state).await;
        let is_owner = match &dono_cred {
            Some(expected) => {
                let given = v.get("dono_senha").and_then(|x| x.as_str()).unwrap_or("");
                if given.is_empty() {
                    false // campo opcional vazio não é tentativa
                } else {
                    let key = auth_key("dono", &s.ip, &name);
                    if let Some(retry) = auth_blocked_for(state, &key, now) {
                        dono_blocked_until = Some(now + retry * 1000);
                        false
                    } else if expected.verify(given) {
                        auth_succeeded(state, &key);
                        true
                    } else {
                        if let Some(secs) = auth_failed(state, &key, now) {
                            dono_blocked_until = Some(now + secs * 1000);
                        }
                        false
                    }
                }
            }
            None => false,
        };

        // senha do servidor: comparação em tempo constante e limite de
        // tentativas (chave servidor|IP|apelido). Quem provou ser dono
        // não fica trancado pelo bloqueio (mas a senha do servidor
        // continua exigida e errar continua contando).
        if let Some(senha) = current_senha(state).await {
            let key = auth_key("servidor", &s.ip, &name);
            if !is_owner {
                if let Some(retry) = auth_blocked_for(state, &key, now) {
                    send_and_close(
                        state,
                        &s.client_id,
                        err_json_code(
                            &format!(
                                "Muitas tentativas de senha. Aguarde {}s e tente de novo.",
                                retry
                            ),
                            "rate_limited",
                            Some(retry),
                        ),
                    )
                    .await;
                    return false;
                }
            }
            let given = v.get("senha").and_then(|x| x.as_str()).unwrap_or("");
            if !senha.verify(given) {
                let payload = match auth_failed(state, &key, now) {
                    Some(secs) => err_json_code(
                        &format!(
                            "Senha do servidor incorreta. Muitas tentativas: aguarde {}s.",
                            secs
                        ),
                        "rate_limited",
                        Some(secs),
                    ),
                    None => err_json_code(
                        "Senha do servidor incorreta.",
                        "wrong_password",
                        None,
                    ),
                };
                send_and_close(state, &s.client_id, payload).await;
                return false;
            }
            auth_succeeded(state, &key);
        }

        // código pessoal do apelido (opcional): se o apelido tem código,
        // entrar com ele exige o código — é o que impede quem tem a senha
        // do servidor de entrar como outra pessoa e ler as DMs dela.
        // Apelido sem código entra como sempre. Mesmo limite progressivo
        // (chave codigo|IP|apelido); erro fecha a conexão com código
        // estável p/ a tela mostrar o campo, sem loop de reconexão.
        let pin_hash = {
            let data = state.data.lock().await;
            data.profiles
                .get(&profile_key(&name))
                .and_then(|p| p.pin_hash.clone())
        };
        if let Some(stored) = pin_hash {
            let key = auth_key("codigo", &s.ip, &name);
            if let Some(retry) = auth_blocked_for(state, &key, now) {
                send_and_close(
                    state,
                    &s.client_id,
                    err_json_code(
                        &format!(
                            "Muitas tentativas de código pessoal. Aguarde {}s e tente de novo.",
                            retry
                        ),
                        "pin_rate_limited",
                        Some(retry),
                    ),
                )
                .await;
                return false;
            }
            let given = v.get("pin_code").and_then(|x| x.as_str()).unwrap_or("");
            if given.is_empty() {
                // sem código digitado não é "tentativa errada": só pede
                send_and_close(
                    state,
                    &s.client_id,
                    err_json_code(
                        &format!(
                            "O apelido {} tem código pessoal. Digite seu código para entrar.",
                            name
                        ),
                        "pin_required",
                        None,
                    ),
                )
                .await;
                return false;
            }
            if !verify_pin_hash(&stored, given) {
                let payload = match auth_failed(state, &key, now) {
                    Some(secs) => err_json_code(
                        &format!(
                            "Código pessoal incorreto. Muitas tentativas: aguarde {}s.",
                            secs
                        ),
                        "pin_rate_limited",
                        Some(secs),
                    ),
                    None => err_json_code(
                        "Código pessoal incorreto. Confira e tente de novo.",
                        "pin_wrong",
                        None,
                    ),
                };
                send_and_close(state, &s.client_id, payload).await;
                return false;
            }
            auth_succeeded(state, &key);
        }

        // banido/expulso não entra (mensagem distingue os dois). Quem
        // provou ser dono não é barrado: o dono nunca se tranca fora.
        if !is_owner {
            let ban = {
                let data = state.data.lock().await;
                find_ban(&data, &name, &user_id).cloned()
            };
            if let Some(ban) = ban {
                let msg = if ban.reason.is_empty() {
                    "Você foi banido deste servidor pelo dono. Fale com o dono se achar que foi engano.".to_string()
                } else {
                    format!(
                        "Você foi banido deste servidor pelo dono. Motivo: {}. Fale com o dono se achar que foi engano.",
                        ban.reason
                    )
                };
                send_and_close(state, &s.client_id, err_json_code(&msg, "banned", None))
                    .await;
                return false;
            }
            let kicked_retry = {
                let mut kicked = lock_std(&state.kicked);
                active_kick(&mut kicked, &name, &user_id, now)
            };
            if let Some(retry) = kicked_retry {
                let mins = (retry + 59) / 60;
                send_and_close(
                    state,
                    &s.client_id,
                    err_json_code(
                        &format!(
                            "Você foi expulso pelo dono e só pode voltar em {} min.",
                            mins
                        ),
                        "kicked",
                        Some(retry),
                    ),
                )
                .await;
                return false;
            }
        }

        s.user_id = user_id;
        s.name = name;
        s.authed = true;
        s.is_owner = is_owner;
        s.rules_pending = false; // recalculado abaixo, já com o apelido
        // primeira vez deste apelido? (antes de registrar como conhecido;
        // quem já usava o FST não recebe boas-vindas retroativas)
        let first_time = {
            let data = state.data.lock().await;
            !nickname_already_known(&data, &s.name)
        };
        // painel do admin: lembra quem já entrou (aba Pessoas)
        // + boas-vindas automática na primeira entrada (mensagem do
        // sistema no canal configurado/#geral; entra no histórico antes
        // do welcome, então quem chegou já vê, e os outros recebem o
        // evento logo depois)
        let mut welcome_msg: Option<ChatMessage> = None;
        {
            let mut data = state.data.lock().await;
            let mut changed = remember_known_user(&mut data, &s.name, &s.user_id, now);
            if first_time && data.server.welcome_enabled {
                if let Some(channel_id) = welcome_channel_id(&data) {
                    let msg = ChatMessage {
                        id: Uuid::new_v4().to_string(),
                        channel_id: channel_id.clone(),
                        author: "Sistema".to_string(),
                        author_id: "fst-system".to_string(),
                        content: welcome_text(&data.server.welcome_message.clone(), &s.name),
                        timestamp: now,
                        edited: false,
                        reactions: vec![],
                        reply_to: None,
                        attachment: None,
                        system: true,
                    };
                    let list = data.messages.entry(channel_id.clone()).or_default();
                    list.push(msg.clone());
                    if list.len() > MAX_HISTORY_PER_CHANNEL {
                        let excess = list.len() - MAX_HISTORY_PER_CHANNEL;
                        list.drain(0..excess);
                    }
                    prune_pins(&mut data, &channel_id);
                    welcome_msg = Some(msg);
                    changed = true;
                }
            }
            if changed {
                save_data(&state.data_file, &data);
            }
        }

        let (channels, messages, pins, profile, profiles, my_dms, bans, owner_log, has_pin, owner_pins, roles, user_roles, server_public, categories, member_since, rules_pending) = {
            let data = state.data.lock().await;
            let profile = data
                .profiles
                .get(&profile_key(&s.name))
                .cloned()
                .unwrap_or_default();
            // perfis de todo mundo (p/ foto ao lado de mensagem antiga);
            // invisível dos outros chega mascarado como offline
            let profiles: HashMap<String, Profile> = data
                .profiles
                .iter()
                .map(|(k, p)| {
                    let is_self = *k == profile_key(&s.name);
                    (k.clone(), profile_for_others(p, is_self))
                })
                .collect();
            // minhas conversas DM: outro apelido -> mensagens
            let mut my_dms: HashMap<String, Vec<DmMessage>> = HashMap::new();
            for conv in data.dms.values() {
                if conv
                    .participants
                    .iter()
                    .any(|n| profile_key(n) == profile_key(&s.name))
                {
                    if let Some(other) = conv
                        .participants
                        .iter()
                        .find(|n| profile_key(n) != profile_key(&s.name))
                    {
                        my_dms.insert(other.clone(), conv.messages.clone());
                    }
                }
            }
            let has_pin = profile.pin_hash.is_some();
            let member_since = member_since_map(&data);
            let rules_pending = rules_required(&data, &s.name, s.is_owner);
            // meu perfil também vai sem o hash (has_pin diz o resto)
            let profile = profile_for_others(&profile, true);
            (
                sorted_channels(&data),
                data.messages.clone(),
                data.pins.clone(),
                profile,
                profiles,
                my_dms,
                data.bans.clone(),
                data.owner_log.clone(),
                has_pin,
                pin_nicknames(&data),
                data.roles.clone(),
                data.user_roles.clone(),
                server_public_json(&data),
                sorted_categories(&data),
                member_since,
                rules_pending,
            )
        };
        s.rules_pending = rules_pending;
        {
            let mut clients = state.clients.lock().await;
            if let Some(c) = clients.get_mut(&s.client_id) {
                c.presence.user_id = s.user_id.clone();
                c.presence.screen_preview = true;
                c.presence.member_since = member_since
                    .get(&profile_key(&s.name)).copied().unwrap_or(now);
                c.presence.name = s.name.clone();
                c.presence.avatar = profile.avatar.clone();
                c.presence.status = profile.status.clone();
                c.presence.activity = profile.activity.clone();
                c.presence.is_owner = s.is_owner;
                c.presence.role_id = user_roles
                    .get(&profile_key(&s.name))
                    .cloned()
                    .filter(|id| roles.iter().any(|r| &r.id == id));
            }
        }
        let users: Vec<Presence> = {
            let clients = state.clients.lock().await;
            let all: Vec<Presence> =
                clients.values().map(|c| c.presence.clone()).collect();
            presence_for(&all, &s.client_id)
        };
        let yt = {
            let yt = state.yt.lock().await;
            yt.to_json(now_ms())
        };
        let mut welcome = serde_json::json!({
            "event": "welcome",
            "client_id": s.client_id,
            "user_id": s.user_id,
            "name": s.name,
            "channels": channels,
            "messages": messages,
            "pins": pins,
            "users": users,
            "profile": profile,
            "profiles": profiles,
            "dms": my_dms,
            "is_owner": s.is_owner,
            "categories": categories,
            "member_since": member_since,
            "rules_pending": rules_pending,
            "roles": roles,
            "user_roles": user_roles,
            "server": server_public,
            "has_pin": has_pin,
            "dono_enabled": dono_cred.is_some(),
            "yt": yt,
            "server_time_ms": now_ms(),
        });
        // banidos e registro só vão para o dono (campo ausente p/ os demais)
        if s.is_owner {
            welcome["bans"] = serde_json::json!(bans);
            welcome["owner_log"] = serde_json::json!(owner_log);
            welcome["owner_pins"] = serde_json::json!(owner_pins);
        }
        if let Some(until) = dono_blocked_until {
            welcome["owner_blocked_until_ms"] = serde_json::json!(until);
        }
        send_direct(state, &s.client_id, welcome.to_string());
        if let Some(msg) = welcome_msg {
            // quem já estava dentro recebe a boas-vindas ao vivo
            // (quem chegou já a viu no histórico do welcome)
            let payload = serde_json::json!({ "event": "message", "message": msg }).to_string();
            let clients = state.clients.lock().await;
            for (id, c) in clients.iter() {
                if id != &s.client_id && !c.presence.name.is_empty() {
                    let _ = c.tx.send(payload.clone());
                }
            }
        }
        broadcast_presence(state).await;
        return true;
    }

    if !s.authed {
        return true; // qualquer outro evento exige hello antes
    }

    match event {
        "ping" => {
            send_direct(
                state,
                &s.client_id,
                serde_json::json!({ "event": "pong", "server_time_ms": now_ms() }).to_string(),
            );
        }

        // --- chat ----------------------------------------------------------
        "message" => {
            // anti-spam: no máximo 12 mensagens em 5 segundos
            let now = now_ms();
            s.recent_msgs.retain(|t| now - *t < 5000);
            if s.recent_msgs.len() >= 12 {
                send_direct(state, &s.client_id, err_json("Calma aí! Muitas mensagens seguidas."));
                return true;
            }
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let raw_content = v.get("content").and_then(|x| x.as_str()).unwrap_or("");
            let attachment_id = v
                .get("attachment_id")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            if s.rules_pending {
                send_direct(state, &s.client_id,
                    err_json("Aceite as regras do servidor para conversar."));
                return true;
            }
            let content = match valid_message_content(raw_content) {
                Some(c) => c,
                None if attachment_id.is_empty() => return true,
                None if raw_content.trim().is_empty() => String::new(),
                None => return true, // texto acima do limite, mesmo com anexo
            };
            // chat da sala de voz: canal de voz aceita mensagem de quem
            // está NA sala; histórico fica guardado e aparece ao entrar
            let my_voice = {
                let clients = state.clients.lock().await;
                clients.get(&s.client_id)
                    .and_then(|c| c.presence.voice_channel.clone())
            };
            let mut data = state.data.lock().await;
            let chan_kind = data.channels.iter()
                .find(|c| c.id == channel_id).map(|c| c.kind.clone());
            let allowed = match chan_kind.as_deref() {
                Some("text") => true,
                Some("voice") => my_voice.as_deref() == Some(channel_id),
                _ => false,
            };
            if !allowed {
                if chan_kind.as_deref() == Some("voice") {
                    send_direct(state, &s.client_id,
                        err_json("Entre na sala de voz para usar o chat dela."));
                }
                return true;
            }
            // comandos da casa: /dado e /moeda viram mensagem do sistema;
            // /shrug e /me viram mensagem normal transformada
            let mut system = false;
            let mut author = s.name.clone();
            let mut author_id = s.user_id.clone();
            let content = if attachment_id.is_empty() {
                let roll = |sides: i64| -> i64 {
                    let seed = Uuid::new_v4().as_u128();
                    ((seed % (sides.max(1) as u128)) as i64) + 1
                };
                if let Some(sys) = house_command(&content, &s.name, &roll) {
                    system = true;
                    author = "Sistema".to_string();
                    author_id = "fst-system".to_string();
                    sys
                } else if let Some(transformed) = transform_house_message(&content, &s.name) {
                    transformed
                } else { content }
            } else { content };
            // anexo só vale se existir no registro e não for foto de perfil
            let attachment = if attachment_id.is_empty() {
                None
            } else {
                match data.uploads.get(attachment_id) {
                    Some(m) if m.kind != "avatar" && m.kind != "banner" && m.kind != "server_icon" => Some(Attachment {
                        id: m.id.clone(),
                        name: m.original_name.clone(),
                        size: m.size,
                        mime: m.mime.clone(),
                        kind: m.kind.clone(),
                        url: format!("/uploads/{}", m.id),
                    }),
                    _ => {
                        send_direct(state, &s.client_id, err_json("Anexo não encontrado no servidor. Envie o arquivo de novo."));
                        return true;
                    }
                }
            };
            // resposta: só vale se a original existir NESTE canal;
            // referência inválida vira mensagem comum (não perde o texto)
            let reply_to = v
                .get("reply_to_id")
                .and_then(|x| x.as_str())
                .filter(|id| !id.is_empty() && id.len() <= 64)
                .and_then(|id| {
                    data.messages
                        .get(channel_id)
                        .and_then(|l| l.iter().find(|m| m.id == id))
                        .map(make_reply_ref)
                });
            let msg = ChatMessage {
                id: Uuid::new_v4().to_string(),
                channel_id: channel_id.to_string(),
                author,
                author_id,
                content,
                timestamp: now,
                edited: false,
                reactions: vec![],
                reply_to: if system { None } else { reply_to },
                attachment,
                system,
            };
            let list = data.messages.entry(channel_id.to_string()).or_default();
            list.push(msg.clone());
            if list.len() > MAX_HISTORY_PER_CHANNEL {
                let excess = list.len() - MAX_HISTORY_PER_CHANNEL;
                list.drain(0..excess);
            }
            prune_pins(&mut data, channel_id);
            save_data(&state.data_file, &data);
            drop(data);
            s.recent_msgs.push(now);
            let _ = state
                .tx
                .send(serde_json::json!({ "event": "message", "message": msg }).to_string());
        }

        "edit_message" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            let content = match v.get("content").and_then(|x| x.as_str()).and_then(valid_message_content) {
                Some(c) => c,
                None => return true,
            };
            let mut data = state.data.lock().await;
            if let Some(msg) = data
                .messages
                .get_mut(channel_id)
                .and_then(|l| l.iter_mut().find(|m| m.id == message_id))
            {
                if msg.author_id == s.user_id {
                    msg.content = content;
                    msg.edited = true;
                    let updated = msg.clone();
                    save_data(&state.data_file, &data);
                    drop(data);
                    let _ = state.tx.send(
                        serde_json::json!({ "event": "message_updated", "message": updated }).to_string(),
                    );
                }
            }
        }

        "delete_message" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            let mut data = state.data.lock().await;
            let mut removed = false;
            if let Some(list) = data.messages.get_mut(channel_id) {
                if let Some(pos) = list.iter().position(|m| {
                    m.id == message_id && (m.author_id == s.user_id || s.is_owner)
                }) {
                    list.remove(pos);
                    removed = true;
                }
            }
            let pins_changed = removed && prune_pins(&mut data, channel_id);
            let pins_now = if pins_changed {
                data.pins.get(channel_id).cloned().unwrap_or_default()
            } else {
                Vec::new()
            };
            if removed {
                save_data(&state.data_file, &data);
                drop(data);
                let _ = state.tx.send(
                    serde_json::json!({
                        "event": "message_deleted",
                        "channel_id": channel_id,
                        "message_id": message_id,
                    })
                    .to_string(),
                );
                if pins_changed {
                    let _ = state.tx.send(
                        serde_json::json!({
                            "event": "pins_updated",
                            "channel_id": channel_id,
                            "pins": pins_now,
                        })
                        .to_string(),
                    );
                }
            }
        }

        "reaction" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            let emoji = v.get("emoji").and_then(|x| x.as_str()).unwrap_or("").trim();
            if !valid_reaction(emoji) {
                return true;
            }
            let mut data = state.data.lock().await;
            let mut updated: Option<ChatMessage> = None;
            if let Some(msg) = data
                .messages
                .get_mut(channel_id)
                .and_then(|l| l.iter_mut().find(|m| m.id == message_id))
            {
                match msg.reactions.iter_mut().find(|r| r.emoji == emoji) {
                    Some(r) => {
                        // alterna: se já reagiu, tira; senão, coloca
                        if let Some(pos) = r.users.iter().position(|u| u == &s.user_id) {
                            r.users.remove(pos);
                        } else {
                            r.users.push(s.user_id.clone());
                        }
                    }
                    None => {
                        if msg.reactions.len() < MAX_REACTIONS_PER_MESSAGE {
                            msg.reactions.push(Reaction {
                                emoji: emoji.to_string(),
                                users: vec![s.user_id.clone()],
                            });
                        }
                    }
                }
                msg.reactions.retain(|r| !r.users.is_empty());
                updated = Some(msg.clone());
            }
            if let Some(msg) = updated {
                save_data(&state.data_file, &data);
                drop(data);
                let _ = state.tx.send(
                    serde_json::json!({ "event": "message_updated", "message": msg }).to_string(),
                );
            }
        }

        // Fixar/desafixar: qualquer pessoa pode (o dono vem numa leva futura).
        // Só mensagem existente de canal de texto; broadcast só se mudou.
        "pin_message" | "unpin_message" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            if message_id.is_empty() || message_id.len() > 64 {
                return true;
            }
            let mut data = state.data.lock().await;
            let exists = data
                .channels
                .iter()
                .any(|c| c.id == channel_id)
                && data
                    .messages
                    .get(channel_id)
                    .map(|l| l.iter().any(|m| m.id == message_id))
                    .unwrap_or(false);
            if !exists {
                return true;
            }
            let pins = data.pins.entry(channel_id.to_string()).or_default();
            let changed = toggle_pin(pins, message_id, event == "pin_message");
            if changed {
                let pins_now = pins.clone();
                save_data(&state.data_file, &data);
                drop(data);
                let _ = state.tx.send(
                    serde_json::json!({
                        "event": "pins_updated",
                        "channel_id": channel_id,
                        "pins": pins_now,
                    })
                    .to_string(),
                );
            }
        }

        "typing" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            if !channel_id.is_empty() && channel_id.len() <= 64 {
                let _ = state.tx.send(
                    serde_json::json!({
                        "event": "typing",
                        "channel_id": channel_id,
                        "client_id": s.client_id,
                        "name": s.name,
                    })
                    .to_string(),
                );
            }
        }

        "create_channel" => {
            let raw_name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let kind = if v.get("type").and_then(|x| x.as_str()) == Some("voice") {
                "voice"
            } else {
                "text"
            };
            let name = if kind == "voice" {
                // canal de voz pode ter nome "bonito" com espaços
                sanitize_name(raw_name)
            } else {
                sanitize_channel_name(raw_name)
            };
            let name = match name {
                Some(n) => n,
                None => {
                    send_direct(state, &s.client_id, err_json("Nome de canal inválido."));
                    return true;
                }
            };
            let mut data = state.data.lock().await;
            if data.channels.len() >= MAX_CHANNELS {
                send_direct(state, &s.client_id, err_json("Limite de canais atingido."));
                return true;
            }
            if data
                .channels
                .iter()
                .any(|c| c.kind == kind && c.name.eq_ignore_ascii_case(&name))
            {
                send_direct(state, &s.client_id, err_json("Já existe um canal com esse nome."));
                return true;
            }
            let category_id = v.get("category_id").and_then(|x| x.as_str())
                .filter(|id| data.categories.iter().any(|c| &c.id == id))
                .map(|id| id.to_string());
            let position = next_channel_position(&data, kind, category_id.as_deref());
            let channel = Channel {
                id: Uuid::new_v4().to_string(),
                name,
                kind: kind.to_string(),
                topic: String::new(),
                afk: false,
                category_id,
                position,
            };
            data.channels.push(channel.clone());
            save_data(&state.data_file, &data);
            drop(data);
            let _ = state.tx.send(
                serde_json::json!({ "event": "channel_created", "channel": channel }).to_string(),
            );
        }

        // --- voz / presença --------------------------------------------------
        "voice_join" => {
            if s.rules_pending {
                send_direct(state, &s.client_id,
                    err_json("Aceite as regras do servidor para entrar na voz."));
                return true;
            }
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let (is_voice, afk_id) = {
                let data = state.data.lock().await;
                (
                    data.channels.iter().any(|c| c.id == channel_id && c.kind == "voice"),
                    data.server.afk_channel_id.clone(),
                )
            };
            if is_voice {
                let mut clients = state.clients.lock().await;
                if let Some(c) = clients.get_mut(&s.client_id) {
                    c.presence.voice_channel = Some(channel_id.to_string());
                    c.presence.muted = v.get("muted").and_then(|x| x.as_bool()).unwrap_or(false)
                        || c.presence.server_muted
                        || c.presence.server_deafened;
                    c.presence.deafened = v.get("deafened").and_then(|x| x.as_bool()).unwrap_or(false)
                        || c.presence.server_deafened;
                    c.presence.camera = false;
                    c.presence.screen = false;
                    c.presence.watching.clear();
                    // relógio do AFK: entrou mudo, começa a contar agora
                    c.muted_since_ms = None;
                    refresh_muted_since(c, afk_id.as_deref(), now_ms());
                }
                drop(clients);
                broadcast_presence(state).await;
            }
        }

        "voice_leave" => {
            let mut clients = state.clients.lock().await;
            if let Some(c) = clients.get_mut(&s.client_id) {
                c.presence.voice_channel = None;
                c.presence.camera = false;
                c.presence.screen = false;
                c.presence.watching.clear();
                c.muted_since_ms = None; // fora de voz não conta p/ o AFK
            }
            // quem assistia a tela dele sai da contagem junto
            for c in clients.values_mut() {
                c.presence.watching.retain(|id| id != &s.client_id);
            }
            drop(clients);
            broadcast_presence(state).await;
        }

        "voice_state" => {
            let afk_id = { state.data.lock().await.server.afk_channel_id.clone() };
            let mut clients = state.clients.lock().await;
            if let Some(c) = clients.get_mut(&s.client_id) {
                if let Some(x) = v.get("muted").and_then(|x| x.as_bool()) {
                    // mutado pelo dono: não desmuta sozinho
                    c.presence.muted = x || c.presence.server_muted || c.presence.server_deafened;
                }
                if let Some(x) = v.get("deafened").and_then(|x| x.as_bool()) {
                    c.presence.deafened = x || c.presence.server_deafened;
                    if c.presence.deafened {
                        c.presence.muted = true;
                    }
                }
                if let Some(x) = v.get("camera").and_then(|x| x.as_bool()) {
                    c.presence.camera = x;
                }
                if let Some(x) = v.get("screen").and_then(|x| x.as_bool()) {
                    c.presence.screen = x;
                }
                if let Some(x) = v.get("screen_preview").and_then(|x| x.as_bool()) {
                    c.presence.screen_preview = x;
                }
                refresh_muted_since(c, afk_id.as_deref(), now_ms());
            }
            let screen_off = v.get("screen").and_then(|x| x.as_bool()) == Some(false);
            if screen_off {
                for c in clients.values_mut() {
                    c.presence.watching.retain(|id| id != &s.client_id);
                }
            }
            drop(clients);
            broadcast_presence(state).await;
        }

        // "Estou assistindo a tela de fulano": alimenta o contador AO VIVO.
        // Servidor valida: só quem está na sala, alvo na MESMA sala,
        // transmitindo tela, sem si mesmo, sem duplicar, com teto.
        "watch_state" => {
            let requested: Vec<String> = v
                .get("watching")
                .and_then(|x| x.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .filter(|id| !id.is_empty() && id.len() <= 64)
                        .take(MAX_WATCHING)
                        .map(|id| id.to_string())
                        .collect()
                })
                .unwrap_or_default();
            let mut clients = state.clients.lock().await;
            let my_chan = clients
                .get(&s.client_id)
                .and_then(|c| c.presence.voice_channel.clone());
            let mut valid: Vec<String> = Vec::new();
            if let Some(chan) = &my_chan {
                for id in requested {
                    if id == s.client_id || valid.contains(&id) {
                        continue;
                    }
                    let ok = clients
                        .get(&id)
                        .map(|c| {
                            c.presence.voice_channel.as_deref() == Some(chan.as_str())
                                && c.presence.screen
                        })
                        .unwrap_or(false);
                    if ok {
                        valid.push(id);
                    }
                }
            }
            let changed = match clients.get_mut(&s.client_id) {
                Some(c) if c.presence.watching != valid => {
                    c.presence.watching = valid;
                    true
                }
                _ => false,
            };
            drop(clients);
            if changed {
                broadcast_presence(state).await;
            }
        }

        // Aceite das regras: registra a versão aceita pelo apelido e
        // libera a sessão (dono nunca fica pendente).
        "rules_accept" => {
            let version = {
                let mut data = state.data.lock().await;
                let version = data.server.rules_version;
                data.rules_accepted.insert(profile_key(&s.name), version);
                save_data(&state.data_file, &data);
                version
            };
            s.rules_pending = false;
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "rules_accepted", "version": version,
            }).to_string());
        }

        // Prévia da transmissão: miniatura JPEG pequena do transmissor,
        // repassada só para quem está na MESMA sala e ainda NÃO clicou
        // em Assistir (quem assiste já vê o vídeo de verdade). Não
        // conta como espectador e não fica guardada no servidor.
        // Custo: ~10–40 KB por quadro a cada ~4s por pessoa vendo a
        // prévia (o servidor repassa uma cópia para cada uma).
        "screen_preview" => {
            let now = now_ms();
            if now - s.last_preview_ms < PREVIEW_MIN_INTERVAL_MS {
                return true;
            }
            let image = v.get("image").and_then(|x| x.as_str()).unwrap_or("");
            if !valid_preview_image(image) {
                return true;
            }
            let clients = state.clients.lock().await;
            let me = clients.get(&s.client_id);
            let (room, ok) = match me {
                Some(c) => (c.presence.voice_channel.clone(),
                            c.presence.screen && c.presence.screen_preview),
                None => (None, false),
            };
            if !ok {
                return true;
            }
            let room = match room { Some(r) => r, None => return true };
            s.last_preview_ms = now;
            let payload = serde_json::json!({
                "event": "screen_preview",
                "from_id": s.client_id,
                "from_name": s.name,
                "image": image,
                "timestamp": now,
            }).to_string();
            for c in clients.values() {
                if c.presence.id == s.client_id { continue; }
                if c.presence.voice_channel.as_deref() != Some(room.as_str()) { continue; }
                if c.presence.watching.contains(&s.client_id) { continue; }
                let _ = c.tx.send(payload.clone());
            }
        }

        // Sinalização WebRTC: só entre quem está no MESMO canal de voz,
        // entregue só ao destinatário, com o remetente carimbado pelo servidor.
        "signal" => {
            let to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            if to.is_empty() || to == s.client_id {
                return true;
            }
            let clients = state.clients.lock().await;
            let my_chan = clients
                .get(&s.client_id)
                .and_then(|c| c.presence.voice_channel.clone());
            let target = clients.get(to);
            let target_chan = target.and_then(|c| c.presence.voice_channel.clone());
            if my_chan.is_some() && my_chan == target_chan {
                if let Some(c) = target {
                    let mut msg = v.clone();
                    msg["from"] = serde_json::json!(s.client_id);
                    msg["from_name"] = serde_json::json!(s.name);
                    let _ = c.tx.send(msg.to_string());
                }
            }
        }

        // --- YouTube juntos --------------------------------------------------
        "yt_play_now" | "yt_enqueue" => {
            let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("");
            let (video_id, start) = match parse_youtube_url(url) {
                Some(x) => x,
                None => {
                    send_direct(
                        state,
                        &s.client_id,
                        err_json("Link do YouTube não reconhecido. Cole um link youtube.com/watch, youtu.be, shorts ou live."),
                    );
                    return true;
                }
            };
            let item = YtItem {
                id: Uuid::new_v4().to_string(),
                video_id,
                added_by: s.name.clone(),
            };
            let now = now_ms();
            {
                let mut yt = state.yt.lock().await;
                if event == "yt_play_now" || yt.current.is_none() {
                    yt.set_current(item, start, now);
                } else if yt.queue.len() < MAX_YT_QUEUE {
                    yt.queue.push(item);
                } else {
                    send_direct(state, &s.client_id, err_json("A fila do YouTube está cheia."));
                    return true;
                }
            }
            broadcast_yt(state).await;
        }

        "yt_control" => {
            // play / pause / seek — vale para TODOS
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("");
            let position = v.get("position_secs").and_then(|x| x.as_f64());
            let now = now_ms();
            {
                let mut yt = state.yt.lock().await;
                if yt.current.is_none() {
                    return true;
                }
                match action {
                    "play" => {
                        if let Some(p) = position.and_then(clamp_position) {
                            yt.position_secs = p;
                        } else {
                            yt.position_secs = yt.position_now(now);
                        }
                        yt.playing = true;
                        yt.updated_at_ms = now;
                    }
                    "pause" => {
                        if let Some(p) = position.and_then(clamp_position) {
                            yt.position_secs = p;
                        } else {
                            yt.position_secs = yt.position_now(now);
                        }
                        yt.playing = false;
                        yt.updated_at_ms = now;
                    }
                    "seek" => {
                        if let Some(p) = position.and_then(clamp_position) {
                            yt.position_secs = p;
                            yt.updated_at_ms = now;
                            if let Some(playing) = v.get("playing").and_then(|x| x.as_bool()) {
                                yt.playing = playing;
                            }
                        } else {
                            return true;
                        }
                    }
                    _ => return true,
                }
            }
            broadcast_yt(state).await;
        }

        "yt_skip" => {
            let now = now_ms();
            {
                let mut yt = state.yt.lock().await;
                if yt.current.is_some() {
                    yt.advance(now);
                }
            }
            broadcast_yt(state).await;
        }

        "yt_remove" => {
            let item_id = v.get("item_id").and_then(|x| x.as_str()).unwrap_or("");
            {
                let mut yt = state.yt.lock().await;
                yt.queue.retain(|i| i.id != item_id);
            }
            broadcast_yt(state).await;
        }

        "yt_ended" => {
            // vários clientes avisam o fim; só o primeiro avança,
            // porque depois disso o vídeo atual já é outro.
            let video_id = v.get("video_id").and_then(|x| x.as_str()).unwrap_or("");
            let now = now_ms();
            let advanced = {
                let mut yt = state.yt.lock().await;
                if yt
                    .current
                    .as_ref()
                    .map(|c| c.video_id == video_id)
                    .unwrap_or(false)
                {
                    yt.advance(now);
                    true
                } else {
                    false
                }
            };
            if advanced {
                broadcast_yt(state).await;
            }
        }

        "yt_stop" => {
            let now = now_ms();
            {
                let mut yt = state.yt.lock().await;
                yt.current = None;
                yt.queue.clear();
                yt.playing = false;
                yt.position_secs = 0.0;
                yt.updated_at_ms = now;
            }
            broadcast_yt(state).await;
        }


        // --- perfil: status / atividade / tirar a foto ---------------------
        "profile_update" => {
            let profile = {
                let mut data = state.data.lock().await;
                let profile = data.profiles.entry(profile_key(&s.name)).or_default();
                if let Some(status) = v.get("status").and_then(|x| x.as_str()) {
                    if valid_status(status) {
                        profile.status = status.to_string();
                    }
                }
                if let Some(activity) = v.get("activity").and_then(|x| x.as_str()) {
                    profile.activity = sanitize_activity(activity);
                }
                if v.get("avatar_clear").and_then(|x| x.as_bool()) == Some(true) {
                    profile.avatar = None;
                }
                if v.get("banner_clear").and_then(|x| x.as_bool()) == Some(true) {
                    profile.banner = None;
                }
                if let Some(bio) = v.get("bio").and_then(|x| x.as_str()) {
                    profile.bio = sanitize_bio(bio);
                }
                let profile = profile.clone();
                save_data(&state.data_file, &data);
                profile
            };
            {
                let mut clients = state.clients.lock().await;
                for c in clients.values_mut() {
                    if profile_key(&c.presence.name) == profile_key(&s.name) {
                        c.presence.avatar = profile.avatar.clone();
                        c.presence.status = profile.status.clone();
                        c.presence.activity = profile.activity.clone();
                    }
                }
            }
            broadcast_profile(state, &s.name, &profile).await;
            broadcast_presence(state).await;
        }

        // --- código pessoal do meu apelido (definir/trocar/remover) -------
        // new_code vazio = remover. Se já tem código, trocar/remover exige
        // o código atual (quem entrou provou que sabe; a conferência de
        // novo protege uma sessão aberta esquecida). Erro de código atual
        // conta no mesmo limite progressivo do hello.
        "pin_update" => {
            let current = v.get("current_code").and_then(|x| x.as_str()).unwrap_or("");
            let new_code = v.get("new_code").and_then(|x| x.as_str()).unwrap_or("");
            if !new_code.is_empty() && !valid_pin_code(new_code) {
                send_direct(
                    state,
                    &s.client_id,
                    err_json(&format!(
                        "O código pessoal precisa ter de {} a {} caracteres.",
                        MIN_PIN_LEN, MAX_PIN_LEN
                    )),
                );
                return true;
            }
            let stored = {
                let data = state.data.lock().await;
                data.profiles
                    .get(&profile_key(&s.name))
                    .and_then(|p| p.pin_hash.clone())
            };
            if let Some(stored) = stored {
                let key = auth_key("codigo", &s.ip, &s.name);
                let now = now_ms();
                if let Some(retry) = auth_blocked_for(state, &key, now) {
                    send_direct(
                        state,
                        &s.client_id,
                        err_json_code(
                            &format!(
                                "Muitas tentativas de código pessoal. Aguarde {}s e tente de novo.",
                                retry
                            ),
                            "pin_rate_limited",
                            Some(retry),
                        ),
                    );
                    return true;
                }
                if !verify_pin_hash(&stored, current) {
                    let payload = match auth_failed(state, &key, now) {
                        Some(secs) => err_json_code(
                            &format!(
                                "Código atual incorreto. Muitas tentativas: aguarde {}s.",
                                secs
                            ),
                            "pin_rate_limited",
                            Some(secs),
                        ),
                        None => err_json_code(
                            "Código atual incorreto.",
                            "pin_wrong",
                            None,
                        ),
                    };
                    send_direct(state, &s.client_id, payload);
                    return true;
                }
                auth_succeeded(state, &key);
            }
            let has_pin = !new_code.is_empty();
            {
                let mut data = state.data.lock().await;
                let profile = data.profiles.entry(profile_key(&s.name)).or_default();
                profile.pin_hash = if has_pin {
                    Some(make_pin_hash(new_code))
                } else {
                    None
                };
                save_data(&state.data_file, &data);
            }
            send_direct(
                state,
                &s.client_id,
                serde_json::json!({
                    "event": "pin_updated",
                    "has_pin": has_pin,
                    "message": if has_pin {
                        "🔐 Código pessoal definido. A partir de agora, entrar com seu apelido pede o código."
                    } else {
                        "🔓 Código pessoal removido. Seu apelido volta a entrar sem código."
                    },
                })
                .to_string(),
            );
            broadcast_owner_pins(state).await;
        }

        // --- entrar como dono depois do hello (configurações) --------------
        // Mesmo limite de tentativas do hello (chave dono|IP|apelido):
        // durante o bloqueio a senha nem é conferida e a espera não é
        // prorrogada por tentar de novo.
        "owner_login" => {
            let given = v.get("senha").and_then(|x| x.as_str()).unwrap_or("");
            let dono_cred = current_dono_senha(state).await;
            match &dono_cred {
                None => {
                    send_direct(
                        state,
                        &s.client_id,
                        err_json(
                            "Este servidor não tem senha de dono configurada (FST_DONO_SENHA no .bat ou senha salva pelo painel).",
                        ),
                    );
                }
                Some(expected) => {
                    let key = auth_key("dono", &s.ip, &s.name);
                    let now = now_ms();
                    if let Some(retry) = auth_blocked_for(state, &key, now) {
                        send_direct(
                            state,
                            &s.client_id,
                            err_json_code(
                                &format!(
                                    "Muitas tentativas de senha de dono. Aguarde {}s e tente de novo.",
                                    retry
                                ),
                                "rate_limited",
                                Some(retry),
                            ),
                        );
                    } else if !given.is_empty() && expected.verify(given) {
                        auth_succeeded(state, &key);
                        s.is_owner = true;
                        {
                            let mut clients = state.clients.lock().await;
                            if let Some(c) = clients.get_mut(&s.client_id) {
                                c.presence.is_owner = true;
                            }
                        }
                        let (bans, owner_log, owner_pins) = {
                            let data = state.data.lock().await;
                            (
                                data.bans.clone(),
                                data.owner_log.clone(),
                                pin_nicknames(&data),
                            )
                        };
                        send_direct(
                            state,
                            &s.client_id,
                            serde_json::json!({
                                "event": "owner_ok",
                                "is_owner": true,
                                "bans": bans,
                                "owner_log": owner_log,
                                "owner_pins": owner_pins,
                            })
                            .to_string(),
                        );
                        broadcast_presence(state).await;
                    } else {
                        let payload = match auth_failed(state, &key, now) {
                            Some(secs) => err_json_code(
                                &format!(
                                    "Senha de dono incorreta. Muitas tentativas: aguarde {}s.",
                                    secs
                                ),
                                "rate_limited",
                                Some(secs),
                            ),
                            None => err_json_code(
                                "Senha de dono incorreta.",
                                "wrong_password",
                                None,
                            ),
                        };
                        send_direct(state, &s.client_id, payload);
                    }
                }
            }
        }

        // --- mensagem direta 1x1 -------------------------------------------
        "dm_message" => {
            let now = now_ms();
            s.recent_msgs.retain(|t| now - *t < 5000);
            if s.recent_msgs.len() >= 12 {
                send_direct(state, &s.client_id, err_json("Calma aí! Muitas mensagens seguidas."));
                return true;
            }
            let to = match v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                Some(t) if profile_key(&t) != profile_key(&s.name) => t,
                _ => return true,
            };
            let raw_content = v.get("content").and_then(|x| x.as_str()).unwrap_or("");
            let attachment_id = v.get("attachment_id").and_then(|x| x.as_str()).unwrap_or("");
            if s.rules_pending {
                send_direct(state, &s.client_id,
                    err_json("Aceite as regras do servidor para conversar."));
                return true;
            }
            let content = match valid_message_content(raw_content) {
                Some(c) => c,
                None if attachment_id.is_empty() => return true,
                None if raw_content.trim().is_empty() => String::new(),
                None => return true,
            };
            let content = if attachment_id.is_empty() {
                transform_house_message(&content, &s.name).unwrap_or(content)
            } else { content };
            let msg = {
                let mut data = state.data.lock().await;
                let attachment = if attachment_id.is_empty() {
                    None
                } else {
                    match data.uploads.get(attachment_id) {
                        Some(m) if m.kind != "avatar" && m.kind != "banner" && m.kind != "server_icon" => Some(Attachment {
                            id: m.id.clone(),
                            name: m.original_name.clone(),
                            size: m.size,
                            mime: m.mime.clone(),
                            kind: m.kind.clone(),
                            url: format!("/uploads/{}", m.id),
                        }),
                        _ => {
                            send_direct(state, &s.client_id, err_json("Anexo não encontrado no servidor. Envie o arquivo de novo."));
                            return true;
                        }
                    }
                };
                let key = dm_key(&s.name, &to);
                if !data.dms.contains_key(&key) && data.dms.len() >= MAX_DM_CONVERSATIONS {
                    send_direct(state, &s.client_id, err_json("Limite de conversas privadas atingido no servidor."));
                    return true;
                }
                let conv = data.dms.entry(key).or_insert_with(|| DmConversation {
                    participants: vec![s.name.clone(), to.clone()],
                    messages: Vec::new(),
                });
                // mantém os apelidos como digitados mais recentemente
                conv.participants = vec![s.name.clone(), to.clone()];
                let msg = DmMessage {
                    id: Uuid::new_v4().to_string(),
                    from: s.name.clone(),
                    from_id: s.user_id.clone(),
                    to: to.clone(),
                    content,
                    timestamp: now,
                    attachment,
                };
                conv.messages.push(msg.clone());
                if conv.messages.len() > MAX_DM_PER_CONVERSATION {
                    let excess = conv.messages.len() - MAX_DM_PER_CONVERSATION;
                    conv.messages.drain(0..excess);
                }
                save_data(&state.data_file, &data);
                msg
            };
            s.recent_msgs.push(now);
            // só os dois lados recebem (todas as sessões de cada apelido)
            let payload = serde_json::json!({ "event": "dm_message", "message": msg }).to_string();
            send_to_name(state, &msg.to, &payload).await;
            send_to_name(state, &msg.from, &payload).await;
        }

        "dm_typing" => {
            if let Some(to) = v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                if profile_key(&to) != profile_key(&s.name) {
                    let payload = serde_json::json!({
                        "event": "dm_typing",
                        "from": s.name,
                        "client_id": s.client_id,
                    })
                    .to_string();
                    send_to_name(state, &to, &payload).await;
                }
            }
        }

        // --- soundboard: toca para toda a sala de voz ----------------------
        "soundboard" => {
            let sound = v.get("sound").and_then(|x| x.as_str()).unwrap_or("");
            if !SOUNDBOARD_IDS.contains(&sound) {
                return true;
            }
            let now = now_ms();
            let (room, silenced_by_owner) = {
                let clients = state.clients.lock().await;
                match clients.get(&s.client_id) {
                    Some(c) => (
                        c.presence.voice_channel.clone(),
                        c.presence.server_muted || c.presence.server_deafened,
                    ),
                    None => (None, false),
                }
            };
            if silenced_by_owner {
                send_direct(
                    state,
                    &s.client_id,
                    err_json("👑 Você foi mutado pelo dono — o soundboard também fica mudo até ele liberar."),
                );
                return true;
            }
            let room = match room {
                Some(r) => r,
                None => {
                    send_direct(state, &s.client_id, err_json("Entre num canal de voz para usar o soundboard."));
                    return true;
                }
            };
            {
                let mut log = state.soundboard_log.lock().await;
                let mine = log.entry(s.client_id.clone()).or_default();
                mine.retain(|t| now - *t < SOUNDBOARD_COOLDOWN_MS);
                if !mine.is_empty() {
                    return true; // cooldown por pessoa: ignora em silêncio
                }
                mine.push(now);
                let room_log = log.entry(format!("room:{}", room)).or_default();
                room_log.retain(|t| now - *t < 10_000);
                if room_log.len() >= SOUNDBOARD_ROOM_MAX {
                    send_direct(state, &s.client_id, err_json("Soundboard em pausa: muitos sons seguidos na sala."));
                    return true;
                }
                room_log.push(now);
            }
            // só quem está na mesma sala ouve (quem disparou também)
            let payload = serde_json::json!({
                "event": "soundboard",
                "sound": sound,
                "from_id": s.client_id,
                "from_name": s.name,
            })
            .to_string();
            let clients = state.clients.lock().await;
            for c in clients.values() {
                if c.presence.voice_channel.as_deref() == Some(room.as_str()) {
                    let _ = c.tx.send(payload.clone());
                }
            }
        }

        // --- poderes de dono (tudo validado aqui) --------------------------
        "owner_action" => {
            if !s.is_owner {
                send_direct(state, &s.client_id, err_json("Só o dono do servidor pode fazer isso."));
                return true;
            }
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("");
            match action {
                "server_mute" | "server_unmute" | "server_deafen" | "server_undeafen"
                | "disconnect_voice" | "move" => {
                    let target_id = v.get("target_id").and_then(|x| x.as_str()).unwrap_or("");
                    let dest = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    if action == "move" {
                        let is_voice = {
                            let data = state.data.lock().await;
                            data.channels.iter().any(|c| c.id == dest && c.kind == "voice")
                        };
                        if !is_voice {
                            send_direct(state, &s.client_id, err_json("Canal de voz de destino inválido."));
                            return true;
                        }
                    }
                    let afk_id = { state.data.lock().await.server.afk_channel_id.clone() };
                    let mut notice: Option<(String, String)> = None; // (client_id, json)
                    let mut refusal: Option<&str> = None;
                    let mut log_target: Option<(String, String)> = None; // (apelido, user_id)
                    {
                        let mut clients = state.clients.lock().await;
                        let target = clients.get(target_id).map(|c| {
                            (
                                c.presence.is_owner,
                                c.presence.name.clone(),
                                c.presence.user_id.clone(),
                                c.presence.voice_channel.clone(),
                            )
                        });
                        match target {
                            None => refusal = Some("Pessoa não encontrada (talvez tenha saído)."),
                            Some((target_owner, target_name, target_user_id, target_chan)) => {
                                if !owner_can_act(true, target_owner, target_id == s.client_id) {
                                    refusal = Some("Não dá para fazer isso com outro dono (nem consigo mesmo).");
                                } else if (action == "move" || action == "disconnect_voice")
                                    && target_chan.is_none()
                                {
                                    refusal = Some("Essa pessoa não está num canal de voz.");
                                } else if let Some(c) = clients.get_mut(target_id) {
                                    let msg = match action {
                                        "server_mute" => {
                                            c.presence.server_muted = true;
                                            c.presence.muted = true;
                                            format!("{} (dono) mutou seu microfone. Só o dono desmuta.", s.name)
                                        }
                                        "server_unmute" => {
                                            c.presence.server_muted = false;
                                            format!("{} (dono) liberou seu microfone.", s.name)
                                        }
                                        "server_deafen" => {
                                            c.presence.server_deafened = true;
                                            c.presence.deafened = true;
                                            c.presence.muted = true;
                                            format!("{} (dono) ensurdeceu você. Só o dono desfaz.", s.name)
                                        }
                                        "server_undeafen" => {
                                            c.presence.server_deafened = false;
                                            format!("{} (dono) liberou seu áudio.", s.name)
                                        }
                                        "disconnect_voice" => {
                                            c.presence.voice_channel = None;
                                            c.presence.camera = false;
                                            c.presence.screen = false;
                                            c.presence.watching.clear();
                                            format!("{} (dono) desconectou você da voz.", s.name)
                                        }
                                        _ => {
                                            // move
                                            c.presence.voice_channel = Some(dest.to_string());
                                            c.presence.watching.clear();
                                            format!("{} (dono) moveu você para outra sala de voz.", s.name)
                                        }
                                    };
                                    refresh_muted_since(c, afk_id.as_deref(), now_ms());
                                    log_target = Some((target_name, target_user_id));
                                    notice = Some((
                                        target_id.to_string(),
                                        serde_json::json!({
                                            "event": "owner_notice",
                                            "action": action,
                                            "channel_id": if action == "move" { Some(dest) } else { None },
                                            "message": msg,
                                        })
                                        .to_string(),
                                    ));
                                }
                            }
                        }
                        if action == "disconnect_voice" {
                            for c in clients.values_mut() {
                                c.presence.watching.retain(|id| id != target_id);
                            }
                        }
                    }
                    if let Some(msg) = refusal {
                        send_direct(state, &s.client_id, err_json(msg));
                        return true;
                    }
                    if let Some((tid, payload)) = notice {
                        send_direct(state, &tid, payload);
                    }
                    if let Some((target_name, target_user_id)) = log_target {
                        let detail = if action == "move" {
                            format!("para o canal {}", dest)
                        } else {
                            String::new()
                        };
                        record_owner_action(
                            state,
                            owner_log_entry(s, action, &target_name, &target_user_id, &detail),
                        )
                        .await;
                    }
                    broadcast_presence(state).await;
                }
                "delete_channel" => {
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let mut occupants: Vec<String> = Vec::new();
                    let mut recreated_afk: Option<Channel> = None;
                    {
                        let mut data = state.data.lock().await;
                        let chan = data.channels.iter().find(|c| c.id == channel_id).cloned();
                        let chan = match chan {
                            Some(c) => c,
                            None => return true,
                        };
                        if chan.kind == "text"
                            && data.channels.iter().filter(|c| c.kind == "text").count() <= 1
                        {
                            send_direct(state, &s.client_id, err_json("Não dá para apagar o último canal de texto."));
                            return true;
                        }
                        data.channels.retain(|c| c.id != channel_id);
                        data.messages.remove(channel_id);
                        data.pins.remove(channel_id);
                        if data.server.welcome_channel_id.as_deref() == Some(channel_id) {
                            data.server.welcome_channel_id = None;
                        }
                        if chan.afk || data.server.afk_channel_id.as_deref() == Some(channel_id) {
                            // a sala AFK volta sozinha (regra do servidor)
                            data.server.afk_channel_id = None;
                            let (new_id, _) = ensure_afk_channel(&mut data);
                            recreated_afk = data.channels.iter()
                                .find(|c| c.id == new_id).cloned();
                        }
                        push_owner_log(
                            &mut data,
                            owner_log_entry(
                                s,
                                "delete_channel",
                                &chan.name,
                                "",
                                &format!("canal {} ({})", channel_id, chan.kind),
                            ),
                        );
                        save_data(&state.data_file, &data);
                    }
                    {
                        let mut clients = state.clients.lock().await;
                        for (id, c) in clients.iter_mut() {
                            if c.presence.voice_channel.as_deref() == Some(channel_id) {
                                c.presence.voice_channel = None;
                                c.presence.camera = false;
                                c.presence.screen = false;
                                c.presence.watching.clear();
                                occupants.push(id.clone());
                            }
                            c.presence.watching.retain(|w| !occupants.contains(w));
                        }
                    }
                    let _ = state.tx.send(
                        serde_json::json!({
                            "event": "channel_deleted",
                            "channel_id": channel_id,
                        })
                        .to_string(),
                    );
                    if let Some(chan) = recreated_afk {
                        let _ = state.tx.send(
                            serde_json::json!({ "event": "channel_created", "channel": chan })
                                .to_string(),
                        );
                        broadcast_server(state).await;
                    }
                    for id in occupants {
                        send_direct(
                            state,
                            &id,
                            serde_json::json!({
                                "event": "owner_notice",
                                "action": "disconnect_voice",
                                "message": format!("{} (dono) apagou a sala de voz; você saiu dela.", s.name),
                            })
                            .to_string(),
                        );
                    }
                    broadcast_presence(state).await;
                    broadcast_owner_log(state).await;
                }
                "rename_channel" => {
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let raw = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
                    let updated = {
                        let mut data = state.data.lock().await;
                        let kind = data
                            .channels
                            .iter()
                            .find(|c| c.id == channel_id)
                            .map(|c| c.kind.clone());
                        let kind = match kind {
                            Some(k) => k,
                            None => return true,
                        };
                        let name = if kind == "voice" {
                            sanitize_name(raw)
                        } else {
                            sanitize_channel_name(raw)
                        };
                        let name = match name {
                            Some(n) => n,
                            None => {
                                send_direct(state, &s.client_id, err_json("Nome de canal inválido."));
                                return true;
                            }
                        };
                        if data.channels.iter().any(|c| {
                            c.id != channel_id
                                && c.kind == kind
                                && c.name.eq_ignore_ascii_case(&name)
                        }) {
                            send_direct(state, &s.client_id, err_json("Já existe um canal com esse nome."));
                            return true;
                        }
                        let chan = data
                            .channels
                            .iter_mut()
                            .find(|c| c.id == channel_id)
                            .unwrap();
                        let old_name = chan.name.clone();
                        chan.name = name;
                        let updated = chan.clone();
                        push_owner_log(
                            &mut data,
                            owner_log_entry(
                                s,
                                "rename_channel",
                                &updated.name,
                                "",
                                &format!("antes: {} (canal {})", old_name, channel_id),
                            ),
                        );
                        save_data(&state.data_file, &data);
                        updated
                    };
                    let _ = state.tx.send(
                        serde_json::json!({ "event": "channel_updated", "channel": updated })
                            .to_string(),
                    );
                    broadcast_owner_log(state).await;
                }
                // --- expulsar: desconecta e barra a volta por 30 min ------
                // Alvo: target_id (online) ou name + user_id. O bloqueio é
                // do par apelido+user_id e fica só em memória.
                "kick" => {
                    let (target_name, target_user_id) =
                        match resolve_owner_target(state, v).await {
                            Ok(x) => x,
                            Err(msg) => {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                        };
                    if let Some(msg) =
                        owner_target_refusal(state, s, &target_name, &target_user_id).await
                    {
                        send_direct(state, &s.client_id, err_json(msg));
                        return true;
                    }
                    let until = now_ms() + KICK_MINUTES * 60 * 1000;
                    {
                        let mut kicked = lock_std(&state.kicked);
                        kicked.insert(
                            kick_key(&target_name, &target_user_id),
                            KickRecord {
                                name: target_name.clone(),
                                user_id: target_user_id.clone(),
                                until_ms: until,
                                kicked_by: s.name.clone(),
                            },
                        );
                    }
                    let notice = serde_json::json!({
                        "event": "owner_notice",
                        "action": "kick",
                        "message": format!(
                            "{} (dono) expulsou você. Você pode voltar em {} minutos.",
                            s.name, KICK_MINUTES
                        ),
                    })
                    .to_string();
                    let disconnected =
                        disconnect_identity(state, &target_name, &target_user_id, notice).await;
                    record_owner_action(
                        state,
                        owner_log_entry(
                            s,
                            "kick",
                            &target_name,
                            &target_user_id,
                            &format!(
                                "{} sessão(ões) desconectada(s); volta em {} min",
                                disconnected, KICK_MINUTES
                            ),
                        ),
                    )
                    .await;
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({
                            "event": "owner_action_ok",
                            "action": "kick",
                            "target_name": target_name,
                            "target_user_id": target_user_id,
                            "disconnected_sessions": disconnected,
                            "kicked_until_ms": until,
                            "message": format!(
                                "{} foi expulso por {} minutos.",
                                target_name, KICK_MINUTES
                            ),
                        })
                        .to_string(),
                    );
                }
                // --- banir: persiste no data.json e desconecta -------------
                // Alvo: target_id (online) ou name + user_id (online ou
                // offline). reason opcional. Banir quem já está banido
                // atualiza o registro (quem/quando/motivo), sem duplicar.
                "ban" => {
                    let (target_name, target_user_id) =
                        match resolve_owner_target(state, v).await {
                            Ok(x) => x,
                            Err(msg) => {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                        };
                    if let Some(msg) =
                        owner_target_refusal(state, s, &target_name, &target_user_id).await
                    {
                        send_direct(state, &s.client_id, err_json(msg));
                        return true;
                    }
                    let reason = sanitize_ban_reason(
                        v.get("reason").and_then(|x| x.as_str()).unwrap_or(""),
                    );
                    {
                        let mut data = state.data.lock().await;
                        upsert_ban(
                            &mut data,
                            BanRecord {
                                name: target_name.clone(),
                                user_id: target_user_id.clone(),
                                banned_by: s.name.clone(),
                                banned_at: now_ms(),
                                reason: reason.clone(),
                            },
                        );
                        push_owner_log(
                            &mut data,
                            owner_log_entry(s, "ban", &target_name, &target_user_id, &reason),
                        );
                        save_data(&state.data_file, &data);
                    }
                    // banimento substitui uma expulsão temporária vigente
                    lock_std(&state.kicked).remove(&kick_key(&target_name, &target_user_id));
                    let notice = serde_json::json!({
                        "event": "owner_notice",
                        "action": "ban",
                        "message": if reason.is_empty() {
                            format!("{} (dono) baniu você deste servidor.", s.name)
                        } else {
                            format!("{} (dono) baniu você deste servidor. Motivo: {}", s.name, reason)
                        },
                    })
                    .to_string();
                    let disconnected =
                        disconnect_identity(state, &target_name, &target_user_id, notice).await;
                    broadcast_bans(state).await;
                    broadcast_owner_log(state).await;
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({
                            "event": "owner_action_ok",
                            "action": "ban",
                            "target_name": target_name,
                            "target_user_id": target_user_id,
                            "disconnected_sessions": disconnected,
                            "message": format!("{} foi banido.", target_name),
                        })
                        .to_string(),
                    );
                }
                // --- desbanir ----------------------------------------------
                "unban" => {
                    let (target_name, target_user_id) =
                        match resolve_owner_target(state, v).await {
                            Ok(x) => x,
                            Err(msg) => {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                        };
                    let removed = {
                        let mut data = state.data.lock().await;
                        let removed = remove_ban(&mut data, &target_name, &target_user_id);
                        if removed.is_some() {
                            push_owner_log(
                                &mut data,
                                owner_log_entry(s, "unban", &target_name, &target_user_id, ""),
                            );
                            save_data(&state.data_file, &data);
                        }
                        removed
                    };
                    match removed {
                        None => {
                            send_direct(
                                state,
                                &s.client_id,
                                err_json("Essa pessoa não está na lista de banidos."),
                            );
                        }
                        Some(rec) => {
                            broadcast_bans(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(
                                state,
                                &s.client_id,
                                serde_json::json!({
                                    "event": "owner_action_ok",
                                    "action": "unban",
                                    "target_name": rec.name,
                                    "target_user_id": rec.user_id,
                                    "message": format!("{} foi desbanido.", rec.name),
                                })
                                .to_string(),
                            );
                        }
                    }
                }
                // --- resgate: remover o código pessoal de um apelido ------
                "reset_pin" => {
                    let target_name = v
                        .get("name")
                        .and_then(|x| x.as_str())
                        .and_then(sanitize_name)
                        .or_else(|| {
                            v.get("nick").and_then(|x| x.as_str()).and_then(sanitize_name)
                        });
                    let target_name = match target_name {
                        Some(n) => n,
                        None => {
                            send_direct(
                                state,
                                &s.client_id,
                                err_json("Informe o apelido para remover o código pessoal."),
                            );
                            return true;
                        }
                    };
                    let removed = {
                        let mut data = state.data.lock().await;
                        let had = data
                            .profiles
                            .get_mut(&profile_key(&target_name))
                            .map(|p| p.pin_hash.take().is_some())
                            .unwrap_or(false);
                        if had {
                            push_owner_log(
                                &mut data,
                                owner_log_entry(
                                    s,
                                    "reset_pin",
                                    &target_name,
                                    "",
                                    "código pessoal removido pelo dono (resgate)",
                                ),
                            );
                            save_data(&state.data_file, &data);
                        }
                        had
                    };
                    if !removed {
                        send_direct(
                            state,
                            &s.client_id,
                            err_json("Esse apelido não tem código pessoal."),
                        );
                    } else {
                        // quem estiver dentro com o apelido cai: para voltar
                        // entra sem código e pode definir um novo
                        let notice = serde_json::json!({
                            "event": "owner_notice",
                            "action": "reset_pin",
                            "message": format!(
                                "{} (dono) removeu o código pessoal do apelido {}. Entre de novo e defina um código novo se quiser.",
                                s.name, target_name
                            ),
                        })
                        .to_string();
                        let disconnected =
                            disconnect_name(state, &target_name, notice).await;
                        broadcast_owner_pins(state).await;
                        broadcast_owner_log(state).await;
                        send_direct(
                            state,
                            &s.client_id,
                            serde_json::json!({
                                "event": "owner_action_ok",
                                "action": "reset_pin",
                                "target_name": target_name,
                                "disconnected_sessions": disconnected,
                                "message": format!(
                                    "Código pessoal de {} removido. A pessoa já pode entrar sem código.",
                                    target_name
                                ),
                            })
                            .to_string(),
                        );
                    }
                }
                // --- painel do admin: snapshot completo (só dono) --------
                "admin_snapshot" => {
                    let now = now_ms();
                    s.recent_admin.retain(|x| now - *x < 60_000);
                    if s.recent_admin.len() >= 60 {
                        send_direct(state, &s.client_id, err_json("Painel atualizado muitas vezes seguidas. Espere um pouco."));
                        return true;
                    }
                    s.recent_admin.push(now);
                    let snapshot = build_admin_snapshot(state).await;
                    send_direct(state, &s.client_id, snapshot.to_string());
                }
                // --- painel: desconectar do servidor (sem expulsar) ------
                "disconnect" => {
                    let (target_name, target_user_id) =
                        match resolve_owner_target(state, v).await {
                            Ok(x) => x,
                            Err(msg) => {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                        };
                    if let Some(msg) =
                        owner_target_refusal(state, s, &target_name, &target_user_id).await
                    {
                        send_direct(state, &s.client_id, err_json(msg));
                        return true;
                    }
                    let notice = serde_json::json!({
                        "event": "owner_notice",
                        "action": "disconnect",
                        "message": format!("{} (dono) desconectou você do servidor. Você pode entrar de novo.", s.name),
                    })
                    .to_string();
                    let disconnected =
                        disconnect_identity(state, &target_name, &target_user_id, notice).await;
                    record_owner_action(
                        state,
                        owner_log_entry(
                            s,
                            "disconnect",
                            &target_name,
                            &target_user_id,
                            &format!("{} sessão(ões) desconectada(s)", disconnected),
                        ),
                    )
                    .await;
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({
                            "event": "owner_action_ok",
                            "action": "disconnect",
                            "target_name": target_name,
                            "disconnected_sessions": disconnected,
                            "message": format!("{} foi desconectado.", target_name),
                        })
                        .to_string(),
                    );
                }
                // --- painel: criar canal (com registro no log) -----------
                "create_channel" => {
                    let raw_name = v.get("name").and_then(|x| x.as_str()).unwrap_or("");
                    let kind = if v.get("type").and_then(|x| x.as_str()) == Some("voice") {
                        "voice"
                    } else {
                        "text"
                    };
                    let name = if kind == "voice" {
                        sanitize_name(raw_name)
                    } else {
                        sanitize_channel_name(raw_name)
                    };
                    let name = match name {
                        Some(n) => n,
                        None => {
                            send_direct(state, &s.client_id, err_json("Nome de canal inválido."));
                            return true;
                        }
                    };
                    let channel = {
                        let mut data = state.data.lock().await;
                        if data.channels.len() >= MAX_CHANNELS {
                            send_direct(state, &s.client_id, err_json("Limite de canais atingido."));
                            return true;
                        }
                        if data.channels.iter().any(|c| {
                            c.kind == kind && c.name.eq_ignore_ascii_case(&name)
                        }) {
                            send_direct(state, &s.client_id, err_json("Já existe um canal com esse nome."));
                            return true;
                        }
                        let category_id = v.get("category_id").and_then(|x| x.as_str())
                            .filter(|id| data.categories.iter().any(|c| &c.id == id))
                            .map(|id| id.to_string());
                        let position = next_channel_position(&data, kind, category_id.as_deref());
                        let channel = Channel {
                            id: Uuid::new_v4().to_string(),
                            name,
                            kind: kind.to_string(),
                            topic: String::new(),
                            afk: false,
                            category_id,
                            position,
                        };
                        data.channels.push(channel.clone());
                        push_owner_log(
                            &mut data,
                            owner_log_entry(
                                s,
                                "create_channel",
                                &channel.name,
                                "",
                                &format!("canal {} ({})", channel.id, channel.kind),
                            ),
                        );
                        save_data(&state.data_file, &data);
                        channel
                    };
                    let _ = state.tx.send(
                        serde_json::json!({ "event": "channel_created", "channel": channel })
                            .to_string(),
                    );
                    broadcast_owner_log(state).await;
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({
                            "event": "owner_action_ok",
                            "action": "create_channel",
                            "message": format!("Canal {} criado.", channel.name),
                        })
                        .to_string(),
                    );
                }
                // --- painel: aviso para todo mundo -----------------------
                "announce" => {
                    let now = now_ms();
                    s.recent_announcements.retain(|x| now - *x < 60_000);
                    if s.recent_announcements.len() >= 5 {
                        send_direct(state, &s.client_id, err_json("Muitos avisos seguidos. Espere um minuto."));
                        return true;
                    }
                    let text = match v
                        .get("message")
                        .and_then(|x| x.as_str())
                        .and_then(sanitize_announcement)
                    {
                        Some(x) => x,
                        None => {
                            send_direct(state, &s.client_id, err_json("Escreva o aviso primeiro."));
                            return true;
                        }
                    };
                    s.recent_announcements.push(now);
                    let payload = serde_json::json!({
                        "event": "admin_announcement",
                        "from": s.name,
                        "message": text,
                        "timestamp": now,
                    })
                    .to_string();
                    let mut delivered = 0usize;
                    {
                        let clients = state.clients.lock().await;
                        for c in clients.values() {
                            if !c.presence.name.is_empty() && c.tx.send(payload.clone()).is_ok() {
                                delivered += 1;
                            }
                        }
                    }
                    record_owner_action(
                        state,
                        owner_log_entry(s, "announce", "", "", &text),
                    )
                    .await;
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({
                            "event": "owner_action_ok",
                            "action": "announce",
                            "message": format!("Aviso enviado para {} sessão(ões).", delivered),
                        })
                        .to_string(),
                    );
                }
                // --- painel: trocar senhas pela tela ---------------------
                // Exige a senha de dono atual de novo (sessão aberta
                // esquecida não troca senha) e respeita o .bat: se a
                // variável de ambiente define a senha, ela continua
                // mandando; a senha da tela fica salva (hash) e passa a
                // valer quando a variável sair e o servidor reiniciar.
                "set_server_password" | "set_owner_password" => {
                    let is_owner_password = action == "set_owner_password";
                    let new_password = v
                        .get("new_password")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let current = v
                        .get("current_owner_password")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let dono_cred = match current_dono_senha(state).await {
                        Some(c) => c,
                        None => {
                            send_direct(state, &s.client_id, err_json("Este servidor não tem senha de dono configurada."));
                            return true;
                        }
                    };
                    let key = auth_key("dono", &s.ip, &s.name);
                    let now = now_ms();
                    if let Some(retry) = auth_blocked_for(state, &key, now) {
                        send_direct(
                            state,
                            &s.client_id,
                            err_json_code(
                                &format!("Muitas tentativas de senha de dono. Aguarde {}s.", retry),
                                "rate_limited",
                                Some(retry),
                            ),
                        );
                        return true;
                    }
                    if current.is_empty() || !dono_cred.verify(current) {
                        let payload = match auth_failed(state, &key, now) {
                            Some(secs) => err_json_code(
                                &format!("Senha de dono atual incorreta. Muitas tentativas: aguarde {}s.", secs),
                                "rate_limited",
                                Some(secs),
                            ),
                            None => err_json_code("Senha de dono atual incorreta.", "wrong_password", None),
                        };
                        send_direct(state, &s.client_id, payload);
                        return true;
                    }
                    auth_succeeded(state, &key);
                    let existing = if is_owner_password {
                        current_dono_senha(state).await
                    } else {
                        current_senha(state).await
                    };
                    // Com a variável no .bat, ela continua mandando
                    // enquanto existir; a senha salva aqui fica guardada
                    // (hash) e passa a valer quando a variável sair do
                    // .bat e o servidor reiniciar. Sem variável, a troca
                    // vale na hora para as próximas entradas.
                    let env_manda = existing.as_ref().is_some_and(|c| c.from_env);
                    // senha de entrada pode ser removida (vazia); a de
                    // dono não — sem ela ninguém mais entra como dono
                    if new_password.is_empty() && is_owner_password {
                        send_direct(state, &s.client_id, err_json("A senha de dono não pode ficar vazia."));
                        return true;
                    }
                    if !new_password.is_empty() && !valid_panel_password(new_password) {
                        send_direct(
                            state,
                            &s.client_id,
                            err_json(&format!(
                                "A nova senha precisa ter de {} a {} caracteres.",
                                MIN_PANEL_PASSWORD, MAX_PANEL_PASSWORD
                            )),
                        );
                        return true;
                    }
                    let hash = if new_password.is_empty() {
                        None
                    } else {
                        Some(make_pin_hash(new_password))
                    };
                    {
                        let mut data = state.data.lock().await;
                        if is_owner_password {
                            data.owner_password_hash = hash.clone();
                        } else {
                            data.server_password_hash = hash.clone();
                        }
                        push_owner_log(
                            &mut data,
                            owner_log_entry(
                                s,
                                action,
                                "",
                                "",
                                if hash.is_some() {
                                    "senha definida pelo painel (hash salvo)"
                                } else {
                                    "senha removida pelo painel"
                                },
                            ),
                        );
                        save_data(&state.data_file, &data);
                    }
                    if !env_manda {
                        let new_cred = hash.map(Credential::from_panel_hash);
                        if is_owner_password {
                            *state.dono_senha.lock().await = new_cred;
                        } else {
                            *state.senha.lock().await = new_cred;
                        }
                    }
                    broadcast_owner_log(state).await;
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({
                            "event": "owner_action_ok",
                            "action": action,
                            "message": if env_manda {
                                if is_owner_password {
                                    "Senha de dono salva no painel. Atenção: o .bat (FST_DONO_SENHA) continua mandando enquanto a variável existir; a nova vale quando tirar a variável e reiniciar."
                                } else if new_password.is_empty() {
                                    "Senha salva do painel removida. Atenção: o .bat (FST_SENHA) continua mandando enquanto a variável existir."
                                } else {
                                    "Senha de entrada salva no painel. Atenção: o .bat (FST_SENHA) continua mandando enquanto a variável existir; a nova vale quando tirar a variável e reiniciar."
                                }
                            } else if is_owner_password {
                                "Senha de dono trocada. Use a nova na próxima vez que entrar como dono."
                            } else if new_password.is_empty() {
                                "Senha de entrada removida. Quem já está dentro continua; novas entradas não pedem senha."
                            } else {
                                "Senha de entrada trocada. Quem já está dentro continua; novas entradas usam a nova."
                            },
                        })
                        .to_string(),
                    );
                }
                // --- painel: backup (token de uso único p/ download) -----
                "backup_token" => {
                    let now = now_ms();
                    s.recent_admin.retain(|x| now - *x < 60_000);
                    if s.recent_admin.len() >= 60 {
                        send_direct(state, &s.client_id, err_json("Muitos pedidos seguidos ao painel. Espere um pouco."));
                        return true;
                    }
                    s.recent_admin.push(now);
                    let token = {
                        let mut map = lock_std(&state.backup_tokens);
                        issue_backup_token(&mut map, now)
                    };
                    record_owner_action(
                        state,
                        owner_log_entry(s, "backup", "", "", "backup baixado pelo painel (sem hashes)"),
                    )
                    .await;
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({
                            "event": "admin_backup_token",
                            "token": token,
                            "expires_at_ms": now + BACKUP_TOKEN_TTL_MS,
                        })
                        .to_string(),
                    );
                }
                // --- cargos (só visual/organização, sem permissões) ------
                "create_role" | "update_role" => {
                    let name = match v.get("name").and_then(|x| x.as_str())
                        .and_then(sanitize_role_name) {
                        Some(n) => n,
                        None => {
                            send_direct(state, &s.client_id, err_json("Dê um nome ao cargo (até 24 caracteres)."));
                            return true;
                        }
                    };
                    let color = match v.get("color").and_then(|x| x.as_str())
                        .and_then(valid_role_color) {
                        Some(c) => c,
                        None => {
                            send_direct(state, &s.client_id, err_json("Cor do cargo inválida (use o seletor de cor)."));
                            return true;
                        }
                    };
                    let role_id = v.get("role_id").and_then(|x| x.as_str()).unwrap_or("");
                    let result = {
                        let mut data = state.data.lock().await;
                        if data.roles.iter().any(|r| r.id != role_id
                            && r.name.eq_ignore_ascii_case(&name)) {
                            Err("Já existe um cargo com esse nome.".to_string())
                        } else if action == "create_role" {
                            if data.roles.len() >= MAX_ROLES {
                                Err("Limite de cargos atingido.".to_string())
                            } else {
                                let role = Role { id: Uuid::new_v4().to_string(), name: name.clone(), color };
                                data.roles.push(role);
                                push_owner_log(&mut data, owner_log_entry(
                                    s, "create_role", &name, "", "cargo criado (só visual)"));
                                save_data(&state.data_file, &data);
                                Ok(format!("Cargo {} criado.", name))
                            }
                        } else {
                            match data.roles.iter_mut().find(|r| r.id == role_id) {
                                Some(role) => {
                                    role.name = name.clone();
                                    role.color = color;
                                    push_owner_log(&mut data, owner_log_entry(
                                        s, "update_role", &name, "", "cargo editado"));
                                    save_data(&state.data_file, &data);
                                    Ok(format!("Cargo {} atualizado.", name))
                                }
                                None => Err("Cargo não encontrado.".to_string()),
                            }
                        }
                    };
                    match result {
                        Ok(message) => {
                            broadcast_roles(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": message,
                            }).to_string());
                        }
                        Err(msg) => send_direct(state, &s.client_id, err_json(&msg)),
                    }
                }
                "delete_role" => {
                    let role_id = v.get("role_id").and_then(|x| x.as_str()).unwrap_or("");
                    let removed = {
                        let mut data = state.data.lock().await;
                        let removed = delete_role(&mut data, role_id);
                        if let Some(role) = &removed {
                            push_owner_log(&mut data, owner_log_entry(
                                s, "delete_role", &role.name, "",
                                "cargo apagado; quem tinha ficou sem cargo"));
                            save_data(&state.data_file, &data);
                        }
                        removed
                    };
                    match removed {
                        Some(role) => {
                            broadcast_roles(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": format!("Cargo {} apagado.", role.name),
                            }).to_string());
                        }
                        None => send_direct(state, &s.client_id, err_json("Cargo não encontrado.")),
                    }
                }
                "assign_role" => {
                    // um cargo por pessoa, pelo apelido (vale offline também)
                    let target_name = match v.get("name").and_then(|x| x.as_str())
                        .and_then(sanitize_name) {
                        Some(n) => n,
                        None => {
                            send_direct(state, &s.client_id, err_json("Apelido inválido."));
                            return true;
                        }
                    };
                    let role_id = v.get("role_id").and_then(|x| x.as_str()).unwrap_or("");
                    let result = {
                        let mut data = state.data.lock().await;
                        if role_id.is_empty() {
                            data.user_roles.remove(&profile_key(&target_name));
                            push_owner_log(&mut data, owner_log_entry(
                                s, "assign_role", &target_name, "", "ficou sem cargo"));
                            save_data(&state.data_file, &data);
                            Ok(format!("{} ficou sem cargo.", target_name))
                        } else {
                            match data.roles.iter().find(|r| r.id == role_id).cloned() {
                                Some(role) => {
                                    data.user_roles.insert(
                                        profile_key(&target_name), role.id.clone());
                                    push_owner_log(&mut data, owner_log_entry(
                                        s, "assign_role", &target_name, "",
                                        &format!("cargo {}", role.name)));
                                    save_data(&state.data_file, &data);
                                    Ok(format!("{} agora é {}.", target_name, role.name))
                                }
                                None => Err("Cargo não encontrado.".to_string()),
                            }
                        }
                    };
                    match result {
                        Ok(message) => {
                            broadcast_roles(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": message,
                            }).to_string());
                        }
                        Err(msg) => send_direct(state, &s.client_id, err_json(&msg)),
                    }
                }
                // --- identidade do servidor (nome/subtítulo; ícone é upload)
                "set_server_identity" => {
                    let name = match v.get("name").and_then(|x| x.as_str())
                        .and_then(|raw| sanitize_server_text(raw, MAX_SERVER_NAME)) {
                        Some(n) => n,
                        None => {
                            send_direct(state, &s.client_id, err_json("Dê um nome ao servidor (até 48 caracteres)."));
                            return true;
                        }
                    };
                    let subtitle = v.get("subtitle").and_then(|x| x.as_str())
                        .and_then(|raw| sanitize_server_text(raw, MAX_SERVER_SUBTITLE))
                        .unwrap_or_default();
                    {
                        let mut data = state.data.lock().await;
                        data.server.name = name.clone();
                        data.server.subtitle = subtitle;
                        push_owner_log(&mut data, owner_log_entry(
                            s, "set_server_identity", &name, "",
                            "nome/subtítulo do servidor editados no painel"));
                        save_data(&state.data_file, &data);
                    }
                    broadcast_server(state).await;
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": format!("Servidor agora se chama {}.", name),
                    }).to_string());
                }
                "clear_server_icon" => {
                    {
                        let mut data = state.data.lock().await;
                        data.server.icon = None;
                        push_owner_log(&mut data, owner_log_entry(
                            s, "clear_server_icon", "", "",
                            "ícone do servidor voltou para a logo padrão"));
                        save_data(&state.data_file, &data);
                    }
                    broadcast_server(state).await;
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": "Ícone voltou para a logo padrão.",
                    }).to_string());
                }
                // --- boas-vindas automática -------------------------------
                "set_welcome" => {
                    let enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
                    let message = match v.get("message").and_then(|x| x.as_str())
                        .and_then(sanitize_welcome_message) {
                        Some(m) => m,
                        None => {
                            send_direct(state, &s.client_id, err_json("Escreva a mensagem de boas-vindas (use {nome} para o apelido)."));
                            return true;
                        }
                    };
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let result = {
                        let mut data = state.data.lock().await;
                        if !channel_id.is_empty()
                            && !data.channels.iter().any(|c| c.id == channel_id && c.kind == "text") {
                            Err("Canal de boas-vindas inválido.".to_string())
                        } else {
                            data.server.welcome_enabled = enabled;
                            data.server.welcome_message = message;
                            data.server.welcome_channel_id = if channel_id.is_empty() {
                                None
                            } else { Some(channel_id.to_string()) };
                            push_owner_log(&mut data, owner_log_entry(
                                s, "set_welcome", "", "",
                                if enabled { "boas-vindas ligadas/editadas" }
                                else { "boas-vindas desligadas" }));
                            save_data(&state.data_file, &data);
                            Ok(())
                        }
                    };
                    match result {
                        Ok(()) => {
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": if enabled {
                                    "Boas-vindas salvas e ligadas."
                                } else { "Boas-vindas desligadas." },
                            }).to_string());
                        }
                        Err(msg) => send_direct(state, &s.client_id, err_json(&msg)),
                    }
                }
                // --- AFK: ligar/desligar, tempo e sala ---------------------
                "set_afk" => {
                    let enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
                    let minutes = v.get("minutes").and_then(|x| x.as_i64())
                        .unwrap_or(DEFAULT_AFK_MINUTES);
                    if !(MIN_AFK_MINUTES..=MAX_AFK_MINUTES).contains(&minutes) {
                        send_direct(state, &s.client_id, err_json("Tempo do AFK precisa ser de 1 minuto a 24 horas."));
                        return true;
                    }
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let result = {
                        let mut data = state.data.lock().await;
                        if !channel_id.is_empty()
                            && !data.channels.iter().any(|c| c.id == channel_id && c.kind == "voice") {
                            Err("Sala AFK inválida (precisa ser canal de voz).".to_string())
                        } else {
                            data.server.afk_enabled = enabled;
                            data.server.afk_minutes = minutes;
                            if !channel_id.is_empty() {
                                data.server.afk_channel_id = Some(channel_id.to_string());
                            }
                            ensure_afk_channel(&mut data);
                            push_owner_log(&mut data, owner_log_entry(
                                s, "set_afk", "", "",
                                &format!("AFK {} · mudo por {}",
                                    if enabled { "ligado" } else { "desligado" },
                                    afk_minutes_label(minutes))));
                            save_data(&state.data_file, &data);
                            Ok(())
                        }
                    };
                    match result {
                        Ok(()) => {
                            broadcast_server(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": if enabled {
                                    format!("AFK ligado: mudo por {} cai para a sala AFK.",
                                        afk_minutes_label(minutes))
                                } else { "AFK desligado.".to_string() },
                            }).to_string());
                        }
                        Err(msg) => send_direct(state, &s.client_id, err_json(&msg)),
                    }
                }
                // --- categorias, ordem, tópico e regras (pacote 2.1.0) ---
                "create_category" | "rename_category" => {
                    let name = match v.get("name").and_then(|x| x.as_str())
                        .and_then(sanitize_category_name) {
                        Some(n) => n,
                        None => {
                            send_direct(state, &s.client_id, err_json("Nome de categoria inválido."));
                            return true;
                        }
                    };
                    let cat_id = v.get("category_id").and_then(|x| x.as_str()).unwrap_or("");
                    let result = {
                        let mut data = state.data.lock().await;
                        if data.categories.iter().any(|c| c.id != cat_id
                            && c.name.eq_ignore_ascii_case(&name)) {
                            Err("Já existe uma categoria com esse nome.".to_string())
                        } else if action == "create_category" {
                            if data.categories.len() >= MAX_CATEGORIES {
                                Err("Limite de categorias atingido.".to_string())
                            } else {
                                let position = next_category_position(&data);
                                data.categories.push(ChannelCategory {
                                    id: Uuid::new_v4().to_string(),
                                    name: name.clone(), position,
                                });
                                push_owner_log(&mut data, owner_log_entry(
                                    s, action, &name, "", "categoria criada"));
                                save_data(&state.data_file, &data);
                                Ok(format!("Categoria \"{}\" criada.", name))
                            }
                        } else if let Some(cat) = data.categories.iter_mut()
                            .find(|c| c.id == cat_id) {
                            cat.name = name.clone();
                            push_owner_log(&mut data, owner_log_entry(
                                s, action, &name, "", "categoria renomeada"));
                            save_data(&state.data_file, &data);
                            Ok(format!("Categoria renomeada para \"{}\".", name))
                        } else {
                            Err("Categoria não encontrada.".to_string())
                        }
                    };
                    match result {
                        Ok(msg) => {
                            broadcast_channels(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": msg,
                            }).to_string());
                        }
                        Err(msg) => send_direct(state, &s.client_id, err_json(&msg)),
                    }
                }
                "delete_category" => {
                    let cat_id = v.get("category_id").and_then(|x| x.as_str()).unwrap_or("");
                    let removed = {
                        let mut data = state.data.lock().await;
                        let removed = delete_category(&mut data, cat_id);
                        if let Some(cat) = &removed {
                            push_owner_log(&mut data, owner_log_entry(
                                s, action, &cat.name, "",
                                "categoria apagada (canais voltaram p/ sem categoria)"));
                            save_data(&state.data_file, &data);
                        }
                        removed
                    };
                    match removed {
                        Some(cat) => {
                            broadcast_channels(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": format!("Categoria \"{}\" apagada; os canais continuam, sem categoria.", cat.name),
                            }).to_string());
                        }
                        None => send_direct(state, &s.client_id,
                            err_json("Categoria não encontrada.")),
                    }
                }
                "move_channel" => {
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let category_id = v.get("category_id").and_then(|x| x.as_str())
                        .filter(|id| !id.is_empty());
                    let index = v.get("index").and_then(|x| x.as_u64()).unwrap_or(usize::MAX as u64) as usize;
                    let ok = {
                        let mut data = state.data.lock().await;
                        let ok = move_channel(&mut data, channel_id, category_id, index);
                        if ok { save_data(&state.data_file, &data); }
                        ok
                    };
                    if ok {
                        broadcast_channels(state).await;
                        send_direct(state, &s.client_id, serde_json::json!({
                            "event": "owner_action_ok", "action": action,
                            "message": "Ordem dos canais atualizada.",
                        }).to_string());
                    } else {
                        send_direct(state, &s.client_id,
                            err_json("Não consegui mover esse canal (canal ou categoria inválida)."));
                    }
                }
                "reorder_categories" => {
                    let ids: Vec<String> = v.get("ids").and_then(|x| x.as_array())
                        .map(|arr| arr.iter().filter_map(|x| x.as_str())
                            .filter(|id| !id.is_empty() && id.len() <= 64)
                            .take(MAX_CATEGORIES).map(|id| id.to_string()).collect())
                        .unwrap_or_default();
                    {
                        let mut data = state.data.lock().await;
                        if reorder_categories(&mut data, &ids) {
                            save_data(&state.data_file, &data);
                        }
                    }
                    broadcast_channels(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": "Ordem das categorias atualizada.",
                    }).to_string());
                }
                "set_channel_topic" => {
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let topic = sanitize_topic(v.get("topic").and_then(|x| x.as_str()).unwrap_or(""));
                    let updated = {
                        let mut data = state.data.lock().await;
                        let mut found = None;
                        if let Some(c) = data.channels.iter_mut().find(|c| c.id == channel_id) {
                            c.topic = topic.clone();
                            found = Some(c.clone());
                        }
                        if found.is_some() { save_data(&state.data_file, &data); }
                        found
                    };
                    match updated {
                        Some(chan) => {
                            let _ = state.tx.send(serde_json::json!({
                                "event": "channel_updated", "channel": chan,
                            }).to_string());
                            broadcast_channels(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": "Tópico do canal atualizado.",
                            }).to_string());
                        }
                        None => send_direct(state, &s.client_id,
                            err_json("Canal não encontrado.")),
                    }
                }
                "set_rules" => {
                    let enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
                    let text = sanitize_rules(v.get("text").and_then(|x| x.as_str()).unwrap_or(""));
                    let ask_again = v.get("ask_again").and_then(|x| x.as_bool()).unwrap_or(false);
                    if enabled && text.is_empty() {
                        send_direct(state, &s.client_id,
                            err_json("Escreva as regras antes de ligar a tela de aceite."));
                        return true;
                    }
                    let version = {
                        let mut data = state.data.lock().await;
                        data.server.rules_enabled = enabled;
                        data.server.rules_text = text;
                        if ask_again {
                            data.server.rules_version += 1;
                        }
                        let version = data.server.rules_version;
                        push_owner_log(&mut data, owner_log_entry(
                            s, action, "", "",
                            &format!("regras {} (versão {}){}",
                                if enabled { "ligadas" } else { "desligadas" },
                                version,
                                if ask_again { " · pedir aceite de novo" } else { "" })));
                        save_data(&state.data_file, &data);
                        version
                    };
                    broadcast_server(state).await;
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": if enabled {
                            format!("Regras ligadas (versão {}). Quem não aceitou vê a tela ao entrar.", version)
                        } else { "Regras desligadas.".to_string() },
                    }).to_string());
                }
                "list_pins" => {
                    let nicks = { pin_nicknames(&*state.data.lock().await) };
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({ "event": "owner_pins", "nicks": nicks })
                            .to_string(),
                    );
                }
                // --- listas do dono (resposta só para quem pediu) ----------
                "list_bans" => {
                    let bans = { state.data.lock().await.bans.clone() };
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({ "event": "owner_bans", "bans": bans }).to_string(),
                    );
                }
                "owner_log" => {
                    let entries = { state.data.lock().await.owner_log.clone() };
                    send_direct(
                        state,
                        &s.client_id,
                        serde_json::json!({ "event": "owner_log", "entries": entries })
                            .to_string(),
                    );
                }
                _ => {}
            }
        }

        _ => {} // evento desconhecido: ignora
    }
    true
}

fn err_json(msg: &str) -> String {
    serde_json::json!({ "event": "error", "message": msg }).to_string()
}

/// Erro com código estável para a interface distinguir o caso sem ler a
/// mensagem: wrong_password | rate_limited | banned | kicked |
/// pin_required | pin_wrong | pin_rate_limited.
/// retry_after_secs só vai quando há espera (rate_limited/kicked).
fn err_json_code(msg: &str, code: &str, retry_after_secs: Option<i64>) -> String {
    let mut v = serde_json::json!({ "event": "error", "message": msg, "code": code });
    if let Some(secs) = retry_after_secs {
        v["retry_after_secs"] = serde_json::json!(secs);
    }
    v.to_string()
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

fn ice_servers_from_env() -> serde_json::Value {
    let mut servers = vec![
        serde_json::json!({ "urls": "stun:stun.l.google.com:19302" }),
        serde_json::json!({ "urls": "stun:stun1.l.google.com:19302" }),
    ];
    if let Ok(url) = std::env::var("FST_TURN_URL") {
        if !url.trim().is_empty() {
            let mut turn = serde_json::json!({ "urls": url.trim() });
            if let Ok(user) = std::env::var("FST_TURN_USER") {
                turn["username"] = serde_json::json!(user);
            }
            if let Ok(pass) = std::env::var("FST_TURN_PASS") {
                turn["credential"] = serde_json::json!(pass);
            }
            servers.push(turn);
        }
    }
    serde_json::Value::Array(servers)
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("FST_PORT")
        .ok()
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(3000);
    let senha = std::env::var("FST_SENHA")
        .ok()
        .filter(|s| !s.is_empty());
    let dono_senha = std::env::var("FST_DONO_SENHA")
        .ok()
        .filter(|s| !s.is_empty());
    let data_file = std::env::var("FST_DATA_FILE").unwrap_or_else(|_| "data.json".to_string());
    // uploads/ ao lado do data.json (ou FST_UPLOADS_DIR, se definida)
    let uploads_dir = match std::env::var("FST_UPLOADS_DIR") {
        Ok(dir) if !dir.trim().is_empty() => std::path::PathBuf::from(dir.trim()),
        _ => std::path::Path::new(&data_file)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.join("uploads"))
            .unwrap_or_else(|| std::path::PathBuf::from("uploads")),
    };
    let _ = std::fs::create_dir_all(uploads_dir.join("avatars"));

    // senhas: o .bat (ambiente) manda na inicialização; sem ele, vale
    // o hash salvo pelo painel do admin no data.json
    let mut loaded = load_data(&data_file);
    // sala AFK existe desde a subida (data antigo ganha a sala "AFK")
    // + ordem dos canais gravada (data antigo vira lista na ordem atual)
    let layout_changed = normalize_channel_layout(&mut loaded);
    if ensure_afk_channel(&mut loaded).1 || layout_changed {
        save_data(&data_file, &loaded);
    }
    let senha_cred = resolve_credential(senha.clone(), loaded.server_password_hash.clone());
    let dono_cred = resolve_credential(dono_senha.clone(), loaded.owner_password_hash.clone());
    let senha_source = senha_cred.as_ref().map(|c| c.source());
    let dono_source = dono_cred.as_ref().map(|c| c.source());
    let (tx, _rx) = broadcast::channel::<String>(1024);
    let state = Arc::new(AppState {
        data: Mutex::new(loaded),
        data_file,
        senha: Mutex::new(senha_cred),
        dono_senha: Mutex::new(dono_cred),
        started_at_ms: now_ms(),
        backup_tokens: std::sync::Mutex::new(HashMap::new()),
        uploads_dir: uploads_dir.clone(),
        upload_log: Mutex::new(HashMap::new()),
        soundboard_log: Mutex::new(HashMap::new()),
        auth_attempts: std::sync::Mutex::new(HashMap::new()),
        kicked: std::sync::Mutex::new(HashMap::new()),
        revoked_clients: std::sync::Mutex::new(HashSet::new()),
        ice_servers: ice_servers_from_env(),
        tx,
        clients: Mutex::new(HashMap::new()),
        yt: Mutex::new(YtState::default()),
    });

    // vigia do AFK (mudo por 1 hora -> sala AFK; ver afk_watch_loop)
    tokio::spawn(afk_watch_loop(state.clone()));

    let app = Router::new()
        .route("/", get(index))
        .route("/index.html", get(index))
        .route("/app.js", get(app_js))
        .route("/style.css", get(style_css))
        .route("/logo.png", get(logo_png))
        .route("/favicon.ico", get(logo_png))
        .route("/manifest.webmanifest", get(manifest))
        .route("/sw.js", get(service_worker))
        .route("/icon-192.png", get(icon_192))
        .route("/icon-512.png", get(icon_512))
        .route("/icon-maskable-512.png", get(icon_maskable))
        .route("/apple-touch-icon.png", get(apple_touch_icon))
        .route("/api/health", get(health))
        .route("/api/config", get(config))
        .route(
            "/api/upload",
            post(upload_file).layer(DefaultBodyLimit::max(MAX_UPLOAD_BYTES + 1024)),
        )
        .route(
            "/api/avatar",
            post(upload_avatar).layer(DefaultBodyLimit::max(MAX_AVATAR_BYTES + 1024)),
        )
        .route(
            "/api/banner",
            post(upload_banner).layer(DefaultBodyLimit::max(MAX_AVATAR_BYTES + 1024)),
        )
        .route("/api/admin/backup", post(admin_backup))
        .route(
            "/api/admin/server-icon",
            post(upload_server_icon).layer(DefaultBodyLimit::max(MAX_AVATAR_BYTES + 1024)),
        )
        .route("/uploads/:id", get(serve_upload))
        .route("/ws", get(ws_handler))
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            eprintln!("ERRO: não consegui abrir a porta {} ({}).", port, e);
            eprintln!("Provavelmente já tem um FST aberto, ou outro programa usando a porta.");
            eprintln!("Feche o outro programa ou rode com outra porta: FST_PORT=3001");
            std::process::exit(1);
        }
    };
    println!("==================================================");
    println!("  FST — Fracos e sem talento (Discord caseiro v2)");
    println!("==================================================");
    println!("  Você:              http://localhost:{}", port);
    println!("  Amigos na rede:    http://<seu-IP-local>:{}", port);
    match senha_source {
        Some("env") => println!("  Senha do servidor: ATIVADA (FST_SENHA no .bat — manda sobre o painel)"),
        Some(_) => println!("  Senha do servidor: ATIVADA (definida no painel do admin)"),
        None => {}
    }
    match dono_source {
        Some("env") => println!("  Dono do servidor:  ATIVADO (FST_DONO_SENHA no .bat — manda sobre o painel)"),
        Some(_) => println!("  Dono do servidor:  ATIVADO (senha definida no painel do admin)"),
        None => {}
    }
    println!("  Anexos e fotos:    {}", uploads_dir.display());
    println!("  Para amigos fora de casa, use um túnel HTTPS");
    println!("  (Cloudflare Tunnel / ngrok) — veja o README.");
    println!("  Deixe esta janela aberta enquanto estiver usando.");
    println!("  Para encerrar: Ctrl+C");
    println!("==================================================");
    // with_connect_info: o IP de quem conectou alimenta o limite de
    // tentativas de senha (atrás do túnel, ver client_ip)
    if let Err(e) =
        axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>()).await
    {
        eprintln!("Servidor encerrado com erro: {}", e);
        std::process::exit(1);
    }
    let _ = StatusCode::OK; // (mantém o import usado em builds futuros)
}

// ---------------------------------------------------------------------------
// Testes unitários
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn youtube_watch_url() {
        let (id, start) =
            parse_youtube_url("https://www.youtube.com/watch?v=dQw4w9WgXcQ").unwrap();
        assert_eq!(id, "dQw4w9WgXcQ");
        assert_eq!(start, 0.0);
    }

    #[test]
    fn youtube_short_url_com_timestamp() {
        let (id, start) = parse_youtube_url("https://youtu.be/dQw4w9WgXcQ?t=1m30s").unwrap();
        assert_eq!(id, "dQw4w9WgXcQ");
        assert_eq!(start, 90.0);
    }

    #[test]
    fn youtube_shorts_e_live() {
        assert_eq!(
            parse_youtube_url("https://www.youtube.com/shorts/abcDEF123_-").unwrap().0,
            "abcDEF123_-"
        );
        assert_eq!(
            parse_youtube_url("https://www.youtube.com/live/abcDEF123_-?si=xyz").unwrap().0,
            "abcDEF123_-"
        );
    }

    #[test]
    fn youtube_watch_com_outros_parametros() {
        let (id, start) = parse_youtube_url(
            "https://www.youtube.com/watch?list=PL123&v=dQw4w9WgXcQ&t=42",
        )
        .unwrap();
        assert_eq!(id, "dQw4w9WgXcQ");
        assert_eq!(start, 42.0);
    }

    #[test]
    fn youtube_id_puro_e_lixo() {
        assert_eq!(parse_youtube_url("dQw4w9WgXcQ").unwrap().0, "dQw4w9WgXcQ");
        assert!(parse_youtube_url("https://example.com/video").is_none());
        assert!(parse_youtube_url("não é um link").is_none());
        assert!(parse_youtube_url("").is_none());
        assert!(parse_youtube_url("https://www.youtube.com/watch?v=curto").is_none());
    }

    #[test]
    fn timestamps() {
        assert_eq!(parse_timestamp("90"), Some(90.0));
        assert_eq!(parse_timestamp("1h2m3s"), Some(3723.0));
        assert_eq!(parse_timestamp("2m"), Some(120.0));
        assert_eq!(parse_timestamp(""), None);
        assert_eq!(parse_timestamp("abc"), None);
    }

    #[test]
    fn yt_posicao_avanca_quando_tocando() {
        let mut yt = YtState::default();
        yt.set_current(
            YtItem { id: "1".into(), video_id: "dQw4w9WgXcQ".into(), added_by: "Rafa".into() },
            10.0,
            1_000_000,
        );
        // 5 segundos depois, tocando: posição = 15
        assert!((yt.position_now(1_005_000) - 15.0).abs() < 0.001);
        // pausado: posição não anda
        yt.playing = false;
        yt.position_secs = 15.0;
        yt.updated_at_ms = 1_005_000;
        assert!((yt.position_now(1_060_000) - 15.0).abs() < 0.001);
    }

    #[test]
    fn yt_fila_avanca_e_para() {
        let mut yt = YtState::default();
        yt.set_current(
            YtItem { id: "1".into(), video_id: "aaaaaaaaaaa".into(), added_by: "A".into() },
            0.0,
            0,
        );
        yt.queue.push(YtItem { id: "2".into(), video_id: "bbbbbbbbbbb".into(), added_by: "B".into() });
        yt.advance(1000);
        assert_eq!(yt.current.as_ref().unwrap().video_id, "bbbbbbbbbbb");
        assert!(yt.playing);
        yt.advance(2000);
        assert!(yt.current.is_none());
        assert!(!yt.playing);
        assert_eq!(yt.position_now(9999), 0.0);
    }

    #[test]
    fn validacoes() {
        assert_eq!(sanitize_name("  Rafa  ").as_deref(), Some("Rafa"));
        assert!(sanitize_name("   ").is_none());
        assert_eq!(sanitize_name(&"x".repeat(50)).unwrap().chars().count(), MAX_NAME);
        assert_eq!(sanitize_channel_name("#Meu Canal!").as_deref(), Some("meu-canal"));
        assert!(sanitize_channel_name("!!!").is_none());
        assert!(valid_message_content("oi").is_some());
        assert!(valid_message_content("   ").is_none());
        assert!(valid_message_content(&"a".repeat(MAX_MESSAGE + 1)).is_none());
        assert!(valid_user_id("abc-123"));
        assert!(!valid_user_id("abc 123"));
        assert!(!valid_user_id(""));
        assert_eq!(clamp_position(10.0), Some(10.0));
        assert_eq!(clamp_position(-1.0), None);
        assert_eq!(clamp_position(f64::NAN), None);
        assert_eq!(clamp_position(f64::INFINITY), None);
    }

    #[test]
    fn pin_alterna_sem_duplicar_e_com_teto() {
        let mut pins: Vec<String> = vec![];
        assert!(toggle_pin(&mut pins, "a", true));
        assert!(!toggle_pin(&mut pins, "a", true)); // de novo: não duplica
        assert!(toggle_pin(&mut pins, "b", true));
        assert_eq!(pins, vec!["a".to_string(), "b".to_string()]);
        assert!(toggle_pin(&mut pins, "a", false));
        assert!(!toggle_pin(&mut pins, "a", false)); // já saiu
        let mut full: Vec<String> = (0..MAX_PINS_PER_CHANNEL).map(|i| i.to_string()).collect();
        assert!(!toggle_pin(&mut full, "extra", true));
        assert_eq!(full.len(), MAX_PINS_PER_CHANNEL);
    }

    #[test]
    fn reply_ref_corta_trecho() {
        let msg = ChatMessage {
            id: "m1".into(), channel_id: "geral".into(), author: "Rafa".into(),
            author_id: "u1".into(), content: "x".repeat(300), timestamp: 0,
            edited: false, reactions: vec![], reply_to: None, attachment: None,
            system: false,
        };
        let r = make_reply_ref(&msg);
        assert_eq!(r.id, "m1");
        assert_eq!(r.author, "Rafa");
        assert_eq!(r.content.chars().count(), MAX_REPLY_QUOTE + 1); // + "…"
        let short = ChatMessage { content: "oi".into(), ..msg };
        assert_eq!(make_reply_ref(&short).content, "oi");
    }

    #[test]
    fn data_json_antigo_abre_sem_campos_novos() {
        // formato de antes da leva 1: sem pins, sem reply_to, sem watching
        let old = r#"{"channels":[{"id":"geral","name":"geral","type":"text"}],
          "messages":{"geral":[{"id":"m1","channel_id":"geral","author":"Rafa",
          "content":"oi","timestamp":1}]}}"#;
        let data: PersistedData = serde_json::from_str(old).unwrap();
        assert!(data.pins.is_empty());
        assert!(data.messages["geral"][0].reply_to.is_none());
        assert!(data.messages["geral"][0].attachment.is_none());
        assert!(data.profiles.is_empty() && data.dms.is_empty() && data.uploads.is_empty());
        let presence: Presence = serde_json::from_str(
            r#"{"id":"c1","user_id":"u1","name":"Rafa","voice_channel":null,
               "muted":false,"deafened":false,"camera":false,"screen":true}"#,
        )
        .unwrap();
        assert!(presence.watching.is_empty());
        assert_eq!(presence.status, "online");
        assert!(!presence.is_owner && !presence.server_muted);
    }

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 1, 2, 3];

    #[test]
    fn upload_valido_e_invalidos() {
        let (ext, mime, kind) = validate_upload("print.png", "image/png", PNG, false).unwrap();
        assert_eq!((ext.as_str(), mime, kind), ("png", "image/png", "image"));
        // extensão fora da lista
        assert!(validate_upload("virus.exe", "application/octet-stream", b"MZ....", false).is_err());
        assert!(validate_upload("pagina.html", "text/html", b"<html>", false).is_err());
        assert!(validate_upload("sem-extensao", "image/png", PNG, false).is_err());
        // content-type que não bate com a extensão
        assert!(validate_upload("print.png", "text/html", PNG, false).is_err());
        // conteúdo renomeado (magic não bate)
        assert!(validate_upload("print.png", "image/png", b"MZ executavel disfarcado", false).is_err());
        assert!(validate_upload("doc.pdf", "application/pdf", b"nao e pdf", false).is_err());
        assert!(validate_upload("a.zip", "application/zip", b"PK\x03\x04resto", false).is_ok());
        assert!(validate_upload("nota.txt", "text/plain; charset=utf-8", "olá".as_bytes(), false).is_ok());
        assert!(validate_upload("nota.txt", "text/plain", b"com\0nul", false).is_err());
        // vazio e grande demais
        assert!(validate_upload("print.png", "image/png", b"", false).is_err());
        let big = vec![0u8; MAX_UPLOAD_BYTES + 1];
        let mut big_png = PNG.to_vec();
        big_png.resize(MAX_UPLOAD_BYTES + 1, 0);
        assert!(validate_upload("print.png", "image/png", &big_png, false).is_err());
        drop(big);
    }

    #[test]
    fn avatar_so_imagem_pequena() {
        assert!(validate_upload("foto.jpg", "image/jpeg", &[0xFF, 0xD8, 0xFF, 0], true).is_ok());
        assert!(validate_upload("foto.gif", "image/gif", b"GIF89a....", true).is_err());
        assert!(validate_upload("doc.pdf", "application/pdf", b"%PDF-1.4", true).is_err());
        let mut big = PNG.to_vec();
        big.resize(MAX_AVATAR_BYTES + 1, 0);
        assert!(validate_upload("foto.png", "image/png", &big, true).is_err());
        // o mesmo arquivo como anexo comum passa (limite maior)
        assert!(validate_upload("foto.png", "image/png", &big, false).is_ok());
    }

    #[test]
    fn nome_original_sem_caminho() {
        assert_eq!(sanitize_original_name("../../etc/passwd.txt"), "passwd.txt");
        assert_eq!(sanitize_original_name("C:\\Users\\rafa\\print.png"), "print.png");
        assert_eq!(sanitize_original_name("..."), "arquivo");
        assert_eq!(sanitize_original_name("foto <b>.png"), "foto <b>.png"); // escape é no cliente
        assert_eq!(file_extension("Foto.PNG"), "png");
        assert_eq!(file_extension("arquivo.tar.gz"), "gz");
    }

    #[test]
    fn perfil_status_atividade() {
        assert!(valid_status("online") && valid_status("invisible"));
        assert!(!valid_status("offline") && !valid_status("dormindo"));
        assert_eq!(sanitize_activity("  jogando Rust  "), "jogando Rust");
        assert_eq!(sanitize_activity(&"x".repeat(200)).chars().count(), MAX_ACTIVITY);
        let p = Profile { avatar: None, status: "invisible".into(), activity: "segredo".into(), pin_hash: None, banner: None, bio: String::new() };
        assert_eq!(profile_for_others(&p, false).status, "offline");
        assert_eq!(profile_for_others(&p, true).status, "invisible");
    }

    #[test]
    fn dm_chave_par_ordenado() {
        assert_eq!(dm_key("Rafa", "Bia"), dm_key("bia", "RAFA"));
        assert_ne!(dm_key("Rafa", "Bia"), dm_key("Rafa", "Caio"));
    }

    #[test]
    fn reacao_valida_logo_e_emoji() {
        assert!(valid_reaction("fst-logo"));
        assert!(valid_reaction("🔥"));
        assert!(valid_reaction("👨\u{200d}👩\u{200d}👧")); // ZWJ cabe
        assert!(!valid_reaction(""));
        assert!(!valid_reaction("<script>"));
        assert!(!valid_reaction("dois emojis 🔥🔥"));
        assert!(!valid_reaction(&"🔥".repeat(17)));
    }

    #[test]
    fn dono_senha_e_poderes() {
        assert!(const_time_eq("segredo", "segredo"));
        assert!(!const_time_eq("segredo", "errada!"));
        assert!(!const_time_eq("segredo", "segredo2"));
        assert!(!const_time_eq("", "x"));
        assert!(owner_can_act(true, false, false));
        assert!(!owner_can_act(true, true, false)); // outro dono: não
        assert!(!owner_can_act(true, false, true)); // si mesmo: não
        assert!(!owner_can_act(false, false, false)); // não-dono: não
    }

    #[test]
    fn presenca_invisivel_some_para_os_outros() {
        let mk = |id: &str, status: &str, voice: Option<&str>| Presence {
            id: id.into(),
            name: id.into(),
            status: status.into(),
            voice_channel: voice.map(|v| v.to_string()),
            ..Default::default()
        };
        let users = vec![
            mk("a", "online", None),
            mk("b", "invisible", None),
            mk("c", "invisible", Some("voz-geral")),
        ];
        let for_a = presence_for(&users, "a");
        assert!(for_a.iter().any(|u| u.id == "a"));
        assert!(!for_a.iter().any(|u| u.id == "b")); // invisível fora da voz some
        let c = for_a.iter().find(|u| u.id == "c").unwrap(); // na voz, aparece
        assert_eq!(c.status, "offline"); // mas como offline
        let for_b = presence_for(&users, "b");
        assert_eq!(for_b.iter().find(|u| u.id == "b").unwrap().status, "invisible");
    }

    #[test]
    fn persistencia_atomica_roundtrip() {
        let dir = std::env::temp_dir().join(format!("fst-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("data.json").to_string_lossy().to_string();
        let data = default_data();
        save_data(&path, &data);
        // arquivo temporário não pode sobrar
        assert!(!std::path::Path::new(&format!("{}.tmp", path)).exists());
        let loaded = load_data(&path);
        assert_eq!(loaded.channels.len(), data.channels.len());
        assert!(loaded.messages.contains_key("geral"));
        // arquivo corrompido -> volta ao padrão sem quebrar
        std::fs::write(&path, "{lixo").unwrap();
        let loaded2 = load_data(&path);
        assert!(!loaded2.channels.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn limite_tentativas_progressivo_e_isolado() {
        let mut map: HashMap<String, AuthAttempts> = HashMap::new();
        let key = auth_key("servidor", "203.0.113.7", "Rafa");
        let t0 = 1_000_000;
        // 4 erros: sem espera; 5º: espera de 5s
        for i in 0..4 {
            assert_eq!(register_auth_failure(&mut map, &key, t0 + i), None);
        }
        assert_eq!(register_auth_failure(&mut map, &key, t0 + 4), Some(5));
        assert_eq!(auth_retry_after(&map, &key, t0 + 4), Some(5));
        assert_eq!(auth_retry_after(&map, &key, t0 + 4 + 4000), Some(1));
        // amigo legítimo no mesmo IP (túnel) com outro apelido: livre.
        // Mesmo apelido em outro IP: livre. Escopo dono: separado.
        assert_eq!(
            auth_retry_after(&map, &auth_key("servidor", "203.0.113.7", "Bia"), t0 + 4),
            None
        );
        assert_eq!(
            auth_retry_after(&map, &auth_key("servidor", "198.51.100.9", "Rafa"), t0 + 4),
            None
        );
        assert_eq!(
            auth_retry_after(&map, &auth_key("dono", "203.0.113.7", "Rafa"), t0 + 4),
            None
        );
        // apelido sem caixa é a mesma chave
        assert_eq!(
            auth_retry_after(&map, &auth_key("servidor", "203.0.113.7", "RAFA"), t0 + 4),
            Some(5)
        );
        // espera passou: errar de novo sobe para 15s, depois 60s (teto)
        assert_eq!(auth_retry_after(&map, &key, t0 + 4 + 5000), None);
        assert_eq!(register_auth_failure(&mut map, &key, t0 + 4 + 5000), Some(15));
        assert_eq!(register_auth_failure(&mut map, &key, t0 + 4 + 20000), Some(60));
        assert_eq!(register_auth_failure(&mut map, &key, t0 + 4 + 80000), Some(60));
        // acertar a senha limpa os erros da chave
        clear_auth_failures(&mut map, &key);
        assert_eq!(register_auth_failure(&mut map, &key, t0 + 90000), None);
        // erros fora da janela de 15 min não acumulam
        let key2 = auth_key("servidor", "203.0.113.7", "Caio");
        for i in 0..4 {
            register_auth_failure(&mut map, &key2, t0 + i);
        }
        assert_eq!(
            register_auth_failure(&mut map, &key2, t0 + AUTH_WINDOW_MS + 1000),
            None
        );
    }

    #[test]
    fn banimento_por_apelido_e_user_id() {
        let mut data = default_data();
        assert!(data.bans.is_empty() && data.owner_log.is_empty());
        let rec = BanRecord {
            name: "Chato".into(),
            user_id: "user-1".into(),
            banned_by: "Rafa".into(),
            banned_at: 123,
            reason: "spam".into(),
        };
        assert!(upsert_ban(&mut data, rec.clone()));
        assert!(find_ban(&data, "chato", "user-1").is_some()); // apelido sem caixa
        assert!(find_ban(&data, "Chato", "outro-id").is_none()); // user_id manda junto
        // apelido diferente com o mesmo user_id não casa (limite documentado:
        // identidade é o par apelido+user_id)
        assert!(find_ban(&data, "Outro", "user-1").is_none());
        // banir de novo atualiza o registro, sem duplicar
        let rec2 = BanRecord { reason: "spam de novo".into(), banned_at: 456, ..rec.clone() };
        assert!(!upsert_ban(&mut data, rec2));
        assert_eq!(data.bans.len(), 1);
        assert_eq!(data.bans[0].reason, "spam de novo");
        // desbanir (apelido sem caixa) e desbanir quem não está banido
        assert!(remove_ban(&mut data, "CHATO", "user-1").is_some());
        assert!(remove_ban(&mut data, "Chato", "user-1").is_none());
        assert!(data.bans.is_empty());
        // data.json antigo, sem bans/owner_log, abre com listas vazias
        let old: PersistedData =
            serde_json::from_str(r#"{"channels":[],"messages":{}}"#).unwrap();
        assert!(old.bans.is_empty() && old.owner_log.is_empty());
        // e o formato novo sobrevive ao roundtrip do data.json
        upsert_ban(&mut data, rec);
        let text = serde_json::to_string(&data).unwrap();
        let back: PersistedData = serde_json::from_str(&text).unwrap();
        assert_eq!(back.bans.len(), 1);
        assert_eq!(back.bans[0].name, "Chato");
    }

    #[test]
    fn expulsao_temporaria_expira() {
        let mut kicked: HashMap<String, KickRecord> = HashMap::new();
        let t0 = 2_000_000;
        kicked.insert(
            kick_key("Chato", "user-1"),
            KickRecord {
                name: "Chato".into(),
                user_id: "user-1".into(),
                until_ms: t0 + KICK_MINUTES * 60 * 1000,
                kicked_by: "Rafa".into(),
            },
        );
        assert_eq!(active_kick(&mut kicked, "chato", "user-1", t0), Some(30 * 60));
        assert_eq!(active_kick(&mut kicked, "Chato", "outro-id", t0), None);
        assert_eq!(active_kick(&mut kicked, "Outro", "user-1", t0), None);
        // vencidos os 30 min, volta a entrar e o registro some do mapa
        assert_eq!(
            active_kick(&mut kicked, "Chato", "user-1", t0 + KICK_MINUTES * 60 * 1000),
            None
        );
        assert!(kicked.is_empty());
    }

    #[test]
    fn registro_do_dono_com_teto() {
        let mut data = default_data();
        for i in 0..(MAX_OWNER_LOG + 5) {
            push_owner_log(
                &mut data,
                OwnerLogEntry {
                    id: i.to_string(),
                    timestamp: i as i64,
                    actor: "Rafa".into(),
                    actor_user_id: "user-r".into(),
                    action: "kick".into(),
                    target_name: "Chato".into(),
                    target_user_id: "user-1".into(),
                    detail: String::new(),
                },
            );
        }
        assert_eq!(data.owner_log.len(), MAX_OWNER_LOG);
        assert_eq!(data.owner_log[0].id, "5"); // as mais antigas saem
        let text = serde_json::to_string(&data).unwrap();
        let back: PersistedData = serde_json::from_str(&text).unwrap();
        assert_eq!(back.owner_log.len(), MAX_OWNER_LOG);
    }

    #[test]
    fn ip_real_atras_do_tunel() {
        let loopback: IpAddr = "127.0.0.1".parse().unwrap();
        let lan: IpAddr = "192.168.0.10".parse().unwrap();
        // atrás do cloudflared (peer loopback): vale o Cf-Connecting-Ip
        assert_eq!(client_ip(loopback, Some("203.0.113.7"), None), "203.0.113.7");
        assert_eq!(
            client_ip(loopback, None, Some("203.0.113.7, 10.0.0.1")),
            "203.0.113.7"
        );
        assert_eq!(client_ip(loopback, Some("lixo"), None), "127.0.0.1");
        // conexão direta: cabeçalho forjado é ignorado
        assert_eq!(
            client_ip(lan, Some("203.0.113.7"), Some("203.0.113.7")),
            "192.168.0.10"
        );
    }

    #[test]
    fn sha256_vetores_oficiais() {
        // vetores FIPS 180-4 / NIST
        assert_eq!(
            hex_encode(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex_encode(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex_encode(&sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn codigo_pessoal_hash_com_salt() {
        let stored = make_pin_hash("meu-codigo-123");
        // formato v1$iterações$salt$hash, sem o código em texto
        assert!(stored.starts_with(&format!("v1${}$", PIN_HASH_ITERATIONS)));
        assert!(!stored.contains("meu-codigo-123"));
        assert!(verify_pin_hash(&stored, "meu-codigo-123"));
        assert!(!verify_pin_hash(&stored, "meu-codigo-124"));
        assert!(!verify_pin_hash(&stored, ""));
        // salt novo a cada definição: mesmo código, registro diferente
        assert_ne!(stored, make_pin_hash("meu-codigo-123"));
        // registro adulterado/lixo nunca confere (e não quebra)
        assert!(!verify_pin_hash("lixo", "meu-codigo-123"));
        assert!(!verify_pin_hash("v1$0$zz$zz", "meu-codigo-123"));
        assert!(!verify_pin_hash("v2$1$00$00", "meu-codigo-123"));
        // tamanho aceito
        assert!(valid_pin_code("1234"));
        assert!(!valid_pin_code("123"));
        assert!(!valid_pin_code(&"x".repeat(MAX_PIN_LEN + 1)));
        assert!(!valid_pin_code("com\ncontrole"));
    }

    #[test]
    fn perfil_nunca_expoe_hash_do_codigo() {
        let mut data = default_data();
        data.profiles.insert(
            "rafa".into(),
            Profile {
                pin_hash: Some(make_pin_hash("segredo1")),
                ..Default::default()
            },
        );
        data.profiles.insert("bia".into(), Profile::default());
        // lista do dono: só apelidos com código, sem hash
        assert_eq!(pin_nicknames(&data), vec!["rafa".to_string()]);
        // perfil enviado a qualquer um (inclusive ao próprio dono do
        // apelido) vai sem o hash
        let shown = profile_for_others(&data.profiles["rafa"], true);
        assert!(shown.pin_hash.is_none());
        let json = serde_json::to_string(&shown).unwrap();
        assert!(!json.contains("pin_hash") && !json.contains("segredo1"));
        // data.json antigo (perfil sem pin_hash) abre sem código
        let old: Profile =
            serde_json::from_str(r#"{"avatar":null,"status":"online","activity":""}"#).unwrap();
        assert!(old.pin_hash.is_none());
        // e o hash persiste no data.json (roundtrip)
        let text = serde_json::to_string(&data).unwrap();
        let back: PersistedData = serde_json::from_str(&text).unwrap();
        assert!(back.profiles["rafa"].pin_hash.is_some());
        assert!(verify_pin_hash(
            back.profiles["rafa"].pin_hash.as_ref().unwrap(),
            "segredo1"
        ));
    }

    #[test]
    fn painel_senha_ambiente_manda_sobre_hash_salvo() {
        let hash = make_pin_hash("senha-do-painel");
        // .bat define: vale o texto do ambiente, hash salvo é ignorado
        let cred = resolve_credential(Some("senha-do-bat".into()), Some(hash.clone())).unwrap();
        assert!(cred.from_env);
        assert_eq!(cred.source(), "env");
        assert!(cred.verify("senha-do-bat"));
        assert!(!cred.verify("senha-do-painel"));
        // sem .bat: vale o hash do painel, sem guardar texto puro
        let cred = resolve_credential(None, Some(hash)).unwrap();
        assert!(!cred.from_env);
        assert_eq!(cred.source(), "panel");
        assert!(cred.verify("senha-do-painel"));
        assert!(!cred.verify("senha-do-bat"));
        assert!(!cred.value.contains("senha-do-painel"));
        // sem nenhum dos dois (ou vazios): sem credencial
        assert!(resolve_credential(None, None).is_none());
        assert!(resolve_credential(Some(String::new()), Some(String::new())).is_none());
        // info que vai ao painel nunca leva valor/hash
        let info = password_info(&resolve_credential(None, Some(make_pin_hash("x12345"))), true);
        assert_eq!(info["source"], "panel");
        assert!(!info.to_string().contains("v1$"));
        // tamanho da senha definida pela tela
        assert!(valid_panel_password("123456"));
        assert!(!valid_panel_password("12345"));
        assert!(!valid_panel_password(&"x".repeat(MAX_PANEL_PASSWORD + 1)));
        assert!(!valid_panel_password("com\ncontrole"));
    }

    #[test]
    fn painel_backup_sem_segredos_e_token_uso_unico() {
        let mut data = default_data();
        data.profiles.insert(
            "rafa".into(),
            Profile {
                pin_hash: Some(make_pin_hash("codigo-secreto")),
                ..Default::default()
            },
        );
        data.server_password_hash = Some(make_pin_hash("entrada-secreta"));
        data.owner_password_hash = Some(make_pin_hash("dono-secreta"));
        let backup = sanitized_backup(&data);
        let text = backup.to_string();
        assert!(!text.contains("pin_hash"));
        assert!(!text.contains("server_password_hash"));
        assert!(!text.contains("owner_password_hash"));
        assert!(!text.contains("v1$"));
        assert_eq!(backup["_backup"]["secrets_removed"], true);
        // conteúdo continua lá (canais/mensagens)
        assert!(backup["channels"].as_array().is_some_and(|c| !c.is_empty()));
        // token: vale uma vez, depois não; vencido não vale
        let mut map = HashMap::new();
        let token = issue_backup_token(&mut map, 1_000);
        assert!(!consume_backup_token(&mut map, "token-errado", 1_000));
        assert!(consume_backup_token(&mut map, &token, 2_000));
        assert!(!consume_backup_token(&mut map, &token, 2_000));
        let token2 = issue_backup_token(&mut map, 1_000);
        assert!(!consume_backup_token(
            &mut map,
            &token2,
            1_000 + BACKUP_TOKEN_TTL_MS + 1
        ));
    }

    #[test]
    fn painel_conhecidos_aviso_e_data_antigo() {
        let mut data = default_data();
        assert!(remember_known_user(&mut data, "Rafa", "u1", 10_000));
        // mesma pessoa de novo logo depois: atualiza sem duplicar
        assert!(!remember_known_user(&mut data, "Rafa", "u1", 20_000));
        assert_eq!(data.known_users.len(), 1);
        let u = &data.known_users[&known_user_key("rafa", "u1")];
        assert_eq!(u.first_seen_at, 10_000);
        assert_eq!(u.last_seen_at, 20_000);
        assert!(!remember_known_user(&mut data, "", "u2", 1));
        // aviso geral: apara, corta e recusa vazio
        assert_eq!(sanitize_announcement("  oi galera  ").as_deref(), Some("oi galera"));
        assert!(sanitize_announcement("   ").is_none());
        assert_eq!(
            sanitize_announcement(&"x".repeat(MAX_ANNOUNCEMENT + 50))
                .unwrap()
                .chars()
                .count(),
            MAX_ANNOUNCEMENT
        );
        // data.json antigo sem campos do painel abre com padrões
        let old: PersistedData = serde_json::from_str(
            r#"{"channels":[],"messages":{}}"#,
        )
        .unwrap();
        assert!(old.known_users.is_empty());
        assert!(old.server_password_hash.is_none() && old.owner_password_hash.is_none());
    }

    #[test]
    fn etag_de_asset_muda_com_o_conteudo() {
        assert_eq!(asset_etag(b"pagina v1"), asset_etag(b"pagina v1"));
        assert_ne!(asset_etag(b"pagina v1"), asset_etag(b"pagina v2"));
        assert!(asset_etag(b"x").starts_with("\"fst-"));
    }

    #[test]
    fn afk_relogio_de_mudo_e_prazo() {
        // prazo: 1 hora contínua (relógio injetável)
        assert!(!afk_due(None, 10_000_000, 60, true));
        assert!(!afk_due(Some(0), 59 * 60_000, 60, true));
        assert!(afk_due(Some(0), 60 * 60_000, 60, true));
        assert!(!afk_due(Some(0), 120 * 60_000, 60, false)); // desligado
        assert_eq!(afk_minutes_label(60), "1 hora");
        assert_eq!(afk_minutes_label(120), "2 horas");
        assert_eq!(afk_minutes_label(45), "45 minutos");
        // relógio: mudo em voz conta; desmutar/sair/AFK zera
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut h = ClientHandle {
            tx,
            presence: Presence {
                id: "c1".into(), name: "Rafa".into(),
                voice_channel: Some("voz-geral".into()), muted: true,
                ..Default::default()
            },
            muted_since_ms: None,
            force_close: Arc::new(Notify::new()),
        };
        refresh_muted_since(&mut h, Some("voz-afk"), 1_000);
        assert_eq!(h.muted_since_ms, Some(1_000));
        refresh_muted_since(&mut h, Some("voz-afk"), 2_000);
        assert_eq!(h.muted_since_ms, Some(1_000)); // contínuo: não reinicia
        h.presence.muted = false;
        refresh_muted_since(&mut h, Some("voz-afk"), 3_000);
        assert_eq!(h.muted_since_ms, None); // desmutou: zerou
        h.presence.deafened = true; // ensurdecido também conta
        refresh_muted_since(&mut h, Some("voz-afk"), 4_000);
        assert_eq!(h.muted_since_ms, Some(4_000));
        h.presence.voice_channel = Some("voz-afk".into());
        refresh_muted_since(&mut h, Some("voz-afk"), 5_000);
        assert_eq!(h.muted_since_ms, None); // já no AFK: não conta
        h.presence.voice_channel = None;
        h.presence.muted = true;
        refresh_muted_since(&mut h, Some("voz-afk"), 6_000);
        assert_eq!(h.muted_since_ms, None); // fora de voz: não conta
    }

    #[test]
    fn afk_sala_criada_marcada_e_reaproveitada() {
        // data antigo sem sala AFK: cria e marca
        let mut data: PersistedData = serde_json::from_str(
            r#"{"channels":[{"id":"geral","name":"geral","type":"text"},
              {"id":"voz-geral","name":"Geral","type":"voice"}],"messages":{}}"#,
        ).unwrap();
        let (id, changed) = ensure_afk_channel(&mut data);
        assert!(changed);
        let afk = data.channels.iter().find(|c| c.id == id).unwrap();
        assert_eq!(afk.name, "AFK");
        assert!(afk.afk && afk.kind == "voice");
        assert_eq!(data.server.afk_channel_id.as_deref(), Some(id.as_str()));
        // de novo: nada muda, mesma sala
        let (id2, changed2) = ensure_afk_channel(&mut data);
        assert_eq!(id, id2);
        assert!(!changed2);
        // sala de voz chamada AFK é reaproveitada (não duplica)
        let mut data2: PersistedData = serde_json::from_str(
            r#"{"channels":[{"id":"minha","name":"afk","type":"voice"}],"messages":{}}"#,
        ).unwrap();
        let (id3, _) = ensure_afk_channel(&mut data2);
        assert_eq!(id3, "minha");
        assert_eq!(data2.channels.len(), 1);
        // padrões do servidor em data antigo
        assert_eq!(data.server.name, "FST");
        assert!(data.server.welcome_enabled && data.server.afk_enabled);
        assert_eq!(data.server.afk_minutes, 60);
    }

    #[test]
    fn cargos_validacao_e_apagar_limpa_atribuicoes() {
        assert_eq!(sanitize_role_name("  Admin  ").as_deref(), Some("Admin"));
        assert!(sanitize_role_name("   ").is_none());
        assert_eq!(valid_role_color("#F0B232").as_deref(), Some("#f0b232"));
        assert!(valid_role_color("red").is_none());
        assert!(valid_role_color("#fff").is_none());
        assert!(valid_role_color("#12345g").is_none());
        assert!(valid_role_color("javascript:alert(1)").is_none());
        let mut data = default_data();
        data.roles.push(Role { id: "r1".into(), name: "Admin".into(), color: "#ff0000".into() });
        data.user_roles.insert("rafa".into(), "r1".into());
        data.user_roles.insert("bia".into(), "r1".into());
        let removed = delete_role(&mut data, "r1").unwrap();
        assert_eq!(removed.name, "Admin");
        assert!(data.roles.is_empty() && data.user_roles.is_empty());
        assert!(delete_role(&mut data, "r1").is_none());
    }

    #[test]
    fn boas_vindas_texto_canal_e_primeira_vez() {
        assert_eq!(
            welcome_text("👋 {nome} chegou!", "Rafa"),
            "👋 Rafa chegou!"
        );
        assert_eq!(welcome_text("oi {name}", "Bia"), "oi Bia");
        let mut data = default_data();
        assert_eq!(welcome_channel_id(&data).as_deref(), Some("geral"));
        data.server.welcome_channel_id = Some("memes".into());
        assert_eq!(welcome_channel_id(&data).as_deref(), Some("memes"));
        data.server.welcome_channel_id = Some("sumiu".into());
        assert_eq!(welcome_channel_id(&data).as_deref(), Some("geral"));
        // quem já é conhecido (perfil/autor/conhecido) não ganha de novo
        assert!(!nickname_already_known(&data, "Novo"));
        data.profiles.insert("velho".into(), Profile::default());
        assert!(nickname_already_known(&data, "Velho"));
        remember_known_user(&mut data, "Rafa", "u1", 1);
        assert!(nickname_already_known(&data, "RAFA"));
        // mensagem do sistema não marca o apelido como conhecido
        let mut data2 = default_data();
        data2.messages.get_mut("geral").unwrap().push(ChatMessage {
            id: "s1".into(), channel_id: "geral".into(), author: "Sistema".into(),
            author_id: "fst-system".into(),
            content: "👋 Novo entrou".into(), timestamp: 0,
            edited: false, reactions: vec![], reply_to: None,
            attachment: None, system: true,
        });
        assert!(!nickname_already_known(&data2, "Novo"));
    }

    #[test]
    fn categorias_mover_apagar_e_data_antigo() {
        // data antigo (sem categorias/positions) abre e ganha ordem atual
        let old: PersistedData = serde_json::from_str(
            r#"{"channels":[
                {"id":"geral","name":"geral","type":"text"},
                {"id":"memes","name":"memes","type":"text"},
                {"id":"voz","name":"Geral","type":"voice"}
            ]}"#).unwrap();
        let mut data = old;
        assert!(normalize_channel_layout(&mut data));
        assert_eq!(data.channels[0].position, 0);
        assert_eq!(data.channels[1].position, 1);
        assert!(data.categories.is_empty());
        assert!(!data.server.rules_enabled);
        // cria categoria, move canal para dentro e reordena
        data.categories.push(ChannelCategory {
            id: "cat1".into(), name: "Jogos".into(), position: 0,
        });
        assert!(move_channel(&mut data, "memes", Some("cat1"), 0));
        let memes = data.channels.iter().find(|c| c.id == "memes").unwrap();
        assert_eq!(memes.category_id.as_deref(), Some("cat1"));
        // categoria inexistente não move
        assert!(!move_channel(&mut data, "geral", Some("nada"), 0));
        // apagar a categoria devolve o canal p/ sem categoria
        assert!(delete_category(&mut data, "cat1").is_some());
        let memes = data.channels.iter().find(|c| c.id == "memes").unwrap();
        assert_eq!(memes.category_id, None);
        // categoria órfã no canal é limpa na normalização
        data.channels[0].category_id = Some("fantasma".into());
        assert!(normalize_channel_layout(&mut data));
        assert_eq!(data.channels[0].category_id, None);
    }

    #[test]
    fn regras_aceite_por_versao_e_dono_livre() {
        let mut data = default_data();
        assert!(!rules_required(&data, "Bia", false)); // desligadas
        data.server.rules_enabled = true;
        data.server.rules_text = "Sem spam.".into();
        data.server.rules_version = 2;
        assert!(rules_required(&data, "Bia", false));
        assert!(!rules_required(&data, "Rafa", true)); // dono não trava
        data.rules_accepted.insert("bia".into(), 1);
        assert!(rules_required(&data, "Bia", false)); // versão velha
        data.rules_accepted.insert("bia".into(), 2);
        assert!(!rules_required(&data, "BIA", false));
        assert_eq!(sanitize_rules("  oi\n\ttudo bem  "), "oi\n\ttudo bem");
        assert_eq!(sanitize_topic("  tópico\u{7} legal  "), "tópico legal");
        assert_eq!(sanitize_bio("  oi  "), "oi");
    }

    #[test]
    fn comandos_da_casa() {
        let roll_max = |sides: i64| sides;
        assert_eq!(
            house_command("/dado", "Rafa", &roll_max).unwrap(),
            "🎲 Rafa rolou um dado de 6 lados: **6**");
        assert_eq!(
            house_command("/dado 20", "Rafa", &roll_max).unwrap(),
            "🎲 Rafa rolou um dado de 20 lados: **20**");
        assert!(house_command("/dado 1", "Rafa", &roll_max).is_none());
        assert!(house_command("/dado abc", "Rafa", &roll_max).is_none());
        assert_eq!(
            house_command("/moeda", "Bia", &|_| 1).unwrap(),
            "🪙 Bia jogou a moeda: **cara**");
        assert_eq!(
            house_command("/flip", "Bia", &|_| 2).unwrap(),
            "🪙 Bia jogou a moeda: **coroa**");
        assert!(house_command("/lembrar amanhã", "Bia", &roll_max).is_none());
        assert_eq!(transform_house_message("/shrug", "Rafa").unwrap(),
                   "¯\\_(ツ)_/¯");
        assert_eq!(transform_house_message("/me chegou", "Rafa").unwrap(),
                   "_Rafa chegou_");
        assert!(transform_house_message("/me", "Rafa").is_none());
        assert!(transform_house_message("oi", "Rafa").is_none());
    }

    #[test]
    fn previa_de_transmissao_validada() {
        assert!(valid_preview_image("data:image/jpeg;base64,/9j/4AAQ"));
        assert!(valid_preview_image("data:image/png;base64,iVBORw0KGgo="));
        assert!(!valid_preview_image("https://example.com/x.jpg"));
        assert!(!valid_preview_image("data:text/html;base64,PHNjcmlwdD4="));
        assert!(!valid_preview_image("data:image/jpeg;base64,<script>"));
        assert!(!valid_preview_image(""));
        let big = format!("data:image/jpeg;base64,{}", "A".repeat(MAX_PREVIEW_BYTES));
        assert!(!valid_preview_image(&big));
    }
}
