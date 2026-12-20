//! FST v2 — Discord caseiro (Fracos e sem talento)
//!
//! Servidor em Rust (Axum + WebSocket):
//!   * interface web embutida no binário (web/index.html, app.js, style.css, logo.png)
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
        DefaultBodyLimit, Path, State,
    },
    http::{header, HeaderMap, StatusCode},
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{broadcast, mpsc, Mutex};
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
}
impl Default for Profile {
    fn default() -> Self {
        Profile { avatar: None, status: default_status(), activity: String::new() }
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
}

struct AppState {
    data: Mutex<PersistedData>,
    data_file: String,
    senha: Option<String>,
    dono_senha: Option<String>,
    uploads_dir: std::path::PathBuf,
    /// anti-spam de upload: chave (user_id ou apelido) -> instantes
    upload_log: Mutex<HashMap<String, Vec<i64>>>,
    /// cooldown do soundboard por client_id + teto por sala de voz
    soundboard_log: Mutex<HashMap<String, Vec<i64>>>,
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

/// O dono pode agir sobre o alvo? Nunca sobre outro dono nem sobre si.
fn owner_can_act(actor_is_owner: bool, target_is_owner: bool, same_person: bool) -> bool {
    actor_is_owner && !target_is_owner && !same_person
}

fn profile_key(name: &str) -> String {
    name.trim().to_lowercase()
}

/// Perfil como os outros veem: invisível vira "offline" para os outros.
fn profile_for_others(p: &Profile, is_self: bool) -> Profile {
    let mut p = p.clone();
    if p.status == "invisible" && !is_self {
        p.status = "offline".to_string();
    }
    p
}

// ---------------------------------------------------------------------------
// Persistência atômica
// ---------------------------------------------------------------------------

fn default_data() -> PersistedData {
    let channels = vec![
        Channel { id: "geral".into(), name: "geral".into(), kind: "text".into(), topic: "Conversa geral do FST".into() },
        Channel { id: "clips".into(), name: "clips".into(), kind: "text".into(), topic: "Os melhores (e piores) clips".into() },
        Channel { id: "memes".into(), name: "memes".into(), kind: "text".into(), topic: "Só meme bom".into() },
        Channel { id: "jogos".into(), name: "jogos".into(), kind: "text".into(), topic: "Partidas, lobby e rage".into() },
        Channel { id: "voz-geral".into(), name: "Geral".into(), kind: "voice".into(), topic: String::new() },
        Channel { id: "voz-jogos".into(), name: "Jogos".into(), kind: "voice".into(), topic: String::new() },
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
        }],
    );
    PersistedData {
        channels,
        messages,
        pins: HashMap::new(),
        profiles: HashMap::new(),
        dms: HashMap::new(),
        uploads: HashMap::new(),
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

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok", "app": "FST", "version": "2.0.0" }))
}

async fn config(State(state): State<SharedState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "senha_required": state.senha.is_some(),
        "dono_enabled": state.dono_senha.is_some(),
        "ice_servers": state.ice_servers,
        "server_time_ms": now_ms(),
    }))
}

async fn index() -> Html<&'static str> {
    Html(include_str!("../web/index.html"))
}
async fn app_js() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
        include_str!("../web/app.js"),
    )
}
async fn style_css() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "text/css; charset=utf-8")],
        include_str!("../web/style.css"),
    )
}
async fn logo_png() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "image/png")],
        include_bytes!("../web/logo.png").as_slice(),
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
fn upload_identity(
    state: &SharedState,
    headers: &HeaderMap,
) -> Result<(String, String), (StatusCode, Json<serde_json::Value>)> {
    if let Some(senha) = &state.senha {
        let given = pct_decode(&header_str(headers, "x-fst-senha"));
        if !const_time_eq(&given, senha) {
            return Err(json_error(StatusCode::UNAUTHORIZED, "Senha do servidor incorreta."));
        }
    }
    let name = sanitize_name(&pct_decode(&header_str(headers, "x-fst-name")))
        .ok_or_else(|| json_error(StatusCode::BAD_REQUEST, "Apelido inválido."))?;
    let user_id = header_str(headers, "x-fst-user-id");
    let user_id = if valid_user_id(&user_id) { user_id } else { profile_key(&name) };
    Ok((name, user_id))
}

async fn handle_upload(
    state: &SharedState,
    headers: &HeaderMap,
    body: Bytes,
    avatar: bool,
) -> (StatusCode, Json<serde_json::Value>) {
    let (name, user_id) = match upload_identity(state, headers) {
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
    let (ext, mime, kind) = match validate_upload(&original, &content_type, &body, avatar) {
        Ok(x) => x,
        Err(msg) => return json_error(StatusCode::BAD_REQUEST, &msg),
    };

    let id = Uuid::new_v4().to_string();
    let disk_name = if avatar {
        format!("avatars/{}.{}", id, ext)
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
        kind: kind.to_string(),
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
        data.uploads.insert(id.clone(), meta);
        save_data(&state.data_file, &data);
    }
    {
        let mut log = state.upload_log.lock().await;
        log.entry(user_id).or_default().push(now_ms());
    }
    if avatar {
        // presença + perfis de todo mundo já mostram a foto nova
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
            "kind": if avatar { "image" } else { kind },
            "url": url,
        })),
    )
}

async fn upload_file(
    State(state): State<SharedState>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<serde_json::Value>) {
    handle_upload(&state, &headers, body, false).await
}

async fn upload_avatar(
    State(state): State<SharedState>,
    headers: HeaderMap,
    body: Bytes,
) -> (StatusCode, Json<serde_json::Value>) {
    handle_upload(&state, &headers, body, true).await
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
    let disposition = if meta.kind == "image" || meta.kind == "avatar" {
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

// ---------------------------------------------------------------------------
// WebSocket
// ---------------------------------------------------------------------------

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<SharedState>) -> impl IntoResponse {
    ws.max_message_size(MAX_WS_BYTES)
        .max_frame_size(MAX_WS_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, state))
}

struct Session {
    client_id: String,
    user_id: String,
    name: String,
    authed: bool,
    is_owner: bool,
    /// instantes das últimas mensagens de chat (anti-spam simples)
    recent_msgs: Vec<i64>,
}

async fn handle_socket(socket: WebSocket, state: SharedState) {
    use futures_util::{SinkExt, StreamExt};

    let client_id = Uuid::new_v4().to_string();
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
            authed: false,
            is_owner: false,
            recent_msgs: Vec::new(),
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
    broadcast_presence(&state).await;
}

/// Processa um evento do cliente. Retorna false se a conexão deve fechar.
async fn handle_event(state: &SharedState, s: &mut Session, v: &serde_json::Value) -> bool {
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
        if let Some(senha) = &state.senha {
            let given = v.get("senha").and_then(|x| x.as_str()).unwrap_or("");
            if given != senha.as_str() {
                // envia direto (sem spawn) e espera um instante para a
                // mensagem sair antes de fechar a conexão
                {
                    let clients = state.clients.lock().await;
                    if let Some(c) = clients.get(&s.client_id) {
                        let _ = c.tx.send(err_json("Senha do servidor incorreta."));
                    }
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
                return false;
            }
        }
        let user_id_raw = v.get("user_id").and_then(|x| x.as_str()).unwrap_or("");
        s.user_id = if valid_user_id(user_id_raw) {
            user_id_raw.to_string()
        } else {
            Uuid::new_v4().to_string()
        };
        s.name = name;
        s.authed = true;
        // dono: só com FST_DONO_SENHA definida E a senha certa no hello.
        // Senha errada não derruba a entrada — só não vira dono.
        s.is_owner = match &state.dono_senha {
            Some(expected) => {
                let given = v.get("dono_senha").and_then(|x| x.as_str()).unwrap_or("");
                !given.is_empty() && const_time_eq(given, expected)
            }
            None => false,
        };

        let (channels, messages, pins, profile, profiles, my_dms) = {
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
            (
                data.channels.clone(),
                data.messages.clone(),
                data.pins.clone(),
                profile,
                profiles,
                my_dms,
            )
        };
        {
            let mut clients = state.clients.lock().await;
            if let Some(c) = clients.get_mut(&s.client_id) {
                c.presence.user_id = s.user_id.clone();
                c.presence.name = s.name.clone();
                c.presence.avatar = profile.avatar.clone();
                c.presence.status = profile.status.clone();
                c.presence.activity = profile.activity.clone();
                c.presence.is_owner = s.is_owner;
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
        let welcome = serde_json::json!({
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
            "dono_enabled": state.dono_senha.is_some(),
            "yt": yt,
            "server_time_ms": now_ms(),
        });
        send_direct(state, &s.client_id, welcome.to_string());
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
            let content = match valid_message_content(raw_content) {
                Some(c) => c,
                None if attachment_id.is_empty() => return true,
                None if raw_content.trim().is_empty() => String::new(),
                None => return true, // texto acima do limite, mesmo com anexo
            };
            let mut data = state.data.lock().await;
            let is_text = data
                .channels
                .iter()
                .any(|c| c.id == channel_id && c.kind == "text");
            if !is_text {
                return true;
            }
            // anexo só vale se existir no registro e não for foto de perfil
            let attachment = if attachment_id.is_empty() {
                None
            } else {
                match data.uploads.get(attachment_id) {
                    Some(m) if m.kind != "avatar" => Some(Attachment {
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
                author: s.name.clone(),
                author_id: s.user_id.clone(),
                content,
                timestamp: now,
                edited: false,
                reactions: vec![],
                reply_to,
                attachment,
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
                .any(|c| c.id == channel_id && c.kind == "text")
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
            let channel = Channel {
                id: Uuid::new_v4().to_string(),
                name,
                kind: kind.to_string(),
                topic: String::new(),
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
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let is_voice = {
                let data = state.data.lock().await;
                data.channels
                    .iter()
                    .any(|c| c.id == channel_id && c.kind == "voice")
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
            }
            // quem assistia a tela dele sai da contagem junto
            for c in clients.values_mut() {
                c.presence.watching.retain(|id| id != &s.client_id);
            }
            drop(clients);
            broadcast_presence(state).await;
        }

        "voice_state" => {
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

        // --- entrar como dono depois do hello (configurações) --------------
        "owner_login" => {
            let given = v.get("senha").and_then(|x| x.as_str()).unwrap_or("");
            let ok = match &state.dono_senha {
                Some(expected) => !given.is_empty() && const_time_eq(given, expected),
                None => false,
            };
            if ok {
                s.is_owner = true;
                {
                    let mut clients = state.clients.lock().await;
                    if let Some(c) = clients.get_mut(&s.client_id) {
                        c.presence.is_owner = true;
                    }
                }
                send_direct(
                    state,
                    &s.client_id,
                    serde_json::json!({ "event": "owner_ok", "is_owner": true }).to_string(),
                );
                broadcast_presence(state).await;
            } else {
                send_direct(
                    state,
                    &s.client_id,
                    err_json(if state.dono_senha.is_some() {
                        "Senha de dono incorreta."
                    } else {
                        "Este servidor não tem senha de dono configurada (FST_DONO_SENHA)."
                    }),
                );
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
            let content = match valid_message_content(raw_content) {
                Some(c) => c,
                None if attachment_id.is_empty() => return true,
                None if raw_content.trim().is_empty() => String::new(),
                None => return true,
            };
            let msg = {
                let mut data = state.data.lock().await;
                let attachment = if attachment_id.is_empty() {
                    None
                } else {
                    match data.uploads.get(attachment_id) {
                        Some(m) if m.kind != "avatar" => Some(Attachment {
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
            let room = {
                let clients = state.clients.lock().await;
                clients
                    .get(&s.client_id)
                    .and_then(|c| c.presence.voice_channel.clone())
            };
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
                    let mut notice: Option<(String, String)> = None; // (client_id, json)
                    let mut refusal: Option<&str> = None;
                    {
                        let mut clients = state.clients.lock().await;
                        let target = clients.get(target_id).map(|c| {
                            (
                                c.presence.is_owner,
                                c.presence.name.clone(),
                                c.presence.voice_channel.clone(),
                            )
                        });
                        match target {
                            None => refusal = Some("Pessoa não encontrada (talvez tenha saído)."),
                            Some((target_owner, target_name, target_chan)) => {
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
                                    let _ = target_name;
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
                    broadcast_presence(state).await;
                }
                "delete_channel" => {
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let mut occupants: Vec<String> = Vec::new();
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
                        chan.name = name;
                        let updated = chan.clone();
                        save_data(&state.data_file, &data);
                        updated
                    };
                    let _ = state.tx.send(
                        serde_json::json!({ "event": "channel_updated", "channel": updated })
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

    let (tx, _rx) = broadcast::channel::<String>(1024);
    let state = Arc::new(AppState {
        data: Mutex::new(load_data(&data_file)),
        data_file,
        senha: senha.clone(),
        dono_senha: dono_senha.clone(),
        uploads_dir: uploads_dir.clone(),
        upload_log: Mutex::new(HashMap::new()),
        soundboard_log: Mutex::new(HashMap::new()),
        ice_servers: ice_servers_from_env(),
        tx,
        clients: Mutex::new(HashMap::new()),
        yt: Mutex::new(YtState::default()),
    });

    let app = Router::new()
        .route("/", get(index))
        .route("/index.html", get(index))
        .route("/app.js", get(app_js))
        .route("/style.css", get(style_css))
        .route("/logo.png", get(logo_png))
        .route("/favicon.ico", get(logo_png))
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
    if senha.is_some() {
        println!("  Senha do servidor: ATIVADA (FST_SENHA)");
    }
    if dono_senha.is_some() {
        println!("  Dono do servidor:  ATIVADO (FST_DONO_SENHA) — entre como dono nas configurações");
    }
    println!("  Anexos e fotos:    {}", uploads_dir.display());
    println!("  Para amigos fora de casa, use um túnel HTTPS");
    println!("  (Cloudflare Tunnel / ngrok) — veja o README.");
    println!("  Deixe esta janela aberta enquanto estiver usando.");
    println!("  Para encerrar: Ctrl+C");
    println!("==================================================");
    if let Err(e) = axum::serve(listener, app).await {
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
        let p = Profile { avatar: None, status: "invisible".into(), activity: "segredo".into() };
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
}
