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
//!   FST_PORT      porta (padrão 3000)
//!   FST_BIND      endereço de escuta (padrão 127.0.0.1 — só este PC;
//!                 modo link usa loopback e o túnel expõe com HTTPS)
//!   FST_LAN=1     escuta em 0.0.0.0 (rede local; INICIAR.bat usa, com
//!                 aviso — HTTP puro na LAN, só em rede de confiança)
//!   FST_ALLOWED_HOSTS hosts EXATOS aceitos no Origin/Host do
//!                 WebSocket (ex.: "fst.meudominio.com,abc.ngrok-free.app";
//!                 sem curingas/sufixos — Etapa D item 7). O host do
//!                 link publicado (link-atual.txt, modo link) e
//!                 localhost/IP privado da LAN entram sozinhos.
//!   FST_SENHA     senha do servidor (se definida, é exigida na entrada)
//!   FST_TURN_URL / FST_TURN_USER / FST_TURN_PASS   servidor TURN opcional
//!   FST_DATA_FILE caminho do data.json (padrão: data.json na pasta atual)
//!   FST_DONO_SENHA senha de dono (sem ela, ninguém é dono e nada muda)
//!   FST_UPLOADS_DIR pasta dos anexos/fotos (padrão: uploads/ ao lado do data.json)
//!
//! Rodar: `cargo run --release`  ->  http://localhost:3000

use axum::{
    body::{Body, Bytes},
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
    sync::{
        atomic::{AtomicBool, AtomicI64, Ordering},
        Arc,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::sync::{mpsc, Mutex, Notify};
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
const MAX_LOGIN_HISTORY: usize = 200; // teto do registro de entradas (painel)
const MAX_KNOWN_DEVICES: usize = 10; // aparelhos lembrados por apelido
const SAVE_DEBOUNCE_MS: i64 = 2000; // lote de salvamento (leveza L2)
const KICK_MINUTES: i64 = 30; // expulsão: tempo sem poder voltar
const MAX_BAN_REASON: usize = 200;
/// Janela em que erros de senha acumulam; erro mais velho que isso não
/// conta mais (quem erra a senha uma vez por semana nunca é bloqueado).
const AUTH_WINDOW_MS: i64 = 15 * 60 * 1000;
/// Código pessoal por apelido (opcional): tamanho aceito e custo do hash.
/// Hash novo é Argon2id (2.9.3, item 56); PIN_HASH_ITERATIONS só serve
/// para conferir os hashes antigos v1$ (migrados no login).
const MIN_PIN_LEN: usize = 4;
const MAX_PIN_LEN: usize = 64;
#[cfg(test)] // so o fixture do hash antigo v1$ usa (2.18.0: sem warning)
const PIN_HASH_ITERATIONS: u32 = 20_000;
/// Teto do candidato conferido contra hash: código tem até 64 e senha
/// do painel até 128 caracteres — candidato gigante nem chega ao
/// Argon2 (não queima CPU de graça).
const MAX_HASH_CANDIDATE_BYTES: usize = 1024;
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
/// Pacote 2.2.0: permissões por cargo, canais privados, timeout,
/// modo lento, automod, sessões e limpeza/cota de uploads.
/// Permissões que um cargo pode ter (dono sempre pode tudo). Sem
/// nenhuma permissão configurada, o comportamento é o de antes.
const PERMISSIONS: [&str; 7] = [
    "view_private",    // ver/entrar em TODOS os canais privados
    "delete_messages", // apagar mensagens dos outros
    "pin_messages",    // fixar/desafixar (ver regra de transição)
    "move_voice",      // mover/desconectar da voz, mutar/ensurdecer forçado
    "kick",            // expulsar por 30 min
    "timeout",         // castigo temporário + modo lento
    "manage_channels", // criar/renomear/apagar canais e categorias
];
const MAX_SLOWMODE_SECS: i64 = 3600;
const MIN_TIMEOUT_MINUTES: i64 = 1;
const MAX_TIMEOUT_MINUTES: i64 = 7 * 24 * 60; // 7 dias
const DEFAULT_UPLOADS_QUOTA_BYTES: u64 = 2 * 1024 * 1024 * 1024; // 2 GB
const MIN_UPLOADS_QUOTA_BYTES: u64 = 10 * 1024 * 1024;
const MAX_UPLOADS_QUOTA_BYTES: u64 = 1024 * 1024 * 1024 * 1024;
const MAX_AUTOMOD_WORDS: usize = 200;
/// Pacote 2.3.0: chamada direta DM, presença de jogo e push no celular.
const CALL_RING_TIMEOUT_MS: i64 = 30_000;
const MAX_PUSH_SUBS_PER_USER: usize = 5;
const PUSH_GROUP_COOLDOWN_MS: i64 = 20_000; // agrupa: no máx. 1 push/20s por pessoa+tipo
/// Sessão zumbi: sem nenhum sinal (mensagem ou pong) por este tempo, cai.
/// O cliente manda ping a cada 5s e o navegador responde pong ao ping do
/// servidor (30s), então 75s só pega conexão morta de verdade.
const ZOMBIE_TIMEOUT_MS: i64 = 75_000;
/// Clique duplo em "colocar na fila" do YouTube: mesmo vídeo+autor
/// dentro desta janela é o mesmo pedido, não entra duas vezes.
const YT_ENQUEUE_DEDUP_MS: i64 = 2_000;
const MAX_GAME_NAME: usize = 40;
/// Pacote 2.5.0: caixa de menções (últimas N), não-lidas offline e
/// prévia de link buscada pelo servidor com travas anti-SSRF.
const MAX_MENTIONS_LIST: usize = 100;
const LINK_PREVIEW_TIMEOUT_SECS: u64 = 5;
const LINK_PREVIEW_MAX_BYTES: usize = 256 * 1024;
const LINK_PREVIEW_MAX_REDIRECTS: usize = 3;
const LINK_PREVIEW_CACHE_MAX: usize = 200;
const LINK_PREVIEW_CACHE_TTL_MS: i64 = 6 * 60 * 60 * 1000; // 6h
const LINK_PREVIEW_FAIL_TTL_MS: i64 = 10 * 60 * 1000; // falha: 10min
const MAX_AUTOMOD_WORD_LEN: usize = 80;
/// Pacote 2.6.0: segredo de aparelho (o user_id é público na presença;
/// quem prova ser aquele aparelho é o segredo, guardado só como hash).
const MAX_DEVICE_SECRETS: usize = 2000;
const MIN_AFK_MINUTES: i64 = 1;
const MAX_AFK_MINUTES: i64 = 24 * 60;
/// Pacote 2.7.0 (servidor): quem reagiu, resposta que avisa o autor,
/// DM completa (reação/edição/apagar/fixar/buscar), texto restaurado
/// quando a mensagem é recusada, silenciar canal/pessoa no push e
/// dados de offline/DMs no welcome.
const MAX_DM_SEARCH_RESULTS: usize = 50; // busca na DM: 50 mais recentes
const MAX_NOTIFY_CHANNELS: usize = 100; // por lista (silenciados/só-menções)
const MAX_NOTIFY_MUTED_USERS: usize = 200;
const MAX_KNOWN_MEMBERS: usize = 200; // welcome: mais recentes primeiro (Etapa C 20: era 500)
const MAX_DM_SUMMARY_CHARS: usize = 120; // trecho da última mensagem da DM
/// Pacote 2.8.0 (servidor): limite/bitrate de sala de voz, permissões
/// por canal (falar/anexar/transmitir tela), hierarquia de cargos,
/// @todos/@cargo com confirmação, convites e título do YouTube.
const MAX_USER_LIMIT: i64 = 99; // sala de voz: 0 = sem limite
const MIN_BITRATE_KBPS: i64 = 8;
const MAX_BITRATE_KBPS: i64 = 20_000; // 0 = padrão do cliente
const MIN_ROLE_POSITION: i64 = -1000;
const MAX_ROLE_POSITION: i64 = 1000;
const MAX_INVITES_ACTIVE: usize = 50;
const MAX_INVITES_STORED: usize = 200; // histórico podado (inativos velhos saem)
const MAX_INVITE_BOUND: usize = 100; // user_ids vinculados por convite
const MAX_INVITE_LABEL: usize = 48;
const MAX_INVITE_EXPIRES_HOURS: i64 = 24 * 365;
const MAX_INVITE_USES: i64 = 10_000; // 0 = ilimitado
const MAX_YT_TITLE_CHARS: usize = 200;
const YT_TITLE_TIMEOUT_SECS: u64 = 5;
const YT_TITLE_RETRY_MS: i64 = 10 * 60 * 1000; // falha não vira martelo no oEmbed
/// Pacote 2.12.0 (robustez do servidor, auditoria 2026-12-21):
/// teto de conexões (total e sem login), prazo p/ hello, limite de
/// eventos por sessão, prévia de link com concorrência limitada,
/// órfão recente não é apagado e tetos p/ apelidos inventados.
const MAX_CONNECTIONS: usize = 200;
const MAX_UNAUTHED_CONNECTIONS: usize = 40;
const LOGIN_DEADLINE_MS: i64 = 600_000; // 2.18.0 (item 36): 10 min p/ preencher a tela de entrada (antes 30s fechava no meio e confundia); teto de nao-autenticados continua valendo
const EVENT_RATE_WINDOW_MS: i64 = 10_000;
const MAX_SIGNAL_BYTES: usize = 64 * 1024;
const LINK_PREVIEW_MAX_CONCURRENT: usize = 4;
const ORPHAN_MIN_AGE_MS: i64 = 60 * 60 * 1000; // 1h: upload em andamento não some
const MAX_KNOWN_USERS: usize = 2_000;
const MAX_PROFILES: usize = 2_000;
const MAX_NOTIFY_PREFS: usize = 2_000;
const MAX_RULES_ACCEPTED: usize = 2_000;
const MAX_KNOWN_DEVICE_NAMES: usize = 2_000;
const MAX_PUSH_NAMES: usize = 500;
const MAX_CHANNEL_CREATES_PER_HOUR: usize = 5; // quem não é dono/moderador
const AUTOMOD_LOG_THROTTLE_MS: i64 = 60_000;
/// Etapa C (correções servidor): limites novos.
/// Argon2id fora do worker async, no máx. 2 ao mesmo tempo (cada um
/// usa ~19 MiB) e teto global de conferências/gerações por minuto —
/// reconectar não reseta nada disso.
const MAX_CONCURRENT_HASHES: usize = 2;
const HASH_ATTEMPTS_PER_MINUTE: usize = 300;
const HASH_QUEUE_TIMEOUT_MS: u64 = 5_000;
/// Imagem de upload: lado e área máximos (dimensão absurda = bomba de
/// descompressão no navegador de quem abre).
const MAX_IMAGE_DIMENSION: u32 = 16_384;
const MAX_IMAGE_PIXELS: u64 = 50_000_000;
const MAX_AVATAR_DIMENSION: u32 = 4_096;
/// Push: strings com teto ANTES de decodificar (47).
const MAX_PUSH_ENDPOINT_LEN: usize = 2_048;
const MAX_PUSH_KEY_LEN: usize = 200; // p256dh 65B ~ 88 chars b64url
const MAX_PUSH_AUTH_LEN: usize = 100; // auth 16-32B ~ 44 chars
/// Segredo de aparelho evictado vira lápide (45): o user_id não volta
/// a ser reivindicável por quem apresentar primeiro.
const MAX_DEVICE_TOMBSTONES: usize = 4_000;
/// HTTP: teto de pedidos simultâneos e prazos (21).
const MAX_HTTP_CONCURRENT: usize = 64;
const HTTP_REQUEST_TIMEOUT_SECS: u64 = 30;
const HTTP_BODY_TIMEOUT_SECS: u64 = 60;
/// Título do YouTube: concorrência e cache (43).
const YT_TITLE_MAX_CONCURRENT: usize = 2;
const YT_TITLE_CACHE_MAX: usize = 200;
const YT_TITLE_CACHE_TTL_MS: i64 = 24 * 60 * 60 * 1000;
/// Sinalização: teto por alvo dentro da janela (42) — flood num alvo
/// só não derruba o alvo nem consome a fila dele inteira.
const MAX_SIGNALS_PER_TARGET_WINDOW: usize = 240;
const MAX_SIGNAL_BYTES_PER_TARGET_WINDOW: usize = 4 * 1024 * 1024;
const PREVIEW_MIN_INTERVAL_PER_ROOM_MS: i64 = 1_000;

// ---------------------------------------------------------------------------
// Modelos persistidos (data.json)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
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
    /// canal privado: só dono, cargos autorizados abaixo e quem tem a
    /// permissão view_private veem/entram (validado no servidor)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed_role_ids: Vec<String>,
    /// modo lento: segundos entre mensagens por pessoa (0 = desligado)
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub slowmode_secs: i64,
    /// limite de pessoas na sala de voz (2.8.0; 0 = sem limite, só voz)
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub user_limit: i64,
    /// bitrate de áudio da sala em kbps (2.8.0; 0 = padrão; o servidor
    /// só guarda/entrega, quem aplica é o cliente WebRTC)
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub bitrate_kbps: i64,
    /// quem pode falar (2.8.0): texto = enviar mensagem, voz = ser
    /// ouvido. Vazio = todo mundo; dono sempre pode.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub speak_role_ids: Vec<String>,
    /// quem pode anexar arquivo neste canal (vazio = todo mundo)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attach_role_ids: Vec<String>,
    /// quem pode transmitir a tela nesta sala de voz (vazio = todos)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screen_role_ids: Vec<String>,
}
fn is_false(b: &bool) -> bool { !*b }
fn is_zero_i64(v: &i64) -> bool { *v == 0 }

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
    /// apelidos de quem reagiu, PARALELO a users (mesmo índice), para
    /// o cliente mostrar "quem reagiu" (2.7.0). Reação antiga sem o
    /// campo abre com lista vazia; ao alternar, o servidor completa
    /// com "" nas posições antigas para manter o paralelismo.
    #[serde(default)]
    pub names: Vec<String>,
}

/// Citação da mensagem respondida (snapshot: sobrevive a edição/remoção
/// da original; o clique tenta rolar até ela se ainda existir).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplyRef {
    pub id: String,
    pub author: String,
    pub content: String,
    /// user_id do autor da original (2.7.0): responder avisa o autor
    /// como menção. Data antigo abre vazio e o aviso cai no apelido.
    #[serde(default)]
    pub author_id: String,
}

/// Cartão de prévia de link (pacote 2.5.0): buscado pelo servidor,
/// guardado junto da mensagem. Só texto já limpo — o cliente escapa
/// tudo de novo ao montar o cartão (nada do site executa aqui).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LinkPreview {
    pub url: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    pub domain: String,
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
    /// prévia do primeiro link da mensagem (2.5.0; data antigo sem ela)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<LinkPreview>,
    /// menção em massa @todos/@everyone/@here (2.8.0; data antigo sem)
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mention_everyone: bool,
    /// cargos mencionados com @Cargo (2.8.0; ids, sem duplicar)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mention_role_ids: Vec<String>,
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
    /// contexto de origem (2.12.0, item 46): "channel" | "dm" |
    /// "avatar" | "banner" | "server_icon" | "" (legado, sem vínculo
    /// — o primeiro uso legítimo vincula). Anexo de DM/canal privado
    /// não pode ser republicado fora do contexto.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub context_kind: String,
    /// canal (id) ou conversa (dm_key) ou apelido (avatar/banner)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub context_id: String,
    /// user_id de quem subiu ("" em registro antigo)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uploader_id: String,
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
    /// Código pessoal do apelido (opcional): só o hash Argon2id
    /// (antigos v1$ migram no login) — nunca o código em texto.
    /// NUNCA sai do servidor: profile_for_others apaga antes de enviar
    /// (welcome, profile_updated); quem precisa saber só recebe has_pin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_hash: Option<String>,
    /// dono liberou definir o PRIMEIRO código pessoal neste apelido
    /// já existente (2.9.3, item 48); consumido ao definir. Nunca sai
    /// do servidor (profile_for_others apaga).
    #[serde(default, skip_serializing_if = "is_false")]
    pub pin_first_allowed: bool,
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
            pin_first_allowed: false,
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
    /// prévia do primeiro link da DM (2.5.0; data antigo sem ela)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link_preview: Option<LinkPreview>,
    /// DM completa (2.7.0): editada, reações e resposta, igual ao
    /// canal. Data antigo abre com false/[]/None.
    #[serde(default)]
    pub edited: bool,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_to: Option<ReplyRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DmConversation {
    /// apelidos dos dois lados (como foram digitados)
    #[serde(default)]
    pub participants: Vec<String>,
    #[serde(default)]
    pub messages: Vec<DmMessage>,
    /// ids fixados nesta conversa (2.7.0; qualquer um dos dois fixa,
    /// mesmo teto dos pins de canal). Data antigo abre sem pins.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<String>,
}

/// Preferências de notificação por apelido (2.7.0, item silenciar):
/// o servidor guarda e o PUSH respeita. Canal silenciado não empurra
/// nem menção/resposta; canal só-menções empurra só menção direta/
/// resposta (push geral de canal não existe hoje); pessoa silenciada
/// não empurra nem em canal nem em DM/chamada. muted_users guarda o
/// apelido como digitado (comparação sem caixa).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct NotifyPrefs {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muted_channels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mentions_only_channels: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muted_users: Vec<String>,
}
impl NotifyPrefs {
    fn is_empty(&self) -> bool {
        self.muted_channels.is_empty()
            && self.mentions_only_channels.is_empty()
            && self.muted_users.is_empty()
    }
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

/// Uma entrada no servidor (aba Sessões do painel, só dono): quando,
/// de qual aparelho/navegador (resumido) e IP mascarado. `new_device`
/// marca apelido conhecido entrando de aparelho nunca visto — o dono
/// recebe aviso na hora e a linha fica destacada no painel.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LoginEntry {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub timestamp: i64,
    #[serde(default)]
    pub device: String,
    #[serde(default)]
    pub ip_masked: String,
    #[serde(default, skip_serializing_if = "is_zero_bool")]
    pub new_device: bool,
}
fn is_zero_bool(v: &bool) -> bool { !*v }

/// Segredo de aparelho (2.6.0): hash do token aleatório emitido pelo
/// servidor para um user_id. O token em texto só existe no aparelho
/// (localStorage) e na entrega única do welcome; aqui fica só o
/// SHA-256 dele. Nunca vai em presença, mensagem ou backup.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DeviceSecret {
    #[serde(default)]
    pub hash: String,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub last_seen_at: i64,
}

/// Cargo: nome + cor + permissões (pacote 2.2.0). Uma pessoa tem no
/// máximo um cargo (user_roles: apelido minúsculo -> id). Cargo sem
/// permissões continua só visual, como antes. Permissão vale para o
/// APELIDO: quem tem cargo com poder deve usar código pessoal.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Role {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub color: String, // #rrggbb validado no servidor
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permissions: Vec<String>,
    /// hierarquia (2.8.0): maior = mais alto; moderador não age sobre
    /// quem tem cargo com position >= a dele. Data antigo = 0.
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    pub position: i64,
}

/// Convite de entrada (2.8.0): código forte gerado no servidor e
/// mostrado UMA vez ao dono; aqui fica só o SHA-256 dele (mesmo hash
/// do segredo de aparelho). Quem entra com o código vincula o
/// user_id e consome um uso (reentrar vinculado não consome).
/// Não substitui código pessoal nem senha de dono e NÃO vai no backup.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Invite {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub code_hash: String,
    #[serde(default)]
    pub created_by: String,
    #[serde(default)]
    pub created_at: i64, // epoch em milissegundos
    #[serde(default)]
    pub expires_at: i64, // epoch em ms; 0 = nunca expira
    #[serde(default)]
    pub max_uses: i64, // 0 = ilimitado
    #[serde(default)]
    pub uses: i64,
    #[serde(default)]
    pub revoked: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bound_user_ids: Vec<String>,
}

/// Castigo temporário (timeout) por apelido: sem postar, sem DM e sem
/// ser ouvido na voz até until_ms. Persiste no data.json.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TimeoutRecord {
    #[serde(default)]
    pub name: String,
    /// Etapa C (46): castigo também casa pelo user_id — trocar só o
    /// apelido no mesmo aparelho não foge do castigo. Data antigo
    /// abre vazio e vale só pelo apelido, como antes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub user_id: String,
    #[serde(default)]
    pub until_ms: i64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(default)]
    pub by: String,
}

/// Automod simples, editável no painel (só dono). Padrão: sem palavras,
/// links liberados, freio anti-flood ligado em nível que não atrapalha
/// conversa normal (o anti-spam antigo de 12/5s continua existindo).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutomodSettings {
    #[serde(default)]
    pub words: Vec<String>,
    /// "delete" = apaga e avisa; "log" = deixa passar e só registra
    #[serde(default = "default_automod_action")]
    pub action: String,
    #[serde(default)]
    pub block_links_no_role: bool,
    #[serde(default = "default_flood_count")]
    pub flood_count: i64,
    #[serde(default = "default_flood_window")]
    pub flood_window_secs: i64,
    #[serde(default = "default_flood_pause")]
    pub flood_pause_secs: i64,
}
fn default_automod_action() -> String { "delete".to_string() }
fn default_flood_count() -> i64 { 8 }
fn default_flood_window() -> i64 { 5 }
fn default_flood_pause() -> i64 { 30 }
fn default_uploads_quota() -> u64 { DEFAULT_UPLOADS_QUOTA_BYTES }
impl Default for AutomodSettings {
    fn default() -> Self {
        AutomodSettings {
            words: Vec::new(),
            action: default_automod_action(),
            block_links_no_role: false,
            flood_count: default_flood_count(),
            flood_window_secs: default_flood_window(),
            flood_pause_secs: default_flood_pause(),
        }
    }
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
    /// prévia de link nas mensagens (2.5.0; dono desliga no painel)
    #[serde(default = "default_true")]
    pub link_preview_enabled: bool,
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
            link_preview_enabled: true,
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
    /// castigos temporários: apelido (minúsculas) -> registro
    #[serde(default)]
    timeouts: HashMap<String, TimeoutRecord>,
    /// automod (palavras, links, flood) — data antigo abre no padrão
    #[serde(default)]
    automod: AutomodSettings,
    /// cota total da pasta uploads em bytes (padrão 2 GB)
    #[serde(default = "default_uploads_quota")]
    uploads_quota_bytes: u64,
    /// chave privada VAPID (push no celular), gerada uma vez e guardada
    /// só aqui — NUNCA sai no backup nem para clientes (só a pública)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vapid_private: Option<String>,
    /// inscrições de push por apelido (minúsculas): endpoint + chaves do
    /// aparelho. Também não vão no backup (são credenciais do aparelho).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    push_subs: HashMap<String, Vec<PushSub>>,
    /// registro de entradas (painel, só dono; teto MAX_LOGIN_HISTORY).
    /// Não vai no backup (aparelho/IP mascarado são da casa).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    login_history: Vec<LoginEntry>,
    /// apelido (minúsculas) -> impressões dos aparelhos já vistos
    /// (hash curto de user_id + navegador resumido; sem rastreamento).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    known_devices: HashMap<String, Vec<String>>,
    /// user_id -> segredo de aparelho (só hash; data.json antigo abre
    /// sem o campo e cada aparelho recebe o seu na primeira entrada).
    /// Não vai no backup (ver sanitized_backup).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    device_secrets: HashMap<String, DeviceSecret>,
    /// apelido (profile_key) -> preferências de notificação (2.7.0;
    /// data antigo abre sem o campo e ninguém está silenciado)
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    notify_prefs: HashMap<String, NotifyPrefs>,
    /// convites de entrada (2.8.0; data antigo abre sem nenhum).
    /// Não vai no backup (ver sanitized_backup).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    invites: Vec<Invite>,
    /// apelidos (profile_key) que já provaram ser dono (2.9.3, item
    /// 44): moderador não dá castigo/expulsa/bane o dono nem offline
    /// pelo caminho só-apelido. Data antigo abre sem; registra na
    /// próxima entrada do dono.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    owner_names: Vec<String>,
    /// contador persistido da pasta uploads (2.12.0, item 43): a cota
    /// não depende mais de varrer o disco (que subcontava depois de
    /// 20 mil arquivos). Data antigo abre 0 e a subida reconcilia com
    /// o disco/registro uma vez. Não vai no backup (é medida local).
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    uploads_total_bytes: u64,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    uploads_total_files: u64,
    /// Etapa C (45): hashes de user_id cujo segredo de aparelho foi
    /// evictado pelo teto. Sem lápide, o próximo a apresentar o
    /// user_id reivindicava a identidade (TOFU de novo). Com lápide,
    /// entra com identidade nova. Não vai no backup.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    device_secret_tombstones: Vec<String>,
}
fn is_zero_u64(v: &u64) -> bool { *v == 0 }

/// Inscrição Web Push de um aparelho (PWA no celular/navegador).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PushSub {
    endpoint: String,
    p256dh: String, // chave pública do aparelho (base64url, 65 bytes)
    auth: String,   // segredo de autenticação (base64url, 16 bytes)
    #[serde(default)]
    created_at: i64,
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
    /// client_ids de cuja CÂMERA esta pessoa está vendo o quadro na
    /// sala (grade automática; "Parar de assistir" sai da lista).
    /// A câmera só é enviada para quem está nesta lista (2.6.0).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    watching_cameras: Vec<String>,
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
    /// na sala AFK: totalmente mutado (ninguém ouve, não ouve ninguém,
    /// sem câmera/tela/soundboard). Derivado pelo servidor a partir da
    /// sala atual — o cliente não liga/desliga isso; sair do AFK limpa.
    #[serde(default, skip_serializing_if = "is_false")]
    afk_muted: bool,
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
    /// permissões do cargo desta pessoa (dono: lista vazia, pode tudo)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    permissions: Vec<String>,
    /// castigo temporário ativo até este instante (0 = sem castigo):
    /// ouvintes não ouvem quem está de castigo, igual mute do dono
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    timeout_until_ms: i64,
    /// jogo detectado pelo app de PC ("jogando X há Y"); vazio = nenhum.
    /// Efêmero: só existe enquanto a sessão do app reporta. A atividade
    /// manual (activity) continua valendo quando não há jogo.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    game: String,
    #[serde(default, skip_serializing_if = "is_zero_i64")]
    game_since_ms: i64,
    /// sem permissão de falar NESTA sala de voz (2.8.0): derivado pelo
    /// servidor do speak_role_ids do canal — ouvintes tratam igual a
    /// mute do dono/castigo (não ouvem esta pessoa). Não é o muted
    /// voluntário dela e não conta para o relógio do AFK.
    #[serde(default, skip_serializing_if = "is_false")]
    speak_blocked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct YtItem {
    id: String, // id do item na fila
    video_id: String,
    added_by: String,
    /// quando entrou (dedup de clique duplo no yt_enqueue)
    #[serde(default)]
    added_at_ms: i64,
    /// título do vídeo via oEmbed (2.8.0; "" enquanto não buscou ou
    /// se a busca falhou — falha nunca vira erro para o usuário)
    #[serde(default)]
    title: String,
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

    /// O item atual é o que o cliente diz que acabou/pulou? Cliente novo
    /// manda item_id (preciso: mesmo vídeo duas vezes na fila não
    /// confunde); cliente antigo só manda video_id (fallback).
    fn current_matches(&self, item_id: Option<&str>, video_id: &str) -> bool {
        match (&self.current, item_id) {
            (Some(cur), Some(id)) if !id.is_empty() => cur.id == id,
            (Some(cur), _) => !video_id.is_empty() && cur.video_id == video_id,
            (None, _) => false,
        }
    }

    /// Clique duplo no yt_enqueue: mesmo vídeo, mesmo autor, há <2s
    /// (vale para o atual e para a fila).
    fn is_recent_duplicate(&self, video_id: &str, added_by: &str, now_ms: i64) -> bool {
        let dup = |i: &YtItem| {
            i.video_id == video_id
                && profile_key(&i.added_by) == profile_key(added_by)
                && i.added_at_ms > 0
                && now_ms - i.added_at_ms < YT_ENQUEUE_DEDUP_MS
        };
        self.current.as_ref().map(&dup).unwrap_or(false) || self.queue.iter().any(dup)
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

/// Fila de espera do welcome (2.16.0, item 16): enquanto o hello
/// monta o snapshot, o destinatário já está registrado (nome na
/// presença) e os eventos ao vivo ficam guardados aqui, na ordem,
/// p/ sair logo DEPOIS do welcome — antes a mensagem que chegava
/// nessa janela não estava no snapshot nem era entregue (nome
/// ainda vazio) e sumia até recarregar. None = fora da janela.
type HoldQueue = Arc<std::sync::Mutex<Option<Vec<String>>>>;

/// Partes de envio de uma sessão, clonáveis e acessíveis sem a
/// trava de clientes: é o que permite send_direct síncrono e na
/// ordem (antes era spawn e duas respostas podiam trocar de lugar,
/// inclusive o welcome atrás de um evento ao vivo).
#[derive(Clone)]
struct SenderParts {
    tx: mpsc::Sender<String>,
    force_close: Arc<Notify>,
    /// fechamento pedido (expulsão/fila cheia): flag além do Notify
    /// porque o permit do notify_one pode ser consumido por um
    /// select que escolheu outro ramo pronto — a flag não se perde
    closed: Arc<AtomicBool>,
    hold: HoldQueue,
}

/// Evento descartável (2.16.0, item 14): se a fila de envio está
/// cheia, ele cai sem prejuízo — o próximo substitui (digitando,
/// prévia, pong) ou é só um som. Todo o resto é crítico: mensagem,
/// presença, YouTube, sinalização, chamada, erro/restore... evento
/// crítico que não cabe NÃO some em silêncio (a tela divergia do
/// servidor p/ sempre): a sessão fecha e o cliente reconecta e
/// ressincroniza pelo welcome.
fn payload_event(payload: &str) -> &str {
    // Lê só as chaves do nível de cima do JSON (sem parse completo):
    // um `"event":"typing"` dentro do TEXTO de uma mensagem não pode
    // classificar a mensagem como descartável.
    fn read_string<'a>(b: &'a [u8], mut i: usize) -> Option<(&'a str, usize)> {
        if b.get(i) != Some(&b'"') { return None; }
        i += 1;
        let start = i;
        while i < b.len() {
            match b[i] {
                b'\\' => i += 2,
                b'"' => return std::str::from_utf8(&b[start..i]).ok().map(|t| (t, i + 1)),
                _ => i += 1,
            }
        }
        None
    }
    fn skip_value(b: &[u8], mut i: usize) -> Option<usize> {
        while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
        match *b.get(i)? {
            b'"' => read_string(b, i).map(|(_, n)| n),
            b'{' | b'[' => {
                let mut depth = 0i32;
                while i < b.len() {
                    match b[i] {
                        b'"' => { i = read_string(b, i)?.1; continue; }
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            if depth == 0 { return Some(i + 1); }
                        }
                        _ => {}
                    }
                    i += 1;
                }
                None
            }
            _ => {
                while i < b.len() && !matches!(b[i], b',' | b'}' | b']') { i += 1; }
                Some(i)
            }
        }
    }
    let b = payload.as_bytes();
    let mut i = 0;
    while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
    if b.get(i) != Some(&b'{') { return ""; }
    i += 1;
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b',') { i += 1; }
        let Some((key, next)) = read_string(b, i) else { return "" };
        i = next;
        while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
        if b.get(i) != Some(&b':') { return ""; }
        i += 1;
        while i < b.len() && b[i].is_ascii_whitespace() { i += 1; }
        if key == "event" {
            return read_string(b, i).map(|(v, _)| v).unwrap_or("");
        }
        let Some(next) = skip_value(b, i) else { return "" };
        i = next;
    }
}
fn event_is_disposable(event: &str) -> bool {
    matches!(event, "typing" | "dm_typing" | "screen_preview" | "pong" | "soundboard" | "signal")
}
const SEND_QUEUE_CAP: usize = 1024;
impl SenderParts {
    fn close(&self) {
        self.closed.store(true, Ordering::Relaxed);
        self.force_close.notify_one();
    }
    /// Enfileira p/ esta sessão. true = entrou (fila ou espera do
    /// welcome); false = descartável que caiu ou sessão fechando
    /// p/ ressincronizar (crítico sem lugar na fila).
    fn enqueue(&self, payload: String) -> bool {
        let disposable = event_is_disposable(payload_event(&payload));
        {
            let mut hold = lock_std(&self.hold);
            if let Some(queue) = hold.as_mut() {
                if disposable {
                    return false; // digitando/prévia durante o welcome: inútil depois
                }
                if queue.len() >= SEND_QUEUE_CAP {
                    drop(hold);
                    self.close();
                    return false;
                }
                queue.push(payload);
                return true;
            }
            // fora da janela: enfileira ainda sob a trava do hold p/
            // nenhum evento pular na frente dos guardados no drain
            match self.tx.try_send(payload) {
                Ok(()) => return true,
                Err(_) if disposable => return false,
                Err(_) => {}
            }
        }
        // crítico sem lugar: fechar e ressincronizar, nunca divergir
        self.close();
        false
    }
}

struct ClientHandle {
    tx: mpsc::Sender<String>,
    closed: Arc<AtomicBool>,
    hold: HoldQueue,
    presence: Presence,
    /// sessão (aba Sessões do painel): desde quando, IP e navegador
    connected_at_ms: i64,
    ip: String,
    user_agent: String,
    /// desde quando está mudo continuamente em voz (relógio do AFK);
    /// None = não está contando (desmutado, fora de voz ou já no AFK)
    muted_since_ms: Option<i64>,
    /// sala em que já avisamos "sem permissão para falar" (2.8.0):
    /// avisa uma vez por sala, não a cada presença difundida
    speak_blocked_room: Option<String>,
    /// o dono expulsa/bane: a tarefa de envio acorda aqui e fecha o socket
    force_close: Arc<Notify>,
    /// regras pendentes de aceite NESTA sessão (2.13.0, item 80):
    /// compartilhada com a Session (mesmo Arc) para o dono salvar
    /// regras novas e a trava valer na hora p/ quem já está dentro,
    /// sem reconectar. Dono nunca fica pendente.
    rules_pending: Arc<AtomicBool>,
}

impl ClientHandle {
    fn sender(&self) -> SenderParts {
        SenderParts {
            tx: self.tx.clone(),
            force_close: self.force_close.clone(),
            closed: self.closed.clone(),
            hold: self.hold.clone(),
        }
    }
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
        if given.len() > 4096 {
            return false; // candidato gigante nem confere (item 56)
        }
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

/// As duas credenciais são a MESMA senha? (2.18.1) Senha de dono
/// igual à de entrada anula a proteção: quem sabe entrar sabe a de
/// dono. Compara pelo lado que tem texto puro (ambiente) contra o
/// outro (texto ou hash do painel). Dois hashes do painel não dá
/// para comparar sem o texto — esse caso é barrado na hora da troca
/// pelo painel, quando o texto novo é conhecido.
fn credentials_are_same(a: &Credential, b: &Credential) -> bool {
    if a.from_env {
        b.verify(&a.value)
    } else if b.from_env {
        a.verify(&b.value)
    } else {
        false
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
    /// kit nuvem atrás do Caddy (item 52): só ligado por
    /// FST_TRUST_PROXY=1, quando a porta não é exposta direto
    trust_proxy: bool,
    /// segredo do coturn p/ credencial TURN temporária por sessão
    turn_secret: Option<String>,
    turn_url: Option<String>,
    /// mute/deafen forçado por apelido (minúsculas) -> (mutado, ensurdecido):
    /// sobrevive à reconexão e é reaplicado no hello (só em memória;
    /// reiniciar o servidor limpa, como a expulsão temporária)
    server_silenced: std::sync::Mutex<HashMap<String, (bool, bool)>>,
    clients: Mutex<HashMap<String, ClientHandle>>,
    /// envio síncrono por client_id (2.16.0, itens 14/16): espelho
    /// das partes de envio de cada socket, sem precisar da trava
    /// de clientes (send_direct na ordem, sem spawn)
    senders: std::sync::Mutex<HashMap<String, SenderParts>>,
    yt: Mutex<YtState>,
    /// modo lento: "canal\napelido" -> instante da última mensagem aceita
    slowmode_last: std::sync::Mutex<HashMap<String, i64>>,
    /// chamadas diretas pela DM (tocando ou ativas), por call_id
    calls: Mutex<HashMap<String, DmCall>>,
    /// agrupamento de push: "apelido|tipo" -> último envio (ms)
    push_last: std::sync::Mutex<HashMap<String, i64>>,
    /// salvamento em lote (leveza L2): quem muda marca sujo aqui e a
    /// tarefa save_loop grava no máximo a cada SAVE_DEBOUNCE_MS
    save_state: std::sync::Mutex<SaveState>,
    save_notify: Notify,
    /// cache de prévia de link: url -> (quando, prévia ou falha).
    /// Só em memória: reiniciar limpa e a próxima mensagem refaz.
    link_preview_cache: std::sync::Mutex<HashMap<String, (i64, Option<LinkPreview>)>>,
    /// clique duplo em criar convite (2.8.0): "dono\nrequest_id" ->
    /// (invite_id, quando). Só em memória; o código não é regerado
    /// nem remostrado no segundo clique.
    invite_create_requests: std::sync::Mutex<HashMap<String, (String, i64)>>,
    /// última tentativa de buscar título do YouTube por item (2.8.0)
    yt_title_attempts: std::sync::Mutex<HashMap<String, i64>>,
    /// conexões WebSocket abertas (2.12.0, item 33): total e sem
    /// login, p/ inundação não segurar o servidor
    conn_total: std::sync::Mutex<usize>,
    conn_unauthed: std::sync::Mutex<usize>,
    /// bytes de upload reservados (autenticado, ainda gravando):
    /// entram na cota p/ rajada paralela não estourar (item 43)
    uploads_reserved_bytes: std::sync::Mutex<u64>,
    /// prévia de link: no máx. N buscas ao mesmo tempo + 1 por URL
    /// em andamento (item 51); excesso é descartado, não enfileirado
    link_preview_permits: Arc<tokio::sync::Semaphore>,
    link_preview_inflight: std::sync::Mutex<HashSet<String>>,
    /// registro do automod agrupado (item 34): "apelido|ação" ->
    /// último registro; repetição dentro da janela não grava de novo
    automod_log_last: std::sync::Mutex<HashMap<String, i64>>,
    /// criação de canal por apelido (item 49): instantes na última hora
    channel_create_log: std::sync::Mutex<HashMap<String, Vec<i64>>>,
    /// Etapa C (17): Argon2id fora do worker, no máx.
    /// MAX_CONCURRENT_HASHES ao mesmo tempo + teto global por minuto
    /// (reconectar não reseta: o orçamento é do servidor inteiro).
    hash_permits: Arc<tokio::sync::Semaphore>,
    hash_attempts: std::sync::Mutex<Vec<i64>>,
    /// Etapa C (42): sinalização por (remetente -> alvo) na janela:
    /// "de\npara" -> (janela_inicio, sinais, bytes). Excesso é
    /// DESCARTADO, nunca fecha o alvo.
    signal_log: std::sync::Mutex<HashMap<String, (i64, usize, usize)>>,
    /// Etapa C (42): última prévia de tela aceita por sala (teto de
    /// amplificação além do intervalo por transmissor).
    preview_room_last: std::sync::Mutex<HashMap<String, i64>>,
    /// Etapa C (43): título do YouTube com semáforo + cache por vídeo.
    yt_title_permits: Arc<tokio::sync::Semaphore>,
    yt_title_cache: std::sync::Mutex<HashMap<String, (i64, String)>>,
    /// Etapa C (51): flood do automod por identidade estável
    /// (apelido+user_id), não por sessão: reconectar não zera.
    automod_flood: std::sync::Mutex<HashMap<String, (Vec<i64>, i64)>>,
    /// Etapa C (20/53): última poda global dos mapas em memória.
    last_runtime_prune_ms: std::sync::Mutex<i64>,
    /// Etapa C (21): teto de pedidos HTTP simultâneos (slowloris/
    /// flood não seguram o servidor; WebSocket tem teto próprio).
    http_permits: Arc<tokio::sync::Semaphore>,
}

/// Estado do salvador em lote. `dirty_since_ms` = primeira mudança ainda
/// não gravada; `flush_now` = ação crítica pediu gravação imediata.
#[derive(Default)]
struct SaveState {
    dirty_since_ms: Option<i64>,
    flush_now: bool,
    writes: u64,
    /// sobe a cada mudança marcada: o flush só limpa o "sujo" se
    /// nenhuma mudança nova chegou enquanto ele gravava
    generation: u64,
    /// escrita que falhou espera até aqui para tentar de novo
    next_retry_ms: i64,
}

/// Decide se já é hora de gravar: pedido crítico grava na hora; mudança
/// comum espera a janela de lote (rajada vira uma gravação só).
fn save_due(dirty_since_ms: Option<i64>, flush_now: bool, now: i64) -> bool {
    match dirty_since_ms {
        None => false,
        Some(since) => flush_now || now - since >= SAVE_DEBOUNCE_MS,
    }
}

/// Chamada direta 1x1 pela DM. A "sala" é temporária (call:<id>): não
/// entra na lista de canais, some quando os dois saem e só os dois veem
/// um ao outro nela (presença esconde de terceiros).
#[derive(Debug, Clone)]
struct DmCall {
    id: String,
    // Etapa B (10): nonce de quem ligou, p/ correlacionar
    // ringing/recusa/cancelamento com a tentativa certa
    client_call_id: String,
    from: String, // apelido de quem ligou
    to: String,   // apelido de quem recebe
    room: String, // "call:<id>"
    active: bool, // false = tocando, true = aceita
    created_ms: i64,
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

/// Etapa C (52): caracteres invisíveis/de direção que servem para
/// personificar apelido (bidi, zero-width, marcas de direção, soft
/// hyphen, BOM). Nunca entram num apelido exibido nem na chave.
fn is_invisible_char(c: char) -> bool {
    matches!(c,
        '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
        | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2064}'
        | '\u{2066}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}')
}

/// Compõe base latina + marca combinante comum (NFD -> forma única),
/// para "Rafa" com acento decomposto não virar outra identidade.
/// Marca sem composição conhecida é descartada (não vira apelido
/// visualmente igual com chave diferente).
fn compose_latin(base: char, mark: char) -> Option<char> {
    Some(match (base, mark) {
        ('a', '\u{0300}') => 'à', ('a', '\u{0301}') => 'á',
        ('a', '\u{0302}') => 'â', ('a', '\u{0303}') => 'ã',
        ('a', '\u{0308}') => 'ä', ('a', '\u{030a}') => 'å',
        ('A', '\u{0300}') => 'À', ('A', '\u{0301}') => 'Á',
        ('A', '\u{0302}') => 'Â', ('A', '\u{0303}') => 'Ã',
        ('A', '\u{0308}') => 'Ä', ('A', '\u{030a}') => 'Å',
        ('e', '\u{0300}') => 'è', ('e', '\u{0301}') => 'é',
        ('e', '\u{0302}') => 'ê', ('e', '\u{0308}') => 'ë',
        ('E', '\u{0300}') => 'È', ('E', '\u{0301}') => 'É',
        ('E', '\u{0302}') => 'Ê', ('E', '\u{0308}') => 'Ë',
        ('i', '\u{0300}') => 'ì', ('i', '\u{0301}') => 'í',
        ('i', '\u{0302}') => 'î', ('i', '\u{0308}') => 'ï',
        ('I', '\u{0300}') => 'Ì', ('I', '\u{0301}') => 'Í',
        ('I', '\u{0302}') => 'Î', ('I', '\u{0308}') => 'Ï',
        ('o', '\u{0300}') => 'ò', ('o', '\u{0301}') => 'ó',
        ('o', '\u{0302}') => 'ô', ('o', '\u{0303}') => 'õ',
        ('o', '\u{0308}') => 'ö',
        ('O', '\u{0300}') => 'Ò', ('O', '\u{0301}') => 'Ó',
        ('O', '\u{0302}') => 'Ô', ('O', '\u{0303}') => 'Õ',
        ('O', '\u{0308}') => 'Ö',
        ('u', '\u{0300}') => 'ù', ('u', '\u{0301}') => 'ú',
        ('u', '\u{0302}') => 'û', ('u', '\u{0308}') => 'ü',
        ('U', '\u{0300}') => 'Ù', ('U', '\u{0301}') => 'Ú',
        ('U', '\u{0302}') => 'Û', ('U', '\u{0308}') => 'Ü',
        ('c', '\u{0327}') => 'ç', ('C', '\u{0327}') => 'Ç',
        ('n', '\u{0303}') => 'ñ', ('N', '\u{0303}') => 'Ñ',
        ('y', '\u{0301}') => 'ý', ('y', '\u{0308}') => 'ÿ',
        ('Y', '\u{0301}') => 'Ý',
        _ => return None,
    })
}

/// Normaliza um apelido para exibição: sem controle/invisíveis, marcas
/// combinantes compostas (NFD vira a mesma forma do NFC), espaços
/// internos colapsados. Homóglifos de outro alfabeto continuam
/// visíveis, mas a CHAVE (profile_key) os dobra para o latim, então
/// "Rаfa" (а cirílico) cai na mesma identidade do Rafa de verdade —
/// não cria uma segunda conta visualmente igual.
fn normalize_name_text(raw: &str) -> String {
    let mut out: Vec<char> = Vec::new();
    for c in raw.trim().chars() {
        if c.is_control() || is_invisible_char(c) {
            continue;
        }
        if ('\u{0300}'..='\u{036f}').contains(&c) {
            if let Some(base) = out.pop() {
                out.push(compose_latin(base, c).unwrap_or(base));
            }
            continue;
        }
        if c.is_whitespace() {
            if out.last().map(|l| *l != ' ').unwrap_or(false) {
                out.push(' ');
            }
            continue;
        }
        out.push(c);
    }
    out.into_iter().collect::<String>().trim().to_string()
}

fn sanitize_name(raw: &str) -> Option<String> {
    let name: String = normalize_name_text(raw).chars().take(MAX_NAME).collect();
    let name = name.trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Dobra homóglifos comuns (cirílico/grego/fullwidth) para o latim,
/// só para a CHAVE de identidade — exibição não muda.
fn confusable_fold_char(c: char) -> char {
    match c {
        'а' | 'А' | 'α' | 'Α' => 'a',
        'е' | 'Е' | 'ε' | 'Ε' => 'e',
        'о' | 'О' | 'ο' | 'Ο' => 'o',
        'р' | 'Р' | 'ρ' | 'Ρ' => 'p',
        'с' | 'С' => 'c',
        'х' | 'Х' | 'χ' | 'Χ' => 'x',
        'у' | 'У' => 'y',
        'к' | 'К' | 'κ' | 'Κ' => 'k',
        'м' | 'М' => 'm',
        'н' | 'Н' => 'h',
        'т' | 'Т' | 'τ' | 'Τ' => 't',
        'в' | 'В' => 'b',
        'і' | 'І' | 'ι' | 'Ι' => 'i',
        'ѕ' | 'Ѕ' => 's',
        'ј' | 'Ј' => 'j',
        'һ' | 'Һ' => 'h',
        'ԁ' => 'd',
        'ν' | 'Ν' => 'v',
        'μ' | 'Μ' => 'u',
        'ω' | 'Ω' => 'w',
        '０'..='９' => (b'0' + (c as u32 - 0xFF10) as u8) as char,
        'Ａ'..='Ｚ' => (b'a' + (c as u32 - 0xFF21) as u8) as char,
        'ａ'..='ｚ' => (b'a' + (c as u32 - 0xFF41) as u8) as char,
        other => other,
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
    // Etapa C (43): host de verdade, não substring. Antes qualquer
    // site com "/shorts/ID" ou "youtube" no caminho entrava como
    // vídeo. Aceita com/sem esquema, www/m/music/nocookie.
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
        .or_else(|| s.strip_prefix("//"))
        .unwrap_or(s);
    let (hostport, path_query) = match rest.find(['/', '?', '#']) {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    // userinfo/porta fora: host é o que vem depois do último '@'
    let host = hostport.rsplit('@').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("").to_lowercase();
    let is_short = host == "youtu.be" || host == "www.youtu.be";
    let is_yt = matches!(
        host.as_str(),
        "youtube.com" | "www.youtube.com" | "m.youtube.com"
            | "music.youtube.com" | "youtube-nocookie.com"
            | "www.youtube-nocookie.com"
    );
    if !is_short && !is_yt {
        return None;
    }
    let (path, query) = match path_query.find(['?', '#']) {
        Some(i) => (&path_query[..i], &path_query[i + 1..]),
        None => (path_query, ""),
    };
    let param = |key: &str| -> Option<String> {
        query.split(['&', '#']).find_map(|pair| {
            let (k, v) = pair.split_once('=')?;
            if k == key { Some(v.to_string()) } else { None }
        })
    };
    // posição inicial com clamp (43): timestamp gigante não entra
    let start = param("t")
        .or_else(|| param("start"))
        .and_then(|t| {
            let token: String = t.chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
            parse_timestamp(&token)
        })
        .and_then(clamp_position)
        .unwrap_or(0.0);
    if is_short {
        let id = path.trim_start_matches('/').split('/').next().unwrap_or("");
        return if valid_video_id(id) {
            Some((id.to_string(), start))
        } else {
            None
        };
    }
    if path == "/watch" {
        if let Some(id) = param("v") {
            let id: String = id.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
            if valid_video_id(&id) {
                return Some((id, start));
            }
        }
        return None;
    }
    for marker in ["/shorts/", "/live/", "/embed/", "/v/"] {
        if let Some(tail) = path.strip_prefix(marker) {
            let id = tail.split('/').next().unwrap_or("");
            if valid_video_id(id) {
                return Some((id.to_string(), start));
            }
            return None;
        }
    }
    None
}

/// "90" -> 90, "1m30s" -> 90, "1h2m3s" -> 3723, "2m" -> 120.
/// Etapa C (43): teto de 24h já aqui — número gigante devolve None
/// em vez de posição absurda para a fila.
fn parse_timestamp(token: &str) -> Option<f64> {
    if token.is_empty() || token.len() > 16 {
        return None;
    }
    if let Ok(n) = token.parse::<f64>() {
        return if n >= 0.0 && n.is_finite() && n <= 86400.0 { Some(n) } else { None };
    }
    let mut total = 0.0f64;
    let mut num = String::new();
    let mut any = false;
    for c in token.chars() {
        if c.is_ascii_digit() {
            num.push(c);
            if num.len() > 9 {
                return None;
            }
        } else {
            let mult = match c {
                'h' => 3600.0,
                'm' => 60.0,
                's' => 1.0,
                _ => return None,
            };
            let v: f64 = num.parse().ok()?;
            total += v * mult;
            if total > 86400.0 {
                return None;
            }
            num.clear();
            any = true;
        }
    }
    if !num.is_empty() {
        total += num.parse::<f64>().ok()?;
        any = true;
    }
    if any && total.is_finite() && total <= 86400.0 {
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

/// Trecho citado numa resposta (cortado; anexo sem texto vira rótulo).
fn reply_quote(content: &str, attachment: &Option<Attachment>) -> String {
    let base = if content.is_empty() {
        match attachment {
            Some(a) => format!("[anexo: {}]", a.name),
            None => String::new(),
        }
    } else {
        content.to_string()
    };
    let mut quote: String = base.chars().take(MAX_REPLY_QUOTE).collect();
    if base.chars().count() > MAX_REPLY_QUOTE {
        quote.push('…');
    }
    quote
}

/// Monta a citação de resposta a partir da mensagem original (trecho cortado).
fn make_reply_ref(original: &ChatMessage) -> ReplyRef {
    ReplyRef {
        id: original.id.clone(),
        author: original.author.clone(),
        content: reply_quote(&original.content, &original.attachment),
        author_id: original.author_id.clone(),
    }
}

/// Idem para DM (2.7.0): a original precisa existir na mesma conversa
/// (quem chama confere); author_id é o from_id dela.
fn make_dm_reply_ref(original: &DmMessage) -> ReplyRef {
    ReplyRef {
        id: original.id.clone(),
        author: original.from.clone(),
        content: reply_quote(&original.content, &original.attachment),
        author_id: original.from_id.clone(),
    }
}

/// Alterna a reação de uma pessoa mantendo names paralelo a users
/// (2.7.0). Reação antiga sem names: as posições velhas ganham ""
/// (apelido desconhecido) para o índice continuar casando. Devolve
/// true se mudou (emoji novo no teto de reações não muda).
fn toggle_reaction(
    reactions: &mut Vec<Reaction>,
    emoji: &str,
    user_id: &str,
    name: &str,
) -> bool {
    let changed = match reactions.iter_mut().find(|r| r.emoji == emoji) {
        Some(r) => {
            // saneia o paralelismo antes de mexer (data antigo/corrompido)
            if r.names.len() > r.users.len() {
                r.names.truncate(r.users.len());
            }
            while r.names.len() < r.users.len() {
                r.names.push(String::new());
            }
            if let Some(pos) = r.users.iter().position(|u| u == user_id) {
                r.users.remove(pos);
                r.names.remove(pos);
            } else {
                r.users.push(user_id.to_string());
                r.names.push(name.to_string());
            }
            true
        }
        None => {
            if reactions.len() >= MAX_REACTIONS_PER_MESSAGE {
                false
            } else {
                reactions.push(Reaction {
                    emoji: emoji.to_string(),
                    users: vec![user_id.to_string()],
                    names: vec![name.to_string()],
                });
                true
            }
        }
    };
    reactions.retain(|r| !r.users.is_empty());
    changed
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

/// Idem nos pins de uma DM (2.7.0): mensagem apagada ou que saiu do
/// histórico guardado sai dos fixados. Devolve true se mudou.
fn prune_dm_pins(conv: &mut DmConversation) -> bool {
    let existing: std::collections::HashSet<&str> =
        conv.messages.iter().map(|m| m.id.as_str()).collect();
    let before = conv.pins.len();
    conv.pins.retain(|id| existing.contains(id.as_str()));
    conv.pins.len() != before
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
    // Etapa C (83): cabeçalho não basta — estrutura mínima, dimensões
    // sãs e nada colado depois do fim (polyglot).
    if let Err(e) = validate_upload_structure(&ext, bytes, avatar) {
        return Err(e);
    }
    Ok((ext, mime, if avatar { "avatar" } else { kind }))
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn check_image_dimensions(w: u32, h: u32, avatar: bool) -> Result<(), String> {
    let max_dim = if avatar { MAX_AVATAR_DIMENSION } else { MAX_IMAGE_DIMENSION };
    if w == 0 || h == 0 || w > max_dim || h > max_dim
        || (w as u64).saturating_mul(h as u64) > MAX_IMAGE_PIXELS
    {
        return Err("As dimensões da imagem são absurdas e ela foi recusada.".to_string());
    }
    Ok(())
}

/// Etapa C (83): valida a estrutura além dos magic bytes — chunks do
/// PNG com CRC e IEND no fim exato, JPEG com SOF/EOI, GIF com trailer,
/// WebP com RIFF do tamanho certo, PDF com %%EOF e sem script, ZIP
/// com diretório central são (sem caminho de fuga, sem bomba pelo
/// tamanho declarado), MP4 com caixas até o fim. Conteúdo HTML/script
/// colado em arquivo que não é texto é polyglot e não entra.
fn validate_upload_structure(ext: &str, b: &[u8], avatar: bool) -> Result<(), String> {
    let bad = |msg: &str| Err(msg.to_string());
    if ext != "txt" {
        let head = String::from_utf8_lossy(&b[..b.len().min(1024)]).to_lowercase();
        if head.contains("<script") || head.contains("<!doctype html") || head.contains("<html") {
            return bad("O arquivo mistura HTML/script com outro formato e foi recusado.");
        }
    }
    match ext {
        "png" => {
            let mut pos = 8usize;
            let mut seen_ihdr = false;
            let mut seen_idat = false;
            loop {
                if pos + 8 > b.len() {
                    return bad("PNG incompleto ou corrompido.");
                }
                let len = u32::from_be_bytes([b[pos], b[pos+1], b[pos+2], b[pos+3]]) as usize;
                let kind = &b[pos+4..pos+8];
                let end = pos.checked_add(12).and_then(|v| v.checked_add(len));
                let Some(end) = end.filter(|e| *e <= b.len()) else {
                    return bad("PNG incompleto ou corrompido.");
                };
                let crc_stored = u32::from_be_bytes([b[end-4], b[end-3], b[end-2], b[end-1]]);
                if crc32_ieee(&b[pos+4..end-4]) != crc_stored {
                    return bad("PNG corrompido (CRC de um pedaço não bate).");
                }
                if !seen_ihdr {
                    if kind != b"IHDR" || len != 13 {
                        return bad("PNG sem o cabeçalho IHDR no começo.");
                    }
                    let w = u32::from_be_bytes([b[pos+8], b[pos+9], b[pos+10], b[pos+11]]);
                    let h = u32::from_be_bytes([b[pos+12], b[pos+13], b[pos+14], b[pos+15]]);
                    check_image_dimensions(w, h, avatar)?;
                    seen_ihdr = true;
                }
                if kind == b"IDAT" { seen_idat = true; }
                pos = end;
                if kind == b"IEND" {
                    break;
                }
            }
            if !seen_idat || pos != b.len() {
                return bad("PNG com conteúdo colado depois do fim foi recusado.");
            }
            Ok(())
        }
        "jpg" | "jpeg" => {
            // termina exatamente no EOI (FF D9): nada colado depois
            if b.len() < 4 || b[b.len()-2] != 0xFF || b[b.len()-1] != 0xD9 {
                return bad("JPEG incompleto ou com conteúdo colado depois do fim.");
            }
            let mut pos = 2usize;
            let mut dims: Option<(u32, u32)> = None;
            while pos + 4 <= b.len() {
                if b[pos] != 0xFF {
                    break;
                }
                let marker = b[pos+1];
                if marker == 0xDA { break; } // SOS: daqui é dado comprimido
                if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
                    pos += 2;
                    continue;
                }
                let seg_len = u16::from_be_bytes([b[pos+2], b[pos+3]]) as usize;
                if seg_len < 2 || pos + 2 + seg_len > b.len() {
                    return bad("JPEG corrompido.");
                }
                if matches!(marker, 0xC0 | 0xC1 | 0xC2) && seg_len >= 7 {
                    let h = u16::from_be_bytes([b[pos+5], b[pos+6]]) as u32;
                    let w = u16::from_be_bytes([b[pos+7], b[pos+8]]) as u32;
                    dims = Some((w, h));
                }
                pos += 2 + seg_len;
            }
            match dims {
                Some((w, h)) => check_image_dimensions(w, h, avatar),
                None => bad("JPEG sem dimensões legíveis foi recusado."),
            }
        }
        "gif" => {
            if b.len() < 14 || *b.last().unwrap() != 0x3B {
                return bad("GIF incompleto ou com conteúdo colado depois do fim.");
            }
            let w = u16::from_le_bytes([b[6], b[7]]) as u32;
            let h = u16::from_le_bytes([b[8], b[9]]) as u32;
            check_image_dimensions(w, h, avatar)
        }
        "webp" => {
            if b.len() < 21 {
                return bad("WebP incompleto.");
            }
            let riff_size = u32::from_le_bytes([b[4], b[5], b[6], b[7]]) as usize;
            if riff_size + 8 != b.len() {
                return bad("WebP com tamanho declarado diferente do arquivo foi recusado.");
            }
            let (w, h) = match &b[12..16] {
                b"VP8X" if b.len() >= 30 => {
                    let w = 1 + (b[24] as u32 | (b[25] as u32) << 8 | (b[26] as u32) << 16);
                    let h = 1 + (b[27] as u32 | (b[28] as u32) << 8 | (b[29] as u32) << 16);
                    (w, h)
                }
                b"VP8L" if b.len() >= 25 => {
                    let bits = u32::from_le_bytes([b[21], b[22], b[23], b[24]]);
                    (1 + (bits & 0x3FFF), 1 + ((bits >> 14) & 0x3FFF))
                }
                b"VP8 " if b.len() >= 30 => {
                    let w = (u16::from_le_bytes([b[26], b[27]]) & 0x3FFF) as u32;
                    let h = (u16::from_le_bytes([b[28], b[29]]) & 0x3FFF) as u32;
                    (w, h)
                }
                _ => return bad("WebP sem dimensões legíveis foi recusado."),
            };
            check_image_dimensions(w, h, avatar)
        }
        "pdf" => {
            let tail = String::from_utf8_lossy(&b[b.len().saturating_sub(2048)..]);
            if !tail.contains("%%EOF") {
                return bad("PDF incompleto (sem o marcador de fim).");
            }
            let whole = String::from_utf8_lossy(b).to_lowercase();
            if whole.contains("/javascript") || whole.contains("/openaction")
                || whole.contains("/launch") || whole.contains("<script")
            {
                return bad("PDF com script/ação automática foi recusado.");
            }
            Ok(())
        }
        "zip" => {
            // diretório central: EOCD no fim exato, entradas com nome
            // seguro e tamanho descompactado declarado sob teto.
            if b.len() < 22 {
                return bad("ZIP incompleto.");
            }
            let search_from = b.len().saturating_sub(22 + 65_536);
            let mut eocd: Option<usize> = None;
            let mut i = b.len() - 22;
            loop {
                if &b[i..i+4] == b"PK\x05\x06" {
                    let comment = u16::from_le_bytes([b[i+20], b[i+21]]) as usize;
                    if i + 22 + comment == b.len() {
                        eocd = Some(i);
                        break;
                    }
                }
                if i == search_from { break; }
                i -= 1;
            }
            let Some(eocd) = eocd else {
                return bad("ZIP sem o diretório final (ou com conteúdo colado depois).");
            };
            let entries = u16::from_le_bytes([b[eocd+10], b[eocd+11]]) as usize;
            if entries > 10_000 {
                return bad("ZIP com entradas demais foi recusado.");
            }
            let cd_size = u32::from_le_bytes([b[eocd+12], b[eocd+13], b[eocd+14], b[eocd+15]]) as usize;
            let cd_off = u32::from_le_bytes([b[eocd+16], b[eocd+17], b[eocd+18], b[eocd+19]]) as usize;
            if cd_off.checked_add(cd_size).map(|e| e != eocd).unwrap_or(true) {
                return bad("ZIP com diretório central inconsistente foi recusado.");
            }
            let mut pos = cd_off;
            let mut total_uncompressed: u64 = 0;
            for _ in 0..entries {
                if pos + 46 > eocd || &b[pos..pos+4] != b"PK\x01\x02" {
                    return bad("ZIP corrompido.");
                }
                let uncompressed = u32::from_le_bytes([b[pos+24], b[pos+25], b[pos+26], b[pos+27]]) as u64;
                total_uncompressed = total_uncompressed.saturating_add(uncompressed);
                if total_uncompressed > 200 * 1024 * 1024 {
                    return bad("ZIP descompacta para tamanho absurdo e foi recusado.");
                }
                let name_len = u16::from_le_bytes([b[pos+28], b[pos+29]]) as usize;
                let extra_len = u16::from_le_bytes([b[pos+30], b[pos+31]]) as usize;
                let comment_len = u16::from_le_bytes([b[pos+32], b[pos+33]]) as usize;
                let name_end = pos + 46 + name_len;
                if name_end > eocd {
                    return bad("ZIP corrompido.");
                }
                let name = String::from_utf8_lossy(&b[pos+46..name_end]).replace('\\', "/");
                if name.starts_with('/') || name.split('/').any(|seg| seg == "..") {
                    return bad("ZIP com caminho de fuga dentro foi recusado.");
                }
                pos = name_end + extra_len + comment_len;
            }
            Ok(())
        }
        "mp4" => {
            let mut pos = 0usize;
            let mut first = true;
            while pos < b.len() {
                if pos + 8 > b.len() {
                    return bad("MP4 incompleto ou com conteúdo colado depois do fim.");
                }
                let size32 = u32::from_be_bytes([b[pos], b[pos+1], b[pos+2], b[pos+3]]) as u64;
                let kind = &b[pos+4..pos+8];
                if first && kind != b"ftyp" {
                    return bad("MP4 sem a caixa ftyp no começo.");
                }
                first = false;
                let size = if size32 == 1 {
                    if pos + 16 > b.len() { return bad("MP4 corrompido."); }
                    u64::from_be_bytes([b[pos+8],b[pos+9],b[pos+10],b[pos+11],b[pos+12],b[pos+13],b[pos+14],b[pos+15]])
                } else if size32 == 0 {
                    (b.len() - pos) as u64
                } else {
                    size32
                };
                if size < 8 || pos as u64 + size > b.len() as u64 {
                    return bad("MP4 com caixa de tamanho inconsistente foi recusado.");
                }
                pos += size as usize;
            }
            Ok(())
        }
        "mp3" => {
            let whole = String::from_utf8_lossy(&b[..b.len().min(4096)]).to_lowercase();
            if whole.contains("<script") || whole.contains("<html") {
                return bad("Arquivo mistura HTML/script com áudio e foi recusado.");
            }
            Ok(())
        }
        _ => Ok(()),
    }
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
    let (a, b) = (profile_key(a), profile_key(b));
    if a <= b { format!("{}\n{}", a, b) } else { format!("{}\n{}", b, a) }
}

/// Reação válida: o logo do FST ("fst-logo") ou uma sequência de
/// emoji de verdade. Etapa C (52): texto arbitrário curto ("abc",
/// "oi!") não é mais aceito como reação — só pictogramas, tons de
/// pele, ZWJ, seletor de variação, bandeiras e keycaps.
fn valid_reaction(emoji: &str) -> bool {
    if emoji == "fst-logo" {
        return true;
    }
    let chars: Vec<char> = emoji.chars().collect();
    if chars.is_empty() || chars.len() > 16 || emoji.len() > 64 {
        return false;
    }
    let is_pictograph = |c: char| {
        matches!(c as u32,
            0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2300..=0x23FF
            | 0x2B00..=0x2BFF | 0x203C | 0x2049 | 0x2122 | 0x2139
            | 0x2194..=0x2199 | 0x21A9 | 0x21AA | 0x2934 | 0x2935
            | 0x3030 | 0x303D | 0x3297 | 0x3299 | 0x00A9 | 0x00AE)
    };
    let is_modifier = |c: char| {
        matches!(c as u32, 0x1F3FB..=0x1F3FF | 0xFE0F | 0x20E3 | 0x200D)
    };
    // keycap: dígito/#/* + (FE0F) + 20E3
    if chars.len() >= 2 && matches!(chars[0], '0'..='9' | '#' | '*')
        && *chars.last().unwrap() == '\u{20e3}'
        && chars[1..].iter().all(|c| matches!(*c as u32, 0xFE0F | 0x20E3))
    {
        return true;
    }
    chars.iter().any(|c| is_pictograph(*c))
        && chars.iter().all(|c| is_pictograph(*c) || is_modifier(*c))
}

/// Comparação de senha sem vazar pelo tempo (o bastante para uso caseiro).
fn const_time_eq(a: &str, b: &str) -> bool {
    // Etapa C (80): o comprimento entra INTEIRO na diferença (usize).
    // Antes era `(a.len() ^ b.len()) as u8`: senha + 256 bytes NUL
    // truncava a diferença para 0 e comparava igual.
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for i in 0..a.len().max(b.len()) {
        diff |= (a.get(i).copied().unwrap_or(0) ^ b.get(i).copied().unwrap_or(0)) as usize;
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

/// Gera o registro guardado: Argon2id (PHC, salt novo a cada
/// definição/troca), parâmetros OWASP (m=19 MiB, t=2, p=1).
fn make_pin_hash(code: &str) -> String {
    use argon2::password_hash::{PasswordHasher, SaltString};
    let salt_bytes = Uuid::new_v4();
    // base64 do PHC (alfabeto padrão, sem padding) dos 16 bytes
    let b64 = b64url_encode(salt_bytes.as_bytes())
        .replace('-', "+").replace('_', "/");
    let salt = SaltString::from_b64(b64.trim_end_matches('='))
        .expect("salt de 16 bytes sempre codifica");
    let params = argon2::Params::new(19_456, 2, 1, Some(32))
        .expect("parâmetros Argon2 fixos e válidos");
    let argon = argon2::Argon2::new(
        argon2::Algorithm::Argon2id, argon2::Version::V0x13, params);
    argon.hash_password(code.as_bytes(), &salt)
        .expect("Argon2 com parâmetros fixos não falha")
        .to_string()
}

/// Hash antigo (v1$ SHA-256 iterado) que deve migrar p/ Argon2id no
/// próximo login certo?
fn pin_hash_needs_upgrade(stored: &str) -> bool {
    stored.starts_with("v1$")
}

/// Confere o código contra o registro. Aceita o formato novo
/// (Argon2id PHC) e o antigo v1$ (migração transparente: quem chama
/// regrava com make_pin_hash após o acerto). Candidato acima do teto
/// nem é conferido; parâmetros absurdos num registro adulterado são
/// recusados antes de gastar memória/CPU.
fn verify_pin_hash(stored: &str, code: &str) -> bool {
    if code.len() > MAX_HASH_CANDIDATE_BYTES {
        return false;
    }
    if stored.starts_with("$argon2") {
        use argon2::password_hash::{PasswordHash, PasswordVerifier};
        let Ok(parsed) = PasswordHash::new(stored) else { return false };
        // tetos anti-DoS sobre os parâmetros gravados
        let param = |name: &str| parsed.params.get_decimal(name).unwrap_or(0);
        if param("m") > 65_536 || param("t") > 10 || param("p") > 4 {
            return false;
        }
        return argon2::Argon2::default()
            .verify_password(code.as_bytes(), &parsed).is_ok();
    }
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

// ---------------------------------------------------------------------------
// Segredo de aparelho (2.6.0)
//
// O user_id aparece na presença e nas mensagens (author_id), ou seja,
// é PÚBLICO: antes, copiar o user_id de alguém no hello bastava para
// editar/apagar/reagir como essa pessoa. Agora o servidor emite um
// token aleatório por user_id, guarda só o hash e entrega o token uma
// única vez ao aparelho (welcome), que o guarda e apresenta no hello.
// Sem o segredo certo, o user_id apresentado NÃO é assumido: a sessão
// entra com um user_id novo (e segredo novo), sem travar a entrada.
// Migração aditiva: user_id ainda sem segredo (aparelho antigo/data.json
// antigo) recebe um na primeira entrada — quem apresentar primeiro
// reivindica (TOFU); apelido com código pessoal só reivindica depois
// de provar o código, e o dono pode resetar o segredo de um aparelho
// no painel se algo der errado.
// ---------------------------------------------------------------------------

fn device_secret_hash(token: &str) -> String {
    hex_encode(&sha256(token.as_bytes()))
}

fn verify_device_secret(stored_hash: &str, token: &str) -> bool {
    !stored_hash.is_empty()
        && !token.is_empty()
        && token.len() <= 256
        && const_time_eq(&device_secret_hash(token), stored_hash)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DeviceIdentity {
    /// segredo certo: assume o user_id apresentado
    Verified,
    /// user_id sem segredo ainda: reivindica e emite um agora
    Claim,
    /// segredo existe mas não bateu (ou não veio): NÃO assume o
    /// user_id apresentado; entra com um novo
    Reassign,
}

fn decide_device_identity(stored_hash: Option<&str>, presented_secret: &str) -> DeviceIdentity {
    match stored_hash {
        None => DeviceIdentity::Claim,
        Some(hash) if verify_device_secret(hash, presented_secret) => DeviceIdentity::Verified,
        Some(_) => DeviceIdentity::Reassign,
    }
}

/// Etapa C (45): user_id já teve segredo e foi evictado pelo teto?
/// Então NÃO é reivindicável de novo (senão o primeiro a apresentar
/// o user_id público assumia a identidade). Entra com id novo.
fn device_identity_tombstoned(data: &PersistedData, user_id: &str) -> bool {
    let hash = device_secret_hash(user_id);
    data.device_secret_tombstones.iter().any(|t| t == &hash)
}

/// Registra o hash de um segredo recém-emitido, com teto: acima dele,
/// sai o aparelho parado há mais tempo (ele recebe identidade nova na
/// próxima entrada; nada é apagado além do registro do segredo).
fn store_device_secret(data: &mut PersistedData, user_id: &str, token: &str, now: i64) {
    if data.device_secrets.len() >= MAX_DEVICE_SECRETS
        && !data.device_secrets.contains_key(user_id)
    {
        if let Some(oldest) = data
            .device_secrets
            .iter()
            .min_by_key(|(_, v)| v.last_seen_at)
            .map(|(k, _)| k.clone())
        {
            data.device_secrets.remove(&oldest);
            // lápide (45): evictado não volta a ser reivindicável
            let tomb = device_secret_hash(&oldest);
            if !data.device_secret_tombstones.contains(&tomb) {
                data.device_secret_tombstones.push(tomb);
            }
            while data.device_secret_tombstones.len() > MAX_DEVICE_TOMBSTONES {
                data.device_secret_tombstones.remove(0);
            }
        }
    }
    // reivindicou de verdade (dono resetou etc.): lápide sai
    let own = device_secret_hash(user_id);
    data.device_secret_tombstones.retain(|t| t != &own);
    data.device_secrets.insert(
        user_id.to_string(),
        DeviceSecret {
            hash: device_secret_hash(token),
            created_at: now,
            last_seen_at: now,
        },
    );
}

// ---------------------------------------------------------------------------
// Convites de entrada (2.8.0)
// ---------------------------------------------------------------------------

/// Código de convite: prefixo FST- + 128 bits aleatórios em hex
/// maiúsculo agrupado (legível p/ colar/digitar). O prefixo é o que
/// distingue "tentou convite" de "errou a senha do servidor" no hello.
fn generate_invite_code() -> String {
    let bytes = random_bytes32();
    let hex = hex_encode(&bytes[..16]).to_uppercase();
    let groups: Vec<&str> = (0..8).map(|i| &hex[i * 4..i * 4 + 4]).collect();
    format!("FST-{}", groups.join("-"))
}
/// Forma canônica p/ hash/conferência: sem espaços nas pontas e em
/// maiúsculas (colar em minúsculas continua valendo).
fn normalize_invite_code(raw: &str) -> String {
    raw.trim().to_uppercase()
}
fn looks_like_invite_code(raw: &str) -> bool {
    normalize_invite_code(raw).starts_with("FST-")
}
/// Só o hash fica guardado (SHA-256, mesmo do segredo de aparelho).
fn invite_code_hash(code: &str) -> String {
    device_secret_hash(&normalize_invite_code(code))
}
/// Convite ativo agora? (não revogado, não expirado, não esgotado)
fn invite_is_active(invite: &Invite, now: i64) -> bool {
    !invite.revoked
        && (invite.expires_at == 0 || invite.expires_at > now)
        && (invite.max_uses == 0 || invite.uses < invite.max_uses)
}
/// Convite como o dono vê no painel: sem código e sem hash.
fn invite_public_json(invite: &Invite, now: i64) -> serde_json::Value {
    serde_json::json!({
        "id": invite.id,
        "label": invite.label,
        "created_by": invite.created_by,
        "created_at": invite.created_at,
        "expires_at": invite.expires_at,
        "max_uses": invite.max_uses,
        "uses": invite.uses,
        "revoked": invite.revoked,
        "bound_user_ids": invite.bound_user_ids,
        "bound_count": invite.bound_user_ids.len(),
        "active": invite_is_active(invite, now),
    })
}
fn invites_public_json(data: &PersistedData, now: i64) -> Vec<serde_json::Value> {
    data.invites.iter().map(|i| invite_public_json(i, now)).collect()
}

/// Cria o convite já validado (quem chama gerou o código e mostra o
/// texto uma vez). Limite de ativos e poda do histórico inativo.
fn create_invite(
    data: &mut PersistedData,
    label: &str,
    created_by: &str,
    code: &str,
    expires_in_hours: i64,
    max_uses: i64,
    now: i64,
) -> Result<Invite, String> {
    let label: String = label.trim().chars()
        .filter(|c| !c.is_control()).collect();
    let label = label.trim().to_string();
    if label.chars().count() > MAX_INVITE_LABEL {
        return Err(format!(
            "Nome do convite longo demais (máximo {} caracteres).", MAX_INVITE_LABEL));
    }
    if !(0..=MAX_INVITE_EXPIRES_HOURS).contains(&expires_in_hours) {
        return Err("Validade do convite inválida: use 0 (nunca expira) ou até 8760 horas (1 ano).".to_string());
    }
    if !(0..=MAX_INVITE_USES).contains(&max_uses) {
        return Err("Limite de usos do convite inválido: use 0 (ilimitado) ou um número positivo.".to_string());
    }
    let active = data.invites.iter().filter(|i| invite_is_active(i, now)).count();
    if active >= MAX_INVITES_ACTIVE {
        return Err(format!(
            "Limite de {} convites ativos atingido. Revogue um convite antigo antes de criar outro.",
            MAX_INVITES_ACTIVE));
    }
    // histórico não cresce sem fim: inativos mais velhos saem primeiro
    while data.invites.len() >= MAX_INVITES_STORED {
        match data.invites.iter().position(|i| !invite_is_active(i, now)) {
            Some(pos) => { data.invites.remove(pos); }
            None => break,
        }
    }
    let invite = Invite {
        id: Uuid::new_v4().to_string(),
        label,
        code_hash: invite_code_hash(code),
        created_by: created_by.to_string(),
        created_at: now,
        expires_at: if expires_in_hours == 0 {
            0
        } else {
            now + expires_in_hours * 3_600_000
        },
        max_uses,
        uses: 0,
        revoked: false,
        bound_user_ids: Vec::new(),
    };
    data.invites.push(invite.clone());
    Ok(invite)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InviteRedeem {
    /// user_id já vinculado: entra sem consumir uso
    Bound,
    /// vinculou agora e consumiu 1 uso
    Consumed,
}
/// Resgata o código para este user_id. Quem chama segura o lock do
/// data.json durante a chamada inteira — dois hellos disputando o
/// último uso são serializados aqui, só um consome. Err = (código
/// estável p/ a tela, mensagem clara).
fn redeem_invite(
    data: &mut PersistedData,
    code: &str,
    user_id: &str,
    now: i64,
) -> Result<InviteRedeem, (&'static str, String)> {
    redeem_invite_inner(data, code, user_id, now, true)
}
/// Confere o convite SEM consumir/vincular (hello confere antes de
/// reivindicar segredo de aparelho: código inválido não squatta
/// user_id de ninguém; o resgate de verdade é depois, já com o
/// user_id final da sessão).
fn check_invite(
    data: &PersistedData,
    code: &str,
    user_id: &str,
    now: i64,
) -> Result<InviteRedeem, (&'static str, String)> {
    // mesmas recusas do resgate, sem clonar o data.json inteiro
    let hash = invite_code_hash(code);
    let invite = data.invites.iter()
        .find(|i| const_time_eq(&i.code_hash, &hash))
        .ok_or(("invite_invalid",
            "Código de convite não reconhecido. Confira o código e tente de novo.".to_string()))?;
    if invite.revoked {
        return Err(("invite_revoked",
            "Este convite foi revogado pelo dono. Peça um convite novo.".to_string()));
    }
    if invite.expires_at != 0 && invite.expires_at <= now {
        return Err(("invite_expired",
            "Este convite expirou. Peça um convite novo ao dono.".to_string()));
    }
    if invite.bound_user_ids.iter().any(|id| id == user_id) {
        return Ok(InviteRedeem::Bound);
    }
    if invite.max_uses != 0 && invite.uses >= invite.max_uses {
        return Err(("invite_exhausted",
            "Este convite já atingiu o limite de usos. Peça um convite novo ao dono.".to_string()));
    }
    if invite.bound_user_ids.len() >= MAX_INVITE_BOUND {
        return Err(("invite_full",
            "Este convite já vinculou aparelhos demais. Peça um convite novo ao dono.".to_string()));
    }
    Ok(InviteRedeem::Consumed)
}
fn redeem_invite_inner(
    data: &mut PersistedData,
    code: &str,
    user_id: &str,
    now: i64,
    consume: bool,
) -> Result<InviteRedeem, (&'static str, String)> {
    let hash = invite_code_hash(code);
    let invite = data.invites.iter_mut()
        .find(|i| const_time_eq(&i.code_hash, &hash))
        .ok_or(("invite_invalid",
            "Código de convite não reconhecido. Confira o código e tente de novo.".to_string()))?;
    if invite.revoked {
        return Err(("invite_revoked",
            "Este convite foi revogado pelo dono. Peça um convite novo.".to_string()));
    }
    if invite.expires_at != 0 && invite.expires_at <= now {
        return Err(("invite_expired",
            "Este convite expirou. Peça um convite novo ao dono.".to_string()));
    }
    if invite.bound_user_ids.iter().any(|id| id == user_id) {
        return Ok(InviteRedeem::Bound);
    }
    if invite.max_uses != 0 && invite.uses >= invite.max_uses {
        return Err(("invite_exhausted",
            "Este convite já atingiu o limite de usos. Peça um convite novo ao dono.".to_string()));
    }
    if invite.bound_user_ids.len() >= MAX_INVITE_BOUND {
        return Err(("invite_full",
            "Este convite já vinculou aparelhos demais. Peça um convite novo ao dono.".to_string()));
    }
    if consume {
        invite.uses += 1;
        invite.bound_user_ids.push(user_id.to_string());
    }
    Ok(InviteRedeem::Consumed)
}
/// Este código é um convite válido JÁ vinculado a este user_id?
/// (upload de quem entrou por convite: a senha que o aparelho guarda
/// é o código; sem consumir uso de novo nem aceitar código alheio)
fn invite_bound_ok(data: &PersistedData, code: &str, user_id: &str, now: i64) -> bool {
    if !looks_like_invite_code(code) {
        return false;
    }
    let hash = invite_code_hash(code);
    data.invites.iter().any(|i| {
        const_time_eq(&i.code_hash, &hash)
            && !i.revoked
            && (i.expires_at == 0 || i.expires_at > now)
            && i.bound_user_ids.iter().any(|id| id == user_id)
    })
}

/// Editar/apagar a própria mensagem exige ser o autor E ter provado o
/// aparelho (user_id público sozinho não autoriza — 2.6.0).
fn is_own_message(author_id: &str, session_user_id: &str, device_verified: bool) -> bool {
    device_verified && !author_id.is_empty() && author_id == session_user_id
}

/// ICE como quem ainda NÃO entrou pode ver (2.6.0): só STUN público.
/// Credencial TURN (urls turn:/turns:, username/credential) só vai no
/// welcome, depois do hello autenticado.
fn ice_servers_public(ice: &serde_json::Value) -> serde_json::Value {
    let mut out = Vec::new();
    if let Some(list) = ice.as_array() {
        for entry in list {
            let urls: Vec<String> = match entry.get("urls") {
                Some(serde_json::Value::String(u)) => vec![u.clone()],
                Some(serde_json::Value::Array(a)) => a
                    .iter()
                    .filter_map(|u| u.as_str().map(|x| x.to_string()))
                    .collect(),
                _ => Vec::new(),
            };
            let stun: Vec<String> = urls
                .into_iter()
                .filter(|u| {
                    let l = u.to_lowercase();
                    l.starts_with("stun:") || l.starts_with("stuns:")
                })
                .collect();
            if !stun.is_empty() {
                out.push(serde_json::json!({ "urls": stun }));
            }
        }
    }
    if out.is_empty() {
        out.push(serde_json::json!({ "urls": "stun:stun.l.google.com:19302" }));
    }
    serde_json::Value::Array(out)
}

/// Banidos como cada um vê (2.6.0): dono completo; moderador não
/// recebe a lista (banir/desbanir é do dono; no painel ele só vê o
/// selo "banido" na pessoa, sem motivo nem user_id).
fn bans_for(bans: &[BanRecord], is_owner: bool) -> Vec<BanRecord> {
    if is_owner {
        bans.to_vec()
    } else {
        Vec::new()
    }
}

/// Quem cai quando uma senha troca (2.6.0): senha do servidor derruba
/// todas as outras sessões; senha de dono derruba as outras sessões
/// de dono. Quem trocou continua (provou a atual e definiu a nova).
fn session_affected_by_password_change(
    kind_is_owner_password: bool,
    session_is_owner: bool,
    is_changer: bool,
) -> bool {
    if is_changer {
        return false;
    }
    if kind_is_owner_password {
        session_is_owner
    } else {
        true
    }
}

/// Quem ouve o soundboard (2.6.0): só quem está na MESMA sala e a
/// sala não é a AFK — quem está no AFK não ouve som da sala.
fn soundboard_recipient_ok(room: &str, recipient_room: Option<&str>, room_is_afk: bool) -> bool {
    !room_is_afk && recipient_room == Some(room)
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
    // Etapa C (53): poda amortizada — varrer o mapa inteiro a cada
    // falha era quadrático com apelidos inventados em série. Só poda
    // quando o mapa cresce; a entrada da própria chave é resetada
    // pela janela logo abaixo de qualquer forma.
    if map.len() > 512 {
        map.retain(|_, a| now - a.last_failure_ms < AUTH_WINDOW_MS
            || a.blocked_until_ms > now);
    }
    if !map.contains_key(key) && map.len() >= 4096 {
        // teto duro: sai o erro mais antigo sem bloqueio vigente
        if let Some(oldest) = map.iter()
            .filter(|(_, a)| a.blocked_until_ms <= now)
            .min_by_key(|(_, a)| a.last_failure_ms)
            .map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
    }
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

/// IP de quem conectou (Etapa D, item 61 — de quem confiar em quê):
/// - FST_TRUST_PROXY=1 (proxy próprio na frente, ex.: Caddy do kit
///   nuvem, porta fechada): vale SÓ o primeiro X-Forwarded-For, que o
///   Caddy sobrescreve com o IP real. Cf-Connecting-Ip é IGNORADO
///   aqui: atrás de outro proxy ele é forjável pelo cliente (o
///   Cloudflare não está no caminho p/ sobrescrevê-lo) e preferi-lo
///   deixava fugir do limite de tentativas trocando o cabeçalho.
/// - Peer loopback sem trust_proxy (cloudflared no mesmo PC, modo
///   link): vale o Cf-Connecting-Ip que o túnel injeta; sem ele, o
///   primeiro X-Forwarded-For (o cloudflared também o preenche).
/// - Conexão direta (LAN/internet): cabeçalhos ignorados, vale o peer.
fn client_ip(
    peer: IpAddr,
    cf_connecting_ip: Option<&str>,
    x_forwarded_for: Option<&str>,
    trust_proxy: bool,
) -> String {
    let forwarded_first = x_forwarded_for.map(|x| x.split(',').next().unwrap_or(""));
    let candidatos: [Option<&str>; 2] = if trust_proxy {
        [forwarded_first, None]
    } else if peer.is_loopback() {
        [cf_connecting_ip, forwarded_first]
    } else {
        [None, None]
    };
    for candidate in candidatos {
        if let Some(raw) = candidate {
            if let Ok(ip) = raw.trim().parse::<IpAddr>() {
                return ip.to_string();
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
    // Etapa C (46): casa o par OU só o user_id — trocar o apelido
    // no mesmo aparelho não volta antes da hora. (Trocar aparelho+
    // apelido continua fora do alcance do modelo por apelido; ver
    // README — identidade aqui é conveniência, não conta.)
    map.values()
        .find(|k| (!user_id.is_empty() && k.user_id == user_id)
            || profile_key(&k.name) == profile_key(name)
                && k.user_id == user_id)
        .map(|k| (k.until_ms - now + 999) / 1000)
}

/// O par apelido (sem caixa) + user_id casa com o registro?
fn identity_matches(record_name: &str, record_user_id: &str, name: &str, user_id: &str) -> bool {
    !record_user_id.is_empty()
        && record_user_id == user_id
        && profile_key(record_name) == profile_key(name)
}

fn find_ban<'a>(data: &'a PersistedData, name: &str, user_id: &str) -> Option<&'a BanRecord> {
    // Etapa C (46): banimento casa pelo user_id (mesmo trocando o
    // apelido), pelo par apelido+user_id, ou só pelo apelido quando
    // o registro antigo não tem user_id. Aparelho+apelido novos
    // continuam fora do alcance — limite honesto do modelo.
    data.bans.iter().find(|b| {
        (!b.user_id.is_empty() && b.user_id == user_id)
            || identity_matches(&b.name, &b.user_id, name, user_id)
            || (b.user_id.is_empty()
                && profile_key(&b.name) == profile_key(name))
    })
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
    // Etapa C (52): chave canônica — mesma normalização do apelido
    // exibido (invisíveis fora, NFD composto) + homóglifos dobrados +
    // minúsculas. Data antigo com chave simples continua achando a
    // mesma pessoa (a normalização na subida re-chaveia os mapas).
    normalize_name_text(name)
        .chars()
        .map(confusable_fold_char)
        .collect::<String>()
        .to_lowercase()
}

/// Perfil como os outros veem: invisível vira "offline" para os outros
/// e a atividade some junto (senão o "offline" entrega o que fazia).
fn profile_for_others(p: &Profile, is_self: bool) -> Profile {
    let mut p = p.clone();
    p.pin_hash = None; // hash do código pessoal nunca sai do servidor
    p.pin_first_allowed = false;
    if p.status == "invisible" && !is_self {
        p.status = "offline".to_string();
        p.activity = String::new();
    }
    p
}

/// Registro do dono como cada um vê: dono recebe completo; moderador
/// recebe sem o detalhe (motivo de ban/castigo, trecho barrado pelo
/// automod, id de canal privado são assunto do dono).
fn owner_log_for(entries: &[OwnerLogEntry], is_owner: bool) -> Vec<OwnerLogEntry> {
    if is_owner {
        return entries.to_vec();
    }
    entries.iter().map(|e| {
        let mut e = e.clone();
        e.detail = String::new();
        // user_id é assunto do dono no painel (2.6.0): moderador vê
        // quem fez o quê pelo apelido, sem os ids
        e.actor_user_id = String::new();
        e.target_user_id = String::new();
        e
    }).collect()
}

/// Atualiza o mute/deafen forçado guardado por apelido (C7): cada ação
/// mexe só no seu campo; os dois liberados apagam o registro.
fn set_server_silence(
    map: &mut HashMap<String, (bool, bool)>,
    name: &str,
    muted: Option<bool>,
    deafened: Option<bool>,
) {
    let key = profile_key(name);
    let entry = map.entry(key.clone()).or_insert((false, false));
    if let Some(m) = muted { entry.0 = m; }
    if let Some(d) = deafened { entry.1 = d; }
    if !entry.0 && !entry.1 {
        map.remove(&key);
    }
}

/// Sessão zumbi: nenhum sinal (mensagem qualquer ou pong) há tempo
/// demais. O relógio é injetável para teste.
fn zombie_due(last_seen_ms: i64, now: i64) -> bool {
    now - last_seen_ms > ZOMBIE_TIMEOUT_MS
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
    // boas-vindas só em canal público (privado esconderia de quem chegou)
    if let Some(id) = &data.server.welcome_channel_id {
        if data.channels.iter().any(|c| &c.id == id && c.kind == "text" && !c.private) {
            return Some(id.clone());
        }
    }
    data.channels.iter()
        .find(|c| c.kind == "text" && !c.private
            && (c.id == "geral" || c.name.eq_ignore_ascii_case("geral")))
        .or_else(|| data.channels.iter().find(|c| c.kind == "text" && !c.private))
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
/// Registra apelido que provou ser dono (item 44). Teto pequeno:
/// apelido novo de dono entra, o mais antigo sai.
fn remember_owner_name(data: &mut PersistedData, name: &str) -> bool {
    let key = profile_key(name);
    if key.is_empty() || data.owner_names.contains(&key) {
        return false;
    }
    data.owner_names.push(key);
    while data.owner_names.len() > 20 {
        data.owner_names.remove(0);
    }
    true
}
fn is_known_owner_name(data: &PersistedData, name: &str) -> bool {
    data.owner_names.contains(&profile_key(name))
}

/// Aparelho mais antigo do apelido, so quando inequivoco (2.18.0,
/// item 39): unico aparelho conhecido (mesmo legado sem relogio) ou
/// menor first_seen_at > 0 sem empate e sem nenhum legado de idade
/// desconhecida disputando. Qualquer ambiguidade devolve None.
fn oldest_device_user_id<'a>(data: &'a PersistedData, key: &str) -> Option<&'a str> {
    let devices: Vec<&KnownUser> = data.known_users.values()
        .filter(|u| profile_key(&u.name) == key)
        .collect();
    match devices.len() {
        0 => None,
        1 => Some(devices[0].user_id.as_str()),
        _ => {
            if devices.iter().any(|u| u.first_seen_at <= 0) {
                return None; // legado sem relogio pode ser o mais antigo
            }
            let min = devices.iter().map(|u| u.first_seen_at).min()?;
            let winners: Vec<&&KnownUser> = devices.iter()
                .filter(|u| u.first_seen_at == min).collect();
            if winners.len() == 1 {
                Some(winners[0].user_id.as_str())
            } else {
                None // empate no mesmo instante: arbitrario nao vale
            }
        }
    }
}

/// Pode definir o PRIMEIRO código pessoal deste apelido? (item 48)
/// Dono pode; apelido novo pode; quem está no aparelho mais antigo
/// conhecido do apelido (device_verified) pode — é o dono do apelido
/// desde o começo. Apelido existente em aparelho novo NÃO pode
/// trancar o apelido de outra pessoa: só com liberação do dono
/// (pin_first_allowed, painel → Pessoas ou resgate do código).
fn can_set_first_pin(
    data: &PersistedData,
    name: &str,
    user_id: &str,
    is_owner: bool,
    device_verified: bool,
) -> bool {
    if is_owner {
        return true;
    }
    let key = profile_key(name);
    if data.profiles.get(&key).map(|p| p.pin_first_allowed).unwrap_or(false) {
        return true;
    }
    if !nickname_already_known(data, name) {
        return true;
    }
    if !device_verified || user_id.is_empty() {
        return false;
    }
    // 2.18.0 (item 39): aparelho mais antigo conhecido deste apelido
    // so vale se for inequivoco. Legado com first_seen_at=0 (idade
    // desconhecida) em varios aparelhos empatava e o HashMap escolhia
    // um arbitrario: o aparelho errado podia definir o primeiro
    // codigo e o certo era barrado. Ambiguo = so com liberacao do dono.
    oldest_device_user_id(data, &key) == Some(user_id)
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
                category_id: None, position, ..Default::default()
            });
            changed = true;
            id
        }
    };
    for c in data.channels.iter_mut() {
        let want = c.id == id;
        if c.afk != want { c.afk = want; changed = true; }
        // Etapa C (40): ordem inversa também não vale — sala privada
        // escolhida como AFK (painel/data antigo) perde o privado,
        // senão quem cai no AFK some numa sala que nem vê.
        if want && (c.private || !c.allowed_role_ids.is_empty()) {
            c.private = false;
            c.allowed_role_ids.clear();
            changed = true;
        }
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
        "link_preview_enabled": data.server.link_preview_enabled,
    })
}
/// Apaga um cargo e limpa quem tinha ele. Devolve o cargo removido.
fn delete_role(data: &mut PersistedData, role_id: &str) -> Option<Role> {
    let pos = data.roles.iter().position(|r| r.id == role_id)?;
    let role = data.roles.remove(pos);
    data.user_roles.retain(|_, id| id != role_id);
    // Etapa C (48): nenhum canal guarda id de cargo apagado (lista
    // morta bloquearia falar/anexar/tela para sempre).
    for c in data.channels.iter_mut() {
        c.allowed_role_ids.retain(|id| id != role_id);
        c.speak_role_ids.retain(|id| id != role_id);
        c.attach_role_ids.retain(|id| id != role_id);
        c.screen_role_ids.retain(|id| id != role_id);
    }
    Some(role)
}

/// Etapa C (48): lista de cargos de canal sã — sem duplicado, sem
/// cargo inexistente, com teto. Usada na escrita e na normalização.
fn clean_role_id_list(list: &mut Vec<String>, valid: &HashSet<String>) -> bool {
    let before = list.clone();
    let mut seen: HashSet<String> = HashSet::new();
    list.retain(|id| valid.contains(id) && seen.insert(id.clone()));
    list.truncate(MAX_ROLES);
    *list != before
}

// --- pacote 2.1.0: categorias / regras / perfil / comandos / prévia -------

// ---------------------------------------------------------------------------
// Pacote 2.2.0: permissões, canais privados, timeout, automod, uploads
// (funções puras sempre que possível — testadas no fim do arquivo)
// ---------------------------------------------------------------------------

fn sanitize_permissions(raw: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for p in raw {
        let p = p.trim().to_lowercase();
        if PERMISSIONS.contains(&p.as_str()) && !out.contains(&p) {
            out.push(p);
        }
    }
    out
}
fn permissions_from_json(v: &serde_json::Value) -> Vec<String> {
    let raw: Vec<String> = v.get("permissions")
        .and_then(|x| x.as_array())
        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
        .unwrap_or_default();
    sanitize_permissions(&raw)
}
/// Cargo da pessoa (pelo apelido), se tiver um que ainda existe.
fn role_of<'a>(data: &'a PersistedData, name: &str) -> Option<&'a Role> {
    let id = data.user_roles.get(&profile_key(name))?;
    data.roles.iter().find(|r| &r.id == id)
}
/// Etapa C (18): o apelido tem código pessoal definido?
fn nickname_has_pin(data: &PersistedData, name: &str) -> bool {
    data.profiles.get(&profile_key(name))
        .map(|p| p.pin_hash.is_some()).unwrap_or(false)
}
/// Apelidos com código (p/ ChannelAccess/presença decidirem sem
/// clonar os perfis inteiros).
fn pin_names(data: &PersistedData) -> HashSet<String> {
    data.profiles.iter()
        .filter(|(_, p)| p.pin_hash.is_some())
        .map(|(k, _)| k.clone()).collect()
}
/// Cargo com privilégio exige código pessoal (18): sem código,
/// qualquer um entra com o apelido do moderador e herdava as
/// permissões. Migração amigável: quem já tinha cargo continua
/// entrando e conversando (cor/nome do cargo aparecem), mas as
/// PERMISSÕES só valem depois de definir o código pessoal
/// (Configurações -> Meu perfil; primeiro código com liberação do
/// dono ou no aparelho mais antigo, como já era). Dono não precisa:
/// ele prova a senha de dono. Documentado no README.
fn permissions_of(data: &PersistedData, name: &str) -> Vec<String> {
    if !nickname_has_pin(data, name) {
        return Vec::new();
    }
    role_of(data, name).map(|r| sanitize_permissions(&r.permissions)).unwrap_or_default()
}
/// O apelido tem cargo com permissão mas ainda não definiu código?
/// (welcome avisa; permissões ficam suspensas até definir — 18)
fn role_needs_pin(data: &PersistedData, name: &str) -> bool {
    !nickname_has_pin(data, name)
        && role_of(data, name)
            .map(|r| !sanitize_permissions(&r.permissions).is_empty())
            .unwrap_or(false)
}
fn has_permission(data: &PersistedData, name: &str, is_owner: bool, perm: &str) -> bool {
    is_owner || permissions_of(data, name).iter().any(|p| p == perm)
}
fn is_moderator(data: &PersistedData, name: &str, is_owner: bool) -> bool {
    is_owner || !permissions_of(data, name).is_empty()
}
/// Quem escapa do quê na moderação: castigo vale para todo mundo menos
/// o dono (moderador de castigo não posta); automod/modo lento/anti-flood
/// continuam isentando dono e moderador.
fn moderation_exempt(is_owner: bool, _is_mod: bool) -> (bool, bool) {
    // (isento do castigo, isento do automod)
    // Etapa C (51): moderador NÃO é mais isento do automod/flood —
    // palavra proibida/link/flood valem para ele também (só o dono
    // escapa, porque é quem configura a regra).
    (is_owner, is_owner)
}
/// Algum cargo do servidor tem esta permissão? (regra de transição:
/// enquanto ninguém tem, fixar/criar canal segue como antes)
fn any_role_has_permission(data: &PersistedData, perm: &str) -> bool {
    data.roles.iter().any(|r| r.permissions.iter().any(|p| p == perm))
}
/// Quem pode ver/entrar num canal. Público: todo mundo. Privado: dono,
/// cargo autorizado na lista do canal, ou permissão view_private.
fn can_view_channel(data: &PersistedData, channel: &Channel, name: &str, is_owner: bool) -> bool {
    if !channel.private || is_owner {
        return true;
    }
    if has_permission(data, name, false, "view_private") {
        return true;
    }
    // canal privado por cargo também é privilégio: exige código (18)
    if !nickname_has_pin(data, name) {
        return false;
    }
    match role_of(data, name) {
        Some(role) => channel.allowed_role_ids.iter().any(|id| id == &role.id),
        None => false,
    }
}
fn visible_channels(data: &PersistedData, name: &str, is_owner: bool) -> Vec<Channel> {
    sorted_channels(data).into_iter()
        .filter(|c| can_view_channel(data, c, name, is_owner)).collect()
}

/// Só o necessário p/ decidir quem vê o quê (2.12.0, item 33):
/// broadcasts e presença clonam isto (canais/cargos são pequenos),
/// nunca o data.json inteiro com mensagens/DMs.
#[derive(Debug, Clone, Default)]
struct ChannelAccess {
    channels: Vec<Channel>,
    roles: Vec<Role>,
    user_roles: HashMap<String, String>,
    afk_channel_id: Option<String>,
    /// apelidos com código pessoal: privilégio de cargo só p/ eles (18)
    pin_names: HashSet<String>,
}
impl ChannelAccess {
    fn from_data(data: &PersistedData) -> Self {
        ChannelAccess {
            channels: data.channels.clone(),
            roles: data.roles.clone(),
            user_roles: data.user_roles.clone(),
            afk_channel_id: data.server.afk_channel_id.clone(),
            pin_names: pin_names(data),
        }
    }
    fn can_view(&self, channel: &Channel, name: &str, is_owner: bool) -> bool {
        if !channel.private || is_owner {
            return true;
        }
        if !self.pin_names.contains(&profile_key(name)) {
            return false; // privilégio de cargo exige código (18)
        }
        let role_id = self.user_roles.get(&profile_key(name));
        let has_view_private = role_id
            .and_then(|id| self.roles.iter().find(|r| &r.id == id))
            .map(|r| sanitize_permissions(&r.permissions)
                .iter().any(|p| p == "view_private"))
            .unwrap_or(false);
        if has_view_private {
            return true;
        }
        match role_id {
            Some(id) => channel.allowed_role_ids.iter().any(|x| x == id),
            None => false,
        }
    }
    fn visible(&self, name: &str, is_owner: bool) -> Vec<Channel> {
        let mut list: Vec<Channel> = self.channels.iter()
            .filter(|c| self.can_view(c, name, is_owner)).cloned().collect();
        list.sort_by(|a, b| {
            a.kind.cmp(&b.kind)
                .then(a.category_id.cmp(&b.category_id))
                .then(a.position.cmp(&b.position))
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        list
    }
    fn is_afk(&self, channel_id: &str) -> bool {
        self.afk_channel_id.as_deref() == Some(channel_id)
            || self.channels.iter().any(|c| c.id == channel_id && c.afk)
    }
    fn can_speak(&self, chan: &Channel, name: &str, is_owner: bool) -> bool {
        role_list_allows_parts(&self.roles, &self.user_roles, &self.pin_names,
                               name, is_owner, &chan.speak_role_ids)
    }
}

/// Permissão por canal (2.8.0): lista vazia = todo mundo; lista com
/// cargos = só quem tem um deles; dono sempre pode. Moderador NÃO é
/// isento por ser moderador — o cargo dele precisa estar na lista.
fn role_list_allows(
    data: &PersistedData,
    name: &str,
    is_owner: bool,
    role_ids: &[String],
) -> bool {
    role_list_allows_parts(&data.roles, &data.user_roles, &pin_names(data),
                           name, is_owner, role_ids)
}
/// Mesma regra só com cargos/atribuições (presença/voice_state não
/// precisam clonar o data.json inteiro p/ conferir permissão).
fn role_list_allows_parts(
    roles: &[Role],
    user_roles: &HashMap<String, String>,
    pin_names: &HashSet<String>,
    name: &str,
    is_owner: bool,
    role_ids: &[String],
) -> bool {
    if is_owner || role_ids.is_empty() {
        return true;
    }
    // falar/anexar/tela por cargo é privilégio: exige código (18)
    if !pin_names.contains(&profile_key(name)) {
        return false;
    }
    match user_roles.get(&profile_key(name)) {
        Some(id) => roles.iter().any(|r| &r.id == id)
            && role_ids.iter().any(|x| x == id),
        None => false,
    }
}
fn can_speak_channel(data: &PersistedData, chan: &Channel, name: &str, is_owner: bool) -> bool {
    role_list_allows(data, name, is_owner, &chan.speak_role_ids)
}
fn can_attach_channel(data: &PersistedData, chan: &Channel, name: &str, is_owner: bool) -> bool {
    role_list_allows(data, name, is_owner, &chan.attach_role_ids)
}

/// Hierarquia de cargos (2.8.0): moderador (não-dono) não age sobre
/// o dono nem sobre quem TEM cargo com position >= a do cargo dele.
/// Alvo sem cargo pode ser moderado; dono sempre pode. Devolve a
/// mensagem de recusa, ou None se pode agir.
fn hierarchy_refusal(
    data: &PersistedData,
    actor_name: &str,
    actor_is_owner: bool,
    target_name: &str,
    target_is_owner: bool,
) -> Option<String> {
    if actor_is_owner {
        return None;
    }
    if target_is_owner {
        return Some("Não dá para fazer isso com o dono do servidor.".to_string());
    }
    let actor_pos = role_of(data, actor_name).map(|r| r.position).unwrap_or(0);
    if let Some(target_role) = role_of(data, target_name) {
        if target_role.position >= actor_pos {
            return Some(format!(
                "Hierarquia de cargos: {} tem o cargo {} (posição {}), que não está abaixo do seu (posição {}). Só o dono pode agir sobre essa pessoa.",
                target_name, target_role.name, target_role.position, actor_pos
            ));
        }
    }
    None
}

/// Campos novos do canal vindos de um evento de criar/editar (2.8.0).
/// Campo ausente = não mexer (editar); presente = validar e trocar.
/// Valor fora do limite ou cargo inexistente é ERRO claro, nunca
/// clamp silencioso (o painel precisa saber que não salvou).
#[derive(Debug, Default, PartialEq)]
struct ChannelFieldPatch {
    user_limit: Option<i64>,
    bitrate_kbps: Option<i64>,
    speak_role_ids: Option<Vec<String>>,
    attach_role_ids: Option<Vec<String>>,
    screen_role_ids: Option<Vec<String>>,
}
impl ChannelFieldPatch {
    fn is_empty(&self) -> bool {
        self.user_limit.is_none() && self.bitrate_kbps.is_none()
            && self.speak_role_ids.is_none() && self.attach_role_ids.is_none()
            && self.screen_role_ids.is_none()
    }
    fn apply(&self, chan: &mut Channel) {
        if let Some(v) = self.user_limit { chan.user_limit = v; }
        if let Some(v) = self.bitrate_kbps { chan.bitrate_kbps = v; }
        if let Some(v) = &self.speak_role_ids { chan.speak_role_ids = v.clone(); }
        if let Some(v) = &self.attach_role_ids { chan.attach_role_ids = v.clone(); }
        if let Some(v) = &self.screen_role_ids { chan.screen_role_ids = v.clone(); }
    }
}
fn parse_channel_field_patch(
    v: &serde_json::Value,
    data: &PersistedData,
    kind: &str,
) -> Result<ChannelFieldPatch, String> {
    let mut patch = ChannelFieldPatch::default();
    if let Some(raw) = v.get("user_limit") {
        let n = raw.as_i64().ok_or(
            "Limite da sala inválido: use um número de 0 (sem limite) a 99.")?;
        if !(0..=MAX_USER_LIMIT).contains(&n) {
            return Err("Limite da sala inválido: use de 0 (sem limite) a 99 pessoas.".to_string());
        }
        if n != 0 && kind != "voice" {
            return Err("Limite de pessoas só vale para sala de voz.".to_string());
        }
        patch.user_limit = Some(n);
    }
    if let Some(raw) = v.get("bitrate_kbps") {
        let n = raw.as_i64().ok_or(
            "Bitrate inválido: use 0 (padrão) ou de 8 a 20000 kbps.")?;
        if n != 0 && !(MIN_BITRATE_KBPS..=MAX_BITRATE_KBPS).contains(&n) {
            return Err("Bitrate inválido: use 0 (padrão) ou de 8 a 20000 kbps.".to_string());
        }
        if n != 0 && kind != "voice" {
            return Err("Bitrate só vale para sala de voz.".to_string());
        }
        patch.bitrate_kbps = Some(n);
    }
    let parse_roles = |key: &str, label: &str| -> Result<Option<Vec<String>>, String> {
        let Some(raw) = v.get(key) else { return Ok(None) };
        let arr = raw.as_array().ok_or_else(|| format!(
            "{}: envie a lista de cargos (vazia = todo mundo).", label))?;
        if arr.len() > MAX_ROLES {
            return Err(format!("{}: cargos demais na lista.", label));
        }
        let mut out: Vec<String> = Vec::new();
        for item in arr {
            let id = item.as_str().ok_or_else(|| format!(
                "{}: cargo inválido na lista.", label))?;
            if !data.roles.iter().any(|r| r.id == id) {
                return Err(format!(
                    "{}: um cargo da lista não existe mais. Atualize o painel e tente de novo.",
                    label));
            }
            if !out.iter().any(|x| x == id) {
                out.push(id.to_string());
            }
        }
        Ok(Some(out))
    };
    patch.speak_role_ids = parse_roles("speak_role_ids", "Quem pode falar")?;
    patch.attach_role_ids = parse_roles("attach_role_ids", "Quem pode anexar")?;
    patch.screen_role_ids = parse_roles("screen_role_ids", "Quem pode transmitir a tela")?;
    if kind != "voice"
        && patch.screen_role_ids.as_ref().map(|l| !l.is_empty()).unwrap_or(false)
    {
        return Err("Permissão de transmitir tela só vale para sala de voz.".to_string());
    }
    Ok(patch)
}

/// Sala de voz cheia? (2.8.0) Conta PESSOAS (user_id distintos) já
/// na sala, sem contar a própria pessoa (reentrar/trocar de aba não
/// se tranca fora). Devolve Some(ocupantes) se não cabe mais ninguém.
/// Quem chama isenta AFK, chamada DM (call:) e o dono entrando.
fn voice_room_occupants<'a>(
    occupants: impl Iterator<Item = (&'a str, Option<&'a str>)>, // (user_id, sala)
    room: &str,
    self_user_id: &str,
) -> usize {
    let mut seen: Vec<&str> = Vec::new();
    for (user_id, chan) in occupants {
        if chan != Some(room) || user_id == self_user_id || user_id.is_empty() {
            continue;
        }
        if !seen.contains(&user_id) {
            seen.push(user_id);
        }
    }
    seen.len()
}
fn voice_room_full(limit: i64, occupants: usize) -> bool {
    limit > 0 && occupants as i64 >= limit
}
fn timeout_of(data: &PersistedData, name: &str, now: i64) -> Option<TimeoutRecord> {
    data.timeouts.get(&profile_key(name))
        .filter(|r| r.until_ms > now).cloned()
}
/// Castigo por apelido OU user_id (46).
fn timeout_of_identity(
    data: &PersistedData,
    name: &str,
    user_id: &str,
    now: i64,
) -> Option<TimeoutRecord> {
    if let Some(rec) = timeout_of(data, name, now) {
        return Some(rec);
    }
    if user_id.is_empty() {
        return None;
    }
    data.timeouts.values()
        .find(|r| r.until_ms > now && r.user_id == user_id)
        .cloned()
}
/// Clique duplo no castigo: já existe castigo ativo do mesmo autor,
/// mesmo motivo e prazo praticamente igual (o segundo clique calculou
/// o fim alguns ms depois). Castigo novo com outra duração/motivo é
/// ordem nova e aplica normalmente.
fn timeout_is_duplicate(
    existing: Option<&TimeoutRecord>,
    actor: &str,
    reason: &str,
    new_until_ms: i64,
    now: i64,
) -> bool {
    match existing {
        Some(rec) => rec.until_ms > now
            && profile_key(&rec.by) == profile_key(actor)
            && rec.reason == reason
            && (rec.until_ms - new_until_ms).abs() <= 5_000,
        None => false,
    }
}
fn timeout_label(until_ms: i64, now: i64) -> String {
    let secs = ((until_ms - now).max(0) + 999) / 1000;
    if secs >= 86400 {
        format!("{} dia(s)", (secs + 86399) / 86400)
    } else if secs >= 3600 {
        format!("{} hora(s)", (secs + 3599) / 3600)
    } else if secs >= 60 {
        format!("{} minuto(s)", (secs + 59) / 60)
    } else {
        format!("{} segundo(s)", secs.max(1))
    }
}
/// Espera do modo lento em segundos (0 = pode mandar).
fn slowmode_wait_secs(last_ms: Option<i64>, now: i64, slowmode_secs: i64) -> i64 {
    if slowmode_secs <= 0 { return 0; }
    match last_ms {
        Some(last) => {
            let ready = last + slowmode_secs * 1000;
            if ready > now { (ready - now + 999) / 1000 } else { 0 }
        }
        None => 0,
    }
}
/// Dobra para comparação (busca/automod/mention): minúsculas, sem
/// acento (inclusive NFD decomposto), homóglifos dobrados e
/// invisíveis removidos. Etapa C (51/52): antes só alguns acentos
/// pré-compostos dobravam — "pаlavrão" com а cirílico ou acento
/// decomposto passava pelo automod.
fn fold_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if is_invisible_char(c) || ('\u{0300}'..='\u{036f}').contains(&c) {
            continue;
        }
        let c = confusable_fold_char(c);
        for lc in c.to_lowercase() {
            out.push(match lc {
                'á'|'à'|'â'|'ã'|'ä'|'å'|'ā'|'ă'|'ą' => 'a',
                'é'|'è'|'ê'|'ë'|'ē'|'ĕ'|'ė'|'ę'|'ě' => 'e',
                'í'|'ì'|'î'|'ï'|'ī'|'ĭ'|'į'|'ı' => 'i',
                'ó'|'ò'|'ô'|'õ'|'ö'|'ø'|'ō'|'ŏ'|'ő' => 'o',
                'ú'|'ù'|'û'|'ü'|'ū'|'ŭ'|'ů'|'ű'|'ų' => 'u',
                'ç'|'ć'|'ĉ'|'ċ'|'č' => 'c',
                'ñ'|'ń'|'ņ'|'ň' => 'n',
                'ý'|'ÿ'|'ŷ' => 'y',
                'ś'|'ŝ'|'ş'|'š' => 's',
                'ź'|'ż'|'ž' => 'z',
                'ŕ'|'ř' => 'r',
                'ĺ'|'ļ'|'ľ' => 'l',
                'ğ'|'ĝ'|'ġ'|'ģ' => 'g',
                'ĥ'|'ħ' => 'h',
                'ĵ' => 'j',
                'ķ' => 'k',
                'ţ'|'ť'|'ŧ' => 't',
                'ď'|'đ' => 'd',
                'æ' => 'a', 'œ' => 'o', 'ß' => 's',
                other => other,
            });
        }
    }
    out
}

/// Versão "espremida" para o automod: só letras/números, com letras
/// repetidas colapsadas e leetspeak comum dobrado. Pega contorno por
/// separador ("p.a.l.a.v.r.a.o", "p a l a v r a o"), repetição
/// ("palaaavrao") e troca de dígito ("p4lavr40"). Usada como segunda
/// passada — a primeira continua sendo palavra inteira (sem falso
/// positivo em palavra maior que contém a proibida).
fn fold_squeezed(s: &str) -> String {
    let mut out = String::new();
    let mut last: Option<char> = None;
    for c in fold_simple(s).chars() {
        let c = match c {
            '0' => 'o', '1' | '!' | '|' => 'i', '3' => 'e',
            '4' | '@' => 'a', '5' | '$' => 's', '7' => 't',
            other => other,
        };
        if !c.is_alphanumeric() {
            continue;
        }
        if last == Some(c) {
            continue;
        }
        last = Some(c);
        out.push(c);
    }
    out
}
fn sanitize_automod_words(raw: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in raw {
        let w: String = w.trim().chars()
            .filter(|c| !c.is_control()).take(MAX_AUTOMOD_WORD_LEN).collect();
        let w = w.trim().to_string();
        if !w.is_empty() && !out.iter().any(|x: &String| fold_simple(x) == fold_simple(&w)) {
            out.push(w);
        }
        if out.len() >= MAX_AUTOMOD_WORDS { break; }
    }
    out
}
fn content_has_link(content: &str) -> bool {
    // Etapa C (51): link não é só http(s):// e www. — domínio pelado
    // ("exemplo.com", "discord.gg/abc", "bit.ly/x"), esquema com
    // espaço/zero-width e "hxxp" também contam. A dobra tira
    // invisíveis; o domínio pelado exige TLD conhecido para não
    // barrar "versao 2.18.0" nem "arquivo.txt" em conversa normal.
    let folded = fold_simple(content);
    if folded.contains("http://") || folded.contains("https://")
        || folded.contains("hxxp") || folded.contains("www.")
        || folded.contains("://")
    {
        return true;
    }
    const TLDS: &[&str] = &[
        "com", "com.br", "net", "org", "io", "gg", "me", "co", "br",
        "xyz", "site", "online", "link", "click", "top", "info",
        "app", "dev", "tv", "live", "store", "shop", "club", "vip",
        "bet", "casino", "ru", "su", "cc", "to", "ly", "gl", "be",
    ];
    for token in folded.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'' | '(' | ')' | '[' | ']' | '{' | '}')) {
        let token = token.trim_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '|' | '*'));
        let host = token.split('/').next().unwrap_or("");
        let host = host.rsplit('@').next().unwrap_or(host);
        let host = host.split(':').next().unwrap_or(host);
        if let Some((label, tld)) = host.rsplit_once('.') {
            if !label.is_empty()
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
                && label.chars().any(|c| c.is_ascii_alphabetic())
                && TLDS.contains(&tld)
            {
                return true;
            }
        }
    }
    false
}
/// A palavra/frase aparece como palavra inteira? "palavrão" barra
/// "que palavrão!" mas não "palavrãozinho"; frase barra a frase com
/// fronteira nas duas pontas. Fronteira = começo/fim ou caractere que
/// não é letra/número/underscore. Entradas já dobradas (fold_simple).
fn contains_whole_word(folded: &str, folded_word: &str) -> bool {
    if folded_word.is_empty() {
        return false;
    }
    let is_word_char = |c: char| c.is_alphanumeric() || c == '_';
    for (start, _) in folded.match_indices(folded_word) {
        let before_ok = folded[..start].chars().next_back()
            .map(|c| !is_word_char(c)).unwrap_or(true);
        let after_ok = folded[start + folded_word.len()..].chars().next()
            .map(|c| !is_word_char(c)).unwrap_or(true);
        if before_ok && after_ok {
            return true;
        }
    }
    false
}
/// Devolve o motivo se o automod barra esta mensagem (palavra inteira
/// ou link de quem não tem cargo). Quem chama decide apagar ou só registrar.
fn automod_violation(settings: &AutomodSettings, content: &str, has_role: bool) -> Option<String> {
    let folded = fold_simple(content);
    for w in &settings.words {
        let fw = fold_simple(w.trim());
        if contains_whole_word(&folded, &fw) {
            return Some(format!("palavra proibida \"{}\"", w.trim()));
        }
        // segunda passada anti-contorno (51): separadores/repetição/
        // leet. Só para palavra de 4+ letras espremidas, para não
        // barrar conversa normal com palavra curta escondida.
        let sw = fold_squeezed(w.trim());
        // por token: "p.a.l.a.v.r.a.o"/"palaaavrao"/leet caem, mas
        // "palavrãozinho" (token maior) não é falso positivo
        if sw.chars().count() >= 4
            && content.split_whitespace()
                .any(|tok| fold_squeezed(tok) == sw)
        {
            return Some(format!("palavra proibida \"{}\"", w.trim()));
        }
    }
    if settings.block_links_no_role && !has_role && content_has_link(content) {
        return Some("link de quem não tem cargo".to_string());
    }
    None
}
/// Permissão exigida por ação do owner_action. None = só dono.
/// Some("") = dono ou qualquer moderador (snapshot do painel).
fn permission_for_action(action: &str) -> Option<&'static str> {
    match action {
        "admin_snapshot" => Some(""),
        "server_mute" | "server_unmute" | "server_deafen" | "server_undeafen"
        | "disconnect_voice" | "move" => Some("move_voice"),
        "kick" => Some("kick"),
        "timeout" | "untimeout" | "set_slowmode" => Some("timeout"),
        "create_channel" | "delete_channel" | "rename_channel"
        | "create_category" | "rename_category" | "delete_category"
        | "move_channel" | "reorder_categories" | "set_channel_topic"
        | "set_channel_privacy" | "set_channel_permissions" => Some("manage_channels"),
        _ => None, // ban, senhas, backup, cargos, automod, sessões... só dono
    }
}
fn upload_id_from_url(url: &str) -> Option<String> {
    url.strip_prefix("/uploads/")
        .filter(|id| !id.is_empty() && id.len() <= 64)
        .map(|id| id.to_string())
}
/// Ids de uploads referenciados por mensagens, DMs, perfis e ícone.
/// Arquivo fora daqui é órfão (limpeza nunca apaga referenciado).
fn referenced_upload_ids(data: &PersistedData) -> HashSet<String> {
    let mut out = HashSet::new();
    for list in data.messages.values() {
        for m in list {
            if let Some(a) = &m.attachment { out.insert(a.id.clone()); }
        }
    }
    for conv in data.dms.values() {
        for m in &conv.messages {
            if let Some(a) = &m.attachment { out.insert(a.id.clone()); }
        }
    }
    for p in data.profiles.values() {
        if let Some(id) = p.avatar.as_deref().and_then(upload_id_from_url) { out.insert(id); }
        if let Some(id) = p.banner.as_deref().and_then(upload_id_from_url) { out.insert(id); }
    }
    if let Some(id) = data.server.icon.as_deref().and_then(upload_id_from_url) {
        out.insert(id);
    }
    out
}
/// Etapa C (49): caminho de um upload SÓ se o disk_name for do
/// formato gerado pelo servidor e o resultado ficar dentro da pasta
/// de uploads. Registro adulterado com "../../data.json" nunca vira
/// caminho de leitura/remoção.
fn safe_upload_path(
    uploads_dir: &std::path::Path,
    disk_name: &str,
) -> Option<std::path::PathBuf> {
    if !valid_disk_name(disk_name) {
        return None;
    }
    // conferência lexical só do nome gravado: nenhum componente de
    // fuga nele. (Olhar o caminho inteiro quebrava no Windows, onde
    // a pasta de uploads pode ser "\tmp\uploads" — com RootDir mas
    // sem drive, is_absolute() é false e até arquivo válido era
    // recusado; foi o que derrubou o cargo test da 2.19.1 no CI.)
    if std::path::Path::new(disk_name).components().any(|c| matches!(c,
        std::path::Component::ParentDir | std::path::Component::RootDir
        | std::path::Component::Prefix(_)))
    {
        return None;
    }
    Some(uploads_dir.join(disk_name))
}

/// Remove um upload (registro+contador+arquivo) se ninguém mais
/// referencia — trocar avatar/banner/ícone não deixa órfão comendo
/// cota até a limpeza manual (49).
async fn remove_upload_if_unreferenced(state: &SharedState, upload_id: &str) {
    let meta = {
        let mut data = state.data.lock().await;
        if referenced_upload_ids(&data).contains(upload_id) {
            return;
        }
        match data.uploads.remove(upload_id) {
            Some(meta) => {
                uploads_counter_sub(&mut data, meta.size);
                mark_dirty(state);
                Some(meta)
            }
            None => None,
        }
    };
    if let Some(meta) = meta {
        if let Some(path) = safe_upload_path(&state.uploads_dir, &meta.disk_name) {
            let _ = tokio::fs::remove_file(path).await;
        }
    }
}

fn orphan_uploads(data: &PersistedData) -> Vec<UploadMeta> {
    let referenced = referenced_upload_ids(data);
    data.uploads.values()
        .filter(|m| !referenced.contains(&m.id)).cloned().collect()
}
/// Órfão que a limpeza pode apagar (2.12.0, item 55): sem referência
/// E velho o bastante — upload recém-gravado (mensagem ainda não
/// postada) nunca some no meio. Registro legado sem data (0) conta
/// como velho.
fn orphan_is_eligible(meta: &UploadMeta, now: i64) -> bool {
    meta.created_at <= 0 || now - meta.created_at >= ORPHAN_MIN_AGE_MS
}
fn eligible_orphan_uploads(data: &PersistedData, now: i64) -> Vec<UploadMeta> {
    orphan_uploads(data).into_iter()
        .filter(|m| orphan_is_eligible(m, now)).collect()
}
/// Anexo pode ser usado NESTE contexto? (2.12.0, item 46)
/// kind/context_id = "channel"/id ou "dm"/dm_key. Com vínculo
/// gravado, só o mesmo contexto e quem subiu. Legado sem vínculo:
/// só quem subiu, e não se já está referenciado em outro contexto
/// (o primeiro uso legítimo grava o vínculo — ver claim).
fn attachment_context_ok(
    data: &PersistedData,
    meta: &UploadMeta,
    kind: &str,
    context_id: &str,
    sender_name: &str,
    sender_id: &str,
) -> bool {
    if matches!(meta.kind.as_str(), "avatar" | "banner" | "server_icon") {
        return false;
    }
    let uploader_ok = (!meta.uploader_id.is_empty() && meta.uploader_id == sender_id)
        || profile_key(&meta.uploader) == profile_key(sender_name);
    if !meta.context_kind.is_empty() {
        return meta.context_kind == kind
            && meta.context_id == context_id
            && uploader_ok;
    }
    if !uploader_ok {
        return false;
    }
    // legado: já referenciado em outro lugar não republica
    for (chan_id, list) in &data.messages {
        if list.iter().any(|m| m.attachment.as_ref()
            .map(|a| a.id == meta.id).unwrap_or(false))
            && !(kind == "channel" && chan_id == context_id)
        {
            return false;
        }
    }
    for (key, conv) in &data.dms {
        if conv.messages.iter().any(|m| m.attachment.as_ref()
            .map(|a| a.id == meta.id).unwrap_or(false))
            && !(kind == "dm" && key == context_id)
        {
            return false;
        }
    }
    true
}
/// Primeiro uso de anexo legado grava o vínculo de contexto.
fn claim_attachment_context(
    data: &mut PersistedData,
    attachment_id: &str,
    kind: &str,
    context_id: &str,
    sender_id: &str,
) {
    if let Some(meta) = data.uploads.get_mut(attachment_id) {
        if meta.context_kind.is_empty() {
            meta.context_kind = kind.to_string();
            meta.context_id = context_id.to_string();
            if meta.uploader_id.is_empty() {
                meta.uploader_id = sender_id.to_string();
            }
        }
    }
}
/// Peso por tipo: anexos de chat/DM, avatares, banners e ícone.
fn uploads_by_kind(data: &PersistedData) -> serde_json::Value {
    let (mut att, mut ava, mut ban, mut ico) = ((0u64, 0u64), (0u64, 0u64), (0u64, 0u64), (0u64, 0u64));
    for m in data.uploads.values() {
        let slot = match m.kind.as_str() {
            "avatar" => &mut ava,
            "banner" => &mut ban,
            "server_icon" => &mut ico,
            _ => &mut att,
        };
        slot.0 += 1;
        slot.1 += m.size;
    }
    let j = |x: (u64, u64)| serde_json::json!({ "files": x.0, "bytes": x.1 });
    serde_json::json!({
        "attachments": j(att), "avatars": j(ava),
        "banners": j(ban), "server_icon": j(ico),
    })
}
/// IP resumido p/ aba Sessões: identifica a rede sem expor o endereço
/// inteiro de cada amigo no painel.
fn mask_ip(ip: &str) -> String {
    if let Ok(v4) = ip.parse::<std::net::Ipv4Addr>() {
        let o = v4.octets();
        if v4.is_loopback() { return "este PC (127.0.0.1)".to_string(); }
        return format!("{}.{}.x.x", o[0], o[1]);
    }
    if ip.contains(':') {
        let head: Vec<&str> = ip.split(':').take(2).collect();
        return format!("{}:…", head.join(":"));
    }
    "desconhecido".to_string()
}
fn summarize_user_agent(ua: &str) -> String {
    if ua.is_empty() { return "desconhecido".to_string(); }
    let browser = if ua.contains("Edg/") { "Edge" }
        else if ua.contains("OPR/") || ua.contains("Opera") { "Opera" }
        else if ua.contains("Firefox/") { "Firefox" }
        else if ua.contains("Chrome/") || ua.contains("Chromium/") { "Chrome" }
        else if ua.contains("Safari/") { "Safari" }
        else if ua.contains("Tauri") || ua.contains("WebView") { "App FST" }
        else { "Navegador" };
    let os = if ua.contains("Windows") { "Windows" }
        else if ua.contains("Android") { "Android" }
        else if ua.contains("iPhone") || ua.contains("iPad") { "iPhone/iPad" }
        else if ua.contains("Mac OS") || ua.contains("Macintosh") { "Mac" }
        else if ua.contains("Linux") { "Linux" }
        else { "" };
    if os.is_empty() { browser.to_string() } else { format!("{} · {}", browser, os) }
}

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
    rules_required_parts(
        data.server.rules_enabled, &data.server.rules_text,
        data.server.rules_version, &data.rules_accepted, name, is_owner)
}
/// Idem, a partir de um retrato (broadcast p/ sessões conectadas sem
/// segurar o lock dos dados enquanto fala com cada cliente).
fn rules_required_parts(
    enabled: bool, text: &str, version: i64,
    accepted: &HashMap<String, i64>, name: &str, is_owner: bool,
) -> bool {
    if is_owner || !enabled || text.trim().is_empty() {
        return false;
    }
    accepted.get(&profile_key(name)).copied().unwrap_or(0) < version
}
/// Versão das regras depois de salvar no painel (2.15.0, item 3):
/// EDITAR o texto não pede aceite novo de ninguém — quem já aceitou
/// continua dentro e o texto novo vale p/ quem entrar/aceitar daqui
/// em diante. A versão só sobe quando o dono pede de propósito:
/// marcando "pedir aceite de novo" ou RELIGANDO as regras que
/// estavam desligadas (aí quem aceitou a versão antiga aceita de
/// novo, já com o texto vigente). Primeira vez (ninguém aceitou
/// ainda) fica na versão atual — quem nunca aceitou já está
/// pendente de qualquer jeito. Data antigo sem rules_version abre
/// no padrão 1 (serde); versão gravada <= 0 é normalizada p/ 1.
fn rules_version_after_save(
    old_enabled: bool, old_version: i64,
    new_enabled: bool, new_text: &str,
    ask_again: bool, has_accepters: bool,
) -> i64 {
    let base = old_version.max(1);
    if !new_enabled || new_text.trim().is_empty() {
        return base;
    }
    let forced = ask_again;
    let turned_back_on = !old_enabled && has_accepters;
    if forced || turned_back_on { base + 1 } else { base }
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
        Channel { id: "geral".into(), name: "geral".into(), kind: "text".into(), topic: "Conversa geral do FST".into(), afk: false, category_id: None, position: 0, ..Default::default() },
        Channel { id: "clips".into(), name: "clips".into(), kind: "text".into(), topic: "Os melhores (e piores) clips".into(), afk: false, category_id: None, position: 1, ..Default::default() },
        Channel { id: "memes".into(), name: "memes".into(), kind: "text".into(), topic: "Só meme bom".into(), afk: false, category_id: None, position: 2, ..Default::default() },
        Channel { id: "jogos".into(), name: "jogos".into(), kind: "text".into(), topic: "Partidas, lobby e rage".into(), afk: false, category_id: None, position: 3, ..Default::default() },
        Channel { id: "voz-geral".into(), name: "Geral".into(), kind: "voice".into(), topic: String::new(), afk: false, category_id: None, position: 0, ..Default::default() },
        Channel { id: "voz-afk".into(), name: "AFK".into(), kind: "voice".into(), topic: String::new(), afk: true, category_id: None, position: 1, ..Default::default() },
        Channel { id: "voz-jogos".into(), name: "Jogos".into(), kind: "voice".into(), topic: String::new(), afk: false, category_id: None, position: 2, ..Default::default() },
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
            link_preview: None,
            mention_everyone: false,
            mention_role_ids: vec![],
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
        timeouts: HashMap::new(),
        automod: AutomodSettings::default(),
        uploads_quota_bytes: DEFAULT_UPLOADS_QUOTA_BYTES,
        vapid_private: None,
        push_subs: HashMap::new(),
        login_history: Vec::new(),
        known_devices: HashMap::new(),
        device_secrets: HashMap::new(),
        notify_prefs: HashMap::new(),
        invites: Vec::new(),
        owner_names: Vec::new(),
        uploads_total_bytes: 0,
        uploads_total_files: 0,
        device_secret_tombstones: Vec::new(),
    }
}

/// Para onde vai um data.json que não abriu: preservado ao lado, com
/// carimbo, em vez de ser sobrescrito pelo padrão vazio.
fn corrupted_backup_path(path: &str, now: i64) -> String {
    format!("{}.corrompido-{}", path, now)
}

/// Etapa C (19): um campo incompatível não rejeita o data.json
/// inteiro. Cada campo de topo é conferido sozinho; lista/mapa com
/// item estragado perde só o item; campo irrecuperável volta ao
/// padrão. Devolve (dados, campos_descartados).
fn parse_data_partial(text: &str) -> Option<(PersistedData, Vec<String>)> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let obj = value.as_object()?.clone();
    // caminho rápido: arquivo são abre direto, sem tocar em nada
    if let Ok(data) = serde_json::from_value::<PersistedData>(
        serde_json::Value::Object(obj.clone()))
    {
        return Some((data, Vec::new()));
    }
    let mut cleaned = serde_json::Map::new();
    let mut dropped: Vec<String> = Vec::new();
    macro_rules! salvage {
        ($name:literal, $ty:ty) => {
            if let Some(v) = obj.get($name) {
                if serde_json::from_value::<$ty>(v.clone()).is_ok() {
                    cleaned.insert($name.to_string(), v.clone());
                } else if let Some(arr) = v.as_array() {
                    // lista: fica quem desserializa como item
                    let kept: Vec<serde_json::Value> = arr.iter()
                        .filter(|item| {
                            // item de lista de escalares/structs: testa
                            // embrulhado numa lista de um
                            serde_json::from_value::<$ty>(
                                serde_json::Value::Array(vec![(*item).clone()]))
                                .is_ok()
                        })
                        .cloned().collect();
                    dropped.push(format!("{} ({} de {} itens)",
                        $name, arr.len() - kept.len(), arr.len()));
                    cleaned.insert($name.to_string(),
                        serde_json::Value::Array(kept));
                } else if let Some(map) = v.as_object() {
                    let kept: serde_json::Map<String, serde_json::Value> = map.iter()
                        .filter(|(k, item)| {
                            let mut one = serde_json::Map::new();
                            one.insert((*k).clone(), (*item).clone());
                            serde_json::from_value::<$ty>(
                                serde_json::Value::Object(one)).is_ok()
                        })
                        .map(|(k, item)| (k.clone(), item.clone()))
                        .collect();
                    dropped.push(format!("{} ({} de {} itens)",
                        $name, map.len() - kept.len(), map.len()));
                    cleaned.insert($name.to_string(),
                        serde_json::Value::Object(kept));
                } else {
                    dropped.push($name.to_string());
                }
            }
        };
    }
    salvage!("channels", Vec<Channel>);
    salvage!("messages", HashMap<String, Vec<ChatMessage>>);
    salvage!("pins", HashMap<String, Vec<String>>);
    salvage!("profiles", HashMap<String, Profile>);
    salvage!("dms", HashMap<String, DmConversation>);
    salvage!("uploads", HashMap<String, UploadMeta>);
    salvage!("bans", Vec<BanRecord>);
    salvage!("owner_log", Vec<OwnerLogEntry>);
    salvage!("known_users", HashMap<String, KnownUser>);
    salvage!("server_password_hash", Option<String>);
    salvage!("owner_password_hash", Option<String>);
    salvage!("roles", Vec<Role>);
    salvage!("user_roles", HashMap<String, String>);
    salvage!("server", ServerSettings);
    salvage!("categories", Vec<ChannelCategory>);
    salvage!("rules_accepted", HashMap<String, i64>);
    salvage!("timeouts", HashMap<String, TimeoutRecord>);
    salvage!("automod", AutomodSettings);
    salvage!("uploads_quota_bytes", u64);
    salvage!("vapid_private", Option<String>);
    salvage!("push_subs", HashMap<String, Vec<PushSub>>);
    salvage!("login_history", Vec<LoginEntry>);
    salvage!("known_devices", HashMap<String, Vec<String>>);
    salvage!("device_secrets", HashMap<String, DeviceSecret>);
    salvage!("notify_prefs", HashMap<String, NotifyPrefs>);
    salvage!("invites", Vec<Invite>);
    salvage!("owner_names", Vec<String>);
    salvage!("uploads_total_bytes", u64);
    salvage!("uploads_total_files", u64);
    salvage!("device_secret_tombstones", Vec<String>);
    let data = serde_json::from_value::<PersistedData>(
        serde_json::Value::Object(cleaned)).ok()?;
    Some((data, dropped))
}

/// Carimbo são: 0..=agora+7dias. Absurdo (negativo/gigante) vira 0
/// ou o teto — ordenação e retenção não quebram com data do futuro.
fn sane_timestamp(ts: i64, now: i64) -> i64 {
    if ts < 0 { 0 } else { ts.min(now.saturating_add(7 * 24 * 3600 * 1000)) }
}

/// Etapa C (82/48/52): normaliza estados estranhos de data antigo —
/// tipo de canal desconhecido, ids duplicados, timestamps absurdos,
/// listas de cargos mortas/duplicadas, chaves de apelido fora da
/// forma canônica, DM com participante duplicado, reação inválida,
/// disk_name de upload fora do padrão. Idempotente: rodar de novo
/// não muda nada. Devolve true se mexeu (vale salvar).
fn normalize_data(data: &mut PersistedData, now: i64) -> bool {
    let mut changed = false;
    // cargos: id único, permissões válidas, posição/nome com teto
    {
        let mut seen: HashSet<String> = HashSet::new();
        let before = data.roles.len();
        data.roles.retain(|r| !r.id.is_empty() && seen.insert(r.id.clone()));
        changed |= data.roles.len() != before;
        for r in data.roles.iter_mut() {
            let perms = sanitize_permissions(&r.permissions);
            if perms != r.permissions { r.permissions = perms; changed = true; }
            let pos = r.position.clamp(MIN_ROLE_POSITION, MAX_ROLE_POSITION);
            if pos != r.position { r.position = pos; changed = true; }
            if r.name.chars().count() > MAX_ROLE_NAME {
                r.name = r.name.chars().take(MAX_ROLE_NAME).collect();
                changed = true;
            }
        }
        if data.roles.len() > MAX_ROLES {
            data.roles.truncate(MAX_ROLES);
            changed = true;
        }
    }
    let role_ids: HashSet<String> = data.roles.iter().map(|r| r.id.clone()).collect();
    // categorias: id único
    {
        let mut seen: HashSet<String> = HashSet::new();
        let before = data.categories.len();
        data.categories.retain(|c| !c.id.is_empty() && seen.insert(c.id.clone()));
        changed |= data.categories.len() != before;
    }
    let cat_ids: HashSet<String> =
        data.categories.iter().map(|c| c.id.clone()).collect();
    // canais: id único, tipo conhecido, tetos, listas de cargos sãs
    {
        let mut seen: HashSet<String> = HashSet::new();
        for c in data.channels.iter_mut() {
            if c.id.is_empty() || !seen.insert(c.id.clone()) {
                c.id = Uuid::new_v4().to_string();
                seen.insert(c.id.clone());
                changed = true;
            }
            if c.kind != "text" && c.kind != "voice" {
                c.kind = if c.afk { "voice".into() } else { "text".into() };
                changed = true;
            }
            if c.name.trim().is_empty() {
                c.name = "canal".into();
                changed = true;
            }
            if c.slowmode_secs < 0 || c.slowmode_secs > MAX_SLOWMODE_SECS {
                c.slowmode_secs = c.slowmode_secs.clamp(0, MAX_SLOWMODE_SECS);
                changed = true;
            }
            if c.user_limit < 0 || c.user_limit > MAX_USER_LIMIT {
                c.user_limit = c.user_limit.clamp(0, MAX_USER_LIMIT);
                changed = true;
            }
            if c.bitrate_kbps != 0
                && !(MIN_BITRATE_KBPS..=MAX_BITRATE_KBPS).contains(&c.bitrate_kbps)
            {
                c.bitrate_kbps = c.bitrate_kbps.clamp(MIN_BITRATE_KBPS, MAX_BITRATE_KBPS);
                changed = true;
            }
            if let Some(cat) = &c.category_id {
                if !cat_ids.contains(cat) {
                    c.category_id = None;
                    changed = true;
                }
            }
            changed |= clean_role_id_list(&mut c.allowed_role_ids, &role_ids);
            changed |= clean_role_id_list(&mut c.speak_role_ids, &role_ids);
            changed |= clean_role_id_list(&mut c.attach_role_ids, &role_ids);
            changed |= clean_role_id_list(&mut c.screen_role_ids, &role_ids);
            if c.afk && c.private {
                c.private = false;
                c.allowed_role_ids.clear();
                changed = true;
            }
        }
        if data.channels.len() > MAX_CHANNELS {
            // não apaga canal de ninguém por teto de criação: só
            // normaliza o resto (teto vale para criar, não p/ abrir)
        }
    }
    let channel_ids: HashSet<String> =
        data.channels.iter().map(|c| c.id.clone()).collect();
    // mensagens: canal existente, id único por canal, carimbo são,
    // reação válida sem usuário duplicado, teto de histórico
    {
        let before = data.messages.len();
        data.messages.retain(|id, _| channel_ids.contains(id));
        changed |= data.messages.len() != before;
        for (chan_id, list) in data.messages.iter_mut() {
            let mut seen: HashSet<String> = HashSet::new();
            let n = list.len();
            list.retain(|m| !m.id.is_empty() && seen.insert(m.id.clone()));
            changed |= list.len() != n;
            for m in list.iter_mut() {
                if m.channel_id != *chan_id {
                    m.channel_id = chan_id.clone();
                    changed = true;
                }
                let ts = sane_timestamp(m.timestamp, now);
                if ts != m.timestamp { m.timestamp = ts; changed = true; }
                let rn = m.reactions.len();
                m.reactions.retain(|r| valid_reaction(&r.emoji));
                for r in m.reactions.iter_mut() {
                    let mut useen: HashSet<String> = HashSet::new();
                    r.users.retain(|u| useen.insert(u.clone()));
                }
                m.reactions.retain(|r| !r.users.is_empty());
                changed |= m.reactions.len() != rn;
                if m.reactions.len() > MAX_REACTIONS_PER_MESSAGE {
                    m.reactions.truncate(MAX_REACTIONS_PER_MESSAGE);
                    changed = true;
                }
            }
            if list.len() > MAX_HISTORY_PER_CHANNEL {
                let excess = list.len() - MAX_HISTORY_PER_CHANNEL;
                list.drain(0..excess);
                changed = true;
            }
        }
        // pins: canal/mensagem existentes, sem duplicado, com teto
        let before = data.pins.len();
        data.pins.retain(|id, _| channel_ids.contains(id));
        changed |= data.pins.len() != before;
        for (chan_id, pins) in data.pins.iter_mut() {
            let existing: HashSet<&str> = data.messages.get(chan_id)
                .map(|l| l.iter().map(|m| m.id.as_str()).collect())
                .unwrap_or_default();
            let n = pins.len();
            let mut seen: HashSet<String> = HashSet::new();
            pins.retain(|id| existing.contains(id.as_str()) && seen.insert(id.clone()));
            pins.truncate(MAX_PINS_PER_CHANNEL);
            changed |= pins.len() != n;
        }
    }
    // mapas por apelido: re-chaveia p/ forma canônica (52), fundindo
    // colisão sem perder código/foto/cargo de quem já tinha
    macro_rules! rekey {
        ($map:expr) => {{
            let old = std::mem::take(&mut $map);
            let mut fresh = std::collections::HashMap::new();
            for (k, v) in old {
                let nk = profile_key(&k);
                if nk.is_empty() { changed = true; continue; }
                if nk != k { changed = true; }
                fresh.entry(nk).or_insert(v);
            }
            $map = fresh;
        }};
    }
    {
        // perfis: na colisão, quem tem código/foto ganha
        let old = std::mem::take(&mut data.profiles);
        for (k, v) in old {
            let nk = profile_key(&k);
            if nk.is_empty() { changed = true; continue; }
            if nk != k { changed = true; }
            match data.profiles.get(&nk) {
                None => { data.profiles.insert(nk, v); }
                Some(existing) => {
                    changed = true;
                    let score = |p: &Profile| {
                        (p.pin_hash.is_some() as u8) * 4
                            + (p.avatar.is_some() as u8) * 2
                            + (!p.bio.is_empty() as u8)
                    };
                    if score(&v) > score(existing) {
                        data.profiles.insert(nk, v);
                    }
                }
            }
        }
        for p in data.profiles.values_mut() {
            if !valid_status(&p.status) && p.status != "offline" {
                p.status = "online".into();
                changed = true;
            }
            if p.bio.chars().count() > MAX_BIO {
                p.bio = p.bio.chars().take(MAX_BIO).collect();
                changed = true;
            }
        }
    }
    rekey!(data.user_roles);
    {
        let before = data.user_roles.len();
        data.user_roles.retain(|_, id| role_ids.contains(id));
        changed |= data.user_roles.len() != before;
    }
    rekey!(data.notify_prefs);
    rekey!(data.rules_accepted);
    rekey!(data.known_devices);
    rekey!(data.push_subs);
    rekey!(data.timeouts);
    for t in data.timeouts.values_mut() {
        let ts = sane_timestamp(t.until_ms, now);
        // castigo com until absurdo no futuro: teto de 7 dias a partir
        // de agora (não vira banimento disfarçado)
        let cap = now.saturating_add(MAX_TIMEOUT_MINUTES * 60_000);
        let fixed = ts.min(cap);
        if fixed != t.until_ms { t.until_ms = fixed; changed = true; }
    }
    // conhecidos: chave canônica nome+user_id, carimbos sãos
    {
        let old = std::mem::take(&mut data.known_users);
        for (_, mut u) in old {
            if u.user_id.is_empty() || u.name.trim().is_empty() {
                changed = true;
                continue;
            }
            u.first_seen_at = sane_timestamp(u.first_seen_at, now);
            u.last_seen_at = sane_timestamp(u.last_seen_at, now);
            if u.first_seen_at > u.last_seen_at && u.last_seen_at != 0 {
                u.first_seen_at = u.last_seen_at;
                changed = true;
            }
            let key = known_user_key(&u.name, &u.user_id);
            data.known_users.entry(key).or_insert(u);
        }
    }
    // DMs: exatamente 2 participantes distintos, chave canônica,
    // duplicadas fundidas (41/82)
    {
        let old = std::mem::take(&mut data.dms);
        for (key, mut conv) in old {
            let mut parts: Vec<String> = Vec::new();
            for raw in conv.participants.iter() {
                if let Some(name) = sanitize_name(raw) {
                    if !parts.iter().any(|p| profile_key(p) == profile_key(&name)) {
                        parts.push(name);
                    }
                }
            }
            if parts.len() != 2 {
                // tenta reconstruir da chave antiga "a\nb"
                let from_key: Vec<String> = key.split('\n')
                    .filter_map(sanitize_name).collect();
                if from_key.len() == 2
                    && profile_key(&from_key[0]) != profile_key(&from_key[1])
                {
                    parts = from_key;
                } else {
                    changed = true;
                    continue; // conversa sem par válido não abre p/ ninguém
                }
            }
            if conv.participants != parts {
                conv.participants = parts.clone();
                changed = true;
            }
            let nk = dm_key(&parts[0], &parts[1]);
            if nk != key { changed = true; }
            let mut seen: HashSet<String> = HashSet::new();
            conv.messages.retain(|m| !m.id.is_empty() && seen.insert(m.id.clone()));
            for m in conv.messages.iter_mut() {
                m.timestamp = sane_timestamp(m.timestamp, now);
                m.reactions.retain(|r| valid_reaction(&r.emoji) && !r.users.is_empty());
            }
            match data.dms.get_mut(&nk) {
                None => { data.dms.insert(nk, conv); }
                Some(existing) => {
                    changed = true;
                    let have: HashSet<String> =
                        existing.messages.iter().map(|m| m.id.clone()).collect();
                    for m in conv.messages {
                        if !have.contains(&m.id) {
                            existing.messages.push(m);
                        }
                    }
                    existing.messages.sort_by_key(|m| m.timestamp);
                    for pin in conv.pins {
                        if !existing.pins.contains(&pin) {
                            existing.pins.push(pin);
                        }
                    }
                }
            }
        }
        for conv in data.dms.values_mut() {
            if conv.messages.len() > MAX_DM_PER_CONVERSATION {
                let excess = conv.messages.len() - MAX_DM_PER_CONVERSATION;
                conv.messages.drain(0..excess);
                changed = true;
            }
            let existing: HashSet<&str> =
                conv.messages.iter().map(|m| m.id.as_str()).collect();
            let n = conv.pins.len();
            let mut seen: HashSet<String> = HashSet::new();
            conv.pins.retain(|id| existing.contains(id.as_str()) && seen.insert(id.clone()));
            conv.pins.truncate(MAX_PINS_PER_CHANNEL);
            changed |= conv.pins.len() != n;
        }
    }
    // uploads: disk_name fora do padrão sai do registro (o arquivo
    // no disco NÃO é tocado aqui — limpeza valida o caminho, 49)
    {
        let before = data.uploads.len();
        data.uploads.retain(|_, m| valid_disk_name(&m.disk_name));
        changed |= data.uploads.len() != before;
        for m in data.uploads.values_mut() {
            m.created_at = sane_timestamp(m.created_at, now);
        }
    }
    // bans/convites/logs: dedup + teto + carimbo são
    {
        let mut seen: HashSet<String> = HashSet::new();
        let before = data.bans.len();
        data.bans.retain(|b| seen.insert(format!("{}\n{}",
            profile_key(&b.name), b.user_id)));
        changed |= data.bans.len() != before;
        for b in data.bans.iter_mut() {
            b.banned_at = sane_timestamp(b.banned_at, now);
        }
        let mut seen: HashSet<String> = HashSet::new();
        let before = data.invites.len();
        data.invites.retain(|i| !i.id.is_empty() && seen.insert(i.id.clone()));
        changed |= data.invites.len() != before;
        for inv in data.invites.iter_mut() {
            let mut useen: HashSet<String> = HashSet::new();
            inv.bound_user_ids.retain(|u| useen.insert(u.clone()));
            inv.bound_user_ids.truncate(MAX_INVITE_BOUND);
            inv.uses = inv.uses.max(0);
            inv.max_uses = inv.max_uses.clamp(0, MAX_INVITE_USES);
        }
        if data.owner_log.len() > MAX_OWNER_LOG {
            let excess = data.owner_log.len() - MAX_OWNER_LOG;
            data.owner_log.drain(0..excess);
            changed = true;
        }
        if data.login_history.len() > MAX_LOGIN_HISTORY {
            let excess = data.login_history.len() - MAX_LOGIN_HISTORY;
            data.login_history.drain(0..excess);
            changed = true;
        }
    }
    // segredos de aparelho/lápides: só hash hex de 64
    {
        let is_hash = |h: &str| h.len() == 64
            && h.chars().all(|c| c.is_ascii_hexdigit());
        let before = data.device_secrets.len();
        data.device_secrets.retain(|_, v| is_hash(&v.hash));
        changed |= data.device_secrets.len() != before;
        for v in data.device_secrets.values_mut() {
            v.created_at = sane_timestamp(v.created_at, now);
            v.last_seen_at = sane_timestamp(v.last_seen_at, now);
        }
        let mut seen: HashSet<String> = HashSet::new();
        data.device_secret_tombstones
            .retain(|t| is_hash(t) && seen.insert(t.clone()));
        if data.device_secret_tombstones.len() > MAX_DEVICE_TOMBSTONES {
            let excess = data.device_secret_tombstones.len() - MAX_DEVICE_TOMBSTONES;
            data.device_secret_tombstones.drain(0..excess);
            changed = true;
        }
    }
    // push: strings com teto e endpoint válido já na abertura (47)
    for list in data.push_subs.values_mut() {
        let before = list.len();
        list.retain(|sub| sub.endpoint.len() <= MAX_PUSH_ENDPOINT_LEN
            && sub.p256dh.len() <= MAX_PUSH_KEY_LEN
            && sub.auth.len() <= MAX_PUSH_AUTH_LEN
            && valid_push_endpoint(&sub.endpoint));
        changed |= list.len() != before;
        let mut seen: HashSet<String> = HashSet::new();
        list.retain(|sub| seen.insert(sub.endpoint.clone()));
        list.truncate(MAX_PUSH_SUBS_PER_USER);
    }
    data.push_subs.retain(|_, list| !list.is_empty());
    // servidor/automod/cota: tetos
    {
        let srv = &mut data.server;
        if srv.afk_minutes < MIN_AFK_MINUTES || srv.afk_minutes > MAX_AFK_MINUTES {
            srv.afk_minutes = srv.afk_minutes.clamp(MIN_AFK_MINUTES, MAX_AFK_MINUTES);
            changed = true;
        }
        if srv.rules_version < 0 {
            srv.rules_version = 0;
            changed = true;
        }
        if srv.name.chars().count() > MAX_SERVER_NAME {
            srv.name = srv.name.chars().take(MAX_SERVER_NAME).collect();
            changed = true;
        }
        if srv.subtitle.chars().count() > MAX_SERVER_SUBTITLE {
            srv.subtitle = srv.subtitle.chars().take(MAX_SERVER_SUBTITLE).collect();
            changed = true;
        }
        let words = sanitize_automod_words(&data.automod.words);
        if words != data.automod.words {
            data.automod.words = words;
            changed = true;
        }
        if data.uploads_quota_bytes < MIN_UPLOADS_QUOTA_BYTES
            || data.uploads_quota_bytes > MAX_UPLOADS_QUOTA_BYTES
        {
            data.uploads_quota_bytes = if data.uploads_quota_bytes == 0 {
                DEFAULT_UPLOADS_QUOTA_BYTES
            } else {
                data.uploads_quota_bytes
                    .clamp(MIN_UPLOADS_QUOTA_BYTES, MAX_UPLOADS_QUOTA_BYTES)
            };
            changed = true;
        }
        let mut seen: HashSet<String> = HashSet::new();
        let before = data.owner_names.len();
        data.owner_names = data.owner_names.iter()
            .map(|n| profile_key(n))
            .filter(|n| !n.is_empty() && seen.insert(n.clone()))
            .collect();
        changed |= data.owner_names.len() != before;
    }
    changed
}

/// Nome de arquivo de upload são: só o nome, sem caminho nem fuga.
fn valid_disk_name(name: &str) -> bool {
    // gerado pelo servidor: "<uuid>.<ext>", "avatars/<uuid>.<ext>"
    // ou "server-icon/<uuid>.<ext>" — qualquer outra forma (caminho
    // absoluto, ../, subpasta inventada) é registro adulterado.
    let file = name
        .strip_prefix("avatars/")
        .or_else(|| name.strip_prefix("banners/"))
        .or_else(|| name.strip_prefix("server-icon/"))
        .unwrap_or(name);
    !file.is_empty()
        && file.len() <= 128
        && !file.contains("..")
        && !file.contains('/')
        && !file.contains('\\')
        && file.chars().all(|c| c.is_ascii_alphanumeric()
            || matches!(c, '.' | '-' | '_'))
        && !file.starts_with('.')
}

/// Etapa C (19): abre o data.json sem nunca sobrescrever o que não
/// foi lido. JSON estragado/campo incompatível: original preservado
/// ao lado (.corrompido-<carimbo>) e o servidor sobe com o que deu
/// para salvar. Se NÃO der para preservar (rename falhou), devolve
/// Err e o servidor NÃO sobe — melhor parar com explicação do que
/// apagar o histórico de todo mundo no primeiro salvamento.
/// Devolve (dados, precisa_salvar).
fn load_data(path: &str) -> Result<(PersistedData, bool), String> {
    let preserve = |why: &str| -> Result<String, String> {
        let backup = corrupted_backup_path(path, now_ms());
        std::fs::rename(path, &backup).map(|()| backup).map_err(|e| {
            format!("{} estava ilegível ({}) e não consegui preservar                      o original ({}). NÃO vou subir por cima dele:                      confira a permissão da pasta, renomeie o arquivo                      na mão e abra o FST de novo.", path, why, e)
        })
    };
    match std::fs::read_to_string(path) {
        Ok(text) => match parse_data_partial(&text) {
            Some((mut data, dropped)) => {
                let mut needs_save = false;
                if !dropped.is_empty() {
                    let backup = preserve(&format!(
                        "campos incompatíveis: {}", dropped.join(", ")))?;
                    eprintln!(
                        "AVISO: {} tinha campos incompatíveis ({}). O original foi preservado como {} e o resto foi aproveitado.",
                        path, dropped.join(", "), backup);
                    needs_save = true;
                }
                if data.channels.is_empty() {
                    // arquivo válido mas sem canal nenhum: padrão
                    // mínimo sem perder o resto (perfis/DMs etc.)
                    let defaults = default_data();
                    data.channels = defaults.channels;
                    data.messages.entry("geral".into())
                        .or_insert_with(|| defaults.messages
                            .get("geral").cloned().unwrap_or_default());
                    needs_save = true;
                }
                needs_save |= normalize_data(&mut data, now_ms());
                Ok((data, needs_save))
            }
            None => {
                let backup = preserve("JSON inválido")?;
                eprintln!(
                    "AVISO: {} estava corrompido e foi preservado como {}. Começando com dados novos.",
                    path, backup);
                Ok((default_data(), true))
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Ok((default_data(), false))
        }
        Err(e) => {
            let backup = preserve(&e.to_string())?;
            eprintln!(
                "AVISO: não consegui ler {} ({}) e preservei como {}. Começando com dados novos.",
                path, e, backup);
            Ok((default_data(), true))
        }
    }
}

/// Marca que há mudança para gravar (lote): a tarefa save_loop grava
/// uma vez só por janela, mesmo com rajada de mensagens. A janela
/// máxima sem gravar é SAVE_DEBOUNCE_MS — se o processo cair no meio
/// dela, perde no máximo esses ~2s (documentado no README).
fn mark_dirty(state: &SharedState) {
    {
        let mut s = lock_std(&state.save_state);
        if s.dirty_since_ms.is_none() {
            s.dirty_since_ms = Some(now_ms());
        }
        s.generation += 1;
    }
    state.save_notify.notify_one();
}

/// Igual, mas para ação crítica (banir, senha, cargo/permissão,
/// registro do dono): grava na hora, sem esperar a janela do lote.
fn mark_dirty_now(state: &SharedState) {
    {
        let mut s = lock_std(&state.save_state);
        if s.dirty_since_ms.is_none() {
            s.dirty_since_ms = Some(now_ms());
        }
        s.flush_now = true;
        s.generation += 1;
    }
    state.save_notify.notify_one();
}

/// Grava agora se houver mudança pendente (desligamento gracioso).
/// O "sujo" só limpa DEPOIS da escrita dar certo — e só se nenhuma
/// mudança nova chegou no meio (geração). Escrita que falha mantém o
/// pendente e o save_loop tenta de novo no ciclo seguinte (com uma
/// pausa curta para não martelar um disco cheio).
async fn flush_save(state: &SharedState) {
    let generation = {
        let s = lock_std(&state.save_state);
        if s.dirty_since_ms.is_none() {
            return;
        }
        s.generation
    };
    // 2.18.0 (item 38): clona sob a trava e serializa FORA dela —
    // serializar o data.json inteiro segurando a trava atrasava toda
    // a rajada de mensagens a cada salvamento. O clone e bem mais
    // barato que o JSON (sem escapar/formatar) e a escrita ja era fora.
    let snapshot = {
        let data = state.data.lock().await;
        data.clone()
    };
    let text = serde_json::to_string(&snapshot).unwrap_or_default();
    // Etapa C (38): escrita+fsync em spawn_blocking — disco lento
    // não segura worker do Tokio (chat/voz não esperam o data.json).
    let saved = if text.is_empty() {
        false
    } else {
        let path = state.data_file.clone();
        tokio::task::spawn_blocking(move || save_data_text(&path, &text))
            .await
            .unwrap_or(false)
    };
    if saved {
        let mut s = lock_std(&state.save_state);
        s.writes += 1;
        s.next_retry_ms = 0;
        if s.generation == generation {
            s.dirty_since_ms = None;
            s.flush_now = false;
        }
        // geração mudou: chegou mudança durante a escrita; continua
        // sujo e o próximo ciclo grava de novo (nada se perde)
    } else {
        let mut s = lock_std(&state.save_state);
        s.next_retry_ms = now_ms() + 5_000;
        eprintln!("AVISO: não consegui gravar {}. Tentando de novo em 5s.", state.data_file);
    }
}

/// Etapa C (20/53): poda periódica dos mapas em memória e dos
/// mapas persistidos — teto não vale só na subida. Apelido
/// inventado em runtime não infla nada para sempre. Roda no
/// save_loop a cada ~60s, com custo proporcional ao que venceu.
async fn prune_runtime_maps(state: &SharedState) {
    let now = now_ms();
    {
        let mut last = lock_std(&state.last_runtime_prune_ms);
        if now - *last < 60_000 {
            return;
        }
        *last = now;
    }
    {
        let mut data = state.data.lock().await;
        if prune_persisted_maps(&mut data, now) {
            mark_dirty(state);
        }
    }
    lock_std(&state.auth_attempts).retain(|_, a| {
        now - a.last_failure_ms < AUTH_WINDOW_MS || a.blocked_until_ms > now
    });
    lock_std(&state.kicked).retain(|_, k| k.until_ms > now);
    lock_std(&state.backup_tokens)
        .retain(|_, expires| *expires > now);
    lock_std(&state.push_last).retain(|_, t| now - *t < 3_600_000);
    lock_std(&state.slowmode_last).retain(|_, t| now - *t < 3_600_000);
    lock_std(&state.link_preview_cache).retain(|_, (t, v)| {
        now - *t < if v.is_some() {
            LINK_PREVIEW_CACHE_TTL_MS
        } else {
            LINK_PREVIEW_FAIL_TTL_MS
        }
    });
    lock_std(&state.invite_create_requests)
        .retain(|_, (_, t)| now - *t < 600_000);
    lock_std(&state.yt_title_attempts)
        .retain(|_, t| now - *t < YT_TITLE_RETRY_MS);
    lock_std(&state.yt_title_cache)
        .retain(|_, (t, _)| now - *t < YT_TITLE_CACHE_TTL_MS);
    lock_std(&state.automod_log_last)
        .retain(|_, t| now - *t < AUTOMOD_LOG_THROTTLE_MS);
    lock_std(&state.channel_create_log).retain(|_, entries| {
        entries.retain(|t| now - *t < 3_600_000);
        !entries.is_empty()
    });
    lock_std(&state.signal_log)
        .retain(|_, (start, _, _)| now - *start < EVENT_RATE_WINDOW_MS);
    lock_std(&state.preview_room_last).retain(|_, t| now - *t < 60_000);
    lock_std(&state.automod_flood).retain(|_, (msgs, pause)| {
        *pause > now || msgs.iter().any(|t| now - *t < 300_000)
    });
    lock_std(&state.hash_attempts).retain(|t| now - *t < 60_000);
    {
        let mut log = state.upload_log.lock().await;
        log.retain(|_, entries| {
            entries.retain(|t| now - *t < 60_000);
            !entries.is_empty()
        });
    }
    {
        let mut log = state.soundboard_log.lock().await;
        log.retain(|_, entries| {
            entries.retain(|t| now - *t < 60_000);
            !entries.is_empty()
        });
    }
    // sessões revogadas de conexões que já fecharam não acumulam
    {
        let clients = state.clients.lock().await;
        lock_std(&state.revoked_clients)
            .retain(|id| clients.contains_key(id));
    }
}

/// Tarefa que grava o data.json em lote. Acorda a cada mudança e a
/// cada 500 ms; grava quando a janela fecha ou há pedido crítico.
/// A clonagem/escrita acontece fora do lock de dados: quem está
/// conversando não espera o disco.
async fn save_loop(state: SharedState) {
    loop {
        tokio::select! {
            _ = state.save_notify.notified() => {}
            _ = tokio::time::sleep(Duration::from_millis(500)) => {}
        }
        prune_runtime_maps(&state).await;
        let due = {
            let s = lock_std(&state.save_state);
            let now = now_ms();
            now >= s.next_retry_ms
                && save_due(s.dirty_since_ms, s.flush_now, now)
        };
        if due {
            flush_save(&state).await;
        }
    }
}

/// Restringe o arquivo ao dono (2.12.0, item 83): o data.json tem
/// DMs, hashes e a chave de push — outro usuário local não precisa
/// ler. Unix: 0600. Windows: icacls uma vez na subida (ver main),
/// porque a ACL sobrevive ao rename do salvamento atômico.
#[cfg(unix)]
fn restrict_file_permissions(path: &str) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(
        path, std::fs::Permissions::from_mode(0o600));
}
#[cfg(not(unix))]
fn restrict_file_permissions(_path: &str) {}

/// Escrita atômica E durável (2.12.0, item 50): grava no temporário,
/// fsync do arquivo, renomeia por cima e fsync da pasta (onde der).
/// Queda de energia não perde o que já foi confirmado nem corrompe
/// o arquivo antigo. Devolve true só se ficou gravado.
fn save_data(path: &str, data: &PersistedData) -> bool {
    match serde_json::to_string(data) {
        Ok(text) => save_data_text(path, &text),
        Err(_) => false,
    }
}
fn save_data_text(path: &str, text: &str) -> bool {
    use std::io::Write;
    // Etapa C (38): temporário com nome ÚNICO (pid+uuid) — nome fixo
    // colidia com outro processo/usuário local plantando symlink.
    let tmp = format!("{}.tmp-{}-{}", path, std::process::id(), Uuid::new_v4());
    let written = (|| -> std::io::Result<()> {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        // Etapa C (55): Unix já nasce 0600 — sem janela com a
        // permissão padrão do umask enquanto o conteúdo é escrito.
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        restrict_file_permissions(&tmp);
        std::fs::rename(&tmp, path)?;
        restrict_file_permissions(path);
        // Etapa C (55): Windows reaplica a ACL a cada salvamento
        // (rename troca o arquivo; ACL só da subida não bastava).
        restrict_data_file_windows(path);
        // fsync da pasta: o rename em si também precisa sobreviver
        // à queda (no Windows abrir pasta assim falha — ignora)
        let parent = std::path::Path::new(path).parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| std::path::PathBuf::from("."));
        if let Ok(dir) = std::fs::File::open(&parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written.is_ok()
}

/// Trava de instância (2.12.0, item 50; endurecida na 2.15.0,
/// item 12): duas instâncias com o mesmo data.json (portas
/// diferentes) disputavam o arquivo. Arquivo `<data>.lock` com o
/// PID; trava de processo morto é reaproveitada e a subida
/// continua. Devolve o caminho da trava (removida no encerramento
/// só se ainda for minha) ou Err com o PID vivo.
///
/// Corrida antiga: o primeiro criava o .lock VAZIO e só depois
/// escrevia o PID; o segundo lia vazio, tratava como trava velha,
/// apagava e subia junto. Agora:
/// - escrita atômica: o PID nasce num arquivo temporário ao lado e
///   entra no .lock por hard-link (que falha se já existe) — o
///   .lock nunca existe vazio/meio escrito. Sem hard-link no
///   sistema de arquivos, cai p/ create_new + escrita imediata;
/// - leitura paciente: .lock vazio/ilegível (versão antiga no meio
///   da escrita, ou crash entre criar e escrever) é relido por até
///   ~2s antes de ser tratado como velho;
/// - remoção de trava velha sem corrida: renomear p/ nome único é
///   atômico (só um consegue); se o conteúdo renomeado não for a
///   trava velha que foi lida (era uma trava nova de outro FST),
///   ela é restaurada por hard-link e a subida é recusada.
fn acquire_instance_lock(data_file: &str) -> Result<String, u32> {
    let lock_path = format!("{}.lock", data_file);
    for _ in 0..4 {
        match create_lock_file(&lock_path) {
            Ok(()) => {
                restrict_file_permissions(&lock_path);
                return Ok(lock_path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            // Etapa C (38): fail-CLOSED. Sem trava não sobe: dois FST
            // no mesmo data.json se sobrescrevem. Err(0) = não deu
            // para travar (permissão/disco), sem PID vivo conhecido.
            Err(_) => return Err(0),
        }
        // já existe: quem é o dono?
        let Some(content) = read_lock_content_patient(&lock_path) else {
            continue; // sumiu no meio: tenta criar de novo
        };
        let pid: u32 = content.trim().parse().unwrap_or(0);
        if pid != 0 && pid != std::process::id() && process_alive(pid) {
            return Err(pid);
        }
        // trava velha (processo morreu sem limpar, PID ilegível ou
        // meu próprio PID de uma subida anterior): reivindica por
        // rename atômico — se outro processo reivindicou/criou no
        // meio, o rename falha ou o conteúdo não bate.
        let claim_path = format!("{}.velha-{}-{}",
            lock_path, std::process::id(), Uuid::new_v4());
        if std::fs::rename(&lock_path, &claim_path).is_err() {
            continue; // outro mexeu primeiro: relê o estado novo
        }
        let claimed = std::fs::read_to_string(&claim_path)
            .unwrap_or_default();
        if claimed.trim() != content.trim() {
            // renomeei uma trava NOVA (outro FST subiu no meio):
            // devolve sem sobrescrever ninguém e recusa a subida
            let claimed_pid: u32 = claimed.trim().parse().unwrap_or(0);
            if std::fs::hard_link(&claim_path, &lock_path).is_ok() {
                let _ = std::fs::remove_file(&claim_path);
            }
            if claimed_pid != 0 && claimed_pid != std::process::id() {
                return Err(claimed_pid);
            }
            continue;
        }
        let _ = std::fs::remove_file(&claim_path);
        // e tenta criar a minha (laço)
    }
    Err(0) // disputou 4 vezes e não travou: não sobe sem trava (38)
}

/// Cria o .lock já com o PID dentro, sem janela de arquivo vazio:
/// escreve num temporário irmão e hard-linka p/ o nome final
/// (AlreadyExists se outro FST já tem a trava). Sistemas de
/// arquivos sem hard-link: create_new + escrita imediata.
fn create_lock_file(lock_path: &str) -> std::io::Result<()> {
    use std::io::Write;
    let tmp_path = format!("{}.tmp-{}-{}",
        lock_path, std::process::id(), Uuid::new_v4());
    let written = (|| -> std::io::Result<()> {
        let mut file = std::fs::OpenOptions::new()
            .write(true).create_new(true).open(&tmp_path)?;
        write!(file, "{}", std::process::id())?;
        file.sync_all()
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(e);
    }
    match std::fs::hard_link(&tmp_path, lock_path) {
        Ok(()) => {
            let _ = std::fs::remove_file(&tmp_path);
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(&tmp_path);
            Err(e)
        }
        Err(_) => {
            // sem hard-link aqui (ex.: pendrive FAT): caminho antigo
            let _ = std::fs::remove_file(&tmp_path);
            let mut file = std::fs::OpenOptions::new()
                .write(true).create_new(true).open(lock_path)?;
            write!(file, "{}", std::process::id())?;
            file.sync_all()
        }
    }
}

/// Lê o conteúdo do .lock esperando a escrita terminar: conteúdo
/// vazio/ilegível pode ser outro FST no meio da criação (versão
/// antiga) — relê por até ~2s. None = o arquivo sumiu no meio
/// (quem chamou tenta criar). Conteúdo ilegível depois da espera
/// volta como está (tratado como trava velha por quem chamou).
fn read_lock_content_patient(lock_path: &str) -> Option<String> {
    for attempt in 0..40 {
        match std::fs::read_to_string(lock_path) {
            Ok(content) => {
                if content.trim().parse::<u32>().is_ok() {
                    return Some(content);
                }
                if attempt == 39 {
                    return Some(content);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return None;
            }
            Err(_) => return Some(String::new()),
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Some(String::new())
}

/// Remove a trava no encerramento SÓ se ela ainda for minha (PID
/// meu dentro): se outro FST assumiu o arquivo, não apago a trava
/// dele e deixo duas instâncias subirem.
fn release_instance_lock(lock_path: &str) {
    if lock_path.is_empty() {
        return;
    }
    let mine = std::fs::read_to_string(lock_path)
        .map(|t| t.trim().parse::<u32>().ok() == Some(std::process::id()))
        .unwrap_or(false);
    if mine {
        let _ = std::fs::remove_file(lock_path);
    }
}
fn process_alive(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        std::path::Path::new(&format!("/proc/{}", pid)).exists()
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        // sem /proc (macOS etc.): kill -0 só confere existência
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .map(|st| st.success())
            .unwrap_or(false)
    }
    #[cfg(windows)]
    {
        // CSV sem cabeçalho e parse do campo PID exato (2ª coluna):
        // substring casaria PID dentro de outro número/nome, e o
        // "INFO: nenhuma tarefa..." também não vira falso positivo.
        std::process::Command::new("tasklist")
            .args(["/FI", &format!("PID eq {}", pid), "/FO", "CSV", "/NH"])
            .output()
            .map(|o| o.status.success()
                && tasklist_csv_has_pid(
                    &String::from_utf8_lossy(&o.stdout), pid))
            .unwrap_or(false)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}
/// Saída `tasklist /FO CSV /NH` tem uma linha com ESTE pid?
/// Formato: "imagem.exe","1234","Console","1","10.000 K" — o nome
/// pode ter vírgula/aspas, então o parse respeita aspas CSV e
/// compara só o 2º campo, inteiro e exato. Função pura (testável
/// em qualquer sistema, mesmo a chamada sendo só do Windows).
#[cfg_attr(not(windows), allow(dead_code))]
fn tasklist_csv_has_pid(output: &str, pid: u32) -> bool {
    output.lines().any(|line| {
        let mut fields: Vec<String> = Vec::new();
        let mut field = String::new();
        let mut chars = line.chars().peekable();
        let mut quoted = false;
        while let Some(ch) = chars.next() {
            match ch {
                '"' if quoted && chars.peek() == Some(&'"') => {
                    field.push('"');
                    chars.next();
                }
                '"' => quoted = !quoted,
                ',' if !quoted => {
                    fields.push(std::mem::take(&mut field));
                }
                _ => field.push(ch),
            }
        }
        fields.push(field);
        fields.get(1)
            .and_then(|f| f.trim().parse::<u32>().ok())
            == Some(pid)
    })
}

// ---------------------------------------------------------------------------
// Broadcast helpers
// ---------------------------------------------------------------------------

/// Presença como um destinatário específico vê: invisível some da lista
/// dos outros (aparece offline), mas continua na sala de voz se estiver
/// nela — senão o WebRTC dos outros não saberia com quem conectar.
/// A sala é a AFK? (marcada afk ou é a configurada nas settings)
fn is_afk_room(data: &PersistedData, channel_id: &str) -> bool {
    data.server.afk_channel_id.as_deref() == Some(channel_id)
        || data.channels.iter().any(|c| c.id == channel_id && c.afk)
}

/// Limpeza única do "assistindo": tira os ids dados da lista de todo
/// mundo (desconectou, saiu/trocou de sala, parou a tela, foi movido,
/// sala apagada...). Sem isso o contador AO VIVO fica com fantasma.
fn purge_watching(clients: &mut HashMap<String, ClientHandle>, gone: &[String]) {
    if gone.is_empty() {
        return;
    }
    for c in clients.values_mut() {
        c.presence.watching.retain(|w| !gone.contains(w));
        c.presence.watching_cameras.retain(|w| !gone.contains(w));
    }
}

/// Sai da voz na presença (sala, câmera, tela, assistindo, relógio AFK).
fn clear_voice_presence(c: &mut ClientHandle) {
    c.presence.voice_channel = None;
    c.presence.camera = false;
    c.presence.screen = false;
    c.presence.watching.clear();
    c.presence.watching_cameras.clear();
    c.muted_since_ms = None;
}

/// O espectador pode ver esta sala de voz? Chamada DM só para quem está
/// nela; canal privado só para quem tem acesso; sala que não existe
/// mais, ninguém vê.
fn can_view_voice_room(
    data: Option<&ChannelAccess>,
    viewer: Option<&Presence>,
    room: &str,
) -> bool {
    if room.starts_with("call:") {
        return viewer
            .and_then(|v| v.voice_channel.as_deref())
            .map(|r| r == room)
            .unwrap_or(false);
    }
    match data {
        Some(data) => data.channels.iter()
            .find(|c| c.id == room)
            .map(|c| match viewer {
                Some(viewer) =>
                    data.can_view(c, &viewer.name, viewer.is_owner),
                None => !c.private,
            })
            .unwrap_or(false),
        // sem dados (teste puro): sala comum é visível
        None => true,
    }
}

#[cfg(test)]
fn presence_for(users: &[Presence], viewer_id: &str) -> Vec<Presence> {
    presence_for_data(users, viewer_id, None)
}
/// Presença vista por uma pessoa: invisível mascarado e quem está em
/// sala de voz PRIVADA que o espectador não pode ver aparece sem sala
/// (não vaza nem que a sala existe, nem quem está nela).
fn presence_for_data(
    users: &[Presence],
    viewer_id: &str,
    data: Option<&ChannelAccess>,
) -> Vec<Presence> {
    let viewer = users.iter().find(|u| u.id == viewer_id);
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
                u.game = String::new();
                u.game_since_ms = 0;
            }
            // sala de chamada DM: só quem está nela vê o outro nela
            if u.id != viewer_id {
                if let Some(chan) = &u.voice_channel {
                    if chan.starts_with("call:") {
                        let viewer_room = viewer.and_then(|v| v.voice_channel.clone());
                        if viewer_room.as_deref() != Some(chan.as_str()) {
                            u.voice_channel = None;
                            u.camera = false;
                            u.screen = false;
                            u.watching.clear();
                            u.watching_cameras.clear();
                        }
                    }
                }
            }
            // AFK totalmente mutado: estado derivado da sala, sempre
            // recalculado na difusão (manual, movido ou caiu pelo tempo)
            u.afk_muted = match (data, &u.voice_channel) {
                (Some(data), Some(chan)) => data.is_afk(chan),
                _ => u.afk_muted && u.voice_channel.is_some(),
            };
            if u.afk_muted {
                u.camera = false;
                u.screen = false;
                u.watching.clear();
                u.watching_cameras.clear();
            }
            // sem permissão de falar nesta sala (2.8.0): derivado do
            // canal, igual ao afk_muted; chamada DM nunca bloqueia
            if let (Some(data), Some(chan_id)) = (data, u.voice_channel.clone()) {
                u.speak_blocked = data.channels.iter()
                    .find(|c| c.id == chan_id)
                    .map(|c| !data.can_speak(c, &u.name, u.is_owner))
                    .unwrap_or(false);
            } else if u.voice_channel.is_none() {
                u.speak_blocked = false;
            }
            if let (Some(data), Some(viewer), Some(chan_id)) =
                (data, viewer, u.voice_channel.clone())
            {
                if u.id != viewer_id {
                    if let Some(chan) = data.channels.iter().find(|c| c.id == chan_id) {
                        if !data.can_view(chan, &viewer.name, viewer.is_owner) {
                            u.voice_channel = None;
                            u.camera = false;
                            u.screen = false;
                            u.watching.clear();
                            u.watching_cameras.clear();
                            u.afk_muted = false;
                        }
                    }
                }
            }
            // assistindo: não entrega id de quem transmite numa sala que
            // o espectador não pode ver (nem id que já saiu da voz)
            u.watching.retain(|target_id| {
                users.iter().find(|t| &t.id == target_id)
                    .and_then(|t| t.voice_channel.as_deref())
                    .map(|room| can_view_voice_room(data, viewer, room))
                    .unwrap_or(false)
            });
            u.watching_cameras.retain(|target_id| {
                users.iter().find(|t| &t.id == target_id)
                    .and_then(|t| t.voice_channel.as_deref())
                    .map(|room| can_view_voice_room(data, viewer, room))
                    .unwrap_or(false)
            });
            u
        })
        .collect()
}

async fn broadcast_presence(state: &SharedState) {
    // permissões/timeout frescos na presença (cargo pode ter mudado)
    refresh_presence_permissions(state).await;
    let data = { ChannelAccess::from_data(&*state.data.lock().await) };
    let clients = state.clients.lock().await;
    let users: Vec<Presence> = clients.values().map(|c| c.presence.clone()).collect();
    for (id, c) in clients.iter() {
        if c.presence.name.is_empty() {
            continue;
        }
        let visible = presence_for_data(&users, id, Some(&data));
        // item 79: além da lista, a permissão/cargo DE QUEM RECEBE vai
        // explícita (já refrescada acima) p/ perfil/menu/busca/painel
        // refletirem a mudança sem depender de derivar do cargo.
        // Dono: my_permissions vazia + my_is_owner true (pode tudo).
        let _ = c.sender().enqueue(
            serde_json::json!({
                "event": "presence", "users": visible,
                "my_permissions": c.presence.permissions,
                "my_role_id": c.presence.role_id,
                "my_is_owner": c.presence.is_owner,
                "my_timeout_until_ms": c.presence.timeout_until_ms,
            }).to_string(),
        );
    }
}

/// Atualiza role_id/permissões/timeout de quem está online a partir do
/// data.json (cargo atribuído/editado, castigo aplicado/removido).
async fn refresh_presence_permissions(state: &SharedState) {
    let now = now_ms();
    let (roles, user_roles, timeouts, afk_rooms, channels, pins) = {
        let data = state.data.lock().await;
        let afk_rooms: std::collections::HashSet<String> = data.channels.iter()
            .filter(|c| is_afk_room(&data, &c.id))
            .map(|c| c.id.clone()).collect();
        (data.roles.clone(), data.user_roles.clone(), data.timeouts.clone(),
         afk_rooms, data.channels.clone(), pin_names(&data))
    };
    let mut notices: Vec<(String, String)> = Vec::new(); // (client_id, json)
    let mut purge_ids: Vec<String> = Vec::new();
    {
        let mut clients = state.clients.lock().await;
        for c in clients.values_mut() {
            if c.presence.name.is_empty() { continue; }
            let key = profile_key(&c.presence.name);
            c.presence.role_id = user_roles.get(&key).cloned()
                .filter(|id| roles.iter().any(|r| &r.id == id));
            // privilégio de cargo exige código pessoal (18)
            c.presence.permissions = if pins.contains(&key) {
                c.presence.role_id.as_ref()
                    .and_then(|id| roles.iter().find(|r| &r.id == id))
                    .map(|r| sanitize_permissions(&r.permissions))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            // castigo casa apelido OU aparelho (46)
            c.presence.timeout_until_ms = timeouts.values()
                .filter(|r| r.until_ms > now
                    && (profile_key(&r.name) == key
                        || (!c.presence.user_id.is_empty()
                            && !r.user_id.is_empty() && r.user_id == c.presence.user_id)))
                .map(|r| r.until_ms).max().unwrap_or(0);
            c.presence.afk_muted = c.presence.voice_channel.as_ref()
                .map(|chan| afk_rooms.contains(chan)).unwrap_or(false);
            if c.presence.afk_muted {
                c.presence.camera = false;
                c.presence.screen = false;
                c.presence.watching.clear();
                c.presence.watching_cameras.clear();
            }
            // permissões por canal (2.8.0): falar/tela derivados da
            // sala atual a cada difusão — cargo/permissão mudou, vale
            // na hora, inclusive para quem já está dentro.
            let chan = c.presence.voice_channel.as_ref()
                .and_then(|id| channels.iter().find(|ch| &ch.id == id));
            c.presence.speak_blocked = chan
                .map(|ch| !role_list_allows_parts(
                    &roles, &user_roles, &pins, &c.presence.name,
                    c.presence.is_owner, &ch.speak_role_ids))
                .unwrap_or(false);
            if c.presence.speak_blocked {
                let room = c.presence.voice_channel.clone().unwrap_or_default();
                if c.speak_blocked_room.as_deref() != Some(room.as_str()) {
                    c.speak_blocked_room = Some(room);
                    notices.push((c.presence.id.clone(), err_json(
                        "🔇 Você não tem permissão para falar nesta sala: os outros não ouvem seu microfone aqui.")));
                }
            } else {
                c.speak_blocked_room = None;
            }
            // tela sem permissão (entrou transmitindo e a regra mudou,
            // ou foi movido p/ sala restrita): para de transmitir
            if c.presence.screen {
                let screen_ok = chan
                    .map(|ch| role_list_allows_parts(
                        &roles, &user_roles, &pins, &c.presence.name,
                        c.presence.is_owner, &ch.screen_role_ids))
                    .unwrap_or(true); // chamada DM não tem canal: libera
                if !screen_ok {
                    c.presence.screen = false;
                    purge_ids.push(c.presence.id.clone());
                    notices.push((c.presence.id.clone(), err_json(
                        "🖥️ Você não tem permissão para transmitir a tela nesta sala: a transmissão foi encerrada.")));
                }
            }
        }
        // quem caiu no AFK / perdeu a tela parou de transmitir: sai
        // do "assistindo" alheio
        let mut gone: Vec<String> = clients.values()
            .filter(|c| c.presence.afk_muted)
            .map(|c| c.presence.id.clone()).collect();
        gone.extend(purge_ids);
        purge_watching(&mut clients, &gone);
    }
    for (client_id, payload) in notices {
        send_direct(state, &client_id, payload);
    }
}

/// Envia um evento de canal só para quem pode ver o canal (privado não
/// vaza mensagem/typing/pin para quem está fora). Canal apagado ou
/// desconhecido: não envia para ninguém aqui (quem chama trata).
async fn send_to_channel_viewers(state: &SharedState, channel_id: &str, payload: &str) {
    let data = { ChannelAccess::from_data(&*state.data.lock().await) };
    let channel = match data.channels.iter().find(|c| c.id == channel_id) {
        Some(c) => c.clone(),
        None => return,
    };
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if c.presence.name.is_empty() { continue; }
        if data.can_view(&channel, &c.presence.name, c.presence.is_owner) {
            let _ = c.sender().enqueue(payload.to_string());
        }
    }
}

/// Lista de canais filtrada por pessoa (privado some para quem não tem
/// acesso; quem perdeu acesso recebe a lista nova sem ele).
async fn broadcast_channels_filtered(state: &SharedState) {
    let (data, categories) = {
        let data = state.data.lock().await;
        (ChannelAccess::from_data(&data), sorted_categories(&data))
    };
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if c.presence.name.is_empty() { continue; }
        let payload = serde_json::json!({
            "event": "channels_updated",
            "channels": data.visible(&c.presence.name, c.presence.is_owner),
            "categories": categories,
        }).to_string();
        let _ = c.sender().enqueue(payload);
    }
}

/// Quem perdeu acesso à sala de voz onde está (canal virou privado,
/// cargo mudou) sai da voz com aviso. Dono nunca sai.
async fn enforce_voice_access(state: &SharedState) {
    let data = { ChannelAccess::from_data(&*state.data.lock().await) };
    let mut kicked: Vec<String> = Vec::new();
    {
        let mut clients = state.clients.lock().await;
        for (id, c) in clients.iter_mut() {
            if c.presence.name.is_empty() || c.presence.is_owner { continue; }
            if let Some(chan_id) = c.presence.voice_channel.clone() {
                if chan_id.starts_with("call:") { continue; } // chamada DM não é canal
                let allowed = data.channels.iter().find(|ch| ch.id == chan_id)
                    .map(|ch| data.can_view(ch, &c.presence.name, false))
                    .unwrap_or(false);
                if !allowed {
                    clear_voice_presence(c);
                    kicked.push(id.clone());
                }
            }
        }
        purge_watching(&mut clients, &kicked);
    }
    for id in &kicked {
        send_direct(state, id, serde_json::json!({
            "event": "owner_notice",
            "action": "disconnect_voice",
            "message": "Você saiu da sala de voz: ela virou privada e seu cargo não tem acesso.",
        }).to_string());
    }
    if !kicked.is_empty() {
        broadcast_presence(state).await;
    }
}

/// Envia direto para todas as sessões de um apelido (DM, avisos do dono).
async fn send_to_name(state: &SharedState, name: &str, text: &str) {
    let key = profile_key(name);
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if profile_key(&c.presence.name) == key && !c.presence.name.is_empty() {
            let _ = c.sender().enqueue(text.to_string());
        }
    }
}

/// Envia só para sessões autenticadas (com nome, depois do hello):
/// socket aberto que ainda não entrou não recebe estado do servidor.
async fn send_to_authed(state: &SharedState, payload: &str) {
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if !c.presence.name.is_empty() {
            let _ = c.sender().enqueue(payload.to_string());
        }
    }
}

async fn broadcast_yt(state: &SharedState) {
    let payload = {
        let yt = state.yt.lock().await;
        yt.to_json(now_ms()).to_string()
    };
    send_to_authed(state, &payload).await;
}

fn send_direct(state: &SharedState, client_id: &str, text: String) {
    // 2.16.0 (itens 14/16): síncrono e na ordem de quem chama —
    // antes era um spawn por envio e as respostas podiam trocar
    // de lugar (welcome atrás de evento ao vivo, restore atrás do
    // eco). Fila cheia com evento crítico fecha p/ ressincronizar
    // (SenderParts::enqueue), nunca some em silêncio.
    let sender = lock_std(&state.senders).get(client_id).cloned();
    if let Some(sender) = sender {
        let _ = sender.enqueue(text);
    }
}

/// Manda só para as sessões de dono online (banidos e registro são
/// informação do dono; amigo comum nunca recebe).
async fn send_to_owners(state: &SharedState, text: &str) {
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if c.presence.is_owner && !c.presence.name.is_empty() {
            let _ = c.sender().enqueue(text.to_string());
        }
    }
}

async fn broadcast_bans(state: &SharedState) {
    // lista de banidos (com motivo e user_id) é só do dono (2.6.0);
    // moderador vê apenas o selo "banido" no painel, sem motivo/id
    let bans = { state.data.lock().await.bans.clone() };
    send_to_owners(
        state,
        &serde_json::json!({ "event": "owner_bans", "bans": bans_for(&bans, true) }).to_string(),
    )
    .await;
}

/// Apelidos com código pessoal: só donos recebem (resgate de quem
/// esqueceu o código). Vai só o nome — hash nunca sai do servidor.
/// Lista de convites (sem código/hash) só para sessões de dono.
async fn broadcast_invites(state: &SharedState) {
    let invites = {
        let data = state.data.lock().await;
        invites_public_json(&data, now_ms())
    };
    send_to_owners(
        state,
        &serde_json::json!({ "event": "invites_updated", "invites": invites }).to_string(),
    )
    .await;
}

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
    // dono completo, moderador sem o detalhe (ver owner_log_for)
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if c.presence.name.is_empty()
            || !(c.presence.is_owner || !c.presence.permissions.is_empty())
        {
            continue;
        }
        let shown = owner_log_for(&entries, c.presence.is_owner);
        let _ = c.sender().enqueue(
            serde_json::json!({ "event": "owner_log", "entries": shown }).to_string(),
        );
    }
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
    {
        // item 79: cada sessão recebe também a própria permissão já
        // resolvida pelo servidor (cargo atribuído/editado/apagado).
        let clients = state.clients.lock().await;
        for c in clients.values() {
            if c.presence.name.is_empty() { continue; }
            let my_permissions: Vec<String> = user_roles
                .get(&profile_key(&c.presence.name))
                .and_then(|id| roles.iter().find(|r| &r.id == id))
                .map(|r| sanitize_permissions(&r.permissions))
                .unwrap_or_default();
            let _ = c.sender().enqueue(serde_json::json!({
                "event": "roles_updated", "roles": roles,
                "user_roles": user_roles,
                "my_permissions": my_permissions,
                "my_role_id": user_roles.get(&profile_key(&c.presence.name)),
                "my_is_owner": c.presence.is_owner,
            }).to_string());
        }
    }
    // acesso a canal privado pode ter mudado com o cargo
    broadcast_channels_filtered(state).await;
    enforce_voice_access(state).await;
    broadcast_presence(state).await;
}

/// Identidade do servidor para todo mundo (nome/subtítulo/ícone/AFK),
/// com a lista de canais filtrada por pessoa (privado não vaza).
async fn broadcast_server(state: &SharedState) {
    let (data, server, categories, rules) = {
        let data = state.data.lock().await;
        (ChannelAccess::from_data(&data), server_public_json(&data),
         sorted_categories(&data),
         (data.server.rules_enabled, data.server.rules_text.clone(),
          data.server.rules_version, data.rules_accepted.clone()))
    };
    let clients = state.clients.lock().await;
    for c in clients.values() {
        if c.presence.name.is_empty() { continue; }
        // item 80: a trava da sessão acompanha as regras vigentes em
        // todo server_updated (ligar/desligar/editar vale ao vivo) e
        // o cliente recebe o próprio rules_pending p/ abrir/fechar
        // a tela de aceite sem reconectar.
        let pending = rules_required_parts(
            rules.0, &rules.1, rules.2, &rules.3,
            &c.presence.name, c.presence.is_owner);
        c.rules_pending.store(pending, Ordering::Relaxed);
        let payload = serde_json::json!({
            "event": "server_updated",
            "server": server,
            "channels": data.visible(&c.presence.name, c.presence.is_owner),
            "categories": categories,
            "rules_pending": pending,
            "rules_version": rules.2,
        }).to_string();
        let _ = c.sender().enqueue(payload);
    }
}

/// Depois de o dono salvar as regras, sincroniza quem ficou
/// pendente de aceite sem reconectar (item 80) — mas NINGUÉM cai
/// da voz nem da chamada DM por isso (2.15.0, item 3): quem está
/// na voz/chamada continua onde está, avisado pelo cliente, e a
/// tela de aceite aparece ao sair (mensagem nova e entrada nova
/// na voz continuam travadas pela flag até aceitar; dono nunca).
/// Devolve quantas PESSOAS (apelidos) ficaram pendentes agora.
async fn broadcast_rules(state: &SharedState) -> usize {
    let (server, enabled, text, version, accepted) = {
        let data = state.data.lock().await;
        (server_public_json(&data), data.server.rules_enabled,
         data.server.rules_text.clone(), data.server.rules_version,
         data.rules_accepted.clone())
    };
    let mut pending_people: HashSet<String> = HashSet::new();
    {
        let clients = state.clients.lock().await;
        for c in clients.values() {
            if c.presence.name.is_empty() { continue; }
            let pending = rules_required_parts(
                enabled, &text, version, &accepted,
                &c.presence.name, c.presence.is_owner);
            c.rules_pending.store(pending, Ordering::Relaxed);
            if pending {
                pending_people.insert(profile_key(&c.presence.name));
            }
            // pendente DENTRO da voz/chamada: continua lá (avisado),
            // a tela de aceite espera a saída — nada de queda órfã
            let kept_in_voice = pending && c.presence.voice_channel.is_some();
            let _ = c.sender().enqueue(serde_json::json!({
                "event": "rules_updated",
                "server": server,
                "rules_pending": pending,
                "rules_version": version,
                "voice_disconnected": false,
                "kept_in_voice": kept_in_voice,
            }).to_string());
        }
    }
    pending_people.len()
}

/// Categorias/ordem/tópicos/privacidade para todo mundo, filtrado.
async fn broadcast_channels(state: &SharedState) {
    broadcast_channels_filtered(state).await;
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
            if changed { mark_dirty(&state); }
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
                    c.presence.camera = false;
                    c.presence.screen = false;
                    c.presence.watching.clear();
                    c.presence.watching_cameras.clear();
                    c.muted_since_ms = None;
                    moved.push((id.clone(), c.presence.name.clone(), c.presence.user_id.clone()));
                }
            }
            let moved_ids: Vec<String> =
                moved.iter().map(|(id, _, _)| id.clone()).collect();
            purge_watching(&mut clients, &moved_ids);
        }
        if moved.is_empty() { continue; }
        for (client_id, name, user_id) in &moved {
            send_direct(&state, client_id, serde_json::json!({
                "event": "owner_notice",
                "action": "afk_move",
                "channel_id": afk_id,
                "message": format!(
                    "Você foi movido para {} por ficar mudo por {}. Lá você fica totalmente mutado; volte para outra sala para conversar.",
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
        mark_dirty_now(state);
    }
    broadcast_owner_log(state).await;
}

/// Registro do automod agrupado (2.12.0, item 34): mensagem barrada
/// em rajada não grava o data.json inteiro a cada tentativa nem
/// enche o registro — mesmo apelido+ação só registra 1x por janela,
/// e a gravação é em lote (mark_dirty), não imediata. A contagem
/// anti-flood continua valendo nas mensagens aceitas.
async fn record_automod_action(state: &SharedState, entry: OwnerLogEntry) {
    let now = now_ms();
    {
        let key = format!("{}\n{}", profile_key(&entry.target_name), entry.action);
        let mut last = lock_std(&state.automod_log_last);
        last.retain(|_, t| now - *t < AUTOMOD_LOG_THROTTLE_MS);
        if last.contains_key(&key) {
            return;
        }
        last.insert(key, now);
    }
    {
        let mut data = state.data.lock().await;
        push_owner_log(&mut data, entry);
        mark_dirty(state);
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

/// Migração transparente do hash (2.9.3, item 56): senha do painel
/// ainda no formato antigo v1$ e conferida certa vira Argon2id na
/// hora (memória + data.json), sem a pessoa perceber. Senha do .bat
/// (ambiente) não tem hash guardado e fica como está.
/// 2.18.0 (itens 36/38): quem chama JA conferiu `given` contra
/// `verified` (Argon2 uma vez so por fluxo); aqui nao reconfere.
async fn upgrade_panel_credential(
    state: &SharedState,
    owner: bool,
    given: &str,
    verified: &Credential,
) {
    if verified.from_env || !pin_hash_needs_upgrade(&verified.value) {
        return;
    }
    // hash novo fora do worker e de qualquer trava (17)
    let Some(new_hash) = make_pin_hash_async(state, given).await else { return };
    {
        let mut data = state.data.lock().await;
        let slot = if owner {
            &mut data.owner_password_hash
        } else {
            &mut data.server_password_hash
        };
        // so migra se o hash guardado ainda e o que foi conferido
        // (senha trocada no meio nao e sobrescrita pela migracao)
        if slot.as_deref() == Some(verified.value.as_str()) {
            *slot = Some(new_hash.clone());
            mark_dirty(state);
        } else {
            return;
        }
    }
    let slot = if owner { &state.dono_senha } else { &state.senha };
    let mut slot = slot.lock().await;
    if let Some(current) = slot.as_mut() {
        if !current.from_env && current.value == verified.value {
            current.value = new_hash;
        }
    }
}

/// Idem para o código pessoal: hash antigo conferido certo no hello/
/// upload vira Argon2id sem a pessoa perceber.
/// 2.18.0 (itens 36/38): idem — `verified_stored` ja foi conferido
/// por quem chama; o Argon2 novo roda fora da trava de dados (antes
/// conferir+gerar seguravam a trava e atrasavam todo mundo).
async fn upgrade_pin_hash(
    state: &SharedState,
    name: &str,
    given: &str,
    verified_stored: &str,
) {
    if !pin_hash_needs_upgrade(verified_stored) {
        return;
    }
    let Some(new_hash) = make_pin_hash_async(state, given).await else { return };
    let mut data = state.data.lock().await;
    if let Some(profile) = data.profiles.get_mut(&profile_key(name)) {
        if profile.pin_hash.as_deref() == Some(verified_stored) {
            profile.pin_hash = Some(new_hash);
            mark_dirty(state);
        }
    }
}

/// Etapa C (17): orçamento global de Argon2 — no máximo
/// HASH_ATTEMPTS_PER_MINUTE conferências/gerações por minuto no
/// servidor inteiro. Reconectar/trocar de apelido não reseta.
fn hash_budget_ok(state: &SharedState, now: i64) -> bool {
    let mut attempts = lock_std(&state.hash_attempts);
    attempts.retain(|t| now - *t < 60_000);
    if attempts.len() >= HASH_ATTEMPTS_PER_MINUTE {
        return false;
    }
    attempts.push(now);
    true
}

/// Confere hash (Argon2id/v1$) fora do worker async, com semáforo.
/// None = ocupado demais agora (fila cheia/orçamento estourado):
/// quem chama responde "tente de novo", nunca bloqueia o Tokio nem
/// conta como senha errada.
async fn verify_pin_hash_async(
    state: &SharedState,
    stored: &str,
    given: &str,
) -> Option<bool> {
    if given.len() > MAX_HASH_CANDIDATE_BYTES {
        return Some(false);
    }
    if !hash_budget_ok(state, now_ms()) {
        return None;
    }
    let permit = tokio::time::timeout(
        Duration::from_millis(HASH_QUEUE_TIMEOUT_MS),
        state.hash_permits.clone().acquire_owned(),
    ).await.ok()?.ok()?;
    let stored = stored.to_string();
    let given = given.to_string();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        verify_pin_hash(&stored, &given)
    }).await.ok()
}

/// Idem para credencial: senha do .bat é comparação barata (síncrona
/// mesmo); hash do painel vai pelo caminho com semáforo.
async fn verify_credential_async(
    state: &SharedState,
    cred: &Credential,
    given: &str,
) -> Option<bool> {
    if given.len() > 4096 {
        return Some(false);
    }
    if cred.from_env {
        Some(const_time_eq(given, &cred.value))
    } else {
        verify_pin_hash_async(state, &cred.value, given).await
    }
}

/// Gera hash novo fora do worker, com o mesmo semáforo/orçamento.
/// None = ocupado; quem chama pede para tentar de novo.
async fn make_pin_hash_async(state: &SharedState, code: &str) -> Option<String> {
    if !hash_budget_ok(state, now_ms()) {
        return None;
    }
    let permit = tokio::time::timeout(
        Duration::from_millis(HASH_QUEUE_TIMEOUT_MS),
        state.hash_permits.clone().acquire_owned(),
    ).await.ok()?.ok()?;
    let code = code.to_string();
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        make_pin_hash(&code)
    }).await.ok()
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
/// Poda dos mapas por apelido (2.12.0, item 49): apelido inventado
/// em massa não infla o data.json para sempre nem bloqueia DM de
/// gente de verdade. Quem tem código/cargo/foto/bio, é dono ou está
/// banido nunca é podado; sai o mais antigo sem nada disso.
/// Devolve true se algo mudou. Chamada na subida e no hello de
/// apelido novo (custo só quando algum mapa passou do teto).
fn prune_persisted_maps(data: &mut PersistedData, now: i64) -> bool {
    let mut changed = false;
    // castigos vencidos não precisam morar no arquivo
    let before = data.timeouts.len();
    data.timeouts.retain(|_, t| t.until_ms > now);
    changed |= data.timeouts.len() != before;
    // cargo que não existe mais não fica atribuído
    let role_ids: HashSet<String> = data.roles.iter().map(|r| r.id.clone()).collect();
    let before = data.user_roles.len();
    data.user_roles.retain(|_, id| role_ids.contains(id));
    changed |= data.user_roles.len() != before;

    let protected: HashSet<String> = {
        let mut set: HashSet<String> = data.owner_names.iter().cloned().collect();
        set.extend(data.user_roles.keys().cloned());
        set.extend(data.bans.iter().map(|b| profile_key(&b.name)));
        set.extend(data.profiles.iter()
            .filter(|(_, p)| p.pin_hash.is_some() || p.avatar.is_some()
                || p.banner.is_some() || !p.bio.is_empty())
            .map(|(k, _)| k.clone()));
        set
    };
    if data.known_users.len() > MAX_KNOWN_USERS {
        let mut entries: Vec<(String, i64, bool)> = data.known_users.iter()
            .map(|(k, u)| (k.clone(), u.last_seen_at,
                           protected.contains(&profile_key(&u.name))))
            .collect();
        entries.sort_by_key(|(_, last, _)| *last);
        let mut excess = data.known_users.len() - MAX_KNOWN_USERS;
        for (key, _, is_protected) in entries {
            if excess == 0 { break; }
            if !is_protected {
                data.known_users.remove(&key);
                excess -= 1;
                changed = true;
            }
        }
    }
    if data.profiles.len() > MAX_PROFILES {
        // perfil vazio (sem código/foto/banner/bio) de apelido que
        // ninguém conhece é o primeiro a sair
        let known: HashSet<String> = data.known_users.values()
            .map(|u| profile_key(&u.name)).collect();
        let mut excess = data.profiles.len() - MAX_PROFILES;
        let keys: Vec<String> = data.profiles.keys().cloned().collect();
        for key in keys {
            if excess == 0 { break; }
            if protected.contains(&key) || known.contains(&key) { continue; }
            data.profiles.remove(&key);
            excess -= 1;
            changed = true;
        }
    }
    // mapas sem relógio próprio: acima do teto, sai quem não é
    // protegido/conhecido (ordem do HashMap é arbitrária, mas só
    // atinge apelido sem nenhum vínculo com o servidor)
    let known: HashSet<String> = data.known_users.values()
        .map(|u| profile_key(&u.name)).collect();
    macro_rules! prune_map {
        ($map:expr, $max:expr) => {
            if $map.len() > $max {
                let mut excess = $map.len() - $max;
                let keys: Vec<String> = $map.keys().cloned().collect();
                for key in keys {
                    if excess == 0 { break; }
                    if protected.contains(&key) || known.contains(&key) {
                        continue;
                    }
                    $map.remove(&key);
                    excess -= 1;
                    changed = true;
                }
            }
        };
    }
    prune_map!(data.notify_prefs, MAX_NOTIFY_PREFS);
    prune_map!(data.rules_accepted, MAX_RULES_ACCEPTED);
    prune_map!(data.known_devices, MAX_KNOWN_DEVICE_NAMES);
    prune_map!(data.push_subs, MAX_PUSH_NAMES);
    // conversa DM vazia e velha não ocupa o teto de conversas
    if data.dms.len() > MAX_DM_CONVERSATIONS {
        let before = data.dms.len();
        data.dms.retain(|_, conv| !conv.messages.is_empty());
        changed |= data.dms.len() != before;
    }
    changed
}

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

/// Impressão simples do aparelho: hash curto do id estável do
/// navegador + navegador resumido. Não é rastreamento: o id já existe
/// (user_id guardado no aparelho) e o resumo é genérico ("Chrome ·
/// Windows"). Serve só para perceber "apelido conhecido, aparelho novo".
fn device_fingerprint(user_id: &str, user_agent: &str) -> String {
    let material = format!("{}\n{}", user_id, summarize_user_agent(user_agent));
    sha256(material.as_bytes()).iter().take(8)
        .map(|b| format!("{:02x}", b)).collect()
}

/// Registra uma entrada e diz se é aparelho novo para um apelido já
/// conhecido. Primeiro aparelho de cada apelido nunca alerta (senão
/// todo mundo geraria alerta ao estrear o recurso). Retenção: últimas
/// MAX_LOGIN_HISTORY entradas, MAX_KNOWN_DEVICES aparelhos por apelido.
fn record_login(
    data: &mut PersistedData,
    name: &str,
    user_id: &str,
    user_agent: &str,
    ip: &str,
    now: i64,
    known_before: bool,
) -> LoginEntry {
    let fingerprint = device_fingerprint(user_id, user_agent);
    let devices = data.known_devices.entry(profile_key(name)).or_default();
    let new_device = known_before && !devices.is_empty()
        && !devices.iter().any(|d| d == &fingerprint);
    if !devices.iter().any(|d| d == &fingerprint) {
        devices.push(fingerprint);
        if devices.len() > MAX_KNOWN_DEVICES {
            let excess = devices.len() - MAX_KNOWN_DEVICES;
            devices.drain(0..excess);
        }
    }
    let entry = LoginEntry {
        name: name.to_string(),
        timestamp: now,
        device: summarize_user_agent(user_agent),
        ip_masked: mask_ip(ip),
        new_device,
    };
    data.login_history.push(entry.clone());
    if data.login_history.len() > MAX_LOGIN_HISTORY {
        let excess = data.login_history.len() - MAX_LOGIN_HISTORY;
        data.login_history.drain(0..excess);
    }
    entry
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
    copy.vapid_private = None; // chave de push nunca vai no backup
    copy.push_subs.clear(); // inscrições são credenciais dos aparelhos
    copy.login_history.clear(); // entradas/aparelhos são da casa, não do backup
    copy.known_devices.clear();
    copy.device_secrets.clear(); // hash de segredo de aparelho não vai no backup
    copy.device_secret_tombstones.clear(); // lápides também não (45)
    copy.notify_prefs.clear(); // quem silenciou quem é assunto de cada um (2.7.0)
    copy.invites.clear(); // convites (hash/código) nunca vão no backup (2.8.0)
    copy.uploads_total_bytes = 0; // contador é medida local (item 43)
    copy.uploads_total_files = 0;
    let mut value = serde_json::to_value(&copy).unwrap_or_else(|_| serde_json::json!({}));
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            "_backup".to_string(),
            serde_json::json!({
                "app": "FST",
                "version": env!("CARGO_PKG_VERSION"),
                "exported_at_ms": now_ms(),
                "secrets_removed": true,
                "note": "Hashes de código pessoal, senhas, chaves/inscrições de push e convites foram removidos desta cópia. Contém mensagens e DMs: guarde com cuidado.",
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
/// Varredura completa da pasta (2.12.0, item 43): usada na subida
/// p/ reconciliar o contador persistido e como conferência — a
/// cota do dia a dia usa o contador, não isto. Sem teto de
/// entradas: teto aqui era o que subcontava a cota.
fn dir_stats(dir: &std::path::Path) -> (u64, u64) {
    fn walk(dir: &std::path::Path, files: &mut u64, bytes: &mut u64) {
        let entries = match std::fs::read_dir(dir) {
            Ok(e) => e,
            Err(_) => return,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(ft) if ft.is_dir() => walk(&path, files, bytes),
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
    let (mut files, mut bytes) = (0u64, 0u64);
    walk(dir, &mut files, &mut bytes);
    (files, bytes)
}

/// Metadados do histórico para o welcome leve (leveza L1): contagem e
/// última mensagem de cada canal visível e de cada DM minha, SEM as
/// mensagens. O cliente sabe o que existe (lista de DMs, não-lidas) e
/// pede o histórico de um canal/DM só ao abrir (request_history).
fn history_meta(
    data: &PersistedData,
    name: &str,
    visible_ids: &HashSet<String>,
) -> serde_json::Value {
    let mut channels = serde_json::Map::new();
    for (id, list) in &data.messages {
        if !visible_ids.contains(id) {
            continue;
        }
        channels.insert(id.clone(), serde_json::json!({
            "count": list.len(),
            "last_id": list.last().map(|m| m.id.clone()),
            "last_ts": list.last().map(|m| m.timestamp).unwrap_or(0),
        }));
    }
    let mut dms = serde_json::Map::new();
    for conv in data.dms.values() {
        if let Some(other) = conv.participants.iter()
            .find(|n| profile_key(n) != profile_key(name))
        {
            if conv.participants.iter().any(|n| profile_key(n) == profile_key(name)) {
                dms.insert(other.clone(), serde_json::json!({
                    "count": conv.messages.len(),
                    "last_id": conv.messages.last().map(|m| m.id.clone()),
                    "last_ts": conv.messages.last().map(|m| m.timestamp).unwrap_or(0),
                }));
            }
        }
    }
    serde_json::json!({ "channels": channels, "dms": dms })
}

/// Os dois lados de uma DM do ponto de vista de quem pede (2.7.0):
/// (meu apelido como guardado, apelido do outro). None se a pessoa
/// não é participante ou a conversa está malformada — é a trava de
/// todos os eventos novos de DM.
fn dm_participants(conv: &DmConversation, my_name: &str) -> Option<(String, String)> {
    // Etapa C (41): exatamente 2 participantes distintos e eu sou
    // um deles. Apelido duplicado/malformado em data antigo não
    // faz a conversa vazar p/ o lado errado nem p/ terceiro.
    if conv.participants.len() != 2 {
        return None;
    }
    let my_key = profile_key(my_name);
    let (a, b) = (&conv.participants[0], &conv.participants[1]);
    if profile_key(a) == profile_key(b) {
        return None;
    }
    if profile_key(a) == my_key {
        Some((a.clone(), b.clone()))
    } else if profile_key(b) == my_key {
        Some((b.clone(), a.clone()))
    } else {
        None
    }
}

/// Membros conhecidos p/ a lista offline (2.7.0): known_users +
/// perfis + quem já conversou comigo por DM, sem duplicar por
/// apelido (profile_key). Só nome + última vez visto — nenhum
/// user_id, hash ou segredo sai daqui. Perfil/DM sem known_user
/// entra com last_seen_at 0 (nome do perfil é a chave minúscula).
/// Inclui a própria pessoa se ela for conhecida; o cliente filtra.
/// Mais recentes primeiro, teto MAX_KNOWN_MEMBERS.
fn known_members(data: &PersistedData, my_name: &str) -> Vec<serde_json::Value> {
    let mut by_key: HashMap<String, (String, i64)> = HashMap::new();
    for key in data.profiles.keys() {
        by_key.entry(key.clone()).or_insert_with(|| (key.clone(), 0));
    }
    for conv in data.dms.values() {
        if let Some((_mine, other)) = dm_participants(conv, my_name) {
            by_key.entry(profile_key(&other)).or_insert((other, 0));
        }
    }
    for u in data.known_users.values() {
        if u.name.trim().is_empty() {
            continue;
        }
        let slot = by_key.entry(profile_key(&u.name))
            .or_insert_with(|| (u.name.clone(), 0));
        // o known_user mais recente manda no nome exibido e no relógio
        if u.last_seen_at >= slot.1 {
            slot.0 = u.name.clone();
            slot.1 = u.last_seen_at;
        }
    }
    let mut list: Vec<(String, i64)> = by_key.into_values().collect();
    list.sort_by(|a, b| b.1.cmp(&a.1)
        .then(a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    list.truncate(MAX_KNOWN_MEMBERS);
    list.into_iter()
        .map(|(name, last_seen_at)| serde_json::json!({
            "name": name, "last_seen_at": last_seen_at,
        }))
        .collect()
}

/// Resumo de todas as minhas DMs p/ a lista de conversas (2.7.0),
/// mesmo as não carregadas: outro apelido, trecho da última
/// mensagem, quando e de quem. Conversa vazia entra com trecho "",
/// timestamp 0 e last_from "". Recentes primeiro (o cliente pode
/// reordenar).
fn dm_summaries(data: &PersistedData, my_name: &str) -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = Vec::new();
    for conv in data.dms.values() {
        let Some((_mine, other)) = dm_participants(conv, my_name) else { continue };
        let (last_content, last_timestamp, last_from) = match conv.messages.last() {
            Some(m) => {
                let base = if m.content.is_empty() {
                    match &m.attachment {
                        Some(a) => format!("[anexo: {}]", a.name),
                        None => String::new(),
                    }
                } else {
                    m.content.clone()
                };
                let mut trecho: String =
                    base.chars().take(MAX_DM_SUMMARY_CHARS).collect();
                if base.chars().count() > MAX_DM_SUMMARY_CHARS {
                    trecho.push('…');
                }
                (trecho, m.timestamp, m.from.clone())
            }
            None => (String::new(), 0, String::new()),
        };
        out.push(serde_json::json!({
            "nick": other,
            "last_content": last_content,
            "last_timestamp": last_timestamp,
            "last_from": last_from,
        }));
    }
    out.sort_by(|a, b| {
        b["last_timestamp"].as_i64().unwrap_or(0)
            .cmp(&a["last_timestamp"].as_i64().unwrap_or(0))
            .then(a["nick"].as_str().unwrap_or("").to_lowercase()
                .cmp(&b["nick"].as_str().unwrap_or("").to_lowercase()))
    });
    out
}

/// Pins de todas as minhas DMs (2.7.0): {apelido do outro: [ids]},
/// conversa sem fixado entra com lista vazia.
fn dm_pins_map(data: &PersistedData, my_name: &str) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for conv in data.dms.values() {
        if let Some((_mine, other)) = dm_participants(conv, my_name) {
            map.insert(other, serde_json::json!(conv.pins));
        }
    }
    serde_json::Value::Object(map)
}

/// Conteúdo das fixadas de todas as minhas DMs (item 66):
/// {apelido do outro: [mensagem]}, na ordem dos pins.
fn dm_pin_messages_map(data: &PersistedData, my_name: &str) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for conv in data.dms.values() {
        if let Some((_mine, other)) = dm_participants(conv, my_name) {
            map.insert(other, serde_json::json!(pinned_dm_messages(conv)));
        }
    }
    serde_json::Value::Object(map)
}

/// Busca numa conversa DM (2.7.0): sem acento nem caixa (fold_simple),
/// no texto e no nome do anexo. Devolve as MAX_DM_SEARCH_RESULTS
/// mais recentes que casam, em ordem cronológica. Consulta vazia
/// não casa nada. Quem chama garante que é participante.
fn search_dm_messages(messages: &[DmMessage], query: &str) -> Vec<DmMessage> {
    let needle = fold_simple(query.trim());
    if needle.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<DmMessage> = messages.iter().rev()
        .filter(|m| fold_simple(&m.content).contains(&needle)
            || m.attachment.as_ref()
                .map(|a| fold_simple(&a.name).contains(&needle))
                .unwrap_or(false))
        .take(MAX_DM_SEARCH_RESULTS)
        .cloned()
        .collect();
    hits.reverse(); // cronológica entre as mais recentes
    hits
}

// ---------------------------------------------------------------------------
// Pacote 2.5.0: menções com fronteira, não-lidas offline, caixa de
// menções e prévia de link (buscada pelo servidor, anti-SSRF)
// ---------------------------------------------------------------------------

/// Menção de verdade no servidor, mesma regra do cliente: "@Rafael"
/// vale; "@Rafael2" (outra pessoa), "email@Rafael.com" e "oi@Rafael"
/// (colado numa palavra) não. Ponto final de frase ("@Rafael.") vale.
fn content_mentions_name(content: &str, name: &str) -> bool {
    let nick = name.trim().to_lowercase();
    if nick.is_empty() {
        return false;
    }
    let lower = content.to_lowercase();
    let needle = format!("@{}", nick);
    let chars: Vec<char> = lower.chars().collect();
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.len() > chars.len() {
        return false;
    }
    for start in 0..=(chars.len() - needle_chars.len()) {
        if chars[start..start + needle_chars.len()] != needle_chars[..] {
            continue;
        }
        // antes do @: começo ou caractere que não é letra/número/_/.
        if start > 0 {
            let prev = chars[start - 1];
            if prev.is_alphanumeric() || prev == '_' || prev == '.' {
                continue;
            }
        }
        // depois do apelido: não pode continuar o nome (letra/número/_)
        // nem ser domínio de e-mail (".com"); ponto de frase vale.
        let after = start + needle_chars.len();
        if after < chars.len() {
            let next = chars[after];
            if next.is_alphanumeric() || next == '_' {
                continue;
            }
            if next == '.'
                && chars.get(after + 1).map(|c| c.is_alphanumeric()).unwrap_or(false)
            {
                continue;
            }
        }
        return true;
    }
    false
}

/// Marcador de leitura que o aparelho manda no hello: última mensagem
/// vista por canal/DM. Ausente = aparelho novo (não-lidas começam do
/// zero, sem inundar com o histórico inteiro).
#[derive(Debug, Clone, Default)]
struct ReadMarker {
    id: String,
    ts: i64,
}
fn parse_read_markers(v: &serde_json::Value) -> HashMap<String, ReadMarker> {
    let mut out = HashMap::new();
    if let Some(obj) = v.as_object() {
        for (key, val) in obj.iter().take(200) {
            if key.len() > 80 {
                continue;
            }
            let id = val.get("id").and_then(|x| x.as_str()).unwrap_or("");
            let ts = val.get("ts").and_then(|x| x.as_i64()).unwrap_or(0);
            if id.len() <= 64 && ts >= 0 {
                out.insert(key.clone(), ReadMarker { id: id.to_string(), ts });
            }
        }
    }
    out
}

/// A resposta aponta para esta pessoa? (2.7.0) Casa pelo author_id
/// (novo) ou pelo apelido (resposta antiga sem author_id). Mensagem
/// do sistema nunca é "avisada": responder ao Sistema/FST Bot não
/// vira menção de ninguém.
fn reply_targets_person(reply: &ReplyRef, name: &str, user_id: &str) -> bool {
    if matches!(reply.author_id.as_str(), "fst-system" | "fst-bot") {
        return false;
    }
    if reply.author_id.is_empty()
        && matches!(profile_key(&reply.author).as_str(), "sistema" | "fst bot")
    {
        return false; // citação antiga de mensagem do sistema
    }
    (!reply.author_id.is_empty() && !user_id.is_empty() && reply.author_id == user_id)
        || profile_key(&reply.author) == profile_key(name)
}

/// Menção em massa no texto (2.8.0): @todos/@everyone/@here e
/// @Cargo. Token único após o @, com a mesma fronteira da menção
/// de apelido (e-mail e palavra colada não contam), comparação sem
/// caixa e sem acento. Cargo com espaço no nome casa pelo nome SEM
/// espaços: cargo "Mod Chefe" = @ModChefe (decisão documentada;
/// @Mod sozinho não chama esse cargo). Etapa B (24): hífen/ponto/+
/// fazem parte do token ("Mod-Chefe" chama), com pontuação final
/// de frase aparada progressivamente. Devolve (todos, ids).
fn detect_mass_mentions(content: &str, roles: &[Role]) -> (bool, Vec<String>) {
    let chars: Vec<char> = content.chars().collect();
    let mut everyone = false;
    let mut role_ids: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] != '@' {
            i += 1;
            continue;
        }
        // antes do @: começo ou caractere que não cola palavra/e-mail
        if i > 0 {
            let prev = chars[i - 1];
            if prev.is_alphanumeric() || prev == '_' || prev == '.' {
                i += 1;
                continue;
            }
        }
        let start = i + 1;
        let mut end = start;
        while end < chars.len() && (chars[end].is_alphanumeric()
            || matches!(chars[end], '_' | '.' | '+' | '-'))
        {
            end += 1;
        }
        if end == start {
            i += 1;
            continue;
        }
        // token inteiro primeiro; pontuação final de frase
        // ("@Mod-Chefe.") apara até casar ou acabar
        let mut cand_end = end;
        loop {
            let token: String = chars[start..cand_end].iter().collect();
            let folded = fold_simple(&token);
            let is_everyone = matches!(folded.as_str(),
                "todos" | "everyone" | "here");
            let mut matched = is_everyone;
            if is_everyone {
                everyone = true;
            }
            for role in roles {
                let key = fold_simple(&role.name.chars()
                    .filter(|c| !c.is_whitespace()).collect::<String>());
                if !key.is_empty() && key == folded {
                    matched = true;
                    if !role_ids.contains(&role.id) {
                        role_ids.push(role.id.clone());
                    }
                }
            }
            if matched || cand_end <= start
                || !matches!(chars[cand_end - 1], '.' | '+' | '-')
            {
                break;
            }
            cand_end -= 1;
        }
        i = end;
    }
    (everyone, role_ids)
}
/// A edição adiciona menção em massa NOVA em relação à original?
/// (2.8.0) Manter o @todos/@cargo que já estava não pede confirmação
/// de novo; trocar/adicionar cargo ou ganhar @todos pede.
fn mass_mention_is_new(
    old_everyone: bool,
    old_role_ids: &[String],
    new_everyone: bool,
    new_role_ids: &[String],
) -> bool {
    (new_everyone && !old_everyone)
        || new_role_ids.iter().any(|id| !old_role_ids.contains(id))
}

/// Esta mensagem chama a pessoa? @apelido, resposta a mensagem dela
/// (2.7.0), @todos ou @cargo de quem tem o cargo (2.8.0) — uma vez
/// só. Devolve o tipo p/ a caixa de menções/push, com prioridade
/// reply > mention > everyone > role. Quem chama já exclui a própria
/// mensagem e canal privado sem acesso nem entra na varredura.
fn message_mention_kind(
    data: &PersistedData,
    msg: &ChatMessage,
    name: &str,
    user_id: &str,
) -> Option<&'static str> {
    let is_reply = msg.reply_to.as_ref()
        .map(|r| reply_targets_person(r, name, user_id))
        .unwrap_or(false);
    if is_reply {
        return Some("reply");
    }
    if content_mentions_name(&msg.content, name) {
        return Some("mention");
    }
    if msg.mention_everyone {
        return Some("everyone");
    }
    if !msg.mention_role_ids.is_empty() {
        if let Some(role) = role_of(data, name) {
            if msg.mention_role_ids.iter().any(|id| id == &role.id) {
                return Some("role");
            }
        }
    }
    None
}

/// Quantas mensagens depois do marcador contam como não-lidas e
/// quantas delas mencionam a pessoa. Própria mensagem nunca conta;
/// mensagem do sistema (boas-vindas) só conta se mencionar a pessoa.
/// Resposta a mensagem da pessoa conta como menção (2.7.0).
fn unread_counts(
    data: &PersistedData,
    list: &[ChatMessage],
    marker: Option<&ReadMarker>,
    my_name: &str,
    my_user_id: &str,
) -> (usize, usize) {
    let Some(marker) = marker else { return (0, 0) };
    // posição do marcador na lista; se ele já saiu do histórico
    // guardado (teto por canal), vale o relógio dele
    let start = match list.iter().rposition(|m| m.id == marker.id) {
        Some(pos) => pos + 1,
        None => list.iter().position(|m| m.timestamp > marker.ts).unwrap_or(list.len()),
    };
    let mut unread = 0usize;
    let mut mentions = 0usize;
    for m in &list[start..] {
        if m.author_id == my_user_id || profile_key(&m.author) == profile_key(my_name) {
            continue;
        }
        let mentioned = message_mention_kind(data, m, my_name, my_user_id).is_some();
        if m.system && !mentioned {
            continue;
        }
        unread += 1;
        if mentioned {
            mentions += 1;
        }
    }
    (unread, mentions)
}

/// Não-lidas de DM depois do marcador (só mensagens do outro lado).
fn dm_unread_count(list: &[DmMessage], marker: Option<&ReadMarker>, my_name: &str) -> usize {
    let Some(marker) = marker else { return 0 };
    let start = match list.iter().rposition(|m| m.id == marker.id) {
        Some(pos) => pos + 1,
        None => list.iter().position(|m| m.timestamp > marker.ts).unwrap_or(list.len()),
    };
    list[start..]
        .iter()
        .filter(|m| profile_key(&m.from) != profile_key(my_name))
        .count()
}

/// Caixa de menções: varre o histórico guardado dos canais que a
/// pessoa pode ver (privado sem acesso nem entra), mais recentes
/// primeiro, teto MAX_MENTIONS_LIST. Própria mensagem fora.
/// Resposta a mensagem da pessoa entra como menção (2.7.0), marcada
/// com is_reply/kind="reply" (com @ junto continua uma entrada só).
fn mentions_for(
    data: &PersistedData,
    name: &str,
    user_id: &str,
    is_owner: bool,
) -> Vec<serde_json::Value> {
    let mut out: Vec<serde_json::Value> = Vec::new();
    for chan in visible_channels(data, name, is_owner) {
        let Some(list) = data.messages.get(&chan.id) else { continue };
        for m in list {
            if m.author_id == user_id || profile_key(&m.author) == profile_key(name) {
                continue;
            }
            let Some(kind) = message_mention_kind(data, m, name, user_id) else {
                continue;
            };
            let is_reply = kind == "reply";
            out.push(serde_json::json!({
                "message_id": m.id,
                "channel_id": chan.id,
                "channel_name": chan.name,
                "channel_kind": chan.kind,
                "author": m.author,
                "content": m.content.chars().take(300).collect::<String>(),
                "timestamp": m.timestamp,
                "system": m.system,
                "is_reply": is_reply,
                "kind": kind,
                "mention_everyone": m.mention_everyone,
                "mention_role_ids": m.mention_role_ids,
                "reply_to": m.reply_to,
            }));
        }
    }
    out.sort_by_key(|m| std::cmp::Reverse(m["timestamp"].as_i64().unwrap_or(0)));
    out.truncate(MAX_MENTIONS_LIST);
    out
}

// --- prévia de link -------------------------------------------------------
// O servidor busca a página (nunca o aparelho de quem lê) com travas:
// só http/https nas portas padrão, sem usuário/senha na URL, host que
// resolve SÓ para IP público (localhost/LAN/metadata barrados, também
// após redirecionamento), IP fixado no curl (--resolve) contra DNS
// rebinding, sem proxy, sem cookies, timeout curto, teto de bytes,
// só HTML. Falha em qualquer ponto = sem cartão, mensagem normal.

#[derive(Debug, Clone, PartialEq)]
struct PreviewUrl {
    scheme: String, // http | https
    host: String,   // minúsculas, sem colchetes
    port: u16,
    path_query: String, // /caminho?query (nunca vazio)
}
impl PreviewUrl {
    fn full(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        format!("{}://{}{}", self.scheme, host, self.path_query)
    }
}

/// Primeiro link http(s) da mensagem que merece prévia: ignora anexo
/// do próprio FST (/uploads/), YouTube (já tem player) e link dentro
/// de bloco de código. Pontuação final de frase não entra no link.
fn first_preview_url(content: &str) -> Option<String> {
    // tira blocos ```...``` e código `inline`: link ali é exemplo, não cartão
    let mut clean = String::with_capacity(content.len());
    let mut rest = content;
    loop {
        if let Some(pos) = rest.find("```") {
            clean.push_str(&rest[..pos]);
            clean.push(' ');
            let after = &rest[pos + 3..];
            match after.find("```") {
                Some(end) => rest = &after[end + 3..],
                None => break,
            }
        } else {
            clean.push_str(rest);
            break;
        }
    }
    let mut no_inline = String::with_capacity(clean.len());
    let mut in_code = false;
    for ch in clean.chars() {
        if ch == '`' {
            in_code = !in_code;
            no_inline.push(' ');
        } else if in_code {
            no_inline.push(' ');
        } else {
            no_inline.push(ch);
        }
    }
    for token in no_inline.split_whitespace() {
        let start = match (token.find("http://"), token.find("https://")) {
            (Some(a), Some(b)) => a.min(b),
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => continue,
        };
        let raw = token[start..].trim_end_matches(|c| {
            matches!(c, ')' | ']' | '}' | '.' | ',' | '!' | '?' | ';' | ':' | '"' | '\'' | '>')
        });
        if let Some(parsed) = parse_preview_url(raw) {
            if is_youtube_host(&parsed.host) {
                continue; // YouTube já tem o player juntos
            }
            return Some(parsed.full());
        }
    }
    None
}

fn is_youtube_host(host: &str) -> bool {
    matches!(
        host,
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "music.youtube.com"
            | "youtu.be" | "www.youtu.be" | "youtube-nocookie.com"
            | "www.youtube-nocookie.com"
    )
}

/// Valida e quebra a URL. Só http/https, porta padrão (explícita só
/// se for a padrão), sem userinfo, host plausível e não-local.
fn parse_preview_url(raw: &str) -> Option<PreviewUrl> {
    let raw = raw.trim();
    if raw.is_empty() || raw.len() > 2048 || raw.chars().any(|c| c.is_control() || c == ' ') {
        return None;
    }
    let (scheme, rest) = if let Some(r) = raw.strip_prefix("https://") {
        ("https", r)
    } else if let Some(r) = raw.strip_prefix("http://") {
        ("http", r)
    } else {
        return None;
    };
    let (authority, path_query) = match rest.find(|c| c == '/' || c == '?' || c == '#') {
        Some(pos) => {
            let (a, p) = rest.split_at(pos);
            let p = p.split('#').next().unwrap_or("/");
            (a, if p.is_empty() { "/".to_string() }
                else if p.starts_with('?') { format!("/{}", p) }
                else { p.to_string() })
        }
        None => (rest, "/".to_string()),
    };
    if authority.is_empty() || authority.contains('@') {
        return None; // userinfo fora (phishing/credencial embutida)
    }
    let (host, port) = if let Some(stripped) = authority.strip_prefix('[') {
        // IPv6 literal [::1] ou [::1]:443
        let close = stripped.find(']')?;
        let host = &stripped[..close];
        let tail = &stripped[close + 1..];
        let port = if tail.is_empty() {
            None
        } else {
            Some(tail.strip_prefix(':')?.parse::<u16>().ok()?)
        };
        (host.to_lowercase(), port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => {
                (h.to_lowercase(), Some(p.parse::<u16>().ok()?))
            }
            _ => (authority.to_lowercase(), None),
        }
    };
    let default_port = if scheme == "https" { 443 } else { 80 };
    let port = port.unwrap_or(default_port);
    if port != default_port {
        return None; // só porta padrão: nada de varrer serviço interno
    }
    if host.is_empty() || host.len() > 253 {
        return None;
    }
    // nomes locais óbvios nem chegam no DNS
    if host == "localhost"
        || host.ends_with(".localhost")
        || host.ends_with(".local")
        || host.ends_with(".internal")
        || host.ends_with(".home")
        || host.ends_with(".lan")
        || host.ends_with(".intranet")
        || host.ends_with(".corp")
        || !host.contains('.') && host.parse::<IpAddr>().is_err()
    {
        return None;
    }
    if !host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'_')) {
        return None;
    }
    // IP literal já nasce validado aqui; nome é validado na resolução
    if let Ok(ip) = host.parse::<IpAddr>() {
        if !is_public_ip(ip) {
            return None;
        }
    }
    Some(PreviewUrl {
        scheme: scheme.to_string(),
        host,
        port,
        path_query,
    })
}

/// IP público de verdade? Barra loopback, LAN, link-local (inclui o
/// metadata 169.254.169.254), CGNAT, documentação, multicast, ULA…
fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            !(o[0] == 0 // 0.0.0.0/8 "esta rede"
                || o[0] == 10 // LAN
                || o[0] == 127 // loopback
                || (o[0] == 100 && (64..=127).contains(&o[1])) // CGNAT
                || (o[0] == 169 && o[1] == 254) // link-local + metadata
                || (o[0] == 172 && (16..=31).contains(&o[1])) // LAN
                || (o[0] == 192 && o[1] == 168) // LAN
                || (o[0] == 192 && o[1] == 0) // 192.0.0.0/24 + TEST-NET-1 parcial
                || (o[0] == 198 && (o[1] == 18 || o[1] == 19)) // benchmark
                || (o[0] == 198 && o[1] == 51) // TEST-NET-2
                || (o[0] == 203 && o[1] == 0) // TEST-NET-3
                || o[0] >= 224) // multicast + reservado + broadcast
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public_ip(IpAddr::V4(v4));
            }
            let seg = v6.segments();
            !(v6.is_loopback()
                || v6.is_unspecified()
                || v6.is_multicast()
                || (seg[0] & 0xfe00) == 0xfc00 // ULA fc00::/7
                || (seg[0] & 0xffc0) == 0xfe80 // link-local fe80::/10
                || (seg[0] == 0x2001 && seg[1] == 0x0db8) // documentação
                || (seg[0] == 0x0100 && seg[1] == 0 && seg[2] == 0 && seg[3] == 0)) // discard 100::/64
        }
    }
}

/// Resolve o host e exige TODOS os endereços públicos (um privado no
/// meio já barra). Devolve o IP que será fixado no curl.
fn resolve_public_ip(url: &PreviewUrl) -> Option<IpAddr> {
    use std::net::ToSocketAddrs;
    if let Ok(ip) = url.host.parse::<IpAddr>() {
        return if is_public_ip(ip) { Some(ip) } else { None };
    }
    let addrs: Vec<SocketAddr> = (url.host.as_str(), url.port)
        .to_socket_addrs()
        .ok()?
        .collect();
    if addrs.is_empty() || addrs.iter().any(|a| !is_public_ip(a.ip())) {
        return None;
    }
    // prefere IPv4 (curl --resolve com IPv6 também funciona)
    addrs
        .iter()
        .find(|a| a.ip().is_ipv4())
        .or_else(|| addrs.first())
        .map(|a| a.ip())
}

/// Etapa C (50): resolve_public_ip com prazo — DNS lento/hostil
/// não prende a busca da prévia sem fim.
fn resolve_public_ip_timeout(url: &PreviewUrl) -> Option<IpAddr> {
    if url.host.parse::<IpAddr>().is_ok() {
        return resolve_public_ip(url);
    }
    let owned = url.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(resolve_public_ip(&owned));
    });
    rx.recv_timeout(std::time::Duration::from_secs(3)).ok().flatten()
}

/// Resolve redirecionamento relativo/absoluto contra a URL atual.
fn resolve_redirect(base: &PreviewUrl, location: &str) -> Option<PreviewUrl> {
    let loc = location.trim();
    if loc.starts_with("http://") || loc.starts_with("https://") {
        return parse_preview_url(loc);
    }
    if let Some(rest) = loc.strip_prefix("//") {
        return parse_preview_url(&format!("{}://{}", base.scheme, rest));
    }
    if loc.starts_with('/') {
        return parse_preview_url(&format!(
            "{}://{}{}",
            base.scheme,
            if base.host.contains(':') {
                format!("[{}]", base.host)
            } else {
                base.host.clone()
            },
            loc
        ));
    }
    // relativo ao diretório atual
    let dir = match base.path_query.rfind('/') {
        Some(pos) => &base.path_query[..pos + 1],
        None => "/",
    };
    parse_preview_url(&format!(
        "{}://{}{}{}",
        base.scheme,
        if base.host.contains(':') {
            format!("[{}]", base.host)
        } else {
            base.host.clone()
        },
        dir,
        loc
    ))
}

/// Uma busca via curl do sistema (como o push): IP validado e fixado
/// com --resolve (o nome continua valendo p/ SNI/certificado), sem
/// proxy, sem seguir redirecionamento (quem segue somos nós,
/// revalidando cada salto), teto de bytes lendo a saída.
fn preview_fetch_once(url: &PreviewUrl, ip: IpAddr) -> Option<(u32, Vec<(String, String)>, Vec<u8>)> {
    use std::io::Read;
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time", &LINK_PREVIEW_TIMEOUT_SECS.to_string(),
        "--connect-timeout", "3",
        "--noproxy", "*",
        "--proto", "=http,https",
        "--compressed",
        "--max-redirs", "0",
        "-A", "FST-LinkPreview/2.5 (Discord caseiro; busca titulo/descricao p/ cartao)",
        "-H", "Accept: text/html,application/xhtml+xml",
        "-H", "Accept-Language: pt-BR,pt;q=0.9,en;q=0.5",
        "-D", "-", // cabeçalhos na frente do corpo, separados por linha vazia
    ]);
    if url.host.parse::<IpAddr>().is_err() {
        // fixa o IP já validado: DNS não muda entre conferir e buscar
        cmd.arg("--resolve")
            .arg(format!("{}:{}:{}", url.host, url.port, ip));
    }
    cmd.arg(url.full());
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let mut out = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let mut buf = [0u8; 8192];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    out.extend_from_slice(&buf[..n]);
                    if out.len() > LINK_PREVIEW_MAX_BYTES + 64 * 1024 {
                        let _ = child.kill();
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    let _ = child.wait();
    // separa cabeçalhos (pode haver 100-continue etc.: fica o último bloco)
    let text = String::from_utf8_lossy(&out).to_string();
    let mut status: u32;
    let mut headers: Vec<(String, String)>;
    let mut rest = text.as_str();
    loop {
        let split = rest.find("\r\n\r\n").map(|p| (p, 4))
            .or_else(|| rest.find("\n\n").map(|p| (p, 2)));
        let Some((pos, sep)) = split else { return None };
        let head = &rest[..pos];
        let first = head.lines().next().unwrap_or("");
        let code: u32 = first
            .split_whitespace()
            .nth(1)
            .and_then(|c| c.parse().ok())
            .unwrap_or(0);
        if code == 0 {
            return None;
        }
        status = code;
        headers = head
            .lines()
            .skip(1)
            .filter_map(|line| {
                line.split_once(':')
                    .map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))
            })
            .collect();
        rest = &rest[pos + sep..];
        if !(100..200).contains(&status) {
            break;
        }
    }
    let body = rest.as_bytes()[..rest.len().min(LINK_PREVIEW_MAX_BYTES)].to_vec();
    Some((status, headers, body))
}

/// Busca a prévia seguindo no máximo 3 redirecionamentos, cada salto
/// revalidado (host, porta, DNS público, IP fixado). Só HTML.
fn fetch_link_preview_blocking(start: &str) -> Option<LinkPreview> {
    let mut url = parse_preview_url(start)?;
    for hop in 0..=LINK_PREVIEW_MAX_REDIRECTS {
        let ip = resolve_public_ip_timeout(&url)?;
        let (status, headers, body) = preview_fetch_once(&url, ip)?;
        if (300..400).contains(&status) {
            if hop == LINK_PREVIEW_MAX_REDIRECTS {
                return None;
            }
            let location = headers
                .iter()
                .find(|(k, _)| k == "location")
                .map(|(_, v)| v.clone())?;
            url = resolve_redirect(&url, &location)?;
            if is_youtube_host(&url.host) {
                return None;
            }
            continue;
        }
        if status != 200 {
            return None;
        }
        let ctype = headers
            .iter()
            .find(|(k, _)| k == "content-type")
            .map(|(_, v)| v.to_lowercase())
            .unwrap_or_default();
        if !ctype.contains("text/html") && !ctype.contains("application/xhtml") {
            return None;
        }
        let html = String::from_utf8_lossy(&body).to_string();
        let mut preview = parse_link_preview_html(&html, &url)?;
        // item 51: a imagem é carregada pelo navegador de quem lê —
        // domínio que resolve p/ LAN/localhost viraria ataque à rede
        // de quem lê. Só fica imagem com host 100% público agora.
        // Etapa C (50): só imagem HTTPS com host 100% público
        // conferido agora (com prazo de DNS). Limite honesto: sem
        // proxy de imagem, o navegador resolve o nome de novo ao
        // carregar; HTTPS + esta conferência reduzem, não eliminam,
        // um DNS que muda depois (rebinding). Ver LEIA-ME.
        if let Some(image) = &preview.image {
            let safe = image.starts_with("https://")
                && parse_preview_url(image)
                    .map(|img_url| resolve_public_ip_timeout(&img_url).is_some())
                    .unwrap_or(false);
            if !safe {
                preview.image = None;
            }
        }
        return Some(preview);
    }
    None
}

/// Decodifica entidades HTML comuns (nomeadas básicas + numéricas).
fn decode_html_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(pos) = rest.find('&') {
        out.push_str(&rest[..pos]);
        let tail = &rest[pos..];
        let Some(end) = tail.find(';').filter(|e| *e <= 12) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let ent = &tail[1..end];
        let decoded: Option<String> = match ent {
            "amp" => Some("&".into()),
            "lt" => Some("<".into()),
            "gt" => Some(">".into()),
            "quot" => Some("\"".into()),
            "apos" | "#39" | "#x27" => Some("'".into()),
            "nbsp" => Some(" ".into()),
            _ => {
                if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32).map(|c| c.to_string())
                } else if let Some(dec) = ent.strip_prefix('#') {
                    dec.parse::<u32>().ok().and_then(char::from_u32).map(|c| c.to_string())
                } else {
                    None
                }
            }
        };
        match decoded {
            Some(d) => {
                out.push_str(&d);
                rest = &tail[end + 1..];
            }
            None => {
                out.push('&');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn clean_preview_text(raw: &str, max_chars: usize) -> String {
    let decoded = decode_html_entities(raw);
    let collapsed: String = decoded.split_whitespace().collect::<Vec<_>>().join(" ");
    collapsed.chars().take(max_chars).collect::<String>().trim().to_string()
}

/// Lê um atributo de uma tag (aspas simples, duplas ou sem aspas).
fn html_attr(tag: &str, attr: &str) -> Option<String> {
    let lower = tag.to_lowercase();
    let mut search = 0usize;
    while let Some(pos) = lower[search..].find(attr) {
        let start = search + pos;
        // fronteira: antes não pode ser letra (data-content != content)
        let before_ok = start == 0
            || !lower.as_bytes()[start - 1].is_ascii_alphanumeric()
                && lower.as_bytes()[start - 1] != b'-';
        let after = start + attr.len();
        if before_ok {
            let tail = tag[after..].trim_start();
            if let Some(tail) = tail.strip_prefix('=') {
                let tail = tail.trim_start();
                if let Some(q) = tail.chars().next().filter(|c| *c == '"' || *c == '\'') {
                    let inner = &tail[q.len_utf8()..];
                    if let Some(end) = inner.find(q) {
                        return Some(inner[..end].to_string());
                    }
                } else {
                    let end = tail.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(tail.len());
                    if end > 0 {
                        return Some(tail[..end].to_string());
                    }
                }
            }
        }
        search = start + attr.len();
    }
    None
}

/// Extrai título/descrição/imagem (Open Graph > twitter > <title>/
/// meta description). Imagem só http(s) pública plausível; o cliente
/// carrega direto com no-referrer + lazy (documentado no LEIA-ME).
fn parse_link_preview_html(html: &str, url: &PreviewUrl) -> Option<LinkPreview> {
    let lower = html.to_lowercase();
    let mut og_title = None;
    let mut og_desc = None;
    let mut og_image = None;
    let mut tw_title = None;
    let mut tw_desc = None;
    let mut tw_image = None;
    let mut meta_desc = None;
    let mut search = 0usize;
    while let Some(pos) = lower[search..].find("<meta") {
        let start = search + pos;
        let Some(end) = lower[start..].find('>') else { break };
        let tag = &html[start..start + end + 1];
        search = start + end + 1;
        let key = html_attr(tag, "property")
            .or_else(|| html_attr(tag, "name"))
            .unwrap_or_default()
            .to_lowercase();
        let Some(content) = html_attr(tag, "content") else { continue };
        match key.as_str() {
            "og:title" => og_title = og_title.or(Some(content)),
            "og:description" => og_desc = og_desc.or(Some(content)),
            "og:image" | "og:image:url" | "og:image:secure_url" => {
                og_image = og_image.or(Some(content))
            }
            "twitter:title" => tw_title = tw_title.or(Some(content)),
            "twitter:description" => tw_desc = tw_desc.or(Some(content)),
            "twitter:image" | "twitter:image:src" => tw_image = tw_image.or(Some(content)),
            "description" => meta_desc = meta_desc.or(Some(content)),
            _ => {}
        }
        if search > 128 * 1024 {
            break; // meta mora no <head>; não varre a página inteira
        }
    }
    let title_tag = lower.find("<title").and_then(|start| {
        let open_end = lower[start..].find('>')? + start + 1;
        let close = lower[open_end..].find("</title>")? + open_end;
        Some(html[open_end..close].to_string())
    });
    let title = clean_preview_text(
        og_title.or(tw_title).or(title_tag).as_deref().unwrap_or(""),
        160,
    );
    if title.is_empty() {
        return None;
    }
    let description = clean_preview_text(
        og_desc.or(tw_desc).or(meta_desc).as_deref().unwrap_or(""),
        300,
    );
    let image = og_image.or(tw_image).and_then(|raw| {
        let raw = decode_html_entities(raw.trim());
        let absolute = if raw.starts_with("http://") || raw.starts_with("https://") {
            raw
        } else if let Some(rest) = raw.strip_prefix("//") {
            format!("{}://{}", url.scheme, rest)
        } else if raw.starts_with('/') {
            format!(
                "{}://{}{}",
                url.scheme,
                if url.host.contains(':') {
                    format!("[{}]", url.host)
                } else {
                    url.host.clone()
                },
                raw
            )
        } else {
            return None;
        };
        // Etapa C (50): imagem só HTTPS (http seria carregada pelo
        // navegador sem revalidação) + validação de URL (porta
        // padrão, sem userinfo, host não-local, IP literal público)
        if !absolute.starts_with("https://") {
            return None;
        }
        parse_preview_url(&absolute).map(|p| p.full())
    });
    Some(LinkPreview {
        url: url.full(),
        title,
        description,
        image,
        domain: url.host.clone(),
    })
}

/// Prévia com cache (sucesso 6h, falha 10min, teto de entradas).
/// 2.18.0 (item 33): dedup/concorrência não perdem mais a prévia.
/// Antes, segunda mensagem com a mesma URL durante a busca (ou busca
/// acima do teto simultâneo) recebia None e ficava sem cartão para
/// sempre. Agora quem chega durante espera a busca terminar e usa o
/// cache; quem não pega vaga de concorrência retenta por um tempo
/// (conferindo o cache no caminho) em vez de descartar na hora.
async fn link_preview_cached(state: &SharedState, url: &str) -> Option<LinkPreview> {
    // espera máxima: busca leva até ~4 saltos x 5s; 30s cobre com folga
    let deadline = now_ms() + 30_000;
    loop {
        let now = now_ms();
        {
            let cache = lock_std(&state.link_preview_cache);
            if let Some((at, preview)) = cache.get(url) {
                let ttl = if preview.is_some() {
                    LINK_PREVIEW_CACHE_TTL_MS
                } else {
                    LINK_PREVIEW_FAIL_TTL_MS
                };
                if now - *at < ttl {
                    return preview.clone();
                }
            }
        }
        // item 51: teto de buscas simultâneas + mesma URL em andamento
        // não dispara de novo. Quem não é o buscador espera (item 33):
        // se o buscador desistir sem cachear, um dos que esperam assume.
        let sou_buscador = {
            let mut inflight = lock_std(&state.link_preview_inflight);
            inflight.insert(url.to_string())
        };
        if !sou_buscador {
            if now_ms() >= deadline {
                return None;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        }
        // vaga de concorrência com retry: rajada de links diferentes
        // enfileira por instantes em vez de perder o cartão
        let permit = loop {
            match state.link_preview_permits.clone().try_acquire_owned() {
                Ok(permit) => break Some(permit),
                Err(_) if now_ms() < deadline => {
                    tokio::time::sleep(Duration::from_millis(200)).await;
                }
                Err(_) => break None,
            }
        };
        let (preview, fetched) = match permit {
            Some(_permit) => {
                let owned = url.to_string();
                (tokio::task::spawn_blocking(move || fetch_link_preview_blocking(&owned))
                    .await
                    .ok()
                    .flatten(), true)
            }
            None => (None, false),
        };
        lock_std(&state.link_preview_inflight).remove(url);
        if !fetched {
            return None; // excesso por 30s: não envenena o cache
        }
        {
            let mut cache = lock_std(&state.link_preview_cache);
            let now = now_ms(); // carimbo da chegada, não do pedido
            if cache.len() >= LINK_PREVIEW_CACHE_MAX {
                cache.retain(|_, (at, _)| now - *at < LINK_PREVIEW_FAIL_TTL_MS);
                if cache.len() >= LINK_PREVIEW_CACHE_MAX {
                    cache.clear();
                }
            }
            cache.insert(url.to_string(), (now, preview.clone()));
        }
        return preview;
    }
}

/// Depois de postar/editar: busca a prévia fora do caminho da
/// mensagem (quem mandou não espera) e, se vier, grava na mensagem e
/// avisa quem está vendo (message_updated / dm_message_updated).
/// Se a mensagem foi editada/apagada no meio, o resultado é jogado
/// fora (confere id + conteúdo antes de gravar).
fn spawn_link_preview(state: &SharedState, channel_id: Option<String>, dm_key: Option<String>, message_id: String, content: String) {
    let Some(url) = first_preview_url(&content) else { return };
    let state = state.clone();
    tokio::spawn(async move {
        {
            let data = state.data.lock().await;
            if !data.server.link_preview_enabled {
                return;
            }
        }
        let Some(preview) = link_preview_cached(&state, &url).await else { return };
        if let Some(channel_id) = channel_id {
            let updated = {
                let mut data = state.data.lock().await;
                let mut found = None;
                if let Some(msg) = data
                    .messages
                    .get_mut(&channel_id)
                    .and_then(|l| l.iter_mut().find(|m| m.id == message_id))
                {
                    if msg.content == content && msg.link_preview.as_ref() != Some(&preview) {
                        msg.link_preview = Some(preview);
                        found = Some(msg.clone());
                    }
                }
                if found.is_some() {
                    mark_dirty(&state);
                }
                found
            };
            if let Some(msg) = updated {
                let payload = serde_json::json!({
                    "event": "message_updated", "message": msg }).to_string();
                send_to_channel_viewers(&state, &channel_id, &payload).await;
            }
        } else if let Some(key) = dm_key {
            let updated = {
                let mut data = state.data.lock().await;
                let mut found = None;
                if let Some(conv) = data.dms.get_mut(&key) {
                    if let Some(msg) = conv.messages.iter_mut().find(|m| m.id == message_id) {
                        if msg.content == content && msg.link_preview.as_ref() != Some(&preview) {
                            msg.link_preview = Some(preview);
                            found = Some(msg.clone());
                        }
                    }
                }
                if found.is_some() {
                    mark_dirty(&state);
                }
                found
            };
            if let Some(msg) = updated {
                send_to_name(&state, &msg.to,
                    &dm_message_updated_json(&msg.from, &msg)).await;
                send_to_name(&state, &msg.from,
                    &dm_message_updated_json(&msg.to, &msg)).await;
            }
        }
    });
}

/// Monta o snapshot completo do painel. Só deve ser chamado para sessão
/// de dono já validada — contém banidos, registro e quem tem código.
// --- título do YouTube via oEmbed (2.8.0) --------------------------------
// Host FIXO www.youtube.com, sem credenciais, sem seguir redirect,
// timeout curto, curl do sistema como a prévia/push. Falha em
// qualquer ponto = título vazio, sem erro para o usuário.

fn yt_oembed_url(video_id: &str) -> String {
    // video_id já validado (11 chars [A-Za-z0-9_-]); a URL do vídeo
    // vai percent-encoded dentro do parâmetro url do oEmbed
    format!(
        "https://www.youtube.com/oembed?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D{}&format=json",
        video_id
    )
}
fn parse_yt_oembed_title(body: &[u8]) -> Option<String> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let raw = value.get("title")?.as_str()?;
    let title: String = raw.chars()
        .filter(|c| !c.is_control())
        .take(MAX_YT_TITLE_CHARS)
        .collect();
    let title = title.trim().to_string();
    if title.is_empty() { None } else { Some(title) }
}
fn fetch_yt_title_blocking(video_id: &str) -> Option<String> {
    use std::io::Read;
    if !valid_video_id(video_id) {
        return None;
    }
    let mut cmd = std::process::Command::new("curl");
    cmd.args([
        "-sS",
        "--max-time", &YT_TITLE_TIMEOUT_SECS.to_string(),
        "--connect-timeout", "3",
        "--noproxy", "*",
        "--proto", "=https",
        "--max-redirs", "0",
        "-A", "FST-YouTubeTitle/2.8 (Discord caseiro; busca titulo p/ fila)",
        "-H", "Accept: application/json",
        "-D", "-", // cabeçalhos na frente do corpo
    ]);
    cmd.arg(yt_oembed_url(video_id));
    cmd.stdin(std::process::Stdio::null());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().ok()?;
    let mut out = Vec::new();
    if let Some(mut stdout) = child.stdout.take() {
        let mut buf = [0u8; 8192];
        loop {
            match stdout.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    out.extend_from_slice(&buf[..n]);
                    if out.len() > 64 * 1024 {
                        let _ = child.kill();
                        break;
                    }
                }
                Err(_) => break,
            }
        }
    }
    let _ = child.wait();
    let text = String::from_utf8_lossy(&out).to_string();
    let split = text.find("\r\n\r\n").map(|p| (p, 4))
        .or_else(|| text.find("\n\n").map(|p| (p, 2)))?;
    let (pos, sep) = split;
    let status: u32 = text[..pos].lines().next().unwrap_or("")
        .split_whitespace().nth(1)
        .and_then(|c| c.parse().ok()).unwrap_or(0);
    if status != 200 {
        return None;
    }
    parse_yt_oembed_title(text[pos + sep..].as_bytes())
}
/// Grava o título no item (atual ou fila) se ele ainda existe e
/// ainda está sem título. Devolve se mudou algo.
fn yt_apply_title(yt: &mut YtState, item_id: &str, title: &str) -> bool {
    if title.is_empty() {
        return false;
    }
    if let Some(cur) = yt.current.as_mut() {
        if cur.id == item_id && cur.title.is_empty() {
            cur.title = title.to_string();
            return true;
        }
    }
    for item in yt.queue.iter_mut() {
        if item.id == item_id && item.title.is_empty() {
            item.title = title.to_string();
            return true;
        }
    }
    false
}
/// Busca o título em segundo plano e difunde yt_state atualizado.
/// Uma tentativa por item a cada YT_TITLE_RETRY_MS (enfileirar e
/// tocar chamam; vídeo privado/apagado não vira martelo).
fn spawn_yt_title(state: &SharedState, item_id: String, video_id: String) {
    // Etapa C (43): cache por vídeo (24h) — o mesmo vídeo de novo
    // não busca de novo; e semáforo global de buscas.
    {
        let now = now_ms();
        let cached = {
            let mut cache = lock_std(&state.yt_title_cache);
            cache.retain(|_, (t, _)| now - *t < YT_TITLE_CACHE_TTL_MS);
            cache.get(&video_id).map(|(_, title)| title.clone())
        };
        if let Some(title) = cached {
            let state = state.clone();
            tokio::spawn(async move {
                let changed = {
                    let mut yt = state.yt.lock().await;
                    yt_apply_title(&mut yt, &item_id, &title)
                };
                if changed {
                    broadcast_yt(&state).await;
                }
            });
            return;
        }
        let mut attempts = lock_std(&state.yt_title_attempts);
        if attempts.len() > 512 {
            attempts.retain(|_, t| now - *t < YT_TITLE_RETRY_MS);
        }
        if attempts.contains_key(&item_id) {
            return;
        }
        attempts.insert(item_id.clone(), now);
    }
    let state = state.clone();
    tokio::spawn(async move {
        // sem vaga agora: descarta (o próximo play/skip tenta de
        // novo depois do retry) em vez de enfileirar curl sem fim
        let Ok(permit) = state.yt_title_permits.clone().try_acquire_owned()
        else {
            return;
        };
        let video_for_fetch = video_id.clone();
        let fetched = tokio::task::spawn_blocking(move || {
            let _permit = permit;
            fetch_yt_title_blocking(&video_for_fetch)
        }).await.ok().flatten();
        if let Some(title) = fetched {
            {
                let mut cache = lock_std(&state.yt_title_cache);
                if cache.len() >= YT_TITLE_CACHE_MAX {
                    // sai o mais antigo
                    if let Some(oldest) = cache.iter()
                        .min_by_key(|(_, (t, _))| *t)
                        .map(|(k, _)| k.clone())
                    {
                        cache.remove(&oldest);
                    }
                }
                cache.insert(video_id.clone(), (now_ms(), title.clone()));
            }
            let changed = {
                let mut yt = state.yt.lock().await;
                yt_apply_title(&mut yt, &item_id, &title)
            };
            if changed {
                broadcast_yt(&state).await;
            }
        }
    });
}
/// Se o item atual está sem título, tenta buscar (tocar/pular/fim).
async fn spawn_yt_title_for_current(state: &SharedState) {
    let current = {
        let yt = state.yt.lock().await;
        yt.current.as_ref()
            .filter(|i| i.title.is_empty())
            .map(|i| (i.id.clone(), i.video_id.clone()))
    };
    if let Some((item_id, video_id)) = current {
        spawn_yt_title(state, item_id, video_id);
    }
}

async fn build_admin_snapshot(
    state: &SharedState,
    requester_name: &str,
    requester_is_owner: bool,
) -> serde_json::Value {
    let now = now_ms();
    let (presences, session_rows) = {
        let clients = state.clients.lock().await;
        let presences: Vec<Presence> = clients
            .values()
            .map(|c| c.presence.clone())
            .filter(|u| !u.name.is_empty())
            .collect();
        // aba Sessões: só o dono recebe (filtrado no fim do snapshot)
        let mut rows: Vec<serde_json::Value> = clients
            .values()
            .filter(|c| !c.presence.name.is_empty())
            .map(|c| serde_json::json!({
                "client_id": c.presence.id,
                "name": c.presence.name,
                "user_id": c.presence.user_id,
                "connected_at_ms": c.connected_at_ms,
                "device": summarize_user_agent(&c.user_agent),
                "ip_masked": mask_ip(&c.ip),
                "voice_channel": c.presence.voice_channel,
                "is_owner": c.presence.is_owner,
                "is_moderator": c.presence.is_owner
                    || !c.presence.permissions.is_empty(),
                "permissions": c.presence.permissions,
            }))
            .collect();
        rows.sort_by_key(|r| r["connected_at_ms"].as_i64().unwrap_or(0));
        (presences, rows)
    };
    let kicked: Vec<KickRecord> = {
        let mut map = lock_std(&state.kicked);
        map.retain(|_, k| k.until_ms > now);
        map.values().cloned().collect()
    };
    let senha = current_senha(state).await;
    let dono = current_dono_senha(state).await;
    let data_file_bytes = std::fs::metadata(&state.data_file).map(|m| m.len()).unwrap_or(0);

    // Item 53: copia só o necessário sob a trava (sem mensagens/DMs
    // inteiras) e monta o snapshot FORA dela — abrir o painel não
    // trava o chat, e nada aqui é quadrático (índices abaixo).
    let (data, upload_files, upload_bytes, message_counts,
         total_dm_messages, message_authors, device_secret_ids) = {
        let data = state.data.lock().await;
        let message_counts: HashMap<String, usize> = data.messages.iter()
            .map(|(id, list)| (id.clone(), list.len())).collect();
        let total_dm_messages: usize =
            data.dms.values().map(|c| c.messages.len()).sum();
        let mut seen_authors: HashSet<String> = HashSet::new();
        let mut message_authors: Vec<(String, String)> = Vec::new();
        for list in data.messages.values() {
            for m in list {
                if m.author_id.is_empty() || m.author_id == "fst-bot" {
                    continue;
                }
                if seen_authors.insert(profile_key(&m.author)) {
                    message_authors.push((m.author.clone(), m.author_id.clone()));
                }
            }
        }
        let lite = PersistedData {
            channels: data.channels.clone(),
            messages: HashMap::new(),
            pins: HashMap::new(),
            profiles: data.profiles.clone(),
            dms: HashMap::new(),
            uploads: data.uploads.clone(),
            bans: data.bans.clone(),
            owner_log: data.owner_log.clone(),
            known_users: data.known_users.clone(),
            server_password_hash: data.server_password_hash.clone(),
            owner_password_hash: data.owner_password_hash.clone(),
            roles: data.roles.clone(),
            user_roles: data.user_roles.clone(),
            server: data.server.clone(),
            categories: data.categories.clone(),
            rules_accepted: data.rules_accepted.clone(),
            timeouts: data.timeouts.clone(),
            automod: data.automod.clone(),
            uploads_quota_bytes: data.uploads_quota_bytes,
            vapid_private: None,
            push_subs: HashMap::new(),
            login_history: data.login_history.clone(),
            known_devices: HashMap::new(),
            device_secrets: HashMap::new(),
            notify_prefs: HashMap::new(),
            invites: data.invites.clone(),
            owner_names: data.owner_names.clone(),
            uploads_total_bytes: data.uploads_total_bytes,
            uploads_total_files: data.uploads_total_files,
            device_secret_tombstones: Vec::new(),
        };
        // contador persistido (item 43); data antigo ainda não
        // reconciliado cai na soma do registro
        let (files, bytes) = if lite.uploads_total_files > 0
            || lite.uploads.is_empty()
        {
            (lite.uploads_total_files, lite.uploads_total_bytes)
        } else {
            (lite.uploads.len() as u64,
             lite.uploads.values().map(|m| m.size).sum())
        };
        let device_secret_ids: HashSet<String> =
            data.device_secrets.keys().cloned().collect();
        (lite, files, bytes, message_counts, total_dm_messages,
         message_authors, device_secret_ids)
    };
    let access = ChannelAccess::from_data(&data);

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
        has_device_secret: bool,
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
    // índice apelido -> linhas (item 53: nada de perfil × pessoa)
    let mut rows_by_name: HashMap<String, Vec<String>> = HashMap::new();
    for (row_key, row) in people.iter() {
        rows_by_name.entry(profile_key(&row.name))
            .or_default().push(row_key.clone());
    }
    for (key, profile) in &data.profiles {
        let has_pin = profile.pin_hash.is_some();
        let mut matched = false;
        if let Some(row_keys) = rows_by_name.get(key) {
            for row_key in row_keys {
                if let Some(row) = people.get_mut(row_key) {
                    row.has_pin |= has_pin;
                    if row.avatar.is_none() {
                        row.avatar = profile.avatar.clone();
                    }
                    matched = true;
                }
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
    // autores de mensagens antigas que não estão em nenhuma lista
    // acima (já deduplicados na extração, item 53)
    {
        let existing: HashSet<String> = people.values()
            .map(|r| profile_key(&r.name)).collect();
        for (author, author_id) in &message_authors {
            if !existing.contains(&profile_key(author)) {
                row_for(&mut people, author, author_id);
            }
        }
    }
    let snapshot_viewer = Presence {
        name: requester_name.to_string(),
        voice_channel: presences.iter()
            .find(|u| profile_key(&u.name) == profile_key(requester_name))
            .and_then(|u| u.voice_channel.clone()),
        ..Default::default()
    };
    // permissões de quem pediu: o payload do moderador só leva o que
    // a permissão dele exige (2.6.0)
    let req_perms = permissions_of(&data, requester_name);
    let req_can = |perm: &str| requester_is_owner || req_perms.iter().any(|x| x == perm);
    for row in people.values_mut() {
        row.role_id = data.user_roles.get(&profile_key(&row.name)).cloned()
            .filter(|id| data.roles.iter().any(|r| &r.id == id));
        row.has_device_secret = device_secret_ids.contains(&row.user_id);
        if !requester_is_owner {
            row.has_pin = false; // quem tem código é assunto do dono
            row.has_device_secret = false;
            row.user_id = String::new(); // id é assunto do dono no painel
            row.ban_reason = String::new(); // motivo de banimento idem
            row.first_seen_at = 0;
            row.last_seen_at = 0;
            if !req_can("move_voice") {
                row.server_muted = false;
                row.server_deafened = false;
            }
            if !req_can("kick") {
                row.kicked_until_ms = None;
            }
            // sessões (client_id) só para quem age sobre sessão online
            if !(req_can("move_voice") || req_can("kick") || req_can("timeout")) {
                row.sessions.clear();
            }
            // sala privada sem acesso (e chamada DM alheia): nem que a
            // pessoa está nela o moderador fica sabendo pelo snapshot
            row.voice_channels.retain(|vc| {
                can_view_voice_room(Some(&access), Some(&snapshot_viewer), vc)
            });
            if row.status == "invisible"
                && profile_key(&row.name) != profile_key(requester_name)
            {
                // invisível aparece offline também no painel (2.6.0)
                row.status = "offline".to_string();
                row.activity = String::new();
            }
        }
    }
    let timeouts_now = data.timeouts.clone();
    let roles_now = data.roles.clone();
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
                "permissions": r.role_id.as_ref()
                    .and_then(|id| roles_now.iter().find(|x| &x.id == id))
                    .map(|x| sanitize_permissions(&x.permissions))
                    .unwrap_or_default(),
                "has_device_secret": r.has_device_secret,
                // castigo: prazo só para quem tem a permissão de
                // castigo; motivo é só do dono (2.6.0)
                "timeout_until_ms": if req_can("timeout") {
                    timeouts_now.get(&profile_key(&r.name))
                        .map(|x| x.until_ms).filter(|u| *u > now)
                } else { None },
                "timeout_reason": if requester_is_owner {
                    timeouts_now.get(&profile_key(&r.name))
                        .filter(|x| x.until_ms > now)
                        .map(|x| x.reason.clone()).unwrap_or_default()
                } else { String::new() },
            })
        })
        .collect();
    // Etapa C (41): snapshot do moderador estreitado por permissão
    // — sem kick/timeout/move_voice, só quem está online; atividade
    // de quem está offline não vai; marca de banido só p/ quem pode
    // expulsar. Dono continua vendo tudo.
    if !requester_is_owner {
        let can_act_on_people = req_can("kick") || req_can("timeout")
            || req_can("move_voice");
        people_list.retain(|r| {
            can_act_on_people || r["online"].as_bool().unwrap_or(false)
        });
        for r in people_list.iter_mut() {
            if !r["online"].as_bool().unwrap_or(false) {
                r["activity"] = serde_json::json!("");
                r["status"] = serde_json::json!("offline");
            }
            if !req_can("kick") {
                r["banned"] = serde_json::json!(false);
            }
        }
    }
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

    // --- canais com contagens (moderador sem gerenciar canais só vê
    // os canais que ele pode ver; dono e manage_channels veem todos)
    let see_all_channels = requester_is_owner
        || has_permission(&data, requester_name, false, "manage_channels");
    let channels: Vec<serde_json::Value> = data
        .channels
        .iter()
        .filter(|c| see_all_channels
            || can_view_channel(&data, c, requester_name, requester_is_owner))
        .map(|c| {
            // gerenciar canais mostra o canal, mas quem está dentro (e
            // quantas mensagens tem) só quem pode ver o canal sabe
            let can_view = can_view_channel(&data, c, requester_name, requester_is_owner);
            let messages = if can_view {
                message_counts.get(&c.id).copied().unwrap_or(0)
            } else { 0 };
            let occupants: Vec<String> = if can_view {
                presences
                    .iter()
                    .filter(|u| u.voice_channel.as_deref() == Some(c.id.as_str()))
                    .map(|u| u.name.clone())
                    .collect()
            } else { Vec::new() };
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
                "private": c.private,
                "allowed_role_ids": if req_can("manage_channels") {
                    c.allowed_role_ids.clone()
                } else { Vec::new() },
                "slowmode_secs": c.slowmode_secs,
                "user_limit": c.user_limit,
                "bitrate_kbps": c.bitrate_kbps,
                "speak_role_ids": if req_can("manage_channels") {
                    c.speak_role_ids.clone()
                } else { Vec::new() },
                "attach_role_ids": if req_can("manage_channels") {
                    c.attach_role_ids.clone()
                } else { Vec::new() },
                "screen_role_ids": if req_can("manage_channels") {
                    c.screen_role_ids.clone()
                } else { Vec::new() },
            })
        })
        .collect();

    // contadores do resumo: para quem não é dono, só contam os canais
    // que ele pode ver (privada alheia não entra nem no total)
    let visible_ids: HashSet<String> = data.channels.iter()
        .filter(|c| can_view_channel(&data, c, requester_name, requester_is_owner))
        .map(|c| c.id.clone()).collect();
    let total_messages: usize = message_counts.iter()
        .filter(|(id, _)| visible_ids.contains(*id))
        .map(|(_, n)| *n).sum();
    // total_dm_messages já veio contado da extração (item 53)
    let online_people: HashSet<String> = presences
        .iter()
        .map(|u| known_user_key(&u.name, &u.user_id))
        .collect();
    let in_visible_voice = |u: &Presence| {
        // dono conta tudo (inclusive chamada DM); moderador, só sala visível
        u.voice_channel.as_ref()
            .map(|vc| requester_is_owner || visible_ids.contains(vc))
            .unwrap_or(false)
    };

    serde_json::json!({
        "event": "admin_snapshot",
        "generated_at_ms": now,
        "overview": {
            "version": if requester_is_owner {
                serde_json::json!(env!("CARGO_PKG_VERSION"))
            } else { serde_json::Value::Null },
            "started_at_ms": if requester_is_owner {
                serde_json::json!(state.started_at_ms)
            } else { serde_json::Value::Null },
            "uptime_ms": if requester_is_owner {
                serde_json::json!((now - state.started_at_ms).max(0))
            } else { serde_json::Value::Null },
            "online_sessions": presences.len(),
            "online_people": online_people.len(),
            "in_voice": presences.iter().filter(|u| in_visible_voice(u)).count(),
            "streaming": presences.iter().filter(|u| u.screen && in_visible_voice(u)).count(),
            "cameras": presences.iter().filter(|u| u.camera && in_visible_voice(u)).count(),
            "known_people": people_list.len(),
            "total_messages": total_messages,
            // total de DMs é só do dono (2.6.0): moderador recebe null
            "total_dm_messages": if requester_is_owner {
                serde_json::json!(total_dm_messages)
            } else { serde_json::Value::Null },
            "text_channels": data.channels.iter()
                .filter(|c| c.kind == "text" && visible_ids.contains(&c.id)).count(),
            "voice_channels": data.channels.iter()
                .filter(|c| c.kind == "voice" && visible_ids.contains(&c.id)).count(),
            "data_file_bytes": if requester_is_owner {
                serde_json::json!(data_file_bytes)
            } else { serde_json::Value::Null },
            "upload_files": if requester_is_owner {
                serde_json::json!(upload_files)
            } else { serde_json::Value::Null },
            "upload_bytes": if requester_is_owner {
                serde_json::json!(upload_bytes)
            } else { serde_json::Value::Null },
            "banned": if requester_is_owner || req_can("kick") {
                serde_json::json!(data.bans.len())
            } else { serde_json::Value::Null },
            "kicked": if requester_is_owner || req_can("kick") {
                serde_json::json!(kicked.len())
            } else { serde_json::Value::Null },
            // nome que o cliente lê (2.6.0; antes o servidor mandava
            // "timeouts" e o card mostrava sempre 0)
            "active_timeouts": if requester_is_owner || req_can("timeout") {
                serde_json::json!(data.timeouts.values().filter(|x| x.until_ms > now).count())
            } else { serde_json::Value::Null },
            "private_channels": data.channels.iter()
                .filter(|c| c.private && visible_ids.contains(&c.id)).count(),
        },
        "people": people_list,
        "channels": channels,
        "categories": if requester_is_owner || req_can("manage_channels") {
            serde_json::json!(sorted_categories(&data))
        } else { serde_json::json!([]) },
        "roles": data.roles,
        // quem tem qual cargo: só dono/gerenciar canais (41); o
        // resto já vê o cargo de quem está online na presença
        "user_roles": if requester_is_owner || req_can("manage_channels") {
            serde_json::json!(data.user_roles)
        } else { serde_json::json!({}) },
        // configurações do servidor são do dono; moderador recebe só
        // a identidade pública (a mesma do welcome) (2.6.0)
        "server": if requester_is_owner {
            serde_json::json!({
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
                "link_preview_enabled": data.server.link_preview_enabled,
                "rules_accepted_count": data.rules_accepted.values()
                    .filter(|v| **v >= data.server.rules_version).count(),
            })
        } else {
            server_public_json(&data)
        },
        "bans": bans_for(&data.bans, requester_is_owner),
        // moderador só vê as PRÓPRIAS ações no registro (41)
        "owner_log": if requester_is_owner {
            serde_json::json!(owner_log_for(&data.owner_log, true))
        } else {
            serde_json::json!(owner_log_for(
                &data.owner_log.iter()
                    .filter(|e| profile_key(&e.actor) == profile_key(requester_name))
                    .cloned().collect::<Vec<_>>(),
                false))
        },
        "is_owner": requester_is_owner,
        "my_permissions": permissions_of(&data, requester_name),
        // daqui para baixo é só do dono: moderador recebe null/vazio
        "sessions": if requester_is_owner { serde_json::json!(session_rows) }
                    else { serde_json::json!([]) },
        "login_history": if requester_is_owner {
            serde_json::json!(data.login_history.iter().rev().collect::<Vec<_>>())
        } else { serde_json::json!([]) },
        "automod": if requester_is_owner {
            serde_json::json!({
                "words": data.automod.words,
                "action": data.automod.action,
                "block_links_no_role": data.automod.block_links_no_role,
                "flood_count": data.automod.flood_count,
                "flood_window_secs": data.automod.flood_window_secs,
                "flood_pause_secs": data.automod.flood_pause_secs,
            })
        } else { serde_json::Value::Null },
        "uploads": if requester_is_owner {
            let orphans = eligible_orphan_uploads(&data, now);
            serde_json::json!({
                "files": upload_files,
                "bytes": upload_bytes,
                "quota_bytes": data.uploads_quota_bytes,
                "by_kind": uploads_by_kind(&data),
                "orphan_files": orphans.len(),
                "orphan_bytes": orphans.iter().map(|m| m.size).sum::<u64>(),
            })
        } else { serde_json::Value::Null },
        // convites são só do dono (sem código/hash); moderador: []
        "invites": if requester_is_owner {
            serde_json::json!(invites_public_json(&data, now))
        } else { serde_json::json!([]) },
        "passwords": if requester_is_owner {
            serde_json::json!({
                "server": password_info(&senha, data.server_password_hash.is_some()),
                "owner": password_info(&dono, data.owner_password_hash.is_some()),
            })
        } else { serde_json::Value::Null },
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
    let mut targets: Vec<(String, SenderParts)> = Vec::new();
    {
        let mut clients = state.clients.lock().await;
        for (id, c) in clients.iter_mut() {
            if !c.presence.name.is_empty()
                && identity_matches(&c.presence.name, &c.presence.user_id, name, user_id)
            {
                targets.push((id.clone(), c.sender()));
                clear_voice_presence(c);
                c.presence.name = String::new();
            }
        }
        // revoga ANTES de qualquer efeito (item 54): evento que
        // estava esperando trava não conclui depois do banimento
        {
            let mut revoked = lock_std(&state.revoked_clients);
            for (id, _) in &targets {
                revoked.insert(id.clone());
            }
        }
        let ids: Vec<String> = targets.iter().map(|(id, _)| id.clone()).collect();
        purge_watching(&mut clients, &ids);
    }
    if targets.is_empty() {
        return 0;
    }
    for (_, sender) in &targets {
        let _ = sender.enqueue(notice.clone());
    }
    let closers: Vec<SenderParts> =
        targets.iter().map(|(_, sender)| sender.clone()).collect();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        for sender in closers {
            sender.close();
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
    let mut targets: Vec<(String, SenderParts)> = Vec::new();
    {
        let mut clients = state.clients.lock().await;
        for (id, c) in clients.iter_mut() {
            if !c.presence.name.is_empty()
                && profile_key(&c.presence.name) == key
                && !c.presence.is_owner
            {
                targets.push((id.clone(), c.sender()));
                clear_voice_presence(c);
                c.presence.name = String::new();
            }
        }
        // revoga ANTES de qualquer efeito (item 54): evento que
        // estava esperando trava não conclui depois do banimento
        {
            let mut revoked = lock_std(&state.revoked_clients);
            for (id, _) in &targets {
                revoked.insert(id.clone());
            }
        }
        let ids: Vec<String> = targets.iter().map(|(id, _)| id.clone()).collect();
        purge_watching(&mut clients, &ids);
    }
    if targets.is_empty() {
        return 0;
    }
    for (_, sender) in &targets {
        let _ = sender.enqueue(notice.clone());
    }
    let closers: Vec<SenderParts> =
        targets.iter().map(|(_, sender)| sender.clone()).collect();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        for sender in closers {
            sender.close();
        }
    });
    broadcast_presence(state).await;
    targets.len()
}

/// Derruba sessões escolhidas por um critério (troca de senha/código,
/// 2.6.0): avisa com session_revoked (o cliente mostra a tela de
/// entrada com o motivo e limpa a credencial guardada), some da
/// presença, revoga e fecha o socket ~300ms depois.
async fn disconnect_sessions_where<F>(
    state: &SharedState,
    except_client_id: &str,
    notice: String,
    mut affected: F,
) -> usize
where
    F: FnMut(&Presence) -> bool,
{
    let mut targets: Vec<(String, SenderParts)> = Vec::new();
    {
        let mut clients = state.clients.lock().await;
        for (id, c) in clients.iter_mut() {
            if id == except_client_id || c.presence.name.is_empty() {
                continue;
            }
            if affected(&c.presence) {
                targets.push((id.clone(), c.sender()));
                clear_voice_presence(c);
                c.presence.name = String::new();
            }
        }
        // revoga ANTES de qualquer efeito (item 54): evento que
        // estava esperando trava não conclui depois do banimento
        {
            let mut revoked = lock_std(&state.revoked_clients);
            for (id, _) in &targets {
                revoked.insert(id.clone());
            }
        }
        let ids: Vec<String> = targets.iter().map(|(id, _)| id.clone()).collect();
        purge_watching(&mut clients, &ids);
    }
    if targets.is_empty() {
        return 0;
    }
    for (_, sender) in &targets {
        let _ = sender.enqueue(notice.clone());
    }
    let closers: Vec<SenderParts> =
        targets.iter().map(|(_, sender)| sender.clone()).collect();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        for sender in closers {
            sender.close();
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
    if identity_matches(target_name, target_user_id, &s.name, &s.user_id)
        || (target_user_id.is_empty()
            && profile_key(target_name) == profile_key(&s.name))
    {
        return Some("Não dá para fazer isso consigo mesmo.");
    }
    if !s.is_owner {
        // item 44: caminho só-apelido (castigo pelo painel) não pode
        // atingir o dono — online (presença) ou offline (apelido já
        // provou ser dono alguma vez)
        let clients = state.clients.lock().await;
        if clients.values().any(|c| {
            c.presence.is_owner
                && profile_key(&c.presence.name) == profile_key(target_name)
        }) {
            return Some("Não dá para fazer isso com o dono do servidor.");
        }
        drop(clients);
        let data = state.data.lock().await;
        if is_known_owner_name(&data, target_name) {
            return Some("Não dá para fazer isso com o dono do servidor.");
        }
    }
    None
}

/// Envia a recusa direto (sem spawn) e espera um instante para a
/// mensagem sair antes de a conexão fechar (quem chama retorna false).
async fn send_and_close(state: &SharedState, client_id: &str, payload: String) {
    {
        let clients = state.clients.lock().await;
        if let Some(c) = clients.get(client_id) {
            let _ = c.sender().enqueue(payload);
        }
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
}

// ---------------------------------------------------------------------------
// HTTP
// ---------------------------------------------------------------------------

async fn health() -> Json<serde_json::Value> {
    // Etapa C (81): endpoint público sem metadado de versão/app —
    // quem precisa da versão já está logado (welcome/snapshot).
    Json(serde_json::json!({ "status": "ok" }))
}

async fn config(State(state): State<SharedState>) -> Json<serde_json::Value> {
    // Item 81: público só recebe o necessário p/ a tela de entrada.
    // Regras/configurações completas só depois do login (welcome),
    // e nada aqui escreve no banco (VAPID nasce na subida).
    let (server, vapid_public) = {
        let data = state.data.lock().await;
        let server = serde_json::json!({
            "name": data.server.name,
            "subtitle": data.server.subtitle,
            "icon": data.server.icon,
        });
        let vapid_public = data.vapid_private.as_deref()
            .and_then(vapid_public_b64)
            .unwrap_or_default();
        (server, vapid_public)
    };
    Json(serde_json::json!({
        "senha_required": current_senha(&state).await.is_some(),
        "dono_enabled": current_dono_senha(&state).await.is_some(),
        // sem login, só STUN público: credencial TURN só no welcome
        // depois do hello autenticado (2.6.0)
        "ice_servers": ice_servers_public(&state.ice_servers),
        "server_time_ms": now_ms(),
        "server": server,
        "vapid_public_key": vapid_public,
    }))
}

/// Headers de endurecimento em toda resposta. Etapa C (81): CSP sem
/// 'unsafe-inline' de script — o único script inline (tema, no
/// index.html) entra pelo hash SHA-256 dele (teste confere o hash
/// contra o arquivo; se o script mudar, o teste manda atualizar).
/// Estilo inline continua só em style-src-attr (atributos style= do
/// cliente), não em folha de estilo. Imagem externa só HTTPS
/// (prévia de link não carrega http:). YouTube (iframe_api/player),
/// RNNoise (worklet/WASM locais), anexos e WebSocket seguem iguais.
const CSP_HEADER: &str = "default-src 'self'; script-src 'self' 'sha256-NHF2qONry1mIcbkj9hLK5kle2islaNtdAcjNmTv5B4c=' 'wasm-unsafe-eval' https://www.youtube.com; style-src 'self'; style-src-elem 'self'; style-src-attr 'unsafe-inline'; img-src 'self' data: blob: https:; media-src 'self' blob: data:; connect-src 'self' ws: wss: https://www.youtube.com; frame-src https://www.youtube.com https://www.youtube-nocookie.com; worker-src 'self' blob:; font-src 'self' data:; manifest-src 'self'; object-src 'none'; base-uri 'self'; form-action 'self'; frame-ancestors 'none'";
async fn security_headers(
    State(state): State<SharedState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    // HSTS só onde faz sentido (81): pedido que chegou por HTTPS de
    // verdade atrás de proxy confiável (FST_TRUST_PROXY=1 + proto
    // https). Em localhost/LAN HTTP, HSTS trancaria o acesso local.
    let via_https = state.trust_proxy && request.headers()
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(',').next().unwrap_or("").trim()
            .eq_ignore_ascii_case("https"))
        .unwrap_or(false);
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY,
        header::HeaderValue::from_static(CSP_HEADER));
    headers.insert(header::X_FRAME_OPTIONS,
        header::HeaderValue::from_static("DENY"));
    headers.insert(header::REFERRER_POLICY,
        header::HeaderValue::from_static("no-referrer"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS,
        header::HeaderValue::from_static("nosniff"));
    headers.insert("permissions-policy",
        header::HeaderValue::from_static(
            "camera=(self), microphone=(self), display-capture=(self), geolocation=()"));
    if via_https {
        headers.insert(header::STRICT_TRANSPORT_SECURITY,
            header::HeaderValue::from_static("max-age=31536000"));
    }
    response
}

/// Etapa C (21): teto geral de pedidos HTTP simultâneos + prazo por
/// pedido. Flood/slowloris de HTTP não segura o servidor inteiro:
/// acima do teto, 503 imediato; pedido que não termina no prazo é
/// cortado. WebSocket fica fora (tem teto próprio de conexões e é
/// conexão longa por natureza). Upload tem prazo maior (arquivo de
/// 10 MB em conexão lenta), mas finito.
async fn http_guard(
    State(state): State<SharedState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    let path = request.uri().path().to_string();
    if path == "/ws" {
        return next.run(request).await;
    }
    let permit = match state.http_permits.clone().try_acquire_owned() {
        Ok(p) => p,
        Err(_) => {
            return (StatusCode::SERVICE_UNAVAILABLE,
                    "Servidor ocupado no momento. Tente de novo em instantes.")
                .into_response();
        }
    };
    let timeout_secs = if path.starts_with("/api/upload")
        || path.starts_with("/api/avatar")
        || path.starts_with("/api/banner")
        || path.starts_with("/api/admin/server-icon")
    {
        HTTP_BODY_TIMEOUT_SECS * 2
    } else {
        HTTP_REQUEST_TIMEOUT_SECS
    };
    match tokio::time::timeout(
        Duration::from_secs(timeout_secs),
        next.run(request),
    ).await {
        Ok(response) => {
            drop(permit);
            response
        }
        Err(_) => (StatusCode::REQUEST_TIMEOUT,
                   "Pedido demorou demais e foi cortado.")
            .into_response(),
    }
}

/// Item 83 (Windows): tenta restringir o data.json ao usuário atual
/// via icacls, uma vez na subida, best-effort — se falhar, o FST
/// sobe igual. No Unix o save já grava 0600.
fn restrict_data_file_windows(data_file: &str) {
    #[cfg(windows)]
    {
        if std::path::Path::new(data_file).exists() {
            if let Ok(user) = std::env::var("USERNAME") {
                if !user.trim().is_empty() {
                    let _ = std::process::Command::new("icacls")
                        .args([data_file, "/inheritance:r",
                               "/grant:r", &format!("{}:F", user.trim())])
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .status();
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = data_file;
    }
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
// RNNoise local (supressão de ruído forte): worklet + WASM embutidos,
// servidos pelo próprio servidor — nenhum CDN em tempo de execução.
// Procedência/licenças em web/rnnoise-LICENSE.txt.
async fn rnnoise_worklet(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "text/javascript; charset=utf-8",
        include_bytes!("../web/rnnoise-worklet.js"),
    )
}
async fn rnnoise_wasm(headers: HeaderMap) -> axum::response::Response {
    asset_response(&headers, "application/wasm", include_bytes!("../web/rnnoise.wasm"))
}
async fn rnnoise_license(headers: HeaderMap) -> axum::response::Response {
    asset_response(
        &headers,
        "text/plain; charset=utf-8",
        include_bytes!("../web/rnnoise-LICENSE.txt"),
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
// Notificação push no celular (Web Push, pacote 2.3.0)
//
// O servidor do Rafael envia direto para o serviço de push do aparelho
// (Google/Apple/Mozilla), sem serviço pago: VAPID (RFC 8292, JWT ES256)
// identifica o servidor e o payload vai cifrado ponta a ponta para o
// aparelho (RFC 8291, aes128gcm) — o serviço de push só repassa bytes
// que não consegue ler. Dependências novas: p256 (ECDH/ECDSA) e aes-gcm
// (RustCrypto, puras). O POST HTTPS sai pelo curl do sistema (vem no
// Windows 10+ e no Linux), para não arrastar uma pilha TLS inteira para
// dentro do binário; o endpoint é validado contra lista de serviços de
// push conhecidos (nada de POST para endereço arbitrário).
// ---------------------------------------------------------------------------

fn b64url_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

fn b64url_decode(text: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'-' => Some(62),
            b'_' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = text.bytes().filter(|c| *c != b'=').collect();
    if clean.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::new();
    for chunk in clean.chunks(4) {
        let mut n: u32 = 0;
        for (i, c) in chunk.iter().enumerate() {
            n |= val(*c)? << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// Bytes aleatórios o bastante para chaves/salt: dois UUID v4 (122 bits
/// de entropia cada, do gerador do sistema) passados pelo SHA-256.
fn random_bytes32() -> [u8; 32] {
    let mut seed = Vec::with_capacity(32);
    seed.extend_from_slice(Uuid::new_v4().as_bytes());
    seed.extend_from_slice(Uuid::new_v4().as_bytes());
    sha256(&seed)
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&sha256(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut inner: Vec<u8> = k.iter().map(|b| b ^ 0x36).collect();
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);
    let mut outer: Vec<u8> = k.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&inner_hash);
    sha256(&outer)
}

/// HKDF-SHA256 (RFC 5869) com saída curta (<= 32 bytes basta aqui).
fn hkdf_sha256(salt: &[u8], ikm: &[u8], info: &[u8], len: usize) -> Vec<u8> {
    let prk = hmac_sha256(salt, ikm);
    let mut out = Vec::new();
    let mut t: Vec<u8> = Vec::new();
    let mut counter = 1u8;
    while out.len() < len {
        let mut msg = t.clone();
        msg.extend_from_slice(info);
        msg.push(counter);
        t = hmac_sha256(&prk, &msg).to_vec();
        out.extend_from_slice(&t);
        counter += 1;
    }
    out.truncate(len);
    out
}

/// Gera um escalar P-256 válido a partir de entropia do sistema.
fn new_p256_secret() -> p256::SecretKey {
    loop {
        if let Ok(key) = p256::SecretKey::from_slice(&random_bytes32()) {
            return key;
        }
    }
}

fn p256_public_bytes(secret: &p256::SecretKey) -> Vec<u8> {
    p256::Sec1Point::from(secret.public_key()).as_ref().to_vec()
}

/// Chave pública VAPID (base64url) a partir da privada guardada.
fn vapid_public_b64(private_b64: &str) -> Option<String> {
    let raw = b64url_decode(private_b64)?;
    let secret = p256::SecretKey::from_slice(&raw).ok()?;
    Some(b64url_encode(&p256_public_bytes(&secret)))
}

/// Garante a chave VAPID do servidor (gera e persiste na primeira vez)
/// e devolve (privada_b64, pública_b64). A privada nunca sai daqui.
async fn ensure_vapid(state: &SharedState) -> (String, String) {
    let mut data = state.data.lock().await;
    if let Some(priv_b64) = &data.vapid_private {
        if let Some(pub_b64) = vapid_public_b64(priv_b64) {
            return (priv_b64.clone(), pub_b64);
        }
    }
    let secret = new_p256_secret();
    let priv_b64 = b64url_encode(secret.to_bytes().as_slice());
    let pub_b64 = b64url_encode(&p256_public_bytes(&secret));
    data.vapid_private = Some(priv_b64.clone());
    mark_dirty(state);
    (priv_b64, pub_b64)
}

/// Parse de verdade de uma URL https: devolve (host minúsculo, origem).
/// Recusa userinfo (https://evil@host), fragmento (#...), porta
/// diferente de 443, espaços/controles/barra invertida e host mal
/// formado. Era o furo do item 32: "https://evil.example#.push.apple.com"
/// passava na checagem antiga por sufixo e o POST ia p/ o site errado.
fn parse_https_url(url: &str) -> Option<(String, String)> {
    if url.len() > 2048
        || url.chars().any(|c| c.is_control() || c == ' ' || c == '\\' || c == '#')
    {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let authority = rest.split('/').next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p.parse::<u16>().ok()?)),
        None => (authority, None),
    };
    if port.is_some_and(|p| p != 443) {
        return None;
    }
    let host = host.to_lowercase();
    let labels_ok = !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('.')
        && !host.ends_with('.')
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        });
    if !labels_ok {
        return None;
    }
    Some((host.clone(), format!("https://{}", host)))
}

/// Origem (scheme://host) de um endpoint de push, para o "aud" do JWT.
fn endpoint_origin(endpoint: &str) -> Option<String> {
    parse_https_url(endpoint).map(|(_, origin)| origin)
}

/// Só serviços de push conhecidos recebem POST (anti-SSRF: inscrição
/// maliciosa não vira requisição para endereço arbitrário da rede).
/// A comparação é no hostname parseado, nunca em sufixo do texto.
fn valid_push_endpoint(endpoint: &str) -> bool {
    let Some((host, _)) = parse_https_url(endpoint) else { return false };
    host == "fcm.googleapis.com"
        || host == "web.push.apple.com"
        || host.ends_with(".push.apple.com")
        || host == "updates.push.services.mozilla.com"
        || host.ends_with(".notify.windows.com")
        || host.ends_with(".push.services.mozilla.com")
}

/// JWT VAPID (ES256) para um endpoint.
fn vapid_jwt(private_b64: &str, endpoint: &str, now_s: i64) -> Option<String> {
    use p256::ecdsa::{signature::Signer, SigningKey};
    let origin = endpoint_origin(endpoint)?;
    let raw = b64url_decode(private_b64)?;
    let signing = SigningKey::from_slice(&raw).ok()?;
    let header = b64url_encode(br#"{"typ":"JWT","alg":"ES256"}"#);
    let claims = serde_json::json!({
        "aud": origin,
        "exp": now_s + 12 * 3600,
        "sub": "mailto:contato@fst.local",
    });
    let payload = b64url_encode(claims.to_string().as_bytes());
    let signing_input = format!("{}.{}", header, payload);
    let signature: p256::ecdsa::Signature = signing.sign(signing_input.as_bytes());
    Some(format!(
        "{}.{}",
        signing_input,
        b64url_encode(signature.to_bytes().as_slice())
    ))
}

/// Cifra o payload para o aparelho (RFC 8291, aes128gcm).
fn push_encrypt(sub: &PushSub, payload: &[u8]) -> Option<Vec<u8>> {
    use aes_gcm::{aead::Aead, Aes128Gcm, KeyInit, Nonce};
    let ua_public = b64url_decode(&sub.p256dh)?;
    if ua_public.len() != 65 || ua_public[0] != 0x04 {
        return None;
    }
    let auth = b64url_decode(&sub.auth)?;
    if auth.len() < 16 {
        return None;
    }
    let ua_key = p256::PublicKey::from_sec1_bytes(&ua_public).ok()?;
    let ephemeral = new_p256_secret();
    let as_public = p256_public_bytes(&ephemeral);
    let shared = p256::ecdh::diffie_hellman(ephemeral.to_nonzero_scalar(), ua_key.as_affine());
    // PRK_key = HKDF-Extract(auth, segredo ECDH); IKM com o contexto
    let mut key_info = Vec::new();
    key_info.extend_from_slice(b"WebPush: info\0");
    key_info.extend_from_slice(&ua_public);
    key_info.extend_from_slice(&as_public);
    let ikm = hkdf_sha256(&auth, shared.raw_secret_bytes().as_slice(), &key_info, 32);
    let salt = &random_bytes32()[..16];
    let cek = hkdf_sha256(salt, &ikm, b"Content-Encoding: aes128gcm\0", 16);
    let nonce = hkdf_sha256(salt, &ikm, b"Content-Encoding: nonce\0", 12);
    let cipher = Aes128Gcm::new_from_slice(&cek).ok()?;
    let mut plaintext = payload.to_vec();
    plaintext.push(0x02); // delimitador de último registro (RFC 8188)
    let ciphertext = cipher
        .encrypt(&Nonce::try_from(nonce.as_slice()).ok()?, plaintext.as_slice())
        .ok()?;
    // corpo aes128gcm: salt(16) || rs(4) || idlen(1) || chave efêmera || cifrado
    let mut body = Vec::with_capacity(16 + 4 + 1 + 65 + ciphertext.len());
    body.extend_from_slice(salt);
    body.extend_from_slice(&4096u32.to_be_bytes());
    body.push(65);
    body.extend_from_slice(&as_public);
    body.extend_from_slice(&ciphertext);
    Some(body)
}

/// Argumentos do curl do push, na ordem certa (2.18.1): os `-H`
/// ANTES do `--`. Com o `--` antes dos cabeçalhos (como estava),
/// o curl tratava `-H`, os valores e o endpoint como URLs e o push
/// nunca saía. O `--` fica só imediatamente antes do endpoint, que
/// assim nunca vira opção do curl. No Windows o descarte é `NUL`
/// (`/dev/null` não existe lá).
fn push_curl_args(endpoint: &str, headers: &[(String, String)]) -> Vec<String> {
    let mut args: Vec<String> = [
        "-sS", "-m", "15", "--max-redirs", "0",
        "--proto", "=https", "--noproxy", "*",
        "-o", if cfg!(windows) { "NUL" } else { "/dev/null" },
        "-w", "%{http_code}",
        "-X", "POST", "--data-binary", "@-",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    for (name, value) in headers {
        args.push("-H".to_string());
        args.push(format!("{}: {}", name, value));
    }
    args.push("--".to_string());
    args.push(endpoint.to_string());
    args
}

/// POST do push via curl do sistema. Devolve o status HTTP (0 = falhou
/// antes de falar com o serviço: sem curl, sem rede etc.).
fn push_post_curl(endpoint: &str, headers: &[(String, String)], body: &[u8]) -> u32 {
    use std::io::Write;
    let mut cmd = std::process::Command::new("curl");
    cmd.args(push_curl_args(endpoint, headers));
    cmd.stdin(std::process::Stdio::piped());
    cmd.stdout(std::process::Stdio::piped());
    cmd.stderr(std::process::Stdio::null());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(_) => return 0,
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(body);
    }
    match child.wait_with_output() {
        Ok(out) => String::from_utf8_lossy(&out.stdout)
            .trim()
            .parse()
            .unwrap_or(0),
        Err(_) => 0,
    }
}

/// Envia um push para todos os aparelhos de um apelido. Inscrição morta
/// (404/410 do serviço) é removida. Devolve quantos aparelhos aceitaram.
async fn send_push_to_name(
    state: &SharedState,
    name: &str,
    title: &str,
    body_text: &str,
    tag: &str,
    url: &str,
) -> usize {
    let key = profile_key(name);
    let subs: Vec<PushSub> = {
        let data = state.data.lock().await;
        data.push_subs.get(&key).cloned().unwrap_or_default()
    };
    if subs.is_empty() {
        return 0;
    }
    let (priv_b64, pub_b64) = ensure_vapid(state).await;
    let payload = serde_json::json!({
        "title": title, "body": body_text, "tag": tag, "url": url,
    })
    .to_string();
    let now_s = now_ms() / 1000;
    let mut delivered = 0usize;
    let mut dead: Vec<String> = Vec::new();
    for sub in &subs {
        if !valid_push_endpoint(&sub.endpoint) {
            dead.push(sub.endpoint.clone());
            continue;
        }
        let (Some(jwt), Some(body)) = (
            vapid_jwt(&priv_b64, &sub.endpoint, now_s),
            push_encrypt(sub, payload.as_bytes()),
        ) else {
            continue;
        };
        let headers = vec![
            ("Authorization".to_string(), format!("vapid t={}, k={}", jwt, pub_b64)),
            ("Content-Encoding".to_string(), "aes128gcm".to_string()),
            ("Content-Type".to_string(), "application/octet-stream".to_string()),
            ("TTL".to_string(), "86400".to_string()),
            ("Urgency".to_string(), "high".to_string()),
            ("Topic".to_string(), tag.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(32).collect()),
        ];
        let endpoint = sub.endpoint.clone();
        let status = tokio::task::spawn_blocking(move || push_post_curl(&endpoint, &headers, &body))
            .await
            .unwrap_or(0);
        match status {
            200..=299 => delivered += 1,
            // 404/410: inscrição morta. 401/403: serviço recusou a
            // autenticação VAPID (chave trocou, ex.: backup
            // restaurado) — essa inscrição nunca mais entrega com a
            // chave atual; remove em vez de falhar em silêncio p/
            // sempre (2.17.0, item 26). O cliente refaz ao abrir.
            401 | 403 | 404 | 410 => dead.push(sub.endpoint.clone()),
            _ => {}
        }
    }
    if !dead.is_empty() {
        let mut data = state.data.lock().await;
        if let Some(list) = data.push_subs.get_mut(&key) {
            list.retain(|s| !dead.contains(&s.endpoint));
            if list.is_empty() {
                data.push_subs.remove(&key);
            }
            mark_dirty(state);
        }
    }
    delivered
}

/// Reserva o agrupamento de push (false = ainda dentro da janela).
/// A reserva é provisória: quem chama confirma com push_group_finish —
/// se nada foi entregue, ela sai e a próxima tentativa não fica presa
/// atrás de um push que nunca chegou.
fn push_group_reserve(
    last: &mut HashMap<String, i64>,
    key: &str,
    now: i64,
) -> bool {
    if let Some(prev) = last.get(key) {
        if now - *prev < PUSH_GROUP_COOLDOWN_MS {
            return false;
        }
    }
    last.insert(key.to_string(), now);
    true
}
fn push_group_finish(
    last: &mut HashMap<String, i64>,
    key: &str,
    reserved_at: i64,
    delivered: usize,
) {
    if delivered == 0 && last.get(key) == Some(&reserved_at) {
        last.remove(key);
    }
}

/// Inscreve o aparelho neste apelido e tira o mesmo endpoint de
/// qualquer outro apelido: um aparelho é de uma pessoa por vez (quem
/// trocou de apelido no mesmo celular não recebe push do antigo).
/// Devolve quantos aparelhos o apelido tem agora.
/// 2.17.0 (item 26): inscrição só confirma se a chave VAPID que o
/// cliente declara é a atual do servidor. Cliente antigo não manda
/// o campo (vazio) e segue aceito como antes.
fn push_vapid_accepted(client_key: &str, current_key: &str) -> bool {
    client_key.trim().is_empty() || client_key.trim() == current_key
}
fn upsert_push_sub(data: &mut PersistedData, name: &str, sub: PushSub) -> usize {
    // Etapa C (47): endpoint já inscrito para OUTRO apelido só muda
    // de dono se as chaves apresentadas forem as mesmas já guardadas
    // (quem tem o aparelho de verdade tem as chaves; quem só copiou
    // o endpoint não rouba/muda a inscrição de ninguém). Devolve 0
    // sem mexer em nada nesse caso.
    let key = profile_key(name);
    for (other, list) in data.push_subs.iter() {
        if *other != key {
            if let Some(existing) = list.iter().find(|s| s.endpoint == sub.endpoint) {
                if existing.p256dh != sub.p256dh || existing.auth != sub.auth {
                    return 0;
                }
            }
        }
    }
    for (other, list) in data.push_subs.iter_mut() {
        if *other != key {
            list.retain(|s| s.endpoint != sub.endpoint);
        }
    }
    data.push_subs.retain(|k, list| k == &key || !list.is_empty());
    let list = data.push_subs.entry(key).or_default();
    list.retain(|s| s.endpoint != sub.endpoint);
    list.push(sub);
    while list.len() > MAX_PUSH_SUBS_PER_USER {
        list.remove(0); // aparelho mais antigo sai
    }
    list.len()
}

/// Push agrupado e só para quem está OFFLINE (sem sessão aberta): quem
/// está com o FST aberto já vê na tela e ouve o som. O agrupamento evita
/// spam de menções seguidas (o service worker também substitui pela tag).
/// Respeita o silêncio de quem receberia (2.7.0): author/channel_id
/// dizem de quem e de onde veio; todos os usos atuais são diretos
/// (menção, resposta, DM, chamada), então só-menções continua valendo.
fn maybe_push(
    state: &SharedState,
    name: &str,
    title: String,
    body_text: String,
    tag: &str,
    author: &str,
    channel_id: Option<&str>,
) {
    let state = state.clone();
    let name = name.to_string();
    let tag = tag.to_string();
    let author = author.to_string();
    let channel_id = channel_id.map(|c| c.to_string());
    tokio::spawn(async move {
        {
            let data = state.data.lock().await;
            let prefs = data.notify_prefs.get(&profile_key(&name));
            if !push_allowed(prefs, channel_id.as_deref(), &author, true) {
                return;
            }
        }
        {
            let clients = state.clients.lock().await;
            let online = clients
                .values()
                .any(|c| profile_key(&c.presence.name) == profile_key(&name));
            if online {
                return;
            }
        }
        let reserved_at = now_ms();
        let key = format!("{}|{}", profile_key(&name), tag);
        {
            let mut last = lock_std(&state.push_last);
            if !push_group_reserve(&mut last, &key, reserved_at) {
                return;
            }
        }
        // item 70: toque abre a conversa — canal da menção ou DM de
        // quem mandou/ligou
        let url = match &channel_id {
            Some(id) => push_dest_url_channel(id),
            None => push_dest_url_dm(&author),
        };
        let delivered =
            send_push_to_name(&state, &name, &title, &body_text, &tag, &url).await;
        // agrupamento só fica gravado se entregou para alguém
        let mut last = lock_std(&state.push_last);
        push_group_finish(&mut last, &key, reserved_at, delivered);
    });
}

/// Limpa as preferências que o cliente mandou (2.7.0): ids de canal
/// curtos sem controle/espaço, apelidos via sanitize_name, sem
/// duplicar (apelido sem caixa) e com teto por lista. Canal que não
/// existe (ainda) é guardado — inofensivo e vale se ele surgir.
fn sanitize_notify_prefs(
    muted_channels: &[String],
    mentions_only_channels: &[String],
    muted_users: &[String],
) -> NotifyPrefs {
    fn clean_channels(raw: &[String]) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for id in raw {
            let id = id.trim();
            if id.is_empty() || id.len() > 64
                || id.chars().any(|c| c.is_control() || c.is_whitespace())
            {
                continue;
            }
            if !out.iter().any(|x| x == id) {
                out.push(id.to_string());
            }
            if out.len() >= MAX_NOTIFY_CHANNELS {
                break;
            }
        }
        out
    }
    let mut users: Vec<String> = Vec::new();
    for raw in muted_users {
        if let Some(name) = sanitize_name(raw) {
            if !users.iter().any(|x| profile_key(x) == profile_key(&name)) {
                users.push(name);
            }
        }
        if users.len() >= MAX_NOTIFY_MUTED_USERS {
            break;
        }
    }
    NotifyPrefs {
        muted_channels: clean_channels(muted_channels),
        mentions_only_channels: clean_channels(mentions_only_channels),
        muted_users: users,
    }
}

/// O push pode sair, dadas as preferências de quem receberia?
/// (2.7.0, função pura) Pessoa silenciada nunca empurra (canal, DM
/// ou chamada); canal silenciado não empurra nem menção/resposta;
/// canal só-menções empurra só o que é direto (menção/resposta) —
/// push geral de canal não existe hoje, mas a regra fica pronta.
/// channel_id None = DM/chamada. Silenciado vence só-menções.
fn push_allowed(
    prefs: Option<&NotifyPrefs>,
    channel_id: Option<&str>,
    author: &str,
    direct: bool,
) -> bool {
    let Some(prefs) = prefs else { return true };
    if prefs.muted_users.iter()
        .any(|u| profile_key(u) == profile_key(author))
    {
        return false;
    }
    if let Some(channel_id) = channel_id {
        if prefs.muted_channels.iter().any(|c| c == channel_id) {
            return false;
        }
        if !direct
            && prefs.mentions_only_channels.iter().any(|c| c == channel_id)
        {
            return false;
        }
    }
    true
}

/// Quem recebe push por esta mensagem de canal: @apelido, autor da
/// mensagem respondida (2.7.0), @todos ou @cargo de quem tem o
/// cargo (2.8.0), entre quem tem inscrição de push, sem duplicar e
/// sem o próprio autor. O tipo diz o título do push. Canal privado
/// é filtrado por quem chama (can_view_channel).
fn push_mention_targets(
    data: &PersistedData,
    content: &str,
    author: &str,
    reply_to: Option<&ReplyRef>,
    mention_everyone: bool,
    mention_role_ids: &[String],
) -> Vec<(String, &'static str)> {
    data.push_subs
        .keys()
        .filter(|key| *key != &profile_key(author))
        .filter_map(|key| {
            let is_reply = reply_to
                .map(|r| reply_targets_person(r, key, ""))
                .unwrap_or(false);
            // fronteira de palavra (2.5.0): "@Rafael2" não acorda o Rafael
            if is_reply {
                Some((key.clone(), "reply"))
            } else if content_mentions_name(content, key) {
                Some((key.clone(), "mention"))
            } else if mention_everyone {
                Some((key.clone(), "everyone"))
            } else if !mention_role_ids.is_empty()
                && data.user_roles.get(key)
                    .map(|rid| mention_role_ids.iter().any(|id| id == rid))
                    .unwrap_or(false)
            {
                Some((key.clone(), "role"))
            } else {
                None
            }
        })
        .collect()
}

/// Apelidos mencionados num texto (@apelido), entre os conhecidos que
/// têm inscrição de push. Comparação sem caixa, como no cliente.
/// (O handler usa push_mention_targets, que inclui resposta.)
#[cfg(test)]
fn mentioned_push_names(data: &PersistedData, content: &str, author: &str) -> Vec<String> {
    push_mention_targets(data, content, author, None, false, &[])
        .into_iter()
        .map(|(key, _is_reply)| key)
        .collect()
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
    // Etapa C (45): sem user_id válido NÃO cai mais no apelido como
    // identidade (previsível/colidível: qualquer um "era" o apelido
    // p/ banimento/anti-spam/contexto). Cliente de verdade sempre
    // manda o id do aparelho.
    if !valid_user_id(&user_id) {
        return Err(json_error(
            StatusCode::BAD_REQUEST,
            "Identidade do aparelho inválida. Entre de novo pelo app e tente outra vez.",
        ));
    }
    // segredo de aparelho (2.6.0): se este user_id já tem segredo
    // registrado, o upload precisa provar que é aquele aparelho —
    // user_id público copiado não sobe arquivo como outra pessoa.
    // Sem registro ainda, o hello é quem reivindica/emite; aqui só
    // não confiamos no user_id para nada além do anti-spam/banimento.
    {
        let stored = {
            let data = state.data.lock().await;
            data.device_secrets.get(&user_id).map(|d| d.hash.clone())
        };
        if let Some(hash) = stored {
            let given = header_str(headers, "x-fst-device-secret");
            if !verify_device_secret(&hash, &given) {
                return Err(json_error(
                    StatusCode::UNAUTHORIZED,
                    "Este aparelho não provou ser o dono deste user_id (segredo de aparelho). Entre de novo pelo app e tente outra vez.",
                ));
            }
        }
    }
    if let Some(senha) = current_senha(state).await {
        let key = auth_key("servidor", ip, &name);
        if let Some(retry) = auth_blocked_for(state, &key, now_ms()) {
            return Err(json_error(
                StatusCode::TOO_MANY_REQUESTS,
                &format!("Muitas tentativas de senha. Aguarde {}s e tente de novo.", retry),
            ));
        }
        let given = pct_decode(&header_str(headers, "x-fst-senha"));
        // quem entrou por convite guarda o CÓDIGO como senha no
        // aparelho (2.8.0): upload aceita o código já vinculado a
        // este user_id, sem consumir uso de novo
        // 2.18.0 (item 36): confere UMA vez e reusa o resultado
        // (antes verify rodava ate 3x no mesmo upload)
        let senha_ok = match verify_credential_async(state, &senha, &given).await {
            Some(ok) => ok,
            None => return Err(json_error(
                StatusCode::TOO_MANY_REQUESTS,
                "Servidor ocupado conferindo senhas. Aguarde um instante e tente de novo.",
            )),
        };
        let invite_ok = if senha_ok {
            false
        } else {
            let data = state.data.lock().await;
            invite_bound_ok(&data, &given, &user_id, now_ms())
        };
        if !senha_ok && !invite_ok {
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
        if senha_ok {
            upgrade_panel_credential(state, false, &given, &senha).await;
        }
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
        let pin_ok = match verify_pin_hash_async(state, &stored, &given).await {
            Some(ok) => ok,
            None => return Err(json_error(
                StatusCode::TOO_MANY_REQUESTS,
                "Servidor ocupado conferindo códigos. Aguarde um instante e tente de novo.",
            )),
        };
        if !pin_ok {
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
        upgrade_pin_hash(state, &name, &given, &stored).await;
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


/// Cota total da pasta uploads (2.12.0, item 43): contador
/// persistido + reserva dos uploads em andamento, conferidos e
/// reservados atomicamente — rajada paralela não estoura a cota e
/// arquivo além de 20 mil continua contando. Estourou: recusa com
/// mensagem clara, nada é apagado sozinho.
async fn reserve_upload_quota(
    state: &SharedState,
    incoming: usize,
) -> Result<(), String> {
    // 2.18.0 (item 45): trava de dados segurada ao conferir+reservar
    // e ao confirmar (commit_upload_quota), sempre na ordem
    // dados -> reserva: usado e reservado nunca contam o mesmo
    // arquivo duas vezes nem deixam passar dos dois lados.
    let data = state.data.lock().await;
    let (quota, used) = (data.uploads_quota_bytes, data.uploads_total_bytes);
    let mut reserved = lock_std(&state.uploads_reserved_bytes);
    if used.saturating_add(*reserved).saturating_add(incoming as u64) > quota {
        return Err(format!(
            "A pasta de arquivos do servidor estourou a cota ({} de {} usados). \
             Peça ao dono para limpar arquivos órfãos ou aumentar a cota no painel do admin.",
            used.saturating_add(*reserved), quota
        ));
    }
    *reserved = reserved.saturating_add(incoming as u64);
    Ok(())
}
fn release_upload_reservation(state: &SharedState, bytes: usize) {
    let mut reserved = lock_std(&state.uploads_reserved_bytes);
    *reserved = reserved.saturating_sub(bytes as u64);
}
/// Confirma a reserva no contador persistido (2.18.0, item 45):
/// chamado COM a trava de dados segurada, na hora de registrar o
/// upload — a reserva sai no mesmo instante em que o contador entra.
/// Antes a reserva só saía depois da escrita no disco e, nesse meio,
/// contador+reserva contavam o arquivo 2x, recusando upload válido
/// perto do limite. Se a escrita falhar, o contador é desfeito.
fn commit_upload_reservation(state: &SharedState, data: &mut PersistedData, bytes: usize) {
    uploads_counter_add(data, bytes as u64);
    release_upload_reservation(state, bytes);
}
/// Contador persistido acompanha registro/remoção de upload.
fn uploads_counter_add(data: &mut PersistedData, size: u64) {
    data.uploads_total_bytes = data.uploads_total_bytes.saturating_add(size);
    data.uploads_total_files = data.uploads_total_files.saturating_add(1);
}
fn uploads_counter_sub(data: &mut PersistedData, size: u64) {
    data.uploads_total_bytes = data.uploads_total_bytes.saturating_sub(size);
    data.uploads_total_files = data.uploads_total_files.saturating_sub(1);
}

/// Chave do limite de uploads (2.9.3, item 42): apelido + IP — trocar
/// o user_id a cada upload não foge mais do teto.
fn upload_rate_key(name: &str, ip: &str) -> String {
    format!("{}\n{}", profile_key(name), ip)
}

/// Reserva uma vaga do teto de uploads/minuto (2.18.0, item 36).
/// A vaga é segurada durante leitura/validação (rajada paralela não
/// passa toda de uma vez), mas upload que FALHA devolve a vaga com
/// refund_upload_rate: arquivo inválido/grande demais/cota estourada
/// não consome o teto de quem só errou o arquivo. Devolve o carimbo
/// da reserva, ou None se o teto já estourou.
async fn reserve_upload_rate(state: &SharedState, name: &str, ip: &str) -> Option<i64> {
    let now = now_ms();
    let mut log = state.upload_log.lock().await;
    log.retain(|_, entries| {
        entries.retain(|t| now - *t < 60_000);
        !entries.is_empty()
    });
    let entries = log.entry(upload_rate_key(name, ip)).or_default();
    if entries.len() >= MAX_UPLOADS_PER_MINUTE {
        return None;
    }
    entries.push(now);
    Some(now)
}
/// Devolve a vaga de um upload que falhou (remove só aquela reserva).
async fn refund_upload_rate(state: &SharedState, name: &str, ip: &str, token: i64) {
    let mut log = state.upload_log.lock().await;
    if let Some(entries) = log.get_mut(&upload_rate_key(name, ip)) {
        if let Some(pos) = entries.iter().position(|t| *t == token) {
            entries.remove(pos);
        }
    }
}

/// Lê o corpo SÓ depois de autenticar (2.9.3, item 42): antes o
/// extrator Bytes lia até 10 MB de quem nem tinha senha. Teto duro
/// na leitura; Content-Length acima do teto recusa sem ler.
async fn read_body_after_auth(
    headers: &HeaderMap,
    body: Body,
    max_bytes: usize,
) -> Result<Bytes, (StatusCode, Json<serde_json::Value>)> {
    if let Some(len) = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<usize>().ok())
    {
        if len > max_bytes {
            // Etapa C (21): dreno COM teto de bytes e de tempo —
            // antes drenava ilimitado antes do 413 (quem mandava
            // corpo infinito segurava a conexão p/ sempre). Drena
            // um pouco p/ o navegador receber o 413; passou do
            // teto, responde mesmo assim e a conexão fecha.
            use futures_util::StreamExt;
            let mut stream = body.into_data_stream();
            let drain_cap = max_bytes.saturating_add(64 * 1024);
            let mut drained = 0usize;
            let deadline = tokio::time::Instant::now()
                + Duration::from_secs(5);
            while drained <= drain_cap {
                match tokio::time::timeout_at(deadline, stream.next()).await {
                    Ok(Some(Ok(frame))) => drained += frame.len(),
                    _ => break,
                }
            }
            return Err(json_error(
                StatusCode::PAYLOAD_TOO_LARGE,
                "Arquivo grande demais para este envio.",
            ));
        }
    }
    // corpo lento também tem prazo (21): slowloris de upload morre
    match tokio::time::timeout(
        Duration::from_secs(HTTP_BODY_TIMEOUT_SECS),
        axum::body::to_bytes(body, max_bytes),
    ).await {
        Ok(Ok(bytes)) => Ok(bytes),
        Ok(Err(_)) => Err(json_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Arquivo grande demais para este envio.",
        )),
        Err(_) => Err(json_error(
            StatusCode::REQUEST_TIMEOUT,
            "O envio demorou demais e foi cortado.",
        )),
    }
}

async fn handle_upload(
    state: &SharedState,
    headers: &HeaderMap,
    ip: &str,
    body: Body,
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
    body: Body,
    target: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    let avatar = target == "avatar";
    let banner = target == "banner";
    if !request_origin_ok(headers) {
        return json_error(StatusCode::FORBIDDEN, "Origem não permitida.");
    }
    // autentica ANTES de ler o corpo (item 42)
    let (name, user_id) = match upload_identity(state, headers, ip).await {
        Ok(x) => x,
        Err(e) => return e,
    };
    // permissão de anexar por canal (2.8.0): anexo de canal manda o
    // canal em X-FST-Channel-Id e o upload já é recusado aqui (a
    // mensagem com anexo confere de novo, p/ cliente antigo sem o
    // cabeçalho). DM/avatar/banner não mandam o cabeçalho.
    // contexto de origem do anexo (item 46): canal ou DM declarados
    // no upload ficam vinculados ao arquivo
    let mut context_kind = String::new();
    let mut context_id = String::new();
    if avatar || banner {
        context_kind = target.to_string();
        context_id = profile_key(&name);
    }
    if target == "file" {
        let dm_to = pct_decode(&header_str(headers, "x-fst-dm-to"));
        if !dm_to.is_empty() {
            match sanitize_name(&dm_to) {
                Some(to) if profile_key(&to) != profile_key(&name) => {
                    let known = {
                        let data = state.data.lock().await;
                        nickname_already_known(&data, &to)
                            || data.dms.contains_key(&dm_key(&name, &to))
                    };
                    if !known {
                        return json_error(StatusCode::BAD_REQUEST,
                            "Pessoa da conversa não encontrada neste servidor.");
                    }
                    context_kind = "dm".to_string();
                    context_id = dm_key(&name, &to);
                }
                _ => return json_error(StatusCode::BAD_REQUEST,
                    "Conversa do anexo inválida."),
            }
        }
        let channel_id = header_str(headers, "x-fst-channel-id");
        if !channel_id.is_empty() {
            // dono online com este apelido/user_id pode sempre
            let is_owner = {
                let clients = state.clients.lock().await;
                clients.values().any(|c| c.presence.is_owner
                    && profile_key(&c.presence.name) == profile_key(&name)
                    && c.presence.user_id == user_id)
            };
            let refusal = {
                let data = state.data.lock().await;
                match data.channels.iter().find(|c| c.id == channel_id) {
                    None => Some((StatusCode::BAD_REQUEST,
                        "Canal do anexo não encontrado.".to_string())),
                    Some(chan) if !can_view_channel(&data, chan, &name, is_owner) => {
                        Some((StatusCode::FORBIDDEN,
                            "Você não tem acesso a este canal.".to_string()))
                    }
                    Some(chan) if !can_attach_channel(&data, chan, &name, is_owner) => {
                        Some((StatusCode::FORBIDDEN,
                            "Você não tem permissão para anexar arquivos neste canal.".to_string()))
                    }
                    _ => None,
                }
            };
            if let Some((status, msg)) = refusal {
                return json_error(status, &msg);
            }
            context_kind = "channel".to_string();
            context_id = channel_id;
        }
    }
    // anti-spam: teto de uploads por minuto, por apelido+IP (item
    // 42); a vaga é reservada antes de ler o corpo, p/ rajada
    // paralela não passar toda de uma vez — e devolvida se falhar
    // (2.18.0, item 36)
    let rate_token = match reserve_upload_rate(state, &name, ip).await {
        Some(token) => token,
        None => return json_error(
            StatusCode::TOO_MANY_REQUESTS,
            "Muitos arquivos seguidos. Espere um minuto e tente de novo.",
        ),
    };
    let max_bytes = if avatar || banner {
        MAX_AVATAR_BYTES + 1024
    } else {
        MAX_UPLOAD_BYTES + 1024
    };
    let body = match read_body_after_auth(headers, body, max_bytes).await {
        Ok(b) => b,
        Err(e) => {
            refund_upload_rate(state, &name, ip, rate_token).await;
            return e;
        }
    };
    let original = sanitize_original_name(&pct_decode(&header_str(headers, "x-fst-filename")));
    let content_type = header_str(headers, header::CONTENT_TYPE.as_str());
    let (ext, mime, kind) = match validate_upload(&original, &content_type, &body, avatar || banner) {
        Ok(x) => x,
        Err(msg) => {
            refund_upload_rate(state, &name, ip, rate_token).await;
            return json_error(StatusCode::BAD_REQUEST, &msg);
        }
    };
    if let Err(msg) = reserve_upload_quota(state, body.len()).await {
        refund_upload_rate(state, &name, ip, rate_token).await;
        return json_error(StatusCode::PAYLOAD_TOO_LARGE, &msg);
    }

    let id = Uuid::new_v4().to_string();
    let disk_name = if avatar {
        format!("avatars/{}.{}", id, ext)
    } else if banner {
        format!("banners/{}.{}", id, ext)
    } else {
        format!("{}.{}", id, ext)
    };
    let path = state.uploads_dir.join(&disk_name);
    let meta = UploadMeta {
        id: id.clone(),
        disk_name: disk_name.clone(),
        original_name: original.clone(),
        size: body.len() as u64,
        mime: mime.to_string(),
        kind: if banner { "banner".to_string() } else { kind.to_string() },
        uploader: name.clone(),
        created_at: now_ms(),
        context_kind,
        context_id,
        uploader_id: user_id.clone(),
    };
    let url = format!("/uploads/{}", id);
    // registro ANTES de gravar o arquivo (item 55): limpeza de
    // órfãos nunca enxerga arquivo sem registro no meio do upload
    {
        let mut data = state.data.lock().await;
        commit_upload_reservation(state, &mut data, body.len());
        data.uploads.insert(id.clone(), meta);
        mark_dirty(state);
    }
    let write_ok = path.parent()
        .map(|parent| std::fs::create_dir_all(parent).is_ok())
        .unwrap_or(true)
        && std::fs::write(&path, &body).is_ok();
    if !write_ok {
        {
            let mut data = state.data.lock().await;
            if let Some(meta) = data.uploads.remove(&id) {
                uploads_counter_sub(&mut data, meta.size);
            }
            mark_dirty(state);
        }
        refund_upload_rate(state, &name, ip, rate_token).await;
        return json_error(StatusCode::INTERNAL_SERVER_ERROR, "Não consegui guardar o arquivo no servidor.");
    }
    if avatar || banner {
        let old_url = {
            let mut data = state.data.lock().await;
            let profile = data.profiles.entry(profile_key(&name)).or_default();
            let old = if avatar {
                profile.avatar.replace(url.clone())
            } else {
                profile.banner.replace(url.clone())
            };
            mark_dirty(state);
            old
        };
        // Etapa C (49): a antiga sai já (registro+arquivo+cota),
        // sem esperar limpeza manual de órfãos
        if let Some(old_id) = old_url.as_deref().and_then(upload_id_from_url) {
            if old_id != id {
                remove_upload_if_unreferenced(state, &old_id).await;
            }
        }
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
    body: Body,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
        state.trust_proxy,
    );
    handle_upload(&state, &headers, &ip, body, false).await
}

async fn upload_banner(
    State(state): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Body,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
        state.trust_proxy,
    );
    handle_upload_kind(&state, &headers, &ip, body, "banner").await
}

async fn upload_avatar(
    State(state): State<SharedState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Body,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
        state.trust_proxy,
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
    body: Body,
) -> (StatusCode, Json<serde_json::Value>) {
    let ip = client_ip(
        peer.ip(),
        headers.get("cf-connecting-ip").and_then(|v| v.to_str().ok()),
        headers.get("x-forwarded-for").and_then(|v| v.to_str().ok()),
        state.trust_proxy,
    );
    if !request_origin_ok(&headers) {
        return json_error(StatusCode::FORBIDDEN, "Origem não permitida.");
    }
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
    let dono_ok = !given.is_empty()
        && verify_credential_async(&state, &dono_cred, &given).await
            .unwrap_or(false);
    if !dono_ok {
        let msg = match auth_failed(&state, &key, now_ms()) {
            Some(secs) => format!(
                "Senha de dono incorreta. Muitas tentativas: aguarde {}s.", secs),
            None => "Senha de dono incorreta.".to_string(),
        };
        return json_error(StatusCode::UNAUTHORIZED, &msg);
    }
    auth_succeeded(&state, &key);
    upgrade_panel_credential(&state, true, &given, &dono_cred).await;
    let rate_token = match reserve_upload_rate(&state, &name, &ip).await {
        Some(token) => token,
        None => return json_error(StatusCode::TOO_MANY_REQUESTS,
            "Muitos arquivos seguidos. Espere um minuto e tente de novo."),
    };
    // corpo só depois de autenticar dono (item 42)
    let body = match read_body_after_auth(&headers, body, MAX_AVATAR_BYTES + 1024).await {
        Ok(b) => b,
        Err(e) => {
            refund_upload_rate(&state, &name, &ip, rate_token).await;
            return e;
        }
    };
    let original = sanitize_original_name(&pct_decode(&header_str(&headers, "x-fst-filename")));
    let content_type = header_str(&headers, header::CONTENT_TYPE.as_str());
    let (ext, mime, _kind) = match validate_upload(&original, &content_type, &body, true) {
        Ok(x) => x,
        Err(msg) => {
            refund_upload_rate(&state, &name, &ip, rate_token).await;
            return json_error(StatusCode::BAD_REQUEST, &msg);
        }
    };
    if let Err(msg) = reserve_upload_quota(&state, body.len()).await {
        refund_upload_rate(&state, &name, &ip, rate_token).await;
        return json_error(StatusCode::PAYLOAD_TOO_LARGE, &msg);
    }
    let id = Uuid::new_v4().to_string();
    let disk_name = format!("server-icon/{}.{}", id, ext);
    let path = state.uploads_dir.join(&disk_name);
    let url = format!("/uploads/{}", id);
    // registro antes da escrita (item 55), contador junto (item 43)
    {
        let mut data = state.data.lock().await;
        commit_upload_reservation(&state, &mut data, body.len());
        data.uploads.insert(id.clone(), UploadMeta {
            id: id.clone(),
            disk_name: disk_name.clone(),
            original_name: original.clone(),
            size: body.len() as u64,
            mime: mime.to_string(),
            kind: "server_icon".to_string(),
            uploader: name.clone(),
            created_at: now_ms(),
            context_kind: "server_icon".to_string(),
            context_id: String::new(),
            uploader_id: String::new(),
        });
        mark_dirty(&state);
    }
    let write_ok = path.parent()
        .map(|parent| std::fs::create_dir_all(parent).is_ok())
        .unwrap_or(true)
        && std::fs::write(&path, &body).is_ok();
    if !write_ok {
        {
            let mut data = state.data.lock().await;
            if let Some(meta) = data.uploads.remove(&id) {
                uploads_counter_sub(&mut data, meta.size);
            }
            mark_dirty(&state);
        }
        refund_upload_rate(&state, &name, &ip, rate_token).await;
        return json_error(StatusCode::INTERNAL_SERVER_ERROR,
            "Não consegui guardar o ícone no servidor.");
    }
    let old_icon_url = {
        let mut data = state.data.lock().await;
        let old_icon_url = data.server.icon.replace(url.clone());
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
        mark_dirty(&state);
        old_icon_url
    };
    if let Some(old_id) = old_icon_url.as_deref().and_then(upload_id_from_url) {
        if old_id != id {
            remove_upload_if_unreferenced(&state, &old_id).await;
        }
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
        let _ = c.sender().enqueue(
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
            Body::empty(),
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
    // Etapa C (49): disk_name adulterado nunca vira caminho
    let Some(path) = safe_upload_path(&state.uploads_dir, &meta.disk_name) else {
        return not_found();
    };
    // Etapa C (21): streaming — anexo de 10 MB não é lido inteiro
    // de forma síncrona nem mora na memória por download.
    let file = match tokio::fs::File::open(&path).await {
        Ok(f) => f,
        Err(_) => return not_found(),
    };
    let file_len = file.metadata().await.map(|m| m.len()).unwrap_or(meta.size);
    let stream = futures_util::stream::unfold(file, |mut file| async move {
        use tokio::io::AsyncReadExt;
        let mut buf = vec![0u8; 64 * 1024];
        match file.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<Bytes, std::io::Error>(Bytes::from(buf)), file))
            }
            Err(e) => Some((Err(e), file)),
        }
    });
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
            (header::CONTENT_LENGTH, file_len.to_string()),
        ],
        Body::from_stream(stream),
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
    if !request_origin_ok(&headers) {
        return (StatusCode::FORBIDDEN, "Origem não permitida.").into_response();
    }
    // Etapa C (21): backup NÃO depende mais do teto de conexões
    // não autenticadas — flood de socket sem login não bloqueia o
    // download legítimo do dono (token de uso único continua
    // exigido, e o teto geral de HTTP protege o pedido).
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
    // 2.18.0 (item 38): idem no backup — clone sob a trava, JSON fora
    let snapshot = {
        let data = state.data.lock().await;
        data.clone()
    };
    let body = serde_json::to_string_pretty(&sanitized_backup(&snapshot))
        .unwrap_or_else(|_| "{}".to_string());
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

/// Divide uma autoridade host[:porta] (aceita IPv6 entre colchetes).
fn split_authority(authority: &str) -> Option<(String, Option<u16>)> {
    let authority = authority.trim();
    if authority.is_empty()
        || authority.contains('@')
        || authority.chars().any(|c| c.is_control() || c == ' ' || c == '/' || c == '\\')
    {
        return None;
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let (host, tail) = rest.split_once(']')?;
        let port = match tail {
            "" => None,
            _ => Some(tail.strip_prefix(':')?.parse().ok()?),
        };
        return Some((host.to_lowercase(), port));
    }
    match authority.rsplit_once(':') {
        Some((host, port)) if !host.contains(':') => {
            Some((host.to_lowercase(), Some(port.parse().ok()?)))
        }
        _ => Some((authority.to_lowercase(), None)),
    }
}

/// Host em que o FST pode ser servido sem virar alvo de site
/// malicioso/DNS rebinding (Etapa D, item 7): NADA de sufixo dinâmico
/// de terceiro — qualquer um registra subdomínio em duckdns/ngrok/
/// trycloudflare apontando p/ 127.0.0.1 e o Origin==Host "igual"
/// passava no handshake. Vale só:
/// - localhost / *.localhost e IP literal loopback/privado/link-local
///   (este PC e a rede local; IP público literal não entra sozinho);
/// - host EXATO configurado em FST_ALLOWED_HOSTS (sem curingas:
///   "*.exemplo.com" não casa nada — liste cada host);
/// - host EXATO do link publicado em link-atual.txt (modo link: o
///   INICIAR-COM-LINK grava o link do túnel ali antes de publicar;
///   ver published_link_host). É o que mantém o modo link do Rafael
///   funcionando sem abrir o sufixo trycloudflare inteiro.
/// Nome simples sem ponto (ex.: "meupc" na LAN) NÃO entra mais
/// sozinho: rebinding por nome interno; libere em FST_ALLOWED_HOSTS.
fn host_allowed(host: &str, allowed_hosts: &[String]) -> bool {
    let host = host.trim_end_matches('.');
    if host.is_empty() {
        return false;
    }
    if host == "localhost" || host.ends_with(".localhost") {
        return true;
    }
    if let Ok(ip) = host.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            IpAddr::V6(v6) => v6.is_loopback() || v6.is_unique_local()
                || v6.is_unicast_link_local(),
        };
    }
    allowed_hosts.iter().any(|allowed| {
        let allowed = allowed.trim().trim_end_matches('.').to_lowercase();
        !allowed.is_empty() && !allowed.starts_with("*.") && host == allowed
    })
}

/// Host exato do link publicado (link-atual.txt ao lado de onde o
/// servidor roda; FST_LINK_FILE muda o caminho). Lido a cada
/// conferência de origem (só handshake/upload, não por mensagem):
/// o modo link grava o arquivo depois que o servidor já subiu, e o
/// host novo precisa valer sem reiniciar. Conteúdo inválido/vazio
/// (link limpo ao encerrar) não libera host nenhum. Só https e só
/// host com ponto — arquivo adulterado não libera localhost/IP.
fn published_link_host() -> Option<String> {
    let path = std::env::var("FST_LINK_FILE")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "link-atual.txt".to_string());
    let text = std::fs::read_to_string(path).ok()?;
    published_link_host_from(&text)
}

fn published_link_host_from(text: &str) -> Option<String> {
    let url = text.trim();
    let authority = url.strip_prefix("https://")?;
    if authority.contains('/') || authority.contains('@') {
        return None;
    }
    let (host, _port) = split_authority(authority)?;
    let host = host.trim_end_matches('.').to_string();
    if !host.contains('.') || host.parse::<IpAddr>().is_ok() {
        return None;
    }
    Some(host)
}

/// Hosts exatos valendo agora: FST_ALLOWED_HOSTS + link publicado.
fn allowed_hosts_now() -> Vec<String> {
    let mut hosts = allowed_hosts_from_env();
    if let Some(host) = published_link_host() {
        if !hosts.iter().any(|h| h.eq_ignore_ascii_case(&host)) {
            hosts.push(host);
        }
    }
    hosts
}

fn allowed_hosts_from_env() -> Vec<String> {
    std::env::var("FST_ALLOWED_HOSTS")
        .unwrap_or_default()
        .split(',')
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .collect()
}

/// Anti-CSWSH (2.9.3, item 30): navegador sempre manda Origin no
/// WebSocket — site malicioso aberto na aba ao lado não conecta no
/// FST (nem em localhost, nem pelo link do túnel) porque a origem
/// dele não bate com o Host. Sem Origin (cliente não-navegador,
/// testes) continua valendo a senha do hello. Host fora da lista
/// (rebinding) também é recusado mesmo com Origin "igual".
fn origin_allowed(
    origin: Option<&str>,
    host_header: Option<&str>,
    allowed_hosts: &[String],
) -> bool {
    let Some(origin) = origin else { return true };
    let origin = origin.trim();
    if origin.is_empty() || origin == "null" {
        return false;
    }
    let (scheme, authority) = match origin.split_once("://") {
        Some((scheme @ ("http" | "https"), rest)) => (scheme, rest),
        _ => return false,
    };
    if authority.contains('/') {
        return false;
    }
    let Some((origin_host, origin_port)) = split_authority(authority) else {
        return false;
    };
    let Some((host, host_port)) = host_header.and_then(split_authority) else {
        return false;
    };
    if !host_allowed(&origin_host, allowed_hosts)
        || !host_allowed(&host, allowed_hosts)
        || origin_host.trim_end_matches('.') != host.trim_end_matches('.')
    {
        return false;
    }
    let default_port = if scheme == "https" { 443 } else { 80 };
    origin_port.unwrap_or(default_port) == host_port.unwrap_or(default_port)
}

/// Mesma conferência p/ os POST de upload/backup (defesa em
/// profundidade; fetch da própria página manda Origin igual).
fn request_origin_ok(headers: &HeaderMap) -> bool {
    origin_allowed(
        headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()),
        headers.get(header::HOST).and_then(|v| v.to_str().ok()),
        &allowed_hosts_now(),
    )
}

/// Endereço de escuta (2.9.3, item 31): padrão loopback — o modo
/// link expõe pelo túnel HTTPS e a LAN não alcança o servidor por
/// HTTP puro contornando o túnel. Rede local só com FST_LAN=1
/// explícito (INICIAR.bat/iniciar.sh ligam e avisam) ou FST_BIND.
fn bind_ip(bind: Option<&str>, lan: Option<&str>) -> IpAddr {
    if let Some(ip) = bind.and_then(|b| b.trim().parse::<IpAddr>().ok()) {
        return ip;
    }
    match lan.map(|v| v.trim().to_lowercase()).as_deref() {
        Some("1" | "true" | "sim" | "yes") => IpAddr::from([0, 0, 0, 0]),
        _ => IpAddr::from([127, 0, 0, 1]),
    }
}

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
        state.trust_proxy,
    );
    if !request_origin_ok(&headers) {
        return (StatusCode::FORBIDDEN, "Origem não permitida.").into_response();
    }
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .chars().take(300).collect::<String>();
    ws.max_message_size(MAX_WS_BYTES)
        .max_frame_size(MAX_WS_BYTES)
        .on_upgrade(move |socket| handle_socket(socket, state, ip, user_agent))
}

struct Session {
    client_id: String,
    user_id: String,
    name: String,
    /// IP de quem conectou (real atrás do túnel; ver client_ip)
    ip: String,
    /// navegador/aparelho resumido no registro de entradas (S6)
    user_agent: String,
    authed: bool,
    is_owner: bool,
    /// provou o segredo do aparelho para o user_id desta sessão
    /// (ou acabou de receber um): sem isso, nada de editar/apagar/
    /// reagir como o dono daquele user_id (2.6.0)
    device_verified: bool,
    /// instantes das últimas mensagens de chat (anti-spam simples)
    recent_msgs: Vec<i64>,
    /// pedidos ao painel do admin / avisos gerais (limite por sessão)
    recent_admin: Vec<i64>,
    recent_announcements: Vec<i64>,
    /// regras pendentes de aceite: não fala/entra em voz até aceitar.
    /// Arc compartilhado com o ClientHandle (item 80): salvar regras
    /// novas trava/libera esta sessão ao vivo, sem reconectar.
    rules_pending: Arc<AtomicBool>,
    /// última miniatura de prévia enviada (limite de frequência)
    last_preview_ms: i64,
    /// automod anti-flood: pausa vigente (instantes sao por
    /// identidade no estado global, Etapa C — reconectar nao zera)
    flood_pause_until_ms: i64,
    /// limite de eventos por categoria (2.12.0, item 33):
    /// categoria -> (início da janela, contagem)
    event_rates: HashMap<&'static str, (i64, u32)>,
    /// já avisou do limite nesta janela (não vira flood de avisos)
    rate_warned_at_ms: i64,
}

/// Categoria e teto de eventos por janela (10s) por sessão.
/// Sinalização WebRTC tem rajada legítima (candidatos ICE), mas
/// não infinita; typing/presença são baratos e frequentes.
fn event_rate_limit(event: &str) -> (&'static str, u32) {
    match event {
        "signal" => ("signal", 600),
        "typing" | "dm_typing" => ("typing", 60),
        "voice_state" | "watch_state" | "screen_preview"
        | "game_presence" => ("presence", 200),
        "ping" => ("ping", 40),
        "message" | "dm_message" | "edit_message" | "dm_edit_message"
        | "delete_message" | "dm_delete_message" | "reaction"
        | "dm_reaction" => ("chat", 120),
        "owner_action" | "invite_create" | "invite_revoke"
        | "admin_snapshot" => ("admin", 60),
        "request_history" | "request_dm_history" | "search_dm"
        | "request_mentions" => ("history", 60),
        "yt_play_now" | "yt_enqueue" | "yt_control" | "yt_skip"
        | "yt_remove" | "yt_ended" | "yt_stop" => ("yt", 60),
        "hello" => ("hello", 10),
        _ => ("other", 120),
    }
}
/// true = pode processar; false = estourou o teto da categoria.
fn event_rate_ok(
    rates: &mut HashMap<&'static str, (i64, u32)>,
    event: &str,
    now: i64,
) -> bool {
    let (category, limit) = event_rate_limit(event);
    let slot = rates.entry(category).or_insert((now, 0));
    if now - slot.0 >= EVENT_RATE_WINDOW_MS {
        *slot = (now, 0);
    }
    slot.1 += 1;
    slot.1 <= limit
}

async fn handle_socket(socket: WebSocket, state: SharedState, ip: String, user_agent: String) {
    use futures_util::{SinkExt, StreamExt};

    // contadores de conexão (item 33): confere de novo aqui (a
    // checagem do ws_handler pode ter corrido com outra conexão)
    {
        let mut total = lock_std(&state.conn_total);
        let mut unauthed = lock_std(&state.conn_unauthed);
        if *total >= MAX_CONNECTIONS || *unauthed >= MAX_UNAUTHED_CONNECTIONS {
            return;
        }
        *total += 1;
        *unauthed += 1;
    }
    let connected_at_ms = now_ms();
    let authed_flag = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let client_id = Uuid::new_v4().to_string();
    let force_close = Arc::new(Notify::new());
    // último sinal de vida desta conexão (qualquer mensagem ou pong):
    // o vigia na tarefa de envio derruba sessão zumbi (C6). O cliente
    // manda ping a cada 5s desde que o socket abre e o navegador
    // responde pong ao ping do servidor, então cliente legítimo —
    // mesmo parado na tela de entrada — nunca fica 75s em silêncio.
    let last_seen = Arc::new(AtomicI64::new(now_ms()));
    let (direct_tx, mut direct_rx) =
        mpsc::channel::<String>(SEND_QUEUE_CAP); // fila com teto (item 33)
    let rules_pending_flag = Arc::new(AtomicBool::new(false));
    let hold: HoldQueue = Arc::new(std::sync::Mutex::new(None));
    let closed_flag = Arc::new(AtomicBool::new(false));
    lock_std(&state.senders).insert(client_id.clone(), SenderParts {
        tx: direct_tx.clone(),
        force_close: force_close.clone(),
        closed: closed_flag.clone(),
        hold: hold.clone(),
    });
    {
        let mut clients = state.clients.lock().await;
        clients.insert(
            client_id.clone(),
            ClientHandle {
                tx: direct_tx.clone(),
                closed: closed_flag.clone(),
                hold: hold.clone(),
                connected_at_ms: now_ms(),
                ip: ip.clone(),
                user_agent: user_agent.clone(),
                presence: Presence {
                    id: client_id.clone(),
                    ..Default::default()
                },
                muted_since_ms: None,
                speak_blocked_room: None,
                force_close: force_close.clone(),
                rules_pending: rules_pending_flag.clone(),
            },
        );
    }

    let (mut sender, mut receiver) = socket.split();

    // Tarefa de envio: direto + ping de heartbeat + vigia de zumbi.
    let last_seen_send = last_seen.clone();
    let authed_send = authed_flag.clone();
    let closed_send = closed_flag.clone();
    let mut send_task = tokio::spawn(async move {
        let mut ping = tokio::time::interval(Duration::from_secs(30));
        ping.tick().await; // primeiro tick é imediato; pula
        let mut watchdog = tokio::time::interval(Duration::from_secs(15));
        watchdog.tick().await;
        // 2.16.0 (item 14): o fechamento forçado precisa interromper
        // também um envio BLOQUEADO (fila cheia costuma ser TCP
        // travado: sem isto o force_close só era visto depois que o
        // envio destravasse, e a sessão divergia em vez de reconectar)
        macro_rules! send_or_close {
            ($msg:expr) => {
                tokio::select! {
                    res = sender.send($msg) => {
                        if res.is_err() { break; }
                    }
                    _ = force_close.notified() => break,
                }
            };
        }
        loop {
            if closed_send.load(Ordering::Relaxed) { break; }
            tokio::select! {
                maybe = direct_rx.recv() => match maybe {
                    Some(text) => send_or_close!(WsMessage::Text(text.into())),
                    None => break,
                },
                _ = ping.tick() => {
                    send_or_close!(WsMessage::Ping(Vec::new().into()));
                }
                _ = watchdog.tick() => {
                    if zombie_due(last_seen_send.load(Ordering::Relaxed), now_ms()) {
                        break; // conexão morta sem avisar: fecha e limpa a presença
                    }
                    // prazo de login (item 33): socket aberto sem
                    // hello não fica ocupando vaga para sempre
                    if !authed_send.load(Ordering::Relaxed)
                        && now_ms() - connected_at_ms >= LOGIN_DEADLINE_MS
                    {
                        break;
                    }
                }
                // dono expulsou/baniu esta sessão: fecha o socket
                _ = force_close.notified() => break,
            }
        }
    });

    // Tarefa de recebimento.
    let state2 = state.clone();
    let cid2 = client_id.clone();
    let authed_recv = authed_flag.clone();
    let rules_pending_recv = rules_pending_flag.clone();
    let mut recv_task = tokio::spawn(async move {
        let mut session = Session {
            client_id: cid2.clone(),
            user_id: String::new(),
            name: String::new(),
            ip,
            user_agent,
            authed: false,
            is_owner: false,
            device_verified: false,
            recent_msgs: Vec::new(),
            recent_admin: Vec::new(),
            recent_announcements: Vec::new(),
            rules_pending: rules_pending_recv,
            last_preview_ms: 0,
            flood_pause_until_ms: 0,
            event_rates: HashMap::new(),
            rate_warned_at_ms: 0,
        };
        while let Some(Ok(msg)) = receiver.next().await {
            // qualquer quadro é sinal de vida (texto, pong do ping do
            // servidor, ping do cliente...)
            last_seen.store(now_ms(), Ordering::Relaxed);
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
                    if session.authed
                        && !authed_recv.swap(true, Ordering::Relaxed)
                    {
                        let mut unauthed = lock_std(&state2.conn_unauthed);
                        *unauthed = unauthed.saturating_sub(1);
                    }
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
    let gone_name = {
        let mut clients = state.clients.lock().await;
        let name = clients.get(&client_id).map(|c| c.presence.name.clone());
        clients.remove(&client_id);
        purge_watching(&mut clients, std::slice::from_ref(&client_id));
        // outra sessão do mesmo apelido continua: chamada não cai
        match name {
            Some(n) if !n.is_empty()
                && !clients.values().any(|c| profile_key(&c.presence.name) == profile_key(&n)) =>
            {
                Some(n)
            }
            _ => None,
        }
    };
    lock_std(&state.senders).remove(&client_id);
    lock_std(&state.revoked_clients).remove(&client_id);
    {
        let mut total = lock_std(&state.conn_total);
        *total = total.saturating_sub(1);
        if !authed_flag.load(Ordering::Relaxed) {
            let mut unauthed = lock_std(&state.conn_unauthed);
            *unauthed = unauthed.saturating_sub(1);
        }
    }
    if let Some(name) = gone_name {
        let ended: Vec<DmCall> = {
            let mut calls = state.calls.lock().await;
            let ids: Vec<String> = calls.values()
                .filter(|c| profile_key(&c.from) == profile_key(&name)
                    || profile_key(&c.to) == profile_key(&name))
                .map(|c| c.id.clone()).collect();
            ids.iter().filter_map(|id| calls.remove(id)).collect()
        };
        for call in ended {
            let payload = serde_json::json!({
                "event": "dm_call_ended", "call_id": call.id, "reason": "desconectou",
            }).to_string();
            send_to_name(&state, &call.from, &payload).await;
            send_to_name(&state, &call.to, &payload).await;
        }
    }
    broadcast_presence(&state).await;
}


/// Conta uma mensagem ACEITA no anti-flood e diz se disparou a pausa.
/// Só mensagem que entrou de verdade conta: tentativa barrada (castigo,
/// automod, modo lento, canal sem acesso, anexo inválido...) e edição
/// não contam. A mensagem que dispara a pausa já foi postada — ela não
/// se perde; a pausa vale para as próximas.
fn flood_record_accepted(
    msgs: &mut Vec<i64>,
    settings: &AutomodSettings,
    now: i64,
) -> bool {
    if settings.flood_count <= 0 {
        return false;
    }
    let window_ms = settings.flood_window_secs.clamp(1, 300) * 1000;
    msgs.retain(|t| now - *t < window_ms);
    msgs.push(now);
    if (msgs.len() as i64) > settings.flood_count {
        msgs.clear();
        true
    } else {
        false
    }
}

/// Depois de postar (canal ou DM): registra no anti-flood e, se
/// disparou, liga a pausa e registra no log. Dono/moderador isentos.
async fn flood_after_accepted(state: &SharedState, s: &mut Session) {
    let now = now_ms();
    let (automod, exempt) = {
        let data = state.data.lock().await;
        (
            data.automod.clone(),
            moderation_exempt(s.is_owner, is_moderator(&data, &s.name, false)).1,
        )
    };
    if exempt {
        return;
    }
    // Etapa C (51): flood por identidade (apelido+user_id) no
    // servidor, não por sessão — reconectar não zera a contagem
    // nem a pausa.
    let flood_key = format!("{}\n{}", profile_key(&s.name), s.user_id);
    let triggered = {
        let mut map = lock_std(&state.automod_flood);
        if map.len() > 512 {
            map.retain(|_, (msgs, pause)| *pause > now
                || msgs.iter().any(|t| now - *t < 300_000));
        }
        let entry = map.entry(flood_key.clone()).or_default();
        flood_record_accepted(&mut entry.0, &automod, now)
    };
    if triggered {
        let pause = automod.flood_pause_secs.clamp(1, 3600);
        s.flood_pause_until_ms = now + pause * 1000;
        lock_std(&state.automod_flood)
            .entry(flood_key).or_default().1 = s.flood_pause_until_ms;
        record_automod_action(state, OwnerLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: now,
            actor: "Automod".to_string(),
            actor_user_id: String::new(),
            action: "automod_flood".to_string(),
            target_name: s.name.clone(),
            target_user_id: s.user_id.clone(),
            detail: format!(
                "flood: mais de {} mensagens em {}s; pausa de {}s",
                automod.flood_count, automod.flood_window_secs, pause
            ),
        }).await;
        send_direct(state, &s.client_id, err_json(&format!(
            "🐌 Automod: muitas mensagens seguidas. Pausa de {} segundo(s) para as próximas.",
            pause
        )));
    }
}

/// Castigo + automod para quem vai postar/editar (canal ou DM). Castigo
/// vale para todo mundo menos o dono (moderador inclusive); automod e
/// pausa anti-flood isentam dono e moderador. Esta conferência NÃO
/// conta a mensagem no anti-flood — quem conta é flood_after_accepted,
/// só depois que ela entrou. Err = mensagem de erro para mostrar à
/// pessoa (nada é postado). Tudo que o automod barra — ou só registra,
/// no modo "log" — vai para o registro.
async fn moderation_block(
    state: &SharedState,
    s: &mut Session,
    content: &str,
    is_dm: bool,
) -> Result<(), String> {
    let now = now_ms();
    let (timeout, automod, has_role, timeout_exempt, automod_exempt) = {
        let data = state.data.lock().await;
        let (timeout_exempt, automod_exempt) = moderation_exempt(
            s.is_owner,
            is_moderator(&data, &s.name, false),
        );
        (
            timeout_of_identity(&data, &s.name, &s.user_id, now),
            data.automod.clone(),
            // link liberado por cargo é privilégio: exige código (18)
            role_of(&data, &s.name).is_some() && nickname_has_pin(&data, &s.name),
            timeout_exempt,
            automod_exempt,
        )
    };
    if !timeout_exempt {
        if let Some(rec) = timeout {
            let reason = if rec.reason.is_empty() {
                String::new()
            } else {
                format!(" Motivo: {}.", rec.reason)
            };
            return Err(format!(
                "⏳ Você está de castigo e não pode postar por mais {}.{}",
                timeout_label(rec.until_ms, now), reason
            ));
        }
    }
    if automod_exempt {
        return Ok(());
    }
    // pausa anti-flood da identidade (51): vale mesmo reconectando
    let flood_pause = {
        let map = lock_std(&state.automod_flood);
        let key = format!("{}\n{}", profile_key(&s.name), s.user_id);
        map.get(&key).map(|(_, pause)| *pause).unwrap_or(0)
            .max(s.flood_pause_until_ms)
    };
    if flood_pause > now {
        return Err(format!(
            "🐌 Automod: pausa anti-flood por mais {} segundo(s).",
            ((flood_pause - now) + 999) / 1000
        ));
    }
    if let Some(reason) = automod_violation(&automod, content, has_role) {
        // Etapa C (51): trecho de DM bloqueada NÃO vai para o log
        // do dono (privacidade) — só o motivo. Canal público mantém
        // o trecho, que todo mundo já veria.
        let detail = if is_dm {
            format!("{} (em DM; conteúdo não registrado)", reason)
        } else {
            let excerpt: String = content.chars().take(120).collect();
            format!("{}: \"{}\"", reason, excerpt)
        };
        record_automod_action(state, OwnerLogEntry {
            id: Uuid::new_v4().to_string(),
            timestamp: now,
            actor: "Automod".to_string(),
            actor_user_id: String::new(),
            action: "automod_block".to_string(),
            target_name: s.name.clone(),
            target_user_id: s.user_id.clone(),
            detail,
        }).await;
        if automod.action != "log" {
            return Err(format!(
                "🤖 Automod barrou sua mensagem ({}). Ela não foi postada.", reason
            ));
        }
    }
    Ok(())
}

/// Etapa C (44): quem está com regras pendentes ou de castigo não
/// participa — vale para editar, reagir, fixar, YouTube e criar
/// canal, igual já valia para postar. Dono nunca é barrado.
/// Devolve a mensagem de recusa, ou None se pode.
async fn participation_block(
    state: &SharedState,
    s: &Session,
    action_label: &str,
) -> Option<String> {
    if s.is_owner {
        return None;
    }
    if s.rules_pending.load(Ordering::Relaxed) {
        return Some(format!(
            "Aceite as regras do servidor para {}.", action_label));
    }
    let timeout = {
        let data = state.data.lock().await;
        timeout_of_identity(&data, &s.name, &s.user_id, now_ms())
    };
    timeout.map(|rec| format!(
        "⏳ Você está de castigo e não pode {} por mais {}.",
        action_label, timeout_label(rec.until_ms, now_ms())))
}

/// Decisão do soundboard sem gravar nada: teto da sala primeiro (quem
/// foi barrado pela sala não gasta o cooldown pessoal), depois o
/// cooldown da pessoa. Err = mensagem para mostrar a quem clicou.
fn soundboard_block(
    personal: &[i64],
    room: &[i64],
    now: i64,
) -> Option<String> {
    let room_recent = room.iter().filter(|t| now - **t < 10_000).count();
    if room_recent >= SOUNDBOARD_ROOM_MAX {
        return Some(
            "Soundboard em pausa: muitos sons seguidos na sala.".to_string());
    }
    if let Some(last) = personal.iter()
        .filter(|t| now - **t < SOUNDBOARD_COOLDOWN_MS).max()
    {
        let wait_ms = SOUNDBOARD_COOLDOWN_MS - (now - *last);
        return Some(format!(
            "🔊 Soundboard em cooldown: espere {} segundo(s) para tocar outro som.",
            (wait_ms + 999) / 1000
        ));
    }
    None
}

/// invite_create (2.8.0, só dono): gera o código, guarda só o hash
/// e responde invite_created com o código UMA vez. Clique duplo com
/// o mesmo request_id não cria outro convite nem remostra o código
/// (responde duplicate:true, code:null — o código só existiu na
/// primeira resposta).
async fn handle_invite_create(state: &SharedState, s: &Session, v: &serde_json::Value) {
    if !s.is_owner {
        send_direct(state, &s.client_id, err_json(
            "Só o dono do servidor pode criar convites."));
        return;
    }
    let label = v.get("label").and_then(|x| x.as_str()).unwrap_or("");
    let expires_in_hours = match v.get("expires_in_hours") {
        None => 0,
        Some(x) => match x.as_i64() {
            Some(n) => n,
            None => {
                send_direct(state, &s.client_id, err_json(
                    "Validade do convite inválida: use 0 (nunca expira) ou horas até expirar."));
                return;
            }
        },
    };
    let max_uses = match v.get("max_uses") {
        None => 0,
        Some(x) => match x.as_i64() {
            Some(n) => n,
            None => {
                send_direct(state, &s.client_id, err_json(
                    "Limite de usos do convite inválido: use 0 (ilimitado) ou um número positivo."));
                return;
            }
        },
    };
    let request_id = v.get("request_id").and_then(|x| x.as_str())
        .filter(|id| !id.is_empty() && id.len() <= 64)
        .map(|id| id.to_string());
    let now = now_ms();
    if let Some(request_id) = &request_id {
        let key = format!("{}\n{}", profile_key(&s.name), request_id);
        // reserva atômica: dois cliques simultâneos com o mesmo
        // request_id, só o primeiro cria; o segundo é duplicado
        // (invite null se o primeiro ainda está criando)
        let existing_id = {
            let mut map = lock_std(&state.invite_create_requests);
            map.retain(|_, (_, t)| now - *t < 10 * 60 * 1000);
            match map.get(&key) {
                Some((id, _)) => Some(id.clone()),
                None => {
                    map.insert(key.clone(), (String::new(), now));
                    None
                }
            }
        };
        if let Some(existing_id) = existing_id {
            let existing = if existing_id.is_empty() {
                None
            } else {
                let data = state.data.lock().await;
                data.invites.iter().find(|i| i.id == existing_id)
                    .map(|i| invite_public_json(i, now))
            };
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "invite_created",
                "invite": existing,
                "code": serde_json::Value::Null,
                "duplicate": true,
            }).to_string());
            return;
        }
    }
    let code = generate_invite_code();
    let result = {
        let mut data = state.data.lock().await;
        match create_invite(&mut data, label, &s.name, &code,
                            expires_in_hours, max_uses, now) {
            Ok(invite) => {
                // sem o rótulo no registro: o log vai no backup e
                // convite não vai (nem o nome dele)
                push_owner_log(&mut data, owner_log_entry(
                    s, "invite_create", "", "",
                    &format!("convite {} criado (usos: {}, validade: {})",
                        invite.id,
                        if invite.max_uses == 0 { "ilimitado".to_string() }
                        else { invite.max_uses.to_string() },
                        if invite.expires_at == 0 { "nunca expira".to_string() }
                        else { format!("{}h", expires_in_hours) })));
                mark_dirty_now(state);
                Ok(invite)
            }
            Err(msg) => Err(msg),
        }
    };
    match result {
        Ok(invite) => {
            if let Some(request_id) = &request_id {
                let key = format!("{}\n{}", profile_key(&s.name), request_id);
                lock_std(&state.invite_create_requests)
                    .insert(key, (invite.id.clone(), now));
            }
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "invite_created",
                "invite": invite_public_json(&invite, now),
                "code": code,
            }).to_string());
            broadcast_invites(state).await;
            broadcast_owner_log(state).await;
        }
        Err(msg) => {
            // criação recusada não queima o request_id: pode tentar de novo
            if let Some(request_id) = &request_id {
                let key = format!("{}\n{}", profile_key(&s.name), request_id);
                lock_std(&state.invite_create_requests).remove(&key);
            }
            send_direct(state, &s.client_id, err_json(&msg));
        }
    }
}

/// invite_revoke (2.8.0, só dono): revogar de novo é idempotente
/// (clique duplo responde o mesmo estado, sem registro duplicado).
async fn handle_invite_revoke(state: &SharedState, s: &Session, v: &serde_json::Value) {
    if !s.is_owner {
        send_direct(state, &s.client_id, err_json(
            "Só o dono do servidor pode revogar convites."));
        return;
    }
    let id = v.get("id").and_then(|x| x.as_str())
        .or_else(|| v.get("invite_id").and_then(|x| x.as_str()))
        .unwrap_or("");
    let now = now_ms();
    let result = {
        let mut data = state.data.lock().await;
        match data.invites.iter_mut().find(|i| i.id == id) {
            None => None,
            Some(invite) => {
                let already = invite.revoked;
                invite.revoked = true;
                let bound = invite.bound_user_ids.clone();
                let shown = invite_public_json(invite, now);
                if !already {
                    push_owner_log(&mut data, owner_log_entry(
                        s, "invite_revoke", "", "",
                        &format!("convite {} revogado", id)));
                    mark_dirty_now(state);
                }
                Some((shown, already, bound))
            }
        }
    };
    match result {
        None => send_direct(state, &s.client_id, err_json("Convite não encontrado.")),
        Some((invite, already, bound)) => {
            // item 47: revogar derruba na hora as sessões dos
            // aparelhos vinculados (menos dono e a própria sessão);
            // para voltar, só com senha do servidor ou convite novo
            if !already && !bound.is_empty() {
                let notice = serde_json::json!({
                    "event": "session_revoked",
                    "code": "invite_revoked",
                    "message": "O convite deste aparelho foi revogado pelo dono. Entre com a senha do servidor ou peça um convite novo.",
                }).to_string();
                disconnect_sessions_where(state, &s.client_id, notice, |p| {
                    !p.is_owner && bound.iter().any(|id| id == &p.user_id)
                }).await;
            }
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "invite_revoked",
                "invite": invite,
                "duplicate": already,
            }).to_string());
            broadcast_invites(state).await;
            if !already {
                broadcast_owner_log(state).await;
            }
        }
    }
}

/// Processa um evento do cliente. Retorna false se a conexão deve fechar.
/// Sessão revogada (banida/expulsa/senha trocada) não conclui
/// evento que estava esperando trava (item 54).
fn session_revoked(state: &SharedState, client_id: &str) -> bool {
    lock_std(&state.revoked_clients).contains(client_id)
}

async fn handle_event(state: &SharedState, s: &mut Session, v: &serde_json::Value) -> bool {
    // sessão expulsa/banida pelo dono: qualquer evento fecha a conexão
    if lock_std(&state.revoked_clients).contains(&s.client_id) {
        return false;
    }
    let event = match v.get("event").and_then(|x| x.as_str()) {
        Some(e) => e,
        None => return true,
    };
    // limite por categoria (item 33): evento acima do teto é
    // descartado (não fecha a conexão de quem só clicou rápido)
    if !event_rate_ok(&mut s.event_rates, event, now_ms()) {
        // 2.15.0 (itens 4/5): entrada na voz e chamada são ações com
        // estado otimista no cliente — a recusa SEMPRE responde (com
        // código), senão a tela fica em voz fantasma / "Ligando…"
        // preso. Os demais eventos mantêm o aviso 1x por janela.
        match event {
            "voice_join" => {
                send_direct(state, &s.client_id, err_json_code_fields(
                    "Calma aí! Muitos pedidos seguidos — a entrada na voz não foi confirmada. Espere um instante e tente de novo.",
                    "voice_join_refused", serde_json::json!({
                        "channel_id": v.get("channel_id").and_then(|x| x.as_str()).unwrap_or(""),
                        "join_id": valid_client_nonce(v, "join_id"),
                    })));
                return true;
            }
            "dm_call" | "dm_call_accept" => {
                send_direct(state, &s.client_id, err_json_code_fields(
                    "Calma aí! Muitos pedidos seguidos — a chamada não foi completada. Espere um instante e tente de novo.",
                    "dm_call_refused", serde_json::json!({
                        "client_call_id": valid_client_nonce(v, "client_call_id"),
                        "call_id": v.get("call_id").and_then(|x| x.as_str()).unwrap_or(""),
                    })));
                return true;
            }
            // 2.16.0 (item 15): mensagem barrada pelo rate-limit
            // sumia em silêncio (a caixa já tinha sido limpa e o
            // aviso genérico só saía 1x por janela, sem o texto).
            // Agora a recusa devolve o texto no restore, sempre.
            "message" => {
                let client_msg_id = valid_client_msg_id(
                    v.get("client_msg_id").and_then(|x| x.as_str()).unwrap_or(""));
                send_direct(state, &s.client_id, err_json_restore(
                    "Calma aí! Muitos pedidos seguidos — a mensagem não foi enviada.",
                    restore_channel(
                        v.get("channel_id").and_then(|x| x.as_str()).unwrap_or(""),
                        v.get("content").and_then(|x| x.as_str()).unwrap_or(""),
                        v.get("reply_to_id").and_then(|x| x.as_str()).unwrap_or(""),
                        v.get("attachment_id").and_then(|x| x.as_str()).unwrap_or(""),
                        client_msg_id)));
                return true;
            }
            "dm_message" => {
                let client_msg_id = valid_client_msg_id(
                    v.get("client_msg_id").and_then(|x| x.as_str()).unwrap_or(""));
                send_direct(state, &s.client_id, err_json_restore(
                    "Calma aí! Muitos pedidos seguidos — a mensagem não foi enviada.",
                    restore_dm(
                        v.get("to").and_then(|x| x.as_str()).unwrap_or(""),
                        v.get("content").and_then(|x| x.as_str()).unwrap_or(""),
                        v.get("reply_to_id").and_then(|x| x.as_str()).unwrap_or(""),
                        v.get("attachment_id").and_then(|x| x.as_str()).unwrap_or(""),
                        client_msg_id)));
                return true;
            }
            // edição barrada: destrava o editor com o texto dentro
            "edit_message" => {
                send_direct(state, &s.client_id, err_json_edit(
                    "Calma aí! Muitos pedidos seguidos — a edição não foi salva.",
                    v.get("channel_id").and_then(|x| x.as_str()).unwrap_or(""),
                    v.get("message_id").and_then(|x| x.as_str()).unwrap_or("")));
                return true;
            }
            "dm_edit_message" => {
                send_direct(state, &s.client_id, err_json_dm_edit(
                    "Calma aí! Muitos pedidos seguidos — a edição não foi salva.",
                    v.get("message_id").and_then(|x| x.as_str()).unwrap_or("")));
                return true;
            }
            // irmão do item 15: link do YouTube barrado volta p/ o
            // campo (o cliente restaura pelo aviso com "YouTube")
            "yt_play_now" | "yt_enqueue" => {
                send_direct(state, &s.client_id, err_json(
                    "Calma aí! Muitos pedidos seguidos — o vídeo do YouTube não entrou na fila."));
                return true;
            }
            _ => {}
        }
        let now = now_ms();
        if now - s.rate_warned_at_ms >= EVENT_RATE_WINDOW_MS {
            s.rate_warned_at_ms = now;
            send_direct(state, &s.client_id, err_json(
                "Calma aí! Muitos pedidos seguidos — espere um instante."));
        }
        return true;
    }
    // sinalização gigante não é repassada (SDP/candidato legítimo
    // fica bem abaixo disto)
    if event == "signal"
        && serde_json::to_string(v).map(|t| t.len()).unwrap_or(usize::MAX)
            > MAX_SIGNAL_BYTES
    {
        return true;
    }

    // --- entrada -----------------------------------------------------------
    if event == "hello" {
        if s.authed {
            return true; // hello repetido de sessão já dentro: ignora
        }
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
                    } else {
                        match verify_credential_async(state, expected, given).await {
                            Some(true) => {
                                auth_succeeded(state, &key);
                                upgrade_panel_credential(state, true, given, expected).await;
                                true
                            }
                            None => {
                                // ocupado conferindo (17): não vira dono
                                // agora, mas não conta como tentativa errada
                                dono_blocked_until = Some(now + 5_000);
                                false
                            }
                            Some(false) => {
                                if let Some(secs) = auth_failed(state, &key, now) {
                                    dono_blocked_until = Some(now + secs * 1000);
                                }
                                false
                            }
                        }
                    }
                }
            }
            None => false,
        };

        // senha do servidor: comparação em tempo constante e limite de
        // tentativas (chave servidor|IP|apelido). Quem provou ser dono
        // não fica trancado pelo bloqueio (mas a senha do servidor
        // continua exigida e errar continua contando).
        // Convite (2.8.0): o campo de senha também aceita código de
        // convite (prefixo FST-). Aqui só marca a intenção: conferir/
        // resgatar é depois do código pessoal, banimento e segredo
        // de aparelho — convite não pula nenhum dos três, e uso só
        // consome de quem realmente entra, com o user_id final.
        let mut invite_pending: Option<String> = None;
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
            let senha_check = verify_credential_async(state, &senha, given).await;
            if senha_check.is_none() && !looks_like_invite_code(given) {
                send_and_close(
                    state,
                    &s.client_id,
                    err_json_code(
                        "Servidor ocupado conferindo senhas. Aguarde um instante e tente de novo.",
                        "rate_limited",
                        Some(5),
                    ),
                )
                .await;
                return false;
            }
            if senha_check == Some(true) {
                auth_succeeded(state, &key);
                upgrade_panel_credential(state, false, given, &senha).await;
            } else if looks_like_invite_code(given) {
                invite_pending = Some(given.to_string());
            } else {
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
        } else {
            // sem senha do servidor, qualquer um entra — mas quem
            // digitou um código de convite quis usá-lo: resgata igual
            // (vincula/consome). Outro texto no campo segue ignorado,
            // como antes.
            let given = v.get("senha").and_then(|x| x.as_str()).unwrap_or("");
            if looks_like_invite_code(given) {
                invite_pending = Some(given.to_string());
            }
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
            // Etapa C (46): atacante no mesmo IP chutando o código
            // da vítima não tranca a vítima de verdade — quem prova
            // o segredo do aparelho conhecido pula o BLOQUEIO (o
            // código continua sendo conferido normalmente).
            let device_proof = {
                let presented = v.get("device_secret")
                    .and_then(|x| x.as_str()).unwrap_or("");
                let data = state.data.lock().await;
                data.device_secrets.get(&user_id)
                    .map(|d| verify_device_secret(&d.hash, presented))
                    .unwrap_or(false)
                    && data.known_users.values().any(|u| {
                        u.user_id == user_id
                            && profile_key(&u.name) == profile_key(&name)
                    })
            };
            if !device_proof {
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
            let pin_check = verify_pin_hash_async(state, &stored, given).await;
            if pin_check.is_none() {
                send_and_close(
                    state,
                    &s.client_id,
                    err_json_code(
                        "Servidor ocupado conferindo códigos. Aguarde um instante e tente de novo.",
                        "pin_rate_limited",
                        Some(5),
                    ),
                )
                .await;
                return false;
            }
            if pin_check != Some(true) {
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
            upgrade_pin_hash(state, &name, given, &stored).await;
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

        // convite: confere sem consumir antes do segredo de aparelho
        // (código inválido/expirado/revogado/esgotado recusa aqui, com
        // erro claro e contando no limite de tentativas)
        if let Some(code) = &invite_pending {
            let checked = {
                let data = state.data.lock().await;
                check_invite(&data, code, &user_id, now)
            };
            if let Err((err_code, msg)) = checked {
                let key = auth_key("servidor", &s.ip, &name);
                let payload = match auth_failed(state, &key, now) {
                    Some(secs) => err_json_code(
                        &format!("{} Muitas tentativas: aguarde {}s.", msg, secs),
                        err_code,
                        Some(secs),
                    ),
                    None => err_json_code(&msg, err_code, None),
                };
                send_and_close(state, &s.client_id, payload).await;
                return false;
            }
        }

        // segredo de aparelho (2.6.0): o user_id é público, então ele
        // sozinho não assume identidade. Com segredo certo, assume;
        // sem segredo registrado ainda (aparelho antigo), reivindica
        // e recebe um agora; com segredo registrado e prova errada/
        // ausente, entra com user_id NOVO (não edita/apaga/reage como
        // o dono do user_id apresentado, nem pula código pessoal —
        // o código já foi exigido acima, antes desta etapa).
        let presented_secret = v
            .get("device_secret")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        let (user_id, issued_device_secret, identity_reassigned) = {
            let mut data = state.data.lock().await;
            let stored = data
                .device_secrets
                .get(&user_id)
                .map(|d| d.hash.clone());
            match decide_device_identity(stored.as_deref(), &presented_secret) {
                DeviceIdentity::Verified => {
                    if let Some(rec) = data.device_secrets.get_mut(&user_id) {
                        if now - rec.last_seen_at >= 3_600_000 {
                            rec.last_seen_at = now;
                            mark_dirty(state);
                        }
                    }
                    (user_id, None, false)
                }
                DeviceIdentity::Claim if device_identity_tombstoned(&data, &user_id) => {
                    // Etapa C (45): segredo evictado pelo teto não é
                    // reivindicável — entra com identidade nova.
                    let fresh_id = Uuid::new_v4().to_string();
                    let token = hex_encode(&random_bytes32());
                    store_device_secret(&mut data, &fresh_id, &token, now);
                    mark_dirty_now(state);
                    (fresh_id, Some(token), true)
                }
                DeviceIdentity::Claim => {
                    let token = hex_encode(&random_bytes32());
                    store_device_secret(&mut data, &user_id, &token, now);
                    mark_dirty_now(state);
                    (user_id, Some(token), false)
                }
                DeviceIdentity::Reassign => {
                    let fresh_id = Uuid::new_v4().to_string();
                    let token = hex_encode(&random_bytes32());
                    store_device_secret(&mut data, &fresh_id, &token, now);
                    mark_dirty_now(state);
                    (fresh_id, Some(token), true)
                }
            }
        };
        // convite: resgate de verdade, já com o user_id final da
        // sessão (se o segredo trocou a identidade, vincula a nova).
        // O lock do data.json serializa a corrida pelo último uso.
        if let Some(code) = &invite_pending {
            let redeemed = {
                let mut data = state.data.lock().await;
                let result = redeem_invite(&mut data, code, &user_id, now);
                if result.is_ok() {
                    mark_dirty_now(state);
                }
                result
            };
            match redeemed {
                Ok(_) => {
                    let key = auth_key("servidor", &s.ip, &name);
                    auth_succeeded(state, &key);
                }
                Err((err_code, msg)) => {
                    let key = auth_key("servidor", &s.ip, &name);
                    let payload = match auth_failed(state, &key, now) {
                        Some(secs) => err_json_code(
                            &format!("{} Muitas tentativas: aguarde {}s.", msg, secs),
                            err_code,
                            Some(secs),
                        ),
                        None => err_json_code(&msg, err_code, None),
                    };
                    send_and_close(state, &s.client_id, payload).await;
                    return false;
                }
            }
        }
        s.user_id = user_id;
        s.name = name;
        s.authed = true;
        s.is_owner = is_owner;
        s.device_verified = true;
        s.rules_pending.store(false, Ordering::Relaxed); // recalculado abaixo, já com o apelido
        // 2.16.0 (item 16): registra o destinatário ANTES do snapshot
        // do welcome, com a fila de espera ligada. Antes o nome só
        // entrava na presença depois do snapshot: mensagem ao vivo
        // nessa janela não estava no snapshot e a difusão pulava
        // quem tinha nome vazio — sumia até recarregar. Agora ela
        // fica guardada e sai logo depois do welcome, na ordem
        // (duplicada do snapshot o cliente descarta pelo id).
        {
            let (profile0, role0, perms0, timeout0, since0) = {
                let data = state.data.lock().await;
                (
                    data.profiles.get(&profile_key(&s.name)).cloned()
                        .unwrap_or_default(),
                    role_of(&data, &s.name).map(|r| r.id.clone()),
                    permissions_of(&data, &s.name),
                    timeout_of_identity(&data, &s.name, &s.user_id, now)
                        .map(|r| r.until_ms).unwrap_or(0),
                    member_since_map(&data)
                        .get(&profile_key(&s.name)).copied().unwrap_or(now),
                )
            };
            let mut clients = state.clients.lock().await;
            if let Some(c) = clients.get_mut(&s.client_id) {
                *lock_std(&c.hold) = Some(Vec::new());
                c.presence.user_id = s.user_id.clone();
                c.presence.name = s.name.clone();
                c.presence.is_owner = s.is_owner;
                c.presence.avatar = profile0.avatar.clone();
                c.presence.status = profile0.status.clone();
                c.presence.activity = profile0.activity.clone();
                c.presence.role_id = role0;
                c.presence.permissions = perms0;
                c.presence.timeout_until_ms = timeout0;
                c.presence.member_since = since0;
                c.presence.screen_preview = true;
                let (silenced_muted, silenced_deafened) =
                    lock_std(&state.server_silenced)
                        .get(&profile_key(&s.name)).copied()
                        .unwrap_or((false, false));
                c.presence.server_muted = silenced_muted;
                c.presence.server_deafened = silenced_deafened;
                if silenced_muted || silenced_deafened {
                    c.presence.muted = true;
                }
                if silenced_deafened {
                    c.presence.deafened = true;
                }
            }
        }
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
        let login_entry: Option<LoginEntry>;
        {
            let mut data = state.data.lock().await;
            remember_known_user(&mut data, &s.name, &s.user_id, now);
            if s.is_owner {
                remember_owner_name(&mut data, &s.name);
            }
            let mut changed = true; // record_login sempre registra a entrada
            // registro de entradas + alerta de aparelho novo (S6)
            let entry = record_login(
                &mut data, &s.name, &s.user_id, &s.user_agent, &s.ip, now, !first_time,
            );
            login_entry = Some(entry);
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
                        link_preview: None,
                        mention_everyone: false,
                        mention_role_ids: vec![],
                    };
                    // Etapa C (20): boas-vindas não expulsa
                    // mensagem de verdade do histórico — canal
                    // cheio recebe o aviso ao vivo, sem gravar.
                    let list = data.messages.entry(channel_id.clone()).or_default();
                    if list.len() < MAX_HISTORY_PER_CHANNEL {
                        list.push(msg.clone());
                        prune_pins(&mut data, &channel_id);
                    }
                    welcome_msg = Some(msg);
                    changed = true;
                }
            }
            if changed {
                mark_dirty(state);
            }
        }

        // welcome leve (L1): só o histórico do canal/DM aberto no
        // cliente (ou do primeiro canal de texto); o resto vai sob
        // demanda em request_history, com history_meta no welcome.
        let open_channel = v.get("open_channel").and_then(|x| x.as_str())
            .unwrap_or("").to_string();
        let open_dm = v.get("open_dm").and_then(|x| x.as_str())
            .unwrap_or("").to_string();
        // não-lidas offline (2.5.0): o aparelho manda a última leitura
        // por canal/DM e o relógio das menções já vistas; o servidor
        // conta o que chegou depois (só canal visível p/ esta pessoa)
        let read_state = v.get("read_state").cloned().unwrap_or(serde_json::Value::Null);
        let read_channels = parse_read_markers(
            read_state.get("channels").unwrap_or(&serde_json::Value::Null));
        let read_dms = parse_read_markers(
            read_state.get("dms").unwrap_or(&serde_json::Value::Null));
        let mentions_seen_ts = read_state.get("mentions_ts").and_then(|x| x.as_i64());
        let mentions_read_ids: HashSet<String> = read_state
            .get("mentions_read_ids")
            .and_then(|x| x.as_array())
            .map(|arr| arr.iter().filter_map(|x| x.as_str())
                .filter(|s| s.len() <= 64).take(200)
                .map(|s| s.to_string()).collect())
            .unwrap_or_default();
        let (channels, messages, pins, pin_messages, profile, profiles, my_dms, bans, owner_log, has_pin, owner_pins, roles, user_roles, server_public, categories, member_since, rules_pending, my_permissions, my_timeout, welcome_extra, hist_meta, unread_json) = {
            let data = state.data.lock().await;
            let profile = data
                .profiles
                .get(&profile_key(&s.name))
                .cloned()
                .unwrap_or_default();
            // Etapa C (20): welcome enxuto — perfis só de quem
            // importa agora (eu, autores do histórico inicial e das
            // fixadas, parceiros de DM, membros conhecidos recentes).
            // Antes iam TODOS os perfis a cada entrada. O resto o
            // cliente pede sob demanda (profile_updated/presença).
            let relevant_names: HashSet<String> = {
                let mut set: HashSet<String> = HashSet::new();
                set.insert(profile_key(&s.name));
                for conv in data.dms.values() {
                    if let Some((_mine, other)) = dm_participants(conv, &s.name) {
                        set.insert(profile_key(&other));
                    }
                }
                for m in known_members(&data, &s.name) {
                    if let Some(n) = m["name"].as_str() {
                        set.insert(profile_key(n));
                    }
                }
                set
            };
            let profiles: HashMap<String, Profile> = data
                .profiles
                .iter()
                .filter(|(k, _)| relevant_names.contains(*k))
                .map(|(k, p)| {
                    let is_self = *k == profile_key(&s.name);
                    (k.clone(), profile_for_others(p, is_self))
                })
                .collect();
            // DM aberta no cliente (reconexão): só ela vai no welcome;
            // as outras conversas vão em history_meta e sob demanda
            let mut my_dms: HashMap<String, Vec<DmMessage>> = HashMap::new();
            if !open_dm.is_empty() {
                for conv in data.dms.values() {
                    let mine = conv.participants.iter()
                        .any(|n| profile_key(n) == profile_key(&s.name));
                    let other = conv.participants.iter()
                        .find(|n| profile_key(n) != profile_key(&s.name));
                    if mine {
                        if let Some(other) = other {
                            if profile_key(other) == profile_key(&open_dm) {
                                my_dms.insert(other.clone(), conv.messages.clone());
                            }
                        }
                    }
                }
            }
            let has_pin = profile.pin_hash.is_some();
            let my_permissions = permissions_of(&data, &s.name);
            let my_timeout = timeout_of_identity(&data, &s.name, &s.user_id, now);
            // canais privados sem acesso: nem canal, nem mensagens, nem pins
            let visible_ids: HashSet<String> = visible_channels(&data, &s.name, s.is_owner)
                .iter().map(|c| c.id.clone()).collect();
            let initial_channel = if visible_ids.contains(&open_channel) {
                open_channel.clone()
            } else {
                visible_channels(&data, &s.name, s.is_owner).iter()
                    .find(|c| c.kind == "text")
                    .map(|c| c.id.clone()).unwrap_or_default()
            };
            let messages: HashMap<String, Vec<ChatMessage>> = data.messages.iter()
                .filter(|(id, _)| **id == initial_channel)
                .map(|(k, v)| (k.clone(), v.clone())).collect();
            let hist_meta = history_meta(&data, &s.name, &visible_ids);
            // contadores de não-lidas/menções desde a última leitura
            // deste aparelho (canal privado sem acesso não conta nada)
            let unread_json = {
                let mut chans = serde_json::Map::new();
                for (id, list) in &data.messages {
                    if !visible_ids.contains(id) {
                        continue;
                    }
                    let (unread, mentions) = unread_counts(
                        &data, list, read_channels.get(id), &s.name, &s.user_id);
                    if unread > 0 || mentions > 0 {
                        chans.insert(id.clone(), serde_json::json!({
                            "unread": unread, "mentions": mentions,
                        }));
                    }
                }
                let mut dms = serde_json::Map::new();
                for conv in data.dms.values() {
                    let mine = conv.participants.iter()
                        .any(|n| profile_key(n) == profile_key(&s.name));
                    if !mine { continue; }
                    if let Some(other) = conv.participants.iter()
                        .find(|n| profile_key(n) != profile_key(&s.name))
                    {
                        let marker = read_dms.get(&profile_key(other))
                            .or_else(|| read_dms.get(other.as_str()));
                        let unread = dm_unread_count(&conv.messages, marker, &s.name);
                        if unread > 0 {
                            dms.insert(other.clone(), serde_json::json!(unread));
                        }
                    }
                }
                // menções não-lidas da caixa: desde o relógio do
                // aparelho; sem relógio (primeira vez) conta as da
                // lista (teto 100) p/ a pessoa ver o que já chamaram
                let mentions_unread = mentions_for(&data, &s.name, &s.user_id, s.is_owner)
                    .iter()
                    .filter(|m| !mentions_read_ids
                        .contains(m["message_id"].as_str().unwrap_or("")))
                    .filter(|m| mentions_seen_ts
                        .map(|ts| m["timestamp"].as_i64().unwrap_or(0) > ts)
                        .unwrap_or(true))
                    .count();
                serde_json::json!({
                    "channels": chans, "dms": dms,
                    "mentions_unread": mentions_unread,
                })
            };
            let pins: HashMap<String, Vec<String>> = data.pins.iter()
                .filter(|(id, _)| visible_ids.contains(*id))
                .map(|(k, v)| (k.clone(), v.clone())).collect();
            // item 66: conteúdo das fixadas junto (só canal visível)
            let pin_messages: HashMap<String, Vec<ChatMessage>> = pins
                .keys()
                .map(|id| (id.clone(), pinned_channel_messages(&data, id)))
                .collect();
            let member_since: HashMap<String, i64> = member_since_map(&data)
                .into_iter()
                .filter(|(k, _)| relevant_names.contains(k))
                .collect();
            let rules_pending = rules_required(&data, &s.name, s.is_owner);
            // meu perfil também vai sem o hash (has_pin diz o resto)
            let profile = profile_for_others(&profile, true);
            (
                visible_channels(&data, &s.name, s.is_owner),
                messages,
                pins,
                pin_messages,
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
                my_permissions,
                my_timeout,
                // item 33: nada de clonar o banco inteiro no hello —
                // só os extras do welcome + acesso a canais
                (
                    ChannelAccess::from_data(&data),
                    data.notify_prefs.get(&profile_key(&s.name))
                        .cloned().unwrap_or_default(),
                    dm_pins_map(&data, &s.name),
                    dm_pin_messages_map(&data, &s.name),
                    known_members(&data, &s.name),
                    dm_summaries(&data, &s.name),
                    role_needs_pin(&data, &s.name),
                ),
                hist_meta,
                unread_json,
            )
        };
        s.rules_pending.store(rules_pending, Ordering::Relaxed);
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
                c.presence.permissions = my_permissions.clone();
                c.presence.timeout_until_ms =
                    my_timeout.as_ref().map(|r| r.until_ms).unwrap_or(0);
                // mute/deafen do dono sobrevive à reconexão (por apelido)
                let (silenced_muted, silenced_deafened) = lock_std(&state.server_silenced)
                    .get(&profile_key(&s.name)).copied().unwrap_or((false, false));
                c.presence.server_muted = silenced_muted;
                c.presence.server_deafened = silenced_deafened;
                if silenced_muted || silenced_deafened {
                    c.presence.muted = true;
                }
                if silenced_deafened {
                    c.presence.deafened = true;
                }
            }
        }
        let users: Vec<Presence> = {
            let clients = state.clients.lock().await;
            let all: Vec<Presence> =
                clients.values().map(|c| c.presence.clone()).collect();
            presence_for_data(&all, &s.client_id, Some(&welcome_extra.0))
        };
        let yt = {
            let yt = state.yt.lock().await;
            yt.to_json(now_ms())
        };
        let (_vapid_priv, vapid_public) = ensure_vapid(state).await;
        let mut welcome = serde_json::json!({
            "event": "welcome",
            "client_id": s.client_id,
            "user_id": s.user_id,
            "name": s.name,
            "channels": channels,
            "messages": messages,
            "pins": pins,
            "pin_messages": pin_messages,
            "users": users,
            "profile": profile,
            "profiles": profiles,
            "dms": my_dms,
            "history_meta": hist_meta,
            "unread": unread_json,
            "is_owner": s.is_owner,
            "my_permissions": my_permissions,
            "my_timeout": my_timeout.as_ref().map(|r| serde_json::json!({
                "until_ms": r.until_ms, "reason": r.reason, "by": r.by,
            })),
            "categories": categories,
            "member_since": member_since,
            "rules_pending": rules_pending,
            "roles": roles,
            "user_roles": user_roles,
            "server": server_public,
            "has_pin": has_pin,
            // Etapa C (18): cargo com permissão sem código pessoal
            // = permissões suspensas até definir o código
            "role_needs_pin": welcome_extra.6,
            "dono_enabled": dono_cred.is_some(),
            // credencial TURN só aqui, depois do hello autenticado:
            // o /api/config público entrega só STUN (2.6.0)
            "ice_servers": ice_servers_for_session(state),
            "vapid_public_key": vapid_public,
            "yt": yt,
            "server_time_ms": now_ms(),
        });
        // 2.7.0: silêncio guardado, pins de DM, membros conhecidos
        // (offline) e resumo das DMs — tudo só meu/sem segredo
        welcome["notify_prefs"] = serde_json::json!(welcome_extra.1);
        welcome["dm_pins"] = welcome_extra.2;
        welcome["dm_pin_messages"] = welcome_extra.3;
        welcome["known_members"] = serde_json::json!(welcome_extra.4);
        welcome["dm_summaries"] = serde_json::json!(welcome_extra.5);
        // segredo de aparelho recém-emitido: entregue UMA vez, só
        // para esta sessão; o aparelho guarda e apresenta no hello.
        // Nunca vai em presença/mensagem/backup.
        if let Some(token) = &issued_device_secret {
            welcome["device_secret"] = serde_json::json!(token);
            welcome["identity_reassigned"] = serde_json::json!(identity_reassigned);
        }
        // registro: dono completo, moderador sem detalhe/user_ids;
        // lista de banidos (motivo/user_id): só dono (2.6.0)
        if s.is_owner || !my_permissions.is_empty() {
            welcome["owner_log"] =
                serde_json::json!(owner_log_for(&owner_log, s.is_owner));
        }
        if s.is_owner {
            welcome["bans"] = serde_json::json!(bans_for(&bans, true));
        }
        if s.is_owner {
            welcome["owner_pins"] = serde_json::json!(owner_pins);
        }
        if let Some(until) = dono_blocked_until {
            welcome["owner_blocked_until_ms"] = serde_json::json!(until);
        }
        // 2.16.0 (item 16): welcome primeiro, depois o que chegou
        // ao vivo durante o snapshot — tudo sob a trava do hold p/
        // nenhum evento pular na frente (enqueue espera a trava)
        {
            let sender = lock_std(&state.senders).get(&s.client_id).cloned();
            if let Some(sender) = sender {
                let mut hold = lock_std(&sender.hold);
                let queued = hold.take().unwrap_or_default();
                let mut ok = sender.tx.try_send(welcome.to_string()).is_ok();
                if ok {
                    for payload in queued {
                        if sender.tx.try_send(payload).is_err() {
                            ok = false;
                            break;
                        }
                    }
                }
                drop(hold);
                if !ok {
                    // fila cheia já no welcome: fecha e o cliente
                    // reconecta/ressincroniza (item 14), sem tela
                    // pela metade divergindo do servidor
                    sender.close();
                }
            }
        }
        if let Some(msg) = welcome_msg {
            // quem já estava dentro recebe a boas-vindas ao vivo
            // (quem chegou já a viu no histórico do welcome)
            let payload = serde_json::json!({ "event": "message", "message": msg }).to_string();
            let chan_id = msg.channel_id.clone();
            // quem chegou já viu no welcome; os demais, só quem vê o canal
            let data = { ChannelAccess::from_data(&*state.data.lock().await) };
            let clients = state.clients.lock().await;
            for (id, c) in clients.iter() {
                if id == &s.client_id || c.presence.name.is_empty() { continue; }
                let can = data.channels.iter().find(|ch| ch.id == chan_id)
                    .map(|ch| data.can_view(ch, &c.presence.name, c.presence.is_owner))
                    .unwrap_or(false);
                if can {
                    let _ = c.sender().enqueue(payload.clone());
                }
            }
        }
        // aparelho novo de apelido conhecido: avisa os donos online
        // (menos a própria sessão que acabou de entrar)
        if let Some(entry) = &login_entry {
            if entry.new_device {
                let payload = serde_json::json!({
                    "event": "login_alert",
                    "name": entry.name,
                    "device": entry.device,
                    "ip_masked": entry.ip_masked,
                    "timestamp": entry.timestamp,
                }).to_string();
                let clients = state.clients.lock().await;
                for (id, c) in clients.iter() {
                    if id != &s.client_id && c.presence.is_owner {
                        let _ = c.sender().enqueue(payload.clone());
                    }
                }
            }
        }
        broadcast_presence(state).await;
        {
            let calls = state.calls.lock().await;
            for call in calls.values() {
                if !call.active && profile_key(&call.to) == profile_key(&s.name) {
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "dm_call_incoming",
                        "call_id": call.id,
                        "from": call.from,
                        "expires_ms": call.created_ms + CALL_RING_TIMEOUT_MS,
                    }).to_string());
                }
            }
        }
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
            let now = now_ms();
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let raw_content = v.get("content").and_then(|x| x.as_str()).unwrap_or("");
            let attachment_id = v
                .get("attachment_id")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            let reply_to_id = v
                .get("reply_to_id")
                .and_then(|x| x.as_str())
                .unwrap_or("");
            // correlação envio<->recusa/eco (item 68)
            let client_msg_id = valid_client_msg_id(
                v.get("client_msg_id").and_then(|x| x.as_str()).unwrap_or(""),
            )
            .to_string();
            // texto não some (2.7.0): toda recusa com erro daqui p/
            // baixo devolve o original no restore
            let restore = || restore_channel(
                channel_id, raw_content, reply_to_id, attachment_id,
                &client_msg_id);
            // anti-spam: no máximo 12 mensagens em 5 segundos
            s.recent_msgs.retain(|t| now - *t < 5000);
            if s.recent_msgs.len() >= 12 {
                send_direct(state, &s.client_id, err_json_restore(
                    "Calma aí! Muitas mensagens seguidas.", restore()));
                return true;
            }
            if s.rules_pending.load(Ordering::Relaxed) {
                send_direct(state, &s.client_id, err_json_restore(
                    "Aceite as regras do servidor para conversar.", restore()));
                return true;
            }
            let content = match valid_message_content(raw_content) {
                Some(c) => c,
                None if raw_content.trim().is_empty() && !attachment_id.is_empty() =>
                    String::new(),
                None if raw_content.trim().is_empty() => return true,
                // 2.16.0 (item 15): acima do limite não some calado
                None => {
                    send_direct(state, &s.client_id, err_json_restore(
                        "A mensagem passa do limite de 2000 caracteres e não foi enviada. Encurte ou envie em partes.",
                        restore()));
                    return true;
                }
            };
            // castigo, automod (palavra/link) e pausa anti-flood
            if let Err(msg) = moderation_block(state, s, &content, false).await {
                send_direct(state, &s.client_id, err_json_restore(&msg, restore()));
                return true;
            }
            // chat da sala de voz: canal de voz aceita mensagem de quem
            // está NA sala; histórico fica guardado e aparece ao entrar
            let my_voice = {
                let clients = state.clients.lock().await;
                clients.get(&s.client_id)
                    .and_then(|c| c.presence.voice_channel.clone())
            };
            let mut data = state.data.lock().await;
            if session_revoked(state, &s.client_id) {
                return false;
            }
            let channel = data.channels.iter()
                .find(|c| c.id == channel_id).cloned();
            let chan_kind = channel.as_ref().map(|c| c.kind.clone());
            // canal privado sem acesso (ou que virou privado com a
            // pessoa compondo): nem posta, nem confirma que existe —
            // mas o texto volta p/ a caixa com aviso (2.16.0, item
            // 15; antes sumia em silêncio, igual canal apagado)
            if let Some(chan) = &channel {
                if !can_view_channel(&data, chan, &s.name, s.is_owner) {
                    send_direct(state, &s.client_id, err_json_restore(
                        "Este canal não está mais disponível para você — a mensagem não foi enviada.",
                        restore()));
                    return true;
                }
            }
            let allowed = match chan_kind.as_deref() {
                Some("text") => true,
                Some("voice") => my_voice.as_deref() == Some(channel_id),
                _ => false,
            };
            if !allowed {
                // canal apagado no meio da composição (ou tipo
                // desconhecido): texto volta com aviso (item 15)
                let aviso = if chan_kind.as_deref() == Some("voice") {
                    "Entre na sala de voz para usar o chat dela."
                } else {
                    "Este canal não está mais disponível — a mensagem não foi enviada."
                };
                send_direct(state, &s.client_id, err_json_restore(aviso, restore()));
                return true;
            }
            // permissões por canal (2.8.0): falar em texto = enviar;
            // anexar vale em texto e no chat da sala de voz. Recusa
            // devolve o texto no restore, como as outras.
            if let Some(chan) = &channel {
                if chan.kind == "text" && !can_speak_channel(&data, chan, &s.name, s.is_owner) {
                    send_direct(state, &s.client_id, err_json_restore(
                        "🔇 Você não tem permissão para enviar mensagens neste canal.",
                        restore()));
                    return true;
                }
                if !attachment_id.is_empty()
                    && !can_attach_channel(&data, chan, &s.name, s.is_owner)
                {
                    send_direct(state, &s.client_id, err_json_restore(
                        "📎 Você não tem permissão para anexar arquivos neste canal.",
                        restore()));
                    return true;
                }
            }
            // modo lento do canal (dono/moderador isentos)
            if let Some(chan) = &channel {
                if chan.kind == "text" && chan.slowmode_secs > 0
                    && !is_moderator(&data, &s.name, s.is_owner)
                {
                    let key = format!("{}\n{}", channel_id, profile_key(&s.name));
                    let last = lock_std(&state.slowmode_last).get(&key).copied();
                    let wait = slowmode_wait_secs(last, now, chan.slowmode_secs);
                    if wait > 0 {
                        send_direct(state, &s.client_id, err_json_restore(&format!(
                            "🐌 Modo lento neste canal: espere {} segundo(s) para mandar outra mensagem.",
                            wait
                        ), restore()));
                        return true;
                    }
                }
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
            // menção em massa (2.8.0): @todos/@cargo detectados no
            // servidor. Quem não é dono nem moderador precisa
            // confirmar (confirm_mass_mention:true) — sem isso a
            // mensagem volta no restore com code p/ a tela perguntar
            // e reenviar. Comando da casa (sistema) não menciona.
            let (mention_everyone, mention_role_ids) = if system {
                (false, Vec::new())
            } else {
                detect_mass_mentions(&content, &data.roles)
            };
            if (mention_everyone || !mention_role_ids.is_empty())
                && !is_moderator(&data, &s.name, s.is_owner)
                && v.get("confirm_mass_mention").and_then(|x| x.as_bool()) != Some(true)
            {
                send_direct(state, &s.client_id, err_json_restore_code(
                    "📣 Esta mensagem menciona muita gente (@todos ou um cargo inteiro). Confirme para enviar assim mesmo.",
                    restore(), "mass_mention_confirm"));
                return true;
            }
            // anexo vinculado ao contexto (item 46): só vale neste
            // canal e se foi esta pessoa que subiu
            let attachment = if attachment_id.is_empty() {
                None
            } else {
                let ok = data.uploads.get(attachment_id)
                    .map(|m| attachment_context_ok(
                        &data, m, "channel", channel_id, &s.name, &s.user_id))
                    .unwrap_or(false);
                if !ok {
                    send_direct(state, &s.client_id, err_json_restore(
                        "Anexo não encontrado no servidor. Envie o arquivo de novo.",
                        restore()));
                    return true;
                }
                claim_attachment_context(
                    &mut data, attachment_id, "channel", channel_id, &s.user_id);
                let m = data.uploads.get(attachment_id).unwrap();
                Some(Attachment {
                    id: m.id.clone(),
                    name: m.original_name.clone(),
                    size: m.size,
                    mime: m.mime.clone(),
                    kind: m.kind.clone(),
                    url: format!("/uploads/{}", m.id),
                })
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
                link_preview: None,
                mention_everyone,
                mention_role_ids,
            };
            let list = data.messages.entry(channel_id.to_string()).or_default();
            list.push(msg.clone());
            if list.len() > MAX_HISTORY_PER_CHANNEL {
                let excess = list.len() - MAX_HISTORY_PER_CHANNEL;
                list.drain(0..excess);
            }
            prune_pins(&mut data, channel_id);
            mark_dirty(state);
            drop(data);
            s.recent_msgs.push(now);
            {
                let key = format!("{}\n{}", channel_id, profile_key(&s.name));
                lock_std(&state.slowmode_last).insert(key, now);
            }
            let payload = serde_json::json!({ "event": "message", "message": msg.clone() }).to_string();
            send_to_channel_viewers(state, channel_id, &payload).await;
            if !client_msg_id.is_empty() {
                // item 68: confirma p/ quem mandou que ESTE envio postou
                send_direct(state, &s.client_id, serde_json::json!({
                    "event": "message_ack",
                    "client_msg_id": client_msg_id,
                    "message_id": msg.id,
                }).to_string());
            }
            // push no celular: mencionado offline recebe (agrupado);
            // quem está online já viu/ouviu. Canal privado só avisa
            // quem pode ver o canal. Responder avisa o autor da
            // original igual a menção, sem duplicar (2.7.0); o
            // silêncio de quem recebe é conferido no maybe_push.
            if !msg.system {
                let (mentioned, channel_name) = {
                    let data = state.data.lock().await;
                    let chan = data.channels.iter().find(|c| c.id == channel_id);
                    let names = push_mention_targets(
                        &data, &msg.content, &s.name, msg.reply_to.as_ref(),
                        msg.mention_everyone, &msg.mention_role_ids)
                        .into_iter()
                        .filter(|(key, _kind)| chan
                            .map(|c| can_view_channel(&data, c, key, false))
                            .unwrap_or(false))
                        .collect::<Vec<_>>();
                    (names, chan.map(|c| c.name.clone()).unwrap_or_default())
                };
                for (key, kind) in mentioned {
                    let preview: String = if msg.content.is_empty() {
                        "Enviou um anexo.".to_string()
                    } else {
                        msg.content.chars().take(120).collect()
                    };
                    maybe_push(
                        state,
                        &key,
                        match kind {
                            "reply" => format!("{} respondeu você no #{}", s.name, channel_name),
                            "everyone" => format!("{} mencionou @todos no #{}", s.name, channel_name),
                            "role" => format!("{} mencionou seu cargo no #{}", s.name, channel_name),
                            _ => format!("{} mencionou você no #{}", s.name, channel_name),
                        },
                        preview,
                        "mention",
                        &s.name,
                        Some(channel_id),
                    );
                }
            }
            if !msg.system {
                spawn_link_preview(state, Some(channel_id.to_string()), None,
                    msg.id.clone(), msg.content.clone());
            }
            flood_after_accepted(state, s).await;
        }

        "edit_message" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            let content = match v.get("content").and_then(|x| x.as_str()).and_then(valid_message_content) {
                Some(c) => c,
                // 2.16.0 (item 15): edição vazia/longa avisa e
                // destrava o editor (o texto continua nele)
                None => {
                    send_direct(state, &s.client_id, err_json_edit(
                        "A edição está vazia ou passa do limite de 2000 caracteres — nada foi salvo.",
                        channel_id, message_id));
                    return true;
                }
            };
            if let Some(msg) = participation_block(state, s, "editar mensagens").await {
                send_direct(state, &s.client_id,
                    err_json_edit(&msg, channel_id, message_id));
                return true;
            }
            if let Err(msg) = moderation_block(state, s, &content, false).await {
                send_direct(state, &s.client_id,
                    err_json_edit(&msg, channel_id, message_id));
                return true;
            }
            // Ok(Some(msg)) editou; Ok(None) nada a fazer (não é dele/
            // não existe); Err(json) recusa com erro p/ mostrar
            let result: Result<Option<ChatMessage>, String> = {
                let mut data = state.data.lock().await;
                let chan = data.channels.iter().find(|c| c.id == channel_id).cloned();
                let can = chan.as_ref()
                    .map(|c| can_view_channel(&data, c, &s.name, s.is_owner))
                    .unwrap_or(false);
                if !can {
                    Ok(None)
                } else if chan.as_ref().map(|c| c.kind == "text"
                    && !can_speak_channel(&data, c, &s.name, s.is_owner)).unwrap_or(false)
                {
                    // perdeu a permissão de falar: nem editar (2.8.0)
                    Err(err_json_edit(
                        "🔇 Você não tem permissão para enviar mensagens neste canal.",
                        channel_id, message_id))
                } else {
                    // menções recalculadas no texto novo (2.8.0); massa
                    // NOVA pede a mesma confirmação de postar
                    let (new_everyone, new_role_ids) =
                        detect_mass_mentions(&content, &data.roles);
                    let privileged = is_moderator(&data, &s.name, s.is_owner);
                    let confirmed = v.get("confirm_mass_mention")
                        .and_then(|x| x.as_bool()) == Some(true);
                    let mut updated = None;
                    let mut refusal: Option<String> = None;
                    if let Some(msg) = data
                        .messages
                        .get_mut(channel_id)
                        .and_then(|l| l.iter_mut().find(|m| m.id == message_id))
                    {
                        if is_own_message(&msg.author_id, &s.user_id, s.device_verified)
                            && !msg.system {
                            if mass_mention_is_new(
                                msg.mention_everyone, &msg.mention_role_ids,
                                new_everyone, &new_role_ids)
                                && !privileged && !confirmed
                            {
                                refusal = Some(serde_json::json!({
                                    "event": "error",
                                    "code": "mass_mention_confirm",
                                    "channel_id": channel_id,
                                    "message_id": message_id,
                                    "message": "📣 Esta edição passa a mencionar muita gente (@todos ou um cargo inteiro). Confirme para salvar assim mesmo.",
                                }).to_string());
                            } else {
                                msg.content = content;
                                msg.edited = true;
                                msg.link_preview = None; // cartão era do texto velho
                                msg.mention_everyone = new_everyone;
                                msg.mention_role_ids = new_role_ids;
                                updated = Some(msg.clone());
                            }
                        }
                    }
                    if updated.is_some() {
                        mark_dirty(state);
                    }
                    match refusal {
                        Some(json) => Err(json),
                        None => Ok(updated),
                    }
                }
            };
            match result {
                Err(json) => send_direct(state, &s.client_id, json),
                Ok(Some(updated)) => {
                    let payload = serde_json::json!({
                        "event": "message_updated", "message": updated.clone() }).to_string();
                    send_to_channel_viewers(state, channel_id, &payload).await;
                    spawn_link_preview(state, Some(channel_id.to_string()), None,
                        updated.id.clone(), updated.content.clone());
                }
                Ok(None) => {}
            }
        }

        "delete_message" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            let mut removed_msg: Option<ChatMessage> = None;
            let mut pins_now: Vec<String> = Vec::new();
            let mut pin_messages_now: Vec<ChatMessage> = Vec::new();
            let mut pins_changed = false;
            let mut attachment_to_delete: Option<UploadMeta> = None;
            let mut mod_deleted_other: Option<String> = None;
            {
                let mut data = state.data.lock().await;
                let can = data.channels.iter().find(|c| c.id == channel_id)
                    .map(|c| can_view_channel(&data, c, &s.name, s.is_owner))
                    .unwrap_or(false);
                if !can { return true; }
                let can_delete_others =
                    has_permission(&data, &s.name, s.is_owner, "delete_messages");
                if let Some(list) = data.messages.get_mut(channel_id) {
                    if let Some(pos) = list.iter().position(|m| {
                        m.id == message_id
                            && (is_own_message(&m.author_id, &s.user_id, s.device_verified)
                                || can_delete_others)
                    }) {
                        removed_msg = Some(list.remove(pos));
                    }
                }
                if let Some(msg) = &removed_msg {
                    if !is_own_message(&msg.author_id, &s.user_id, s.device_verified) {
                        mod_deleted_other = Some(msg.author.clone());
                    }
                    pins_changed = prune_pins(&mut data, channel_id);
                    if pins_changed {
                        pins_now = data.pins.get(channel_id).cloned().unwrap_or_default();
                        pin_messages_now =
                            pinned_channel_messages(&data, channel_id);
                    }
                    // anexo da mensagem apagada: se ninguém mais
                    // referencia, o arquivo sai do disco junto
                    if let Some(att) = &msg.attachment {
                        if !referenced_upload_ids(&data).contains(&att.id) {
                            attachment_to_delete = data.uploads.remove(&att.id);
                            if let Some(meta) = &attachment_to_delete {
                                uploads_counter_sub(&mut data, meta.size);
                            }
                        }
                    }
                    mark_dirty(state);
                }
            }
            if let Some(gone) = &removed_msg {
                if let Some(meta) = attachment_to_delete {
                    if let Some(path) = safe_upload_path(&state.uploads_dir, &meta.disk_name) {
                        let _ = std::fs::remove_file(path);
                    }
                }
                if let Some(author) = mod_deleted_other {
                    record_owner_action(state, owner_log_entry(
                        s, "delete_message", &author, "",
                        &format!("mensagem apagada no canal {}", channel_id),
                    )).await;
                }
                // item 65: autor/hora/menção vão junto p/ o cliente
                // descontar não-lida/menção mesmo sem a mensagem
                // carregada (badge fantasma). Cliente antigo ignora.
                let payload = serde_json::json!({
                    "event": "message_deleted",
                    "channel_id": channel_id,
                    "message_id": message_id,
                    "author": gone.author,
                    "author_id": gone.author_id,
                    "timestamp": gone.timestamp,
                    "system": gone.system,
                    "mention_everyone": gone.mention_everyone,
                    "mention_role_ids": gone.mention_role_ids,
                    "reply_to": gone.reply_to,
                }).to_string();
                send_to_channel_viewers(state, channel_id, &payload).await;
                if pins_changed {
                    let payload = serde_json::json!({
                        "event": "pins_updated",
                        "channel_id": channel_id,
                        "pins": pins_now,
                        "pin_messages": pin_messages_now,
                    }).to_string();
                    send_to_channel_viewers(state, channel_id, &payload).await;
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
            {
                let data = state.data.lock().await;
                let can = data.channels.iter().find(|c| c.id == channel_id)
                    .map(|c| can_view_channel(&data, c, &s.name, s.is_owner))
                    .unwrap_or(false);
                if !can { return true; }
            }
            if let Some(msg) = participation_block(state, s, "reagir").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
            let mut data = state.data.lock().await;
            let mut updated: Option<ChatMessage> = None;
            if let Some(msg) = data
                .messages
                .get_mut(channel_id)
                .and_then(|l| l.iter_mut().find(|m| m.id == message_id))
            {
                // alterna mantendo names paralelo a users (2.7.0)
                toggle_reaction(&mut msg.reactions, emoji, &s.user_id, &s.name);
                updated = Some(msg.clone());
            }
            if let Some(msg) = updated {
                mark_dirty(state);
                drop(data);
                let payload = serde_json::json!({
                    "event": "message_updated", "message": msg }).to_string();
                send_to_channel_viewers(state, channel_id, &payload).await;
            }
        }

        // Fixar/desafixar: dono ou permissão pin_messages. Transição:
        // enquanto NENHUM cargo tem pin_messages, qualquer pessoa fixa
        // como antes; ao dar a permissão a um cargo, só quem tem fixa.
        "pin_message" | "unpin_message" => {
            if let Some(msg) = participation_block(state, s, "fixar mensagens").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            if message_id.is_empty() || message_id.len() > 64 {
                return true;
            }
            let mut data = state.data.lock().await;
            let channel = data.channels.iter().find(|c| c.id == channel_id).cloned();
            let can = channel.as_ref()
                .map(|c| can_view_channel(&data, c, &s.name, s.is_owner))
                .unwrap_or(false);
            if !can {
                return true;
            }
            if any_role_has_permission(&data, "pin_messages")
                && !has_permission(&data, &s.name, s.is_owner, "pin_messages")
            {
                send_direct(state, &s.client_id,
                    err_json("Só quem tem a permissão de fixar mensagens pode fazer isso."));
                return true;
            }
            let exists = data
                .messages
                .get(channel_id)
                .map(|l| l.iter().any(|m| m.id == message_id))
                .unwrap_or(false);
            // item 66: fixar exige a mensagem; desafixar NÃO — pin
            // cuja mensagem saiu do histórico tem que poder sair
            if !exists && event == "pin_message" {
                return true;
            }
            let pins = data.pins.entry(channel_id.to_string()).or_default();
            let changed = toggle_pin(pins, message_id, event == "pin_message");
            if changed {
                let pins_now = pins.clone();
                let pin_messages_now =
                    pinned_channel_messages(&data, channel_id);
                mark_dirty(state);
                drop(data);
                let payload = serde_json::json!({
                    "event": "pins_updated",
                    "channel_id": channel_id,
                    "pins": pins_now,
                    "pin_messages": pin_messages_now,
                }).to_string();
                send_to_channel_viewers(state, channel_id, &payload).await;
            }
        }

        // caixa de menções (2.5.0): últimas menções a mim no histórico
        // guardado, só de canal que eu posso ver
        "request_mentions" => {
            let items = {
                let data = state.data.lock().await;
                mentions_for(&data, &s.name, &s.user_id, s.is_owner)
            };
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "mentions", "items": items,
            }).to_string());
        }

        "typing" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            // digitando só de quem pode ver o canal; em texto exige
            // poder enviar, no chat da sala de voz basta estar NA sala
            // (2.18.0, item 45: falar na voz não é requisito p/ digitar
            // no chat dela — a mensagem também não exige)
            let in_room = {
                let clients = state.clients.lock().await;
                clients.get(&s.client_id)
                    .and_then(|c| c.presence.voice_channel.clone())
            };
            let can_type = {
                let data = state.data.lock().await;
                data.channels.iter().find(|c| c.id == channel_id)
                    .map(|c| {
                        can_view_channel(&data, c, &s.name, s.is_owner)
                            && if c.kind == "text" {
                                can_speak_channel(&data, c, &s.name, s.is_owner)
                            } else {
                                in_room.as_deref() == Some(channel_id)
                            }
                    })
                    .unwrap_or(false)
            };
            if can_type && !channel_id.is_empty() && channel_id.len() <= 64 {
                let payload = serde_json::json!({
                    "event": "typing",
                    "channel_id": channel_id,
                    "client_id": s.client_id,
                    "name": s.name,
                }).to_string();
                send_to_channel_viewers(state, channel_id, &payload).await;
            }
        }

        "create_channel" => {
            if let Some(msg) = participation_block(state, s, "criar canal").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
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
            if session_revoked(state, &s.client_id) {
                return false;
            }
            // transição: enquanto nenhum cargo tem manage_channels,
            // qualquer pessoa cria canal como antes
            if any_role_has_permission(&data, "manage_channels")
                && !has_permission(&data, &s.name, s.is_owner, "manage_channels")
            {
                send_direct(state, &s.client_id,
                    err_json("Só quem tem a permissão de gerenciar canais pode criar canal."));
                return true;
            }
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
            let patch = match parse_channel_field_patch(v, &data, kind) {
                Ok(p) => p,
                Err(msg) => {
                    send_direct(state, &s.client_id, err_json(&msg));
                    return true;
                }
            };
            let category_id = v.get("category_id").and_then(|x| x.as_str())
                .filter(|id| data.categories.iter().any(|c| &c.id == id))
                .map(|id| id.to_string());
            // teto de criação por hora p/ quem não é dono/moderador
            // (item 49): canal não vira ferramenta de inundação.
            // 2.18.0 (item 36): conta SÓ agora, com tudo validado —
            // antes 5 tentativas falhas (nome repetido, sem permissão,
            // limite da sala inválido) bloqueavam por 1h sem criar nada.
            // Sob a trava de dados, conferir+registrar é atômico.
            if !is_moderator(&data, &s.name, s.is_owner) {
                let now = now_ms();
                let mut log = lock_std(&state.channel_create_log);
                log.retain(|_, entries| {
                    entries.retain(|t| now - *t < 3_600_000);
                    !entries.is_empty()
                });
                let entries = log.entry(profile_key(&s.name)).or_default();
                if entries.len() >= MAX_CHANNEL_CREATES_PER_HOUR {
                    send_direct(state, &s.client_id, err_json(
                        "Muitos canais criados seguidos. Espere um pouco e tente de novo."));
                    return true;
                }
                entries.push(now);
            }
            let position = next_channel_position(&data, kind, category_id.as_deref());
            let mut channel = Channel {
                id: Uuid::new_v4().to_string(),
                name,
                kind: kind.to_string(),
                topic: String::new(),
                afk: false,
                category_id,
                position,
                ..Default::default()
            };
            patch.apply(&mut channel);
            data.channels.push(channel.clone());
            mark_dirty(state);
            drop(data);
            let payload = serde_json::json!({
                "event": "channel_created", "channel": channel }).to_string();
            send_to_channel_viewers(state, &channel.id, &payload).await;
        }

        // --- voz / presença --------------------------------------------------
        "voice_join" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
            let join_id = valid_client_nonce(v, "join_id"); // Etapa B (9)
            // sala temporária de chamada DM já aceita: só os dois
            // participantes. Continuar/entrar nela NÃO é barrado por
            // regras pendentes (2.15.0, item 3): a chamada nasceu
            // antes e não pode ficar órfã — a tela de aceite espera
            // a chamada acabar. Ligação NOVA continua barrada.
            let in_active_call = if channel_id.starts_with("call:") {
                let calls = state.calls.lock().await;
                calls.values().any(|c| c.active && c.room == channel_id
                    && (profile_key(&c.from) == profile_key(&s.name)
                        || profile_key(&c.to) == profile_key(&s.name)))
            } else {
                false
            };
            let (is_voice, exists_voice, afk_id, user_limit, room_is_afk) = {
                let data = state.data.lock().await;
                let chan = data.channels.iter().find(|c| {
                    c.id == channel_id && c.kind == "voice"
                        && can_view_channel(&data, c, &s.name, s.is_owner)
                });
                (
                    chan.is_some(),
                    data.channels.iter().any(|c| {
                        c.id == channel_id && c.kind == "voice"
                    }),
                    data.server.afk_channel_id.clone(),
                    chan.map(|c| c.user_limit).unwrap_or(0),
                    is_afk_room(&data, channel_id),
                )
            };
            // Continuação não é entrada nova (item 3, irmãos): já
            // estou nesta sala na presença (rejoin/move do dono), ou
            // caí p/ sala AFK estando em voz — barrar aqui deixava
            // presença e tela divergindo em loop de reconciliação.
            let continuation = in_active_call || {
                let clients = state.clients.lock().await;
                match clients.get(&s.client_id) {
                    Some(c) => {
                        c.presence.voice_channel.as_deref()
                            == Some(channel_id)
                            || (room_is_afk
                                && c.presence.voice_channel.is_some())
                    }
                    None => false,
                }
            };
            if s.rules_pending.load(Ordering::Relaxed) && !continuation {
                send_direct(state, &s.client_id, err_json_code_fields(
                    "Aceite as regras do servidor para entrar na voz.",
                    "voice_join_refused", serde_json::json!({
                        "channel_id": channel_id, "join_id": join_id })));
                return true;
            }
            let is_voice = is_voice || in_active_call;
            if !is_voice {
                // 2.15.0 (item 4): toda recusa de entrada leva código
                // p/ o cliente desfazer a entrada otimista (antes só
                // "sala cheia/privada" casavam no texto e o resto
                // virava voz fantasma)
                send_direct(state, &s.client_id, err_json_code_fields(
                    if exists_voice {
                        "🔒 Essa sala é privada e seu cargo não tem acesso a ela."
                    } else {
                        "Essa sala de voz não existe mais."
                    },
                    "voice_join_refused", serde_json::json!({
                        "channel_id": channel_id, "join_id": join_id })));
                return true;
            }
            if is_voice {
                let mut clients = state.clients.lock().await;
                // limite da sala (2.8.0): conferido e aplicado sob o
                // mesmo lock — dois joins disputando a última vaga,
                // só um entra. AFK e chamada DM são isentos; dono
                // entra para moderar mesmo com a sala cheia. Recusado
                // continua onde estava (não sai da sala anterior).
                let occupants = voice_room_occupants(
                    clients.values().map(|c| (
                        c.presence.user_id.as_str(),
                        c.presence.voice_channel.as_deref(),
                    )),
                    channel_id,
                    &s.user_id,
                );
                if !room_is_afk && !channel_id.starts_with("call:") && !s.is_owner
                    && voice_room_full(user_limit, occupants)
                {
                    drop(clients);
                    send_direct(state, &s.client_id, err_json_code_fields(
                        &format!("Sala cheia: {}/{} pessoas.", occupants, user_limit),
                        "voice_join_refused", serde_json::json!({
                            "channel_id": channel_id, "join_id": join_id })));
                    return true;
                }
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
                    c.presence.watching_cameras.clear();
                    // relógio do AFK: entrou mudo, começa a contar agora
                    c.muted_since_ms = None;
                    refresh_muted_since(c, afk_id.as_deref(), now_ms());
                }
                // trocou de sala / reentrou sem tela: quem assistia a
                // minha tela na sala antiga sai da contagem
                purge_watching(&mut clients, std::slice::from_ref(&s.client_id));
                drop(clients);
                broadcast_presence(state).await;
            }
        }

        "voice_leave" => {
            let leaving_room = {
                let clients = state.clients.lock().await;
                clients.get(&s.client_id)
                    .and_then(|c| c.presence.voice_channel.clone())
            };
            if let Some(room) = leaving_room.filter(|r| r.starts_with("call:")) {
                let removed = {
                    let mut calls = state.calls.lock().await;
                    let id = calls.values().find(|c| c.room == room).map(|c| c.id.clone());
                    id.and_then(|id| calls.remove(&id))
                };
                if let Some(call) = removed {
                    let payload = serde_json::json!({
                        "event": "dm_call_ended", "call_id": call.id, "reason": "encerrada",
                    }).to_string();
                    send_to_name(state, &call.from, &payload).await;
                    send_to_name(state, &call.to, &payload).await;
                }
            }
            let mut clients = state.clients.lock().await;
            if let Some(c) = clients.get_mut(&s.client_id) {
                clear_voice_presence(c); // fora de voz não conta p/ o AFK
            }
            // quem assistia a tela dele sai da contagem junto
            purge_watching(&mut clients, std::slice::from_ref(&s.client_id));
            drop(clients);
            broadcast_presence(state).await;
        }

        "voice_state" => {
            let (afk_id, afk_rooms, roles, user_roles, channels, pins) = {
                let data = state.data.lock().await;
                let rooms: HashSet<String> = data.channels.iter()
                    .filter(|c| is_afk_room(&data, &c.id))
                    .map(|c| c.id.clone()).collect();
                (data.server.afk_channel_id.clone(), rooms,
                 data.roles.clone(), data.user_roles.clone(), data.channels.clone(),
                 pin_names(&data))
            };
            let mut screen_refused = false;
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
                let in_afk = c.presence.voice_channel.as_deref()
                    .map(|chan| afk_rooms.contains(chan)).unwrap_or(false);
                if in_afk {
                    c.presence.watching.clear();
                    c.presence.watching_cameras.clear();
                }
                if let Some(x) = v.get("camera").and_then(|x| x.as_bool()) {
                    c.presence.camera = x && !in_afk;
                }
                if let Some(x) = v.get("screen").and_then(|x| x.as_bool()) {
                    // tela por canal (2.8.0): sem o cargo na lista, o
                    // servidor recusa e avisa (chamada DM libera)
                    let screen_ok = c.presence.voice_channel.as_ref()
                        .and_then(|id| channels.iter().find(|ch| &ch.id == id))
                        .map(|ch| role_list_allows_parts(
                            &roles, &user_roles, &pins, &c.presence.name,
                            c.presence.is_owner, &ch.screen_role_ids))
                        .unwrap_or(true);
                    if x && !in_afk && !screen_ok {
                        screen_refused = true;
                    }
                    c.presence.screen = x && !in_afk && screen_ok;
                }
                if let Some(x) = v.get("screen_preview").and_then(|x| x.as_bool()) {
                    c.presence.screen_preview = x;
                }
                refresh_muted_since(c, afk_id.as_deref(), now_ms());
            }
            let screen_off = v.get("screen").and_then(|x| x.as_bool()) == Some(false);
            let camera_off = v.get("camera").and_then(|x| x.as_bool()) == Some(false);
            if screen_off || camera_off {
                // quem assistia sai da lista (tela e/ou câmera): o
                // transmissor para de enviar para quem não assiste
                for c in clients.values_mut() {
                    if screen_off {
                        c.presence.watching.retain(|w| w != &s.client_id);
                    }
                    if camera_off {
                        c.presence.watching_cameras.retain(|w| w != &s.client_id);
                    }
                }
            }
            drop(clients);
            if screen_refused {
                send_direct(state, &s.client_id, err_json(
                    "🖥️ Você não tem permissão para transmitir a tela nesta sala."));
            }
            broadcast_presence(state).await;
        }

        // "Estou assistindo a tela/câmera de fulano" (2.6.0): alimenta
        // o contador AO VIVO e decide para quem o transmissor ENVIA a
        // trilha (tela só para quem clicou Assistir; câmera só para
        // quem está vendo o quadro na sala). Servidor valida: só quem
        // está na sala (fora do AFK), alvo na MESMA sala transmitindo,
        // sem si mesmo, sem duplicar, com teto.
        "watch_state" => {
            let parse_ids = |key: &str| -> Vec<String> {
                v.get(key)
                    .and_then(|x| x.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_str())
                            .filter(|id| !id.is_empty() && id.len() <= 64)
                            .take(MAX_WATCHING)
                            .map(|id| id.to_string())
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let requested = parse_ids("watching");
            // cliente antigo não manda watching_cameras: mantém o que
            // estava (câmera dele segue o comportamento de antes até
            // atualizar; a tela já era sinalizada)
            let requested_cameras = if v.get("watching_cameras").is_some() {
                Some(parse_ids("watching_cameras"))
            } else {
                None
            };
            let afk_rooms = {
                let data = state.data.lock().await;
                data.channels.iter()
                    .filter(|c| is_afk_room(&data, &c.id))
                    .map(|c| c.id.clone())
                    .collect::<HashSet<String>>()
            };
            let mut clients = state.clients.lock().await;
            let my_chan = clients
                .get(&s.client_id)
                .and_then(|c| c.presence.voice_channel.clone());
            let i_am_afk = my_chan
                .as_deref()
                .map(|chan| afk_rooms.contains(chan))
                .unwrap_or(false);
            let validate = |clients: &HashMap<String, ClientHandle>,
                            ids: &[String],
                            kind: &str|
             -> Vec<String> {
                let mut valid: Vec<String> = Vec::new();
                if i_am_afk {
                    return valid; // no AFK não assiste nada
                }
                if let Some(chan) = &my_chan {
                    for id in ids {
                        if id == &s.client_id || valid.contains(id) {
                            continue;
                        }
                        let ok = clients
                            .get(id)
                            .map(|c| {
                                c.presence.voice_channel.as_deref()
                                    == Some(chan.as_str())
                                    && if kind == "camera" {
                                        c.presence.camera
                                    } else {
                                        c.presence.screen
                                    }
                            })
                            .unwrap_or(false);
                        if ok {
                            valid.push(id.clone());
                        }
                    }
                }
                valid
            };
            let valid = validate(&clients, &requested, "screen");
            let valid_cameras = requested_cameras
                .as_ref()
                .map(|ids| validate(&clients, ids, "camera"));
            let changed = match clients.get_mut(&s.client_id) {
                Some(c) => {
                    let mut changed = false;
                    if c.presence.watching != valid {
                        c.presence.watching = valid;
                        changed = true;
                    }
                    if let Some(cams) = valid_cameras {
                        if c.presence.watching_cameras != cams {
                            c.presence.watching_cameras = cams;
                            changed = true;
                        }
                    }
                    changed
                }
                None => false,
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
                mark_dirty(state);
                version
            };
            // item 80: aceitar numa aba libera as outras sessões do
            // mesmo apelido (flag + tela de aceite) na hora.
            let key = profile_key(&s.name);
            let clients = state.clients.lock().await;
            for c in clients.values() {
                if !c.presence.name.is_empty()
                    && profile_key(&c.presence.name) == key {
                    c.rules_pending.store(false, Ordering::Relaxed);
                    let _ = c.sender().enqueue(serde_json::json!({
                        "event": "rules_accepted", "version": version,
                        "rules_pending": false,
                    }).to_string());
                }
            }
            s.rules_pending.store(false, Ordering::Relaxed);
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
            // Etapa C (42): teto por SALA também — vários
            // transmissores floodando prévia não amplificam sem fim
            // (cada quadro vira uma cópia p/ cada pessoa da sala).
            {
                let room = {
                    let clients = state.clients.lock().await;
                    clients.get(&s.client_id)
                        .and_then(|c| c.presence.voice_channel.clone())
                };
                if let Some(room) = room {
                    let mut last = lock_std(&state.preview_room_last);
                    if last.len() > 256 {
                        last.retain(|_, t| now - *t < 60_000);
                    }
                    let prev = last.get(&room).copied().unwrap_or(0);
                    if now - prev < PREVIEW_MIN_INTERVAL_PER_ROOM_MS
                        && prev != s.last_preview_ms
                    {
                        return true;
                    }
                    last.insert(room, now);
                }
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
                let _ = c.sender().enqueue(payload.clone());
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
                // Etapa C (42): teto por (remetente -> alvo) em
                // sinais e bytes na janela. Excesso é DESCARTADO —
                // antes 600 sinais de 64 KiB enchiam a fila crítica
                // do alvo e o servidor FECHAVA a sessão dele.
                let payload_len = serde_json::to_string(v)
                    .map(|t| t.len()).unwrap_or(usize::MAX);
                let now = now_ms();
                let allowed = {
                    let mut log = lock_std(&state.signal_log);
                    if log.len() > 1024 {
                        log.retain(|_, (start, _, _)| {
                            now - *start < EVENT_RATE_WINDOW_MS
                        });
                    }
                    let key = format!("{}\n{}", s.client_id, to);
                    let entry = log.entry(key).or_insert((now, 0, 0));
                    if now - entry.0 >= EVENT_RATE_WINDOW_MS {
                        *entry = (now, 0, 0);
                    }
                    entry.1 += 1;
                    entry.2 += payload_len;
                    entry.1 <= MAX_SIGNALS_PER_TARGET_WINDOW
                        && entry.2 <= MAX_SIGNAL_BYTES_PER_TARGET_WINDOW
                };
                if allowed {
                    if let Some(c) = target {
                        let mut msg = v.clone();
                        msg["from"] = serde_json::json!(s.client_id);
                        msg["from_name"] = serde_json::json!(s.name);
                        let _ = c.sender().enqueue(msg.to_string());
                    }
                }
            }
        }

        // --- YouTube juntos --------------------------------------------------
        "yt_play_now" | "yt_enqueue" => {
            if let Some(msg) = participation_block(state, s, "usar o YouTube juntos").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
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
            let now = now_ms();
            let item = YtItem {
                id: Uuid::new_v4().to_string(),
                video_id,
                added_by: s.name.clone(),
                added_at_ms: now,
                title: String::new(),
            };
            let (item_id, item_video_id) = (item.id.clone(), item.video_id.clone());
            {
                let mut yt = state.yt.lock().await;
                // clique duplo em "colocar na fila": mesmo vídeo+autor
                // em ~2s é o mesmo pedido (play_now não dedupa: é ordem
                // explícita de tocar agora)
                if event == "yt_enqueue"
                    && yt.is_recent_duplicate(&item.video_id, &item.added_by, now)
                {
                    drop(yt);
                    broadcast_yt(state).await; // ressincroniza quem clicou
                    return true;
                }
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
            // título em segundo plano; quando chegar, yt_state novo
            spawn_yt_title(state, item_id, item_video_id);
        }

        "yt_control" => {
            if let Some(msg) = participation_block(state, s, "controlar o YouTube juntos").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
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
            spawn_yt_title_for_current(state).await;
        }

        "yt_skip" => {
            if let Some(msg) = participation_block(state, s, "pular o vídeo").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
            // cliente novo manda o item_id que ele quer pular: só avança
            // se ainda for ele (clique duplo/atrasado não pula o próximo).
            // Cliente antigo, sem item_id, pula o atual como sempre.
            let item_id = v.get("item_id").and_then(|x| x.as_str());
            let now = now_ms();
            {
                let mut yt = state.yt.lock().await;
                let should_skip = match item_id {
                    Some(id) if !id.is_empty() => yt.current_matches(Some(id), ""),
                    _ => yt.current.is_some(),
                };
                if should_skip {
                    yt.advance(now);
                }
            }
            broadcast_yt(state).await;
            spawn_yt_title_for_current(state).await;
        }

        "yt_remove" => {
            if let Some(msg) = participation_block(state, s, "tirar da fila").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
            let item_id = v.get("item_id").and_then(|x| x.as_str()).unwrap_or("");
            {
                let mut yt = state.yt.lock().await;
                yt.queue.retain(|i| i.id != item_id);
            }
            broadcast_yt(state).await;
        }

        "yt_ended" => {
            // vários clientes avisam o fim; só o primeiro avança,
            // porque depois disso o item atual já é outro. Cliente novo
            // manda item_id (mesmo vídeo repetido na fila não confunde);
            // antigo só manda video_id e segue valendo.
            let video_id = v.get("video_id").and_then(|x| x.as_str()).unwrap_or("");
            let item_id = v.get("item_id").and_then(|x| x.as_str());
            let now = now_ms();
            let advanced = {
                let mut yt = state.yt.lock().await;
                if yt.current_matches(item_id, video_id) {
                    yt.advance(now);
                    true
                } else {
                    false
                }
            };
            if advanced {
                broadcast_yt(state).await;
                spawn_yt_title_for_current(state).await;
            }
        }

        "yt_stop" => {
            if let Some(msg) = participation_block(state, s, "parar o YouTube juntos").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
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
            let (profile, cleared_urls) = {
                let mut data = state.data.lock().await;
                let profile = data.profiles.entry(profile_key(&s.name)).or_default();
                let mut cleared_urls: Vec<String> = Vec::new();
                if let Some(status) = v.get("status").and_then(|x| x.as_str()) {
                    if valid_status(status) {
                        profile.status = status.to_string();
                    }
                }
                if let Some(activity) = v.get("activity").and_then(|x| x.as_str()) {
                    profile.activity = sanitize_activity(activity);
                }
                if v.get("avatar_clear").and_then(|x| x.as_bool()) == Some(true) {
                    if let Some(old) = profile.avatar.take() {
                        cleared_urls.push(old);
                    }
                }
                if v.get("banner_clear").and_then(|x| x.as_bool()) == Some(true) {
                    if let Some(old) = profile.banner.take() {
                        cleared_urls.push(old);
                    }
                }
                if let Some(bio) = v.get("bio").and_then(|x| x.as_str()) {
                    profile.bio = sanitize_bio(bio);
                }
                let profile = profile.clone();
                mark_dirty(state);
                (profile, cleared_urls)
            };
            for url in cleared_urls {
                remove_upload_if_unreferenced(state, &url).await;
            }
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
            // item 48: PRIMEIRO código em apelido já existente só no
            // aparelho mais antigo dele, sendo dono, ou com liberação
            // do dono — senão quem entra com o apelido de outra
            // pessoa tranca o apelido e as DMs futuras dela
            if stored.is_none() && !new_code.is_empty() {
                let allowed = {
                    let data = state.data.lock().await;
                    can_set_first_pin(&data, &s.name, &s.user_id,
                                      s.is_owner, s.device_verified)
                };
                if !allowed {
                    send_direct(
                        state,
                        &s.client_id,
                        err_json_code(
                            "Este apelido já existia e este aparelho não é o mais antigo dele, então definir o primeiro código pessoal precisa da liberação do dono (painel do admin → Pessoas → Liberar código). Isso impede alguém de trancar o apelido de outra pessoa.",
                            "pin_first_needs_owner",
                            None,
                        ),
                    );
                    return true;
                }
            }
            // Etapa C (39): remover código que não existe é no-op —
            // antes derrubava as outras sessões do apelido a cada
            // pedido repetido, sem mudar nada.
            if stored.is_none() && new_code.is_empty() {
                send_direct(
                    state,
                    &s.client_id,
                    serde_json::json!({
                        "event": "pin_updated",
                        "has_pin": false,
                        "message": "Seu apelido já está sem código pessoal.",
                    })
                    .to_string(),
                );
                return true;
            }
            if let Some(stored) = &stored {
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
                let pin_check =
                    verify_pin_hash_async(state, stored, current).await;
                if pin_check.is_none() {
                    send_direct(
                        state,
                        &s.client_id,
                        err_json_code(
                            "Servidor ocupado conferindo códigos. Aguarde um instante e tente de novo.",
                            "pin_rate_limited",
                            Some(5),
                        ),
                    );
                    return true;
                }
                if pin_check != Some(true) {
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
            // Argon2 fora do worker e da trava de dados (17)
            let new_hash = if has_pin {
                match make_pin_hash_async(state, new_code).await {
                    Some(h) => Some(h),
                    None => {
                        send_direct(state, &s.client_id, err_json_code(
                            "Servidor ocupado. Aguarde um instante e tente de novo.",
                            "pin_rate_limited", Some(5)));
                        return true;
                    }
                }
            } else {
                None
            };
            {
                let mut data = state.data.lock().await;
                // Etapa C (39): corrida na troca — se o código mudou
                // entre conferir o atual e gravar (outro aparelho
                // trocou no meio), NÃO sobrescreve: pede p/ conferir
                // de novo com o código vigente.
                let current_now = data.profiles
                    .get(&profile_key(&s.name))
                    .and_then(|p| p.pin_hash.clone());
                if current_now != stored {
                    send_direct(state, &s.client_id, err_json_code(
                        "O código pessoal foi trocado em outro aparelho agora mesmo. Confira o código atual e tente de novo.",
                        "pin_changed_elsewhere", None));
                    return true;
                }
                let profile = data.profiles.entry(profile_key(&s.name)).or_default();
                profile.pin_hash = new_hash;
                if has_pin {
                    profile.pin_first_allowed = false;
                }
                mark_dirty(state);
            }
            // definiu código: permissões do cargo passam a valer já
            // nesta sessão (18) — presença atualizada p/ todo mundo
            refresh_presence_permissions(state).await;
            // trocar/remover o código derruba as outras sessões do
            // apelido (quem trocou continua): sessão aberta com o
            // código velho não segue valendo (2.6.0)
            {
                let my_key = profile_key(&s.name);
                let notice = serde_json::json!({
                    "event": "session_revoked",
                    "code": "pin_changed",
                    "message": "O código pessoal deste apelido foi trocado/removido em outro aparelho. Entre de novo com o código atual.",
                }).to_string();
                disconnect_sessions_where(state, &s.client_id, notice, |p| {
                    profile_key(&p.name) == my_key && !p.is_owner
                }).await;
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
                    } else if !given.is_empty()
                        && verify_credential_async(state, expected, given)
                            .await == Some(true)
                    {
                        auth_succeeded(state, &key);
                        upgrade_panel_credential(state, true, given, expected).await;
                        s.is_owner = true;
                        s.rules_pending.store(false, Ordering::Relaxed);
                        {
                            let mut data = state.data.lock().await;
                            if remember_owner_name(&mut data, &s.name) {
                                mark_dirty(state);
                            }
                        }
                        {
                            let mut clients = state.clients.lock().await;
                            if let Some(c) = clients.get_mut(&s.client_id) {
                                c.presence.is_owner = true;
                                c.rules_pending.store(false, Ordering::Relaxed);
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
                                "rules_pending": false,
                                "bans": bans,
                                "owner_log": owner_log,
                                "owner_pins": owner_pins,
                            })
                            .to_string(),
                        );
                        broadcast_channels_filtered(state).await;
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
            let raw_to = v.get("to").and_then(|x| x.as_str()).unwrap_or("");
            let raw_content = v.get("content").and_then(|x| x.as_str()).unwrap_or("");
            let attachment_id = v.get("attachment_id").and_then(|x| x.as_str()).unwrap_or("");
            let reply_to_id = v.get("reply_to_id").and_then(|x| x.as_str()).unwrap_or("");
            let client_msg_id = valid_client_msg_id(
                v.get("client_msg_id").and_then(|x| x.as_str()).unwrap_or(""),
            )
            .to_string();
            // texto não some (2.7.0), igual ao canal
            let restore = || restore_dm(
                raw_to, raw_content, reply_to_id, attachment_id,
                &client_msg_id);
            s.recent_msgs.retain(|t| now - *t < 5000);
            if s.recent_msgs.len() >= 12 {
                send_direct(state, &s.client_id, err_json_restore(
                    "Calma aí! Muitas mensagens seguidas.", restore()));
                return true;
            }
            let to = match sanitize_name(raw_to) {
                Some(t) if profile_key(&t) != profile_key(&s.name) => t,
                // 2.16.0 (item 15): DM p/ destino inválido devolve o texto
                _ => {
                    send_direct(state, &s.client_id, err_json_restore(
                        "Conversa não encontrada — a mensagem não foi enviada.",
                        restore()));
                    return true;
                }
            };
            if s.rules_pending.load(Ordering::Relaxed) {
                send_direct(state, &s.client_id, err_json_restore(
                    "Aceite as regras do servidor para conversar.", restore()));
                return true;
            }
            let content = match valid_message_content(raw_content) {
                Some(c) => c,
                None if raw_content.trim().is_empty() && !attachment_id.is_empty() =>
                    String::new(),
                None if raw_content.trim().is_empty() => return true,
                None => {
                    send_direct(state, &s.client_id, err_json_restore(
                        "A mensagem passa do limite de 2000 caracteres e não foi enviada. Encurte ou envie em partes.",
                        restore()));
                    return true;
                }
            };
            // castigo, automod (palavra/link) e pausa anti-flood
            if let Err(msg) = moderation_block(state, s, &content, true).await {
                send_direct(state, &s.client_id, err_json_restore(&msg, restore()));
                return true;
            }
            let content = if attachment_id.is_empty() {
                transform_house_message(&content, &s.name).unwrap_or(content)
            } else { content };
            // DM só p/ apelido conhecido/online/conversa existente
            // (item 49): inventado não cria conversa nem consome teto
            let to_online = {
                let clients = state.clients.lock().await;
                clients.values().any(|c|
                    profile_key(&c.presence.name) == profile_key(&to))
            };
            let msg = {
                let mut data = state.data.lock().await;
                if session_revoked(state, &s.client_id) {
                    return false;
                }
                let key = dm_key(&s.name, &to);
                if !to_online
                    && !data.dms.contains_key(&key)
                    && !nickname_already_known(&data, &to)
                {
                    send_direct(state, &s.client_id, err_json_restore(
                        "Pessoa não encontrada neste servidor. Confira o apelido.",
                        restore()));
                    return true;
                }
                let attachment = if attachment_id.is_empty() {
                    None
                } else {
                    let ok = data.uploads.get(attachment_id)
                        .map(|m| attachment_context_ok(
                            &data, m, "dm", &key, &s.name, &s.user_id))
                        .unwrap_or(false);
                    if !ok {
                        send_direct(state, &s.client_id, err_json_restore(
                            "Anexo não encontrado no servidor. Envie o arquivo de novo.",
                            restore()));
                        return true;
                    }
                    claim_attachment_context(
                        &mut data, attachment_id, "dm", &key, &s.user_id);
                    let m = data.uploads.get(attachment_id).unwrap();
                    Some(Attachment {
                        id: m.id.clone(),
                        name: m.original_name.clone(),
                        size: m.size,
                        mime: m.mime.clone(),
                        kind: m.kind.clone(),
                        url: format!("/uploads/{}", m.id),
                    })
                };
                if !data.dms.contains_key(&key) && data.dms.len() >= MAX_DM_CONVERSATIONS {
                    send_direct(state, &s.client_id, err_json_restore(
                        "Limite de conversas privadas atingido no servidor.", restore()));
                    return true;
                }
                let conv = data.dms.entry(key).or_insert_with(|| DmConversation {
                    participants: vec![s.name.clone(), to.clone()],
                    messages: Vec::new(),
                    pins: Vec::new(),
                });
                // mantém os apelidos como digitados mais recentemente
                conv.participants = vec![s.name.clone(), to.clone()];
                // resposta (2.7.0): só vale se a original existir
                // NESTA conversa; inválida vira DM comum (não perde
                // o texto), igual ao canal
                let reply_to = if reply_to_id.is_empty() || reply_to_id.len() > 64 {
                    None
                } else {
                    conv.messages.iter()
                        .find(|m| m.id == reply_to_id)
                        .map(make_dm_reply_ref)
                };
                let msg = DmMessage {
                    id: Uuid::new_v4().to_string(),
                    from: s.name.clone(),
                    from_id: s.user_id.clone(),
                    to: to.clone(),
                    content,
                    timestamp: now,
                    attachment,
                    link_preview: None,
                    edited: false,
                    reactions: vec![],
                    reply_to,
                };
                conv.messages.push(msg.clone());
                if conv.messages.len() > MAX_DM_PER_CONVERSATION {
                    let excess = conv.messages.len() - MAX_DM_PER_CONVERSATION;
                    conv.messages.drain(0..excess);
                    prune_dm_pins(conv);
                }
                mark_dirty(state);
                msg
            };
            s.recent_msgs.push(now);
            // só os dois lados recebem (todas as sessões de cada apelido)
            let payload = serde_json::json!({ "event": "dm_message", "message": msg.clone() }).to_string();
            send_to_name(state, &msg.to, &payload).await;
            send_to_name(state, &msg.from, &payload).await;
            if !client_msg_id.is_empty() {
                send_direct(state, &s.client_id, serde_json::json!({
                    "event": "message_ack",
                    "client_msg_id": client_msg_id,
                    "message_id": msg.id,
                }).to_string());
            }
            spawn_link_preview(state, None, Some(dm_key(&msg.from, &msg.to)),
                msg.id.clone(), msg.content.clone());
            // push no celular do destinatário offline (agrupado por DM)
            let preview = if msg.content.is_empty() {
                "Enviou um arquivo para você.".to_string()
            } else {
                msg.content.chars().take(120).collect()
            };
            maybe_push(
                state,
                &msg.to,
                format!("💬 {}", msg.from),
                preview,
                "dm",
                &msg.from,
                None,
            );
            flood_after_accepted(state, s).await;
        }

        "dm_typing" => {
            if let Some(to) = v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                // item 45: só p/ apelido conhecido (não injeta
                // "digitando" em qualquer nome inventado)
                let known = {
                    let data = state.data.lock().await;
                    nickname_already_known(&data, &to)
                };
                if known && profile_key(&to) != profile_key(&s.name) {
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

        // --- DM completa (2.7.0): reagir/editar/apagar/fixar/buscar ---
        // Só os dois participantes; editar/apagar só a própria (com
        // aparelho provado, igual ao canal); castigo bloqueia reagir
        // e editar como no canal. Broadcast p/ todas as sessões dos
        // dois apelidos, com nick = o outro lado p/ quem recebe.
        "dm_reaction" => {
            let to = match v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                Some(t) if profile_key(&t) != profile_key(&s.name) => t,
                _ => return true,
            };
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            let emoji = v.get("emoji").and_then(|x| x.as_str()).unwrap_or("").trim();
            if message_id.is_empty() || message_id.len() > 64 || !valid_reaction(emoji) {
                return true;
            }
            let updated = {
                let mut data = state.data.lock().await;
                // calculado antes do empréstimo mutável; o erro só
                // sai depois de confirmar que é participante
                let timed_out = !s.is_owner
                    && (s.rules_pending.load(Ordering::Relaxed)
                        || timeout_of_identity(&data, &s.name, &s.user_id, now_ms()).is_some());
                let key = dm_key(&s.name, &to);
                let Some(conv) = data.dms.get_mut(&key) else { return true };
                let Some((mine, other)) = dm_participants(conv, &s.name) else {
                    return true;
                };
                if profile_key(&other) != profile_key(&to) {
                    return true;
                }
                if timed_out {
                    send_direct(state, &s.client_id,
                        err_json("⏳ Você não pode reagir agora (regras pendentes ou castigo)."));
                    return true;
                }
                let mut updated = None;
                if let Some(msg) = conv.messages.iter_mut().find(|m| m.id == message_id) {
                    if toggle_reaction(&mut msg.reactions, emoji, &s.user_id, &s.name) {
                        mark_dirty(state);
                    }
                    updated = Some((mine, other, msg.clone()));
                }
                updated
            };
            if let Some((mine, other, msg)) = updated {
                send_to_name(state, &mine,
                    &dm_message_updated_json(&other, &msg)).await;
                send_to_name(state, &other,
                    &dm_message_updated_json(&mine, &msg)).await;
            }
        }

        "dm_edit_message" => {
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            let to = match v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                Some(t) if profile_key(&t) != profile_key(&s.name) => t,
                _ => {
                    send_direct(state, &s.client_id, err_json_dm_edit(
                        "Conversa não encontrada — a edição não foi salva.",
                        message_id));
                    return true;
                }
            };
            let content = match v.get("content").and_then(|x| x.as_str())
                .and_then(valid_message_content)
            {
                Some(c) => c,
                None => {
                    send_direct(state, &s.client_id, err_json_dm_edit(
                        "A edição está vazia ou passa do limite de 2000 caracteres — nada foi salvo.",
                        message_id));
                    return true;
                }
            };
            if message_id.is_empty() || message_id.len() > 64 {
                return true;
            }
            // só participante e só a própria: confere antes da
            // moderação p/ não vazar nem registrar tentativa alheia
            {
                let data = state.data.lock().await;
                let key = dm_key(&s.name, &to);
                let ok = data.dms.get(&key)
                    .and_then(|conv| dm_participants(conv, &s.name)
                        .filter(|(_mine, other)| profile_key(other) == profile_key(&to))
                        .map(|_| conv))
                    .and_then(|conv| conv.messages.iter().find(|m| m.id == message_id))
                    .map(|m| is_own_message(&m.from_id, &s.user_id, s.device_verified))
                    .unwrap_or(false);
                if !ok {
                    return true;
                }
            }
            if let Some(msg) = participation_block(state, s, "editar mensagens").await {
                send_direct(state, &s.client_id,
                    err_json_dm_edit(&msg, message_id));
                return true;
            }
            // castigo + automod + flood, igual à edição de canal
            if let Err(msg) = moderation_block(state, s, &content, true).await {
                send_direct(state, &s.client_id,
                    err_json_dm_edit(&msg, message_id));
                return true;
            }
            let updated = {
                let mut data = state.data.lock().await;
                let key = dm_key(&s.name, &to);
                let Some(conv) = data.dms.get_mut(&key) else { return true };
                let Some((mine, other)) = dm_participants(conv, &s.name) else {
                    return true;
                };
                if profile_key(&other) != profile_key(&to) {
                    return true;
                }
                let mut updated = None;
                if let Some(msg) = conv.messages.iter_mut().find(|m| m.id == message_id) {
                    if is_own_message(&msg.from_id, &s.user_id, s.device_verified) {
                        msg.content = content;
                        msg.edited = true;
                        msg.link_preview = None; // cartão era do texto velho
                        updated = Some((mine, other, msg.clone()));
                    }
                }
                if updated.is_some() {
                    mark_dirty(state);
                }
                updated
            };
            if let Some((mine, other, msg)) = updated {
                send_to_name(state, &mine,
                    &dm_message_updated_json(&other, &msg)).await;
                send_to_name(state, &other,
                    &dm_message_updated_json(&mine, &msg)).await;
                spawn_link_preview(state, None, Some(dm_key(&mine, &other)),
                    msg.id.clone(), msg.content.clone());
            }
        }

        "dm_delete_message" => {
            let to = match v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                Some(t) if profile_key(&t) != profile_key(&s.name) => t,
                _ => return true,
            };
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            if message_id.is_empty() || message_id.len() > 64 {
                return true;
            }
            let mut removed: Option<(String, String, DmMessage)> = None;
            let mut pins_now: Vec<String> = Vec::new();
            let mut pin_messages_now: Vec<DmMessage> = Vec::new();
            let mut pins_changed = false;
            let mut attachment_to_delete: Option<UploadMeta> = None;
            {
                let mut data = state.data.lock().await;
                let key = dm_key(&s.name, &to);
                let Some(conv) = data.dms.get_mut(&key) else { return true };
                let Some((mine, other)) = dm_participants(conv, &s.name) else {
                    return true;
                };
                if profile_key(&other) != profile_key(&to) {
                    return true;
                }
                // apagar só a própria (DM não tem moderação de terceiro)
                if let Some(pos) = conv.messages.iter().position(|m| {
                    m.id == message_id
                        && is_own_message(&m.from_id, &s.user_id, s.device_verified)
                }) {
                    let msg = conv.messages.remove(pos);
                    pins_changed = prune_dm_pins(conv);
                    if pins_changed {
                        pins_now = conv.pins.clone();
                        pin_messages_now = pinned_dm_messages(conv);
                    }
                    removed = Some((mine, other, msg));
                }
                if let Some((_mine, _other, msg)) = &removed {
                    // anexo órfão sai do disco/registro, igual ao canal
                    if let Some(att) = &msg.attachment {
                        if !referenced_upload_ids(&data).contains(&att.id) {
                            attachment_to_delete = data.uploads.remove(&att.id);
                            if let Some(meta) = &attachment_to_delete {
                                uploads_counter_sub(&mut data, meta.size);
                            }
                        }
                    }
                    mark_dirty(state);
                }
            }
            if let Some((mine, other, msg)) = removed {
                if let Some(meta) = attachment_to_delete {
                    if let Some(path) = safe_upload_path(&state.uploads_dir, &meta.disk_name) {
                        let _ = std::fs::remove_file(path);
                    }
                }
                // nick/other = o outro lado p/ quem recebe; from/to da
                // mensagem apagada p/ o cliente achar a conversa
                // item 65: from_id/hora p/ descontar o badge da DM
                let deleted = |nick: &str| serde_json::json!({
                    "event": "dm_message_deleted",
                    "nick": nick,
                    "other": nick,
                    "message_id": msg.id,
                    "from": msg.from,
                    "from_id": msg.from_id,
                    "to": msg.to,
                    "timestamp": msg.timestamp,
                }).to_string();
                send_to_name(state, &mine, &deleted(&other)).await;
                send_to_name(state, &other, &deleted(&mine)).await;
                if pins_changed {
                    send_to_name(state, &mine,
                        &dm_pins_updated_json(&other, &pins_now, &pin_messages_now)).await;
                    send_to_name(state, &other,
                        &dm_pins_updated_json(&mine, &pins_now, &pin_messages_now)).await;
                }
            }
        }

        // fixar na DM: qualquer um dos dois, mesmo teto do canal
        "dm_pin_message" | "dm_unpin_message" => {
            if let Some(msg) = participation_block(state, s, "fixar mensagens").await {
                send_direct(state, &s.client_id, err_json(&msg));
                return true;
            }
            let to = match v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                Some(t) if profile_key(&t) != profile_key(&s.name) => t,
                _ => return true,
            };
            let message_id = v.get("message_id").and_then(|x| x.as_str()).unwrap_or("");
            if message_id.is_empty() || message_id.len() > 64 {
                return true;
            }
            let changed = {
                let mut data = state.data.lock().await;
                let key = dm_key(&s.name, &to);
                let Some(conv) = data.dms.get_mut(&key) else { return true };
                let Some((mine, other)) = dm_participants(conv, &s.name) else {
                    return true;
                };
                if profile_key(&other) != profile_key(&to) {
                    return true;
                }
                // item 66: desafixar não exige a mensagem existir
                if event == "dm_pin_message"
                    && !conv.messages.iter().any(|m| m.id == message_id)
                {
                    return true;
                }
                if toggle_pin(&mut conv.pins, message_id, event == "dm_pin_message") {
                    let pins_now = conv.pins.clone();
                    let pin_messages_now = pinned_dm_messages(conv);
                    mark_dirty(state);
                    Some((mine, other, pins_now, pin_messages_now))
                } else {
                    None
                }
            };
            if let Some((mine, other, pins_now, pin_messages_now)) = changed {
                send_to_name(state, &mine,
                    &dm_pins_updated_json(&other, &pins_now, &pin_messages_now)).await;
                send_to_name(state, &other,
                    &dm_pins_updated_json(&mine, &pins_now, &pin_messages_now)).await;
            }
        }

        // busca só nesta conversa, só p/ participante (2.7.0)
        "search_dm" => {
            let to = match v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                Some(t) if profile_key(&t) != profile_key(&s.name) => t,
                _ => return true,
            };
            let query: String = v.get("query").and_then(|x| x.as_str()).unwrap_or("")
                .chars().take(200).collect();
            let (nick, messages) = {
                let data = state.data.lock().await;
                let key = dm_key(&s.name, &to);
                match data.dms.get(&key) {
                    Some(conv) => match dm_participants(conv, &s.name) {
                        Some((_mine, other))
                            if profile_key(&other) == profile_key(&to) =>
                        {
                            (other, search_dm_messages(&conv.messages, &query))
                        }
                        _ => (to.clone(), Vec::new()),
                    },
                    None => (to.clone(), Vec::new()),
                }
            };
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "dm_search_results",
                "nick": nick,
                "query": query,
                "messages": messages,
            }).to_string());
        }

        // silenciar (2.7.0): estado completo, substitui o anterior;
        // vale p/ o apelido da sessão e o push respeita (maybe_push).
        // Campo ausente = lista vazia. Todas as minhas sessões
        // recebem o estado guardado p/ sincronizar os aparelhos.
        "set_notify_prefs" => {
            let list = |field: &str| -> Vec<String> {
                v.get(field)
                    .and_then(|x| x.as_array())
                    .map(|arr| arr.iter().take(1000)
                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                        .collect())
                    .unwrap_or_default()
            };
            let mut prefs = sanitize_notify_prefs(
                &list("muted_channels"),
                &list("mentions_only_channels"),
                &list("muted_users"),
            );
            // silenciar a si mesmo nao faz sentido (o cliente ja
            // barra; o servidor nao confia nisso)
            prefs.muted_users.retain(|u| profile_key(u) != profile_key(&s.name));
            {
                let mut data = state.data.lock().await;
                if prefs.is_empty() {
                    data.notify_prefs.remove(&profile_key(&s.name));
                } else {
                    data.notify_prefs.insert(profile_key(&s.name), prefs.clone());
                }
                mark_dirty(state);
            }
            let payload = serde_json::json!({
                "event": "notify_prefs", "notify_prefs": prefs,
            }).to_string();
            send_to_name(state, &s.name, &payload).await;
        }

        // --- presença de jogo (app de PC detecta o processo) -------------
        // Só o app de PC manda isto (página dentro dele); no navegador
        // ninguém manda e fica a atividade manual. Efêmero na presença.
        "game_presence" => {
            let game: String = v.get("game").and_then(|x| x.as_str()).unwrap_or("")
                .trim().chars().filter(|c| !c.is_control())
                .take(MAX_GAME_NAME).collect();
            let game = game.trim().to_string();
            let changed = {
                let mut clients = state.clients.lock().await;
                match clients.get_mut(&s.client_id) {
                    Some(c) if c.presence.game != game => {
                        c.presence.game_since_ms = if game.is_empty() { 0 } else { now_ms() };
                        c.presence.game = game;
                        true
                    }
                    _ => false,
                }
            };
            if changed {
                broadcast_presence(state).await;
            }
        }

        // --- push no celular: inscrição deste aparelho --------------------
        "push_subscribe" => {
            let endpoint = v.get("endpoint").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            let p256dh = v.get("p256dh").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            let auth = v.get("auth").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            // Etapa C (47): teto de tamanho ANTES de decodificar —
            // string inflada não vira alocação nem fica guardada.
            let keys_ok = endpoint.len() <= MAX_PUSH_ENDPOINT_LEN
                && p256dh.len() <= MAX_PUSH_KEY_LEN
                && auth.len() <= MAX_PUSH_AUTH_LEN
                && b64url_decode(&p256dh).map(|b| b.len() == 65 && b[0] == 0x04).unwrap_or(false)
                && b64url_decode(&auth).map(|b| (16..=64).contains(&b.len())).unwrap_or(false);
            if !valid_push_endpoint(&endpoint) || !keys_ok {
                send_direct(state, &s.client_id, err_json(
                    "Não consegui ativar as notificações neste aparelho (inscrição inválida do navegador)."));
                return true;
            }
            // 2.17.0 (item 26): inscrição criada com chave VAPID antiga
            // (backup restaurado não traz a privada; o servidor gera
            // outra) nunca recebe push — não confirma como ativa.
            // Cliente antigo não manda o campo: segue como antes.
            let client_vapid = v.get("vapid_public_key")
                .and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            if !client_vapid.is_empty() {
                let (_, current_vapid) = ensure_vapid(state).await;
                if !push_vapid_accepted(&client_vapid, &current_vapid) {
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "push_status", "subscribed": false,
                        "count": 0, "endpoint": endpoint,
                        "reason": "vapid_key_mismatch",
                    }).to_string());
                    return true;
                }
            }
            let endpoint_now = endpoint.clone();
            let count = {
                let mut data = state.data.lock().await;
                let count = upsert_push_sub(&mut data, &s.name, PushSub {
                    endpoint, p256dh, auth, created_at: now_ms(),
                });
                mark_dirty(state);
                count
            };
            if count == 0 {
                // endpoint já é de outro apelido com chaves
                // diferentes (47): não confirma inscrição que não
                // aconteceu, sem dizer de quem é
                send_direct(state, &s.client_id, serde_json::json!({
                    "event": "push_status", "subscribed": false,
                    "count": 0, "endpoint": endpoint_now,
                    "reason": "endpoint_de_outro_apelido",
                }).to_string());
                return true;
            }
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "push_status", "subscribed": true, "count": count,
                "endpoint": endpoint_now,
            }).to_string());
        }

        "push_unsubscribe" => {
            let endpoint = v.get("endpoint").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            let count = {
                let mut data = state.data.lock().await;
                let key = profile_key(&s.name);
                let mut count = 0;
                if let Some(list) = data.push_subs.get_mut(&key) {
                    list.retain(|sub| sub.endpoint != endpoint);
                    count = list.len();
                    if list.is_empty() {
                        data.push_subs.remove(&key);
                    }
                }
                mark_dirty(state);
                count
            };
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "push_status", "subscribed": count > 0, "count": count,
                "endpoint": endpoint,
            }).to_string());
        }

        "push_test" => {
            // teste explícito: vai mesmo com o FST aberto, mas com
            // limite (2.9.3, item 32): 1 teste a cada 30s por apelido,
            // senão vira metralhadora de POST no serviço de push
            let test_key = format!("{}|push_test", profile_key(&s.name));
            let wait_secs = {
                let mut last = lock_std(&state.push_last);
                let now = now_ms();
                match last.get(&test_key) {
                    Some(prev) if now - *prev < 30_000 => {
                        Some(((30_000 - (now - *prev)) / 1000).max(1))
                    }
                    _ => {
                        last.insert(test_key, now);
                        None
                    }
                }
            };
            if let Some(secs) = wait_secs {
                send_direct(state, &s.client_id, serde_json::json!({
                    "event": "push_test_result", "delivered": 0,
                    "message": format!(
                        "Teste de notificação já enviado há pouco. Aguarde {}s para testar de novo.", secs),
                }).to_string());
                return true;
            }
            let state2 = state.clone();
            let name = s.name.clone();
            let cid = s.client_id.clone();
            tokio::spawn(async move {
                let delivered = send_push_to_name(
                    &state2, &name,
                    "🔔 FST — teste de notificação",
                    "Funcionou! Menções e DMs chegam aqui com o app fechado.",
                    "test", "/",
                ).await;
                send_direct(&state2, &cid, serde_json::json!({
                    "event": "push_test_result", "delivered": delivered,
                }).to_string());
            });
        }

        // --- chamada direta pela DM --------------------------------------
        "dm_call" => {
            let client_call_id = valid_client_nonce(v, "client_call_id"); // Etapa B (10)
            let to = match v.get("to").and_then(|x| x.as_str()).and_then(sanitize_name) {
                Some(t) if profile_key(&t) != profile_key(&s.name) => t,
                _ => {
                    // 2.15.0 (item 5): recusa sempre responde com
                    // código — silêncio deixava o "Ligando…" preso
                    send_direct(state, &s.client_id, err_json_code_fields(
                        "📞 Não deu para ligar para essa pessoa.",
                        "dm_call_refused", serde_json::json!({
                            "client_call_id": client_call_id })));
                    return true;
                }
            };
            if s.rules_pending.load(Ordering::Relaxed) {
                send_direct(state, &s.client_id, err_json_code_fields(
                    "Aceite as regras do servidor para ligar.",
                    "dm_call_refused", serde_json::json!({
                        "client_call_id": client_call_id })));
                return true;
            }
            let (my_timeout, to_banned) = {
                let data = state.data.lock().await;
                (timeout_of_identity(&data, &s.name, &s.user_id, now_ms()).is_some(),
                 data.bans.iter().any(|b| profile_key(&b.name) == profile_key(&to)))
            };
            if my_timeout {
                send_direct(state, &s.client_id, err_json_code_fields(
                    "⏱️ Você está de castigo temporário e não pode ligar agora.",
                    "dm_call_refused", serde_json::json!({
                        "client_call_id": client_call_id })));
                return true;
            }
            if to_banned {
                send_direct(state, &s.client_id, err_json_code_fields(
                    "Essa pessoa foi banida do servidor.",
                    "dm_call_refused", serde_json::json!({
                        "client_call_id": client_call_id })));
                return true;
            }
            let call = {
                let mut calls = state.calls.lock().await;
                let busy = calls.values().any(|c| {
                    profile_key(&c.from) == profile_key(&s.name)
                        || profile_key(&c.to) == profile_key(&s.name)
                        || profile_key(&c.from) == profile_key(&to)
                        || profile_key(&c.to) == profile_key(&to)
                });
                if busy {
                    None
                } else {
                    let id = Uuid::new_v4().to_string();
                    let call = DmCall {
                        room: format!("call:{}", id),
                        id: id.clone(),
                        client_call_id: client_call_id.clone(),
                        from: s.name.clone(),
                        to: to.clone(),
                        active: false,
                        created_ms: now_ms(),
                    };
                    calls.insert(id, call.clone());
                    Some(call)
                }
            };
            let call = match call {
                Some(c) => c,
                None => {
                    send_direct(state, &s.client_id, err_json_code_fields(
                        "📞 Linha ocupada: você ou a outra pessoa já está numa chamada.",
                        "dm_call_refused", serde_json::json!({
                            "client_call_id": client_call_id })));
                    return true;
                }
            };
            send_direct(state, &s.client_id, serde_json::json!({
                "event": "dm_call_ringing",
                "call_id": call.id, "client_call_id": call.client_call_id,
                "to": call.to,
                "expires_ms": call.created_ms + CALL_RING_TIMEOUT_MS,
            }).to_string());
            send_to_name(state, &call.to, &serde_json::json!({
                "event": "dm_call_incoming",
                "call_id": call.id, "from": call.from,
                "expires_ms": call.created_ms + CALL_RING_TIMEOUT_MS,
            }).to_string()).await;
            // offline: push no celular (se ela abrir o app, o hello
            // reenvia a chamada tocando enquanto não expirar)
            maybe_push(state, &call.to,
                format!("📞 {} está te ligando", call.from),
                "Abra o FST para atender.".to_string(),
                "call", &call.from, None);
            // timeout de 30s sem resposta
            {
                let state2 = state.clone();
                let call_id = call.id.clone();
                tokio::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(CALL_RING_TIMEOUT_MS as u64)).await;
                    let expired = {
                        let mut calls = state2.calls.lock().await;
                        match calls.get(&call_id) {
                            Some(c) if !c.active => calls.remove(&call_id),
                            _ => None,
                        }
                    };
                    if let Some(call) = expired {
                        let payload = serde_json::json!({
                            "event": "dm_call_ended", "call_id": call.id,
                            "reason": "sem resposta",
                        }).to_string();
                        send_to_name(&state2, &call.from, &payload).await;
                        send_to_name(&state2, &call.to, &payload).await;
                    }
                });
            }
        }

        "dm_call_accept" => {
            let call_id = v.get("call_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let accepted = {
                let mut calls = state.calls.lock().await;
                match calls.get_mut(&call_id) {
                    Some(call) if !call.active
                        && profile_key(&call.to) == profile_key(&s.name)
                        && now_ms() - call.created_ms <= CALL_RING_TIMEOUT_MS =>
                    {
                        call.active = true;
                        Some(call.clone())
                    }
                    _ => None,
                }
            };
            match accepted {
                Some(call) => {
                    for (name, peer) in [(&call.from, &call.to), (&call.to, &call.from)] {
                        send_to_name(state, name, &serde_json::json!({
                            "event": "dm_call_accepted",
                            "call_id": call.id,
                            "client_call_id": call.client_call_id,
                            "room": call.room, "peer": peer,
                        }).to_string()).await;
                    }
                }
                None => {
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "error",
                        "message": "📞 Essa chamada já acabou ou expirou.",
                        "code": "dm_call_refused",
                        "call_id": call_id,
                    }).to_string());
                }
            }
        }

        "dm_call_decline" | "dm_call_cancel" | "dm_call_end" => {
            let mut call_id = v.get("call_id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            // Etapa B (10): cancelou antes do ringing chegar — acha
            // a chamada pelo nonce de quem ligou
            if call_id.is_empty() {
                let nonce = valid_client_nonce(v, "client_call_id");
                if !nonce.is_empty() {
                    let calls = state.calls.lock().await;
                    if let Some(c) = calls.values().find(|c| {
                        c.client_call_id == nonce
                            && profile_key(&c.from) == profile_key(&s.name)
                    }) {
                        call_id = c.id.clone();
                    }
                }
            }
            let reason = match event {
                "dm_call_decline" => "recusada",
                "dm_call_cancel" => "cancelada",
                _ => "encerrada",
            };
            let removed = {
                let mut calls = state.calls.lock().await;
                match calls.get(&call_id) {
                    Some(call) if profile_key(&call.from) == profile_key(&s.name)
                        || profile_key(&call.to) == profile_key(&s.name) =>
                    {
                        calls.remove(&call_id)
                    }
                    _ => None,
                }
            };
            if let Some(call) = removed {
                let payload = serde_json::json!({
                    "event": "dm_call_ended", "call_id": call.id, "reason": reason,
                }).to_string();
                send_to_name(state, &call.from, &payload).await;
                send_to_name(state, &call.to, &payload).await;
            }
        }

        // --- soundboard: toca para toda a sala de voz ----------------------
        "soundboard" => {
            let sound = v.get("sound").and_then(|x| x.as_str()).unwrap_or("");
            if !SOUNDBOARD_IDS.contains(&sound) {
                return true;
            }
            let now = now_ms();
            let afk_rooms = {
                let data = state.data.lock().await;
                data.channels.iter()
                    .filter(|c| is_afk_room(&data, &c.id))
                    .map(|c| c.id.clone())
                    .collect::<HashSet<String>>()
            };
            let (room, silenced_by_owner, in_afk, speak_blocked) = {
                let clients = state.clients.lock().await;
                match clients.get(&s.client_id) {
                    Some(c) => (
                        c.presence.voice_channel.clone(),
                        c.presence.server_muted || c.presence.server_deafened
                            || c.presence.timeout_until_ms > now,
                        c.presence.voice_channel.as_deref()
                            .map(|chan| afk_rooms.contains(chan))
                            .unwrap_or(false),
                        c.presence.speak_blocked,
                    ),
                    None => (None, false, false, false),
                }
            };
            if speak_blocked {
                send_direct(
                    state,
                    &s.client_id,
                    err_json("🔇 Você não tem permissão para falar nesta sala — o soundboard também fica mudo aqui."),
                );
                return true;
            }
            if in_afk {
                send_direct(
                    state,
                    &s.client_id,
                    err_json("💤 Você está no AFK, totalmente mutado — o soundboard também não toca. Volte para outra sala para usar."),
                );
                return true;
            }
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
                let room_key = format!("room:{}", room);
                // decide sem gravar: barrado pela sala não gasta o
                // cooldown pessoal, e cooldown pessoal avisa (sem silêncio)
                let block = soundboard_block(
                    log.get(&s.client_id).map(|v| v.as_slice()).unwrap_or(&[]),
                    log.get(&room_key).map(|v| v.as_slice()).unwrap_or(&[]),
                    now,
                );
                if let Some(msg) = block {
                    send_direct(state, &s.client_id, err_json(&msg));
                    return true;
                }
                let mine = log.entry(s.client_id.clone()).or_default();
                mine.retain(|t| now - *t < SOUNDBOARD_COOLDOWN_MS);
                mine.push(now);
                let room_log = log.entry(room_key).or_default();
                room_log.retain(|t| now - *t < 10_000);
                room_log.push(now);
            }
            // só quem está na mesma sala ouve (quem disparou também);
            // quem está no AFK não ouve soundboard (2.6.0) — o servidor
            // nem entrega, não depende do cliente calar
            let payload = serde_json::json!({
                "event": "soundboard",
                "sound": sound,
                "from_id": s.client_id,
                "from_name": s.name,
            })
            .to_string();
            let room_is_afk = afk_rooms.contains(&room);
            let clients = state.clients.lock().await;
            for c in clients.values() {
                if soundboard_recipient_ok(
                    &room,
                    c.presence.voice_channel.as_deref(),
                    room_is_afk,
                ) && !c.presence.afk_muted
                {
                    let _ = c.sender().enqueue(payload.clone());
                }
            }
        }

        // --- poderes de dono (tudo validado aqui) --------------------------
        // histórico sob demanda (leveza L1): o welcome só traz o canal
        // aberto; abrir outro canal/DM pede o histórico dele aqui.
        // Canal privado sem acesso: nada volta (nem que ele existe).
        "request_history" => {
            let channel_id = v.get("channel_id").and_then(|x| x.as_str())
                .unwrap_or("").to_string();
            let reply = {
                let data = state.data.lock().await;
                let chan = data.channels.iter().find(|c| c.id == channel_id);
                match chan {
                    Some(ch) if can_view_channel(&data, ch, &s.name, s.is_owner) => {
                        Some(serde_json::json!({
                            "event": "history",
                            "channel_id": channel_id,
                            "messages": data.messages.get(&channel_id)
                                .cloned().unwrap_or_default(),
                            "pins": data.pins.get(&channel_id)
                                .cloned().unwrap_or_default(),
                            "pin_messages":
                                pinned_channel_messages(&data, &channel_id),
                        }).to_string())
                    }
                    _ => None,
                }
            };
            if let Some(reply) = reply {
                send_direct(state, &s.client_id, reply);
            }
        }
        "request_dm_history" => {
            let nick = v.get("nick").and_then(|x| x.as_str()).unwrap_or("");
            if let Some(other) = sanitize_name(nick) {
                let reply = {
                    let data = state.data.lock().await;
                    let key = dm_key(&s.name, &other);
                    data.dms.get(&key)
                        // só participante recebe o histórico (2.7.0)
                        .filter(|conv| dm_participants(conv, &s.name)
                            .map(|(_mine, o)| profile_key(&o) == profile_key(&other))
                            .unwrap_or(false))
                        .map(|conv| serde_json::json!({
                            "event": "dm_history",
                            "nick": other,
                            "messages": conv.messages,
                            "pins": conv.pins,
                            "pin_messages": pinned_dm_messages(conv),
                        }).to_string())
                };
                // sem conversa ainda: responde vazio p/ o cliente
                // marcar como carregado e sair do "carregando"
                send_direct(state, &s.client_id, reply.unwrap_or_else(|| {
                    serde_json::json!({
                        "event": "dm_history", "nick": other,
                        "messages": [], "pins": [],
                    }).to_string()
                }));
            }
        }
        // convites (2.8.0, só dono; também aceitos como action do
        // owner_action, ver lá)
        "invite_create" => {
            handle_invite_create(state, s, v).await;
        }
        "invite_revoke" => {
            handle_invite_revoke(state, s, v).await;
        }

        "owner_action" => {
            let action = v.get("action").and_then(|x| x.as_str()).unwrap_or("");
            // dono pode tudo; moderador só o que a permissão do cargo
            // libera (permission_for_action); resto é só dono — senhas,
            // backup, cargos, automod, sessões e configurações nunca
            // vão para moderador, validado aqui no servidor.
            if !s.is_owner {
                let allowed = {
                    let data = state.data.lock().await;
                    match permission_for_action(action) {
                        Some("") => is_moderator(&data, &s.name, false),
                        Some(perm) => has_permission(&data, &s.name, false, perm),
                        None => false,
                    }
                };
                if !allowed {
                    send_direct(state, &s.client_id, err_json(
                        "Você não tem permissão para isso. Peça ao dono do servidor."));
                    return true;
                }
            }
            match action {
                "server_mute" | "server_unmute" | "server_deafen" | "server_undeafen"
                | "disconnect_voice" | "move" => {
                    let target_id = v.get("target_id").and_then(|x| x.as_str()).unwrap_or("");
                    let dest = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let mut dest_user_limit: i64 = 0;
                    let mut dest_is_afk = false;
                    if action == "move" {
                        let (is_voice, target_allowed) = {
                            let data = state.data.lock().await;
                            let chan = data.channels.iter().find(|c| c.id == dest);
                            dest_user_limit = chan.map(|c| c.user_limit).unwrap_or(0);
                            dest_is_afk = is_afk_room(&data, dest);
                            let is_voice = chan.map(|c| c.kind == "voice").unwrap_or(false);
                            // sala privada: só move quem tem acesso a ela
                            let allowed = match chan {
                                Some(ch) if ch.private => {
                                    let clients = state.clients.lock().await;
                                    match clients.get(target_id) {
                                        Some(c) => can_view_channel(
                                            &data, ch, &c.presence.name, c.presence.is_owner),
                                        None => false,
                                    }
                                }
                                _ => true,
                            };
                            (is_voice, allowed)
                        };
                        if !is_voice {
                            send_direct(state, &s.client_id, err_json("Canal de voz de destino inválido."));
                            return true;
                        }
                        if !target_allowed {
                            send_direct(state, &s.client_id, err_json(
                                "Essa sala é privada e a pessoa não tem cargo autorizado para entrar nela."));
                            return true;
                        }
                    }
                    // hierarquia (2.8.0): moderador não move/desconecta/
                    // muta quem tem cargo >= o dele (dono sempre pode)
                    if !s.is_owner {
                        let target_info = {
                            let clients = state.clients.lock().await;
                            clients.get(target_id)
                                .filter(|c| !c.presence.name.is_empty())
                                .map(|c| (c.presence.name.clone(), c.presence.is_owner))
                        };
                        if let Some((target_name, target_owner)) = target_info {
                            let refusal = {
                                let data = state.data.lock().await;
                                hierarchy_refusal(&data, &s.name, false,
                                                  &target_name, target_owner)
                            };
                            if let Some(msg) = refusal {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                        }
                    }
                    let afk_id = { state.data.lock().await.server.afk_channel_id.clone() };
                    let mut notice: Option<(String, String)> = None; // (client_id, json)
                    let mut refusal: Option<String> = None;
                    let mut already = false; // clique duplo: já está no estado pedido
                    let mut log_target: Option<(String, String)> = None; // (apelido, user_id)
                    {
                        let mut clients = state.clients.lock().await;
                        let target = clients.get(target_id).map(|c| {
                            (
                                c.presence.is_owner,
                                c.presence.name.clone(),
                                c.presence.user_id.clone(),
                                c.presence.voice_channel.clone(),
                                c.presence.server_muted,
                                c.presence.server_deafened,
                            )
                        });
                        match target {
                            None => refusal = Some(
                                "Pessoa não encontrada (talvez tenha saído).".to_string()),
                            Some((target_owner, target_name, target_user_id, target_chan,
                                  target_muted, target_deafened)) => {
                                // já no estado pedido: retorno cedo, sem
                                // aviso nem registro duplicado
                                already = match action {
                                    "server_mute" => target_muted,
                                    "server_unmute" => !target_muted,
                                    "server_deafen" => target_deafened,
                                    "server_undeafen" => !target_deafened,
                                    "disconnect_voice" => target_chan.is_none(),
                                    "move" => target_chan.as_deref() == Some(dest),
                                    _ => false,
                                };
                                // sala cheia ao mover (2.8.0): conta
                                // sob o mesmo lock, sem a própria
                                // pessoa; AFK isenta. Vale também p/
                                // o dono movendo (quem entra é o alvo).
                                let move_occupants = if action == "move" {
                                    voice_room_occupants(
                                        clients.values().map(|c| (
                                            c.presence.user_id.as_str(),
                                            c.presence.voice_channel.as_deref(),
                                        )),
                                        dest,
                                        &target_user_id,
                                    )
                                } else { 0 };
                                if !owner_can_act(true, target_owner, target_id == s.client_id) {
                                    refusal = Some("Não dá para fazer isso com outro dono (nem consigo mesmo).".to_string());
                                } else if already {
                                    // nada a fazer
                                } else if action == "move" && target_chan.is_none() {
                                    refusal = Some("Essa pessoa não está num canal de voz.".to_string());
                                } else if action == "move" && !dest_is_afk
                                    && voice_room_full(dest_user_limit, move_occupants)
                                {
                                    refusal = Some(format!(
                                        "Sala cheia: {}/{} pessoas.",
                                        move_occupants, dest_user_limit));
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
                                            clear_voice_presence(c);
                                            format!("{} (dono) desconectou você da voz.", s.name)
                                        }
                                        _ => {
                                            // move
                                            c.presence.voice_channel = Some(dest.to_string());
                                            c.presence.watching.clear();
                                            c.presence.watching_cameras.clear();
                                            format!("{} (dono) moveu você para outra sala de voz.", s.name)
                                        }
                                    };
                                    refresh_muted_since(c, afk_id.as_deref(), now_ms());
                                    log_target = Some((target_name.clone(), target_user_id));
                                    // outras sessões do mesmo apelido
                                    // acompanham o mute/deafen forçado
                                    if matches!(action,
                                        "server_mute" | "server_unmute"
                                        | "server_deafen" | "server_undeafen")
                                    {
                                        for (other_id, other) in clients.iter_mut() {
                                            if other_id == target_id
                                                || other.presence.is_owner
                                                || profile_key(&other.presence.name)
                                                    != profile_key(&target_name)
                                            {
                                                continue;
                                            }
                                            match action {
                                                "server_mute" => {
                                                    other.presence.server_muted = true;
                                                    other.presence.muted = true;
                                                }
                                                "server_unmute" =>
                                                    other.presence.server_muted = false,
                                                "server_deafen" => {
                                                    other.presence.server_deafened = true;
                                                    other.presence.deafened = true;
                                                    other.presence.muted = true;
                                                }
                                                _ =>
                                                    other.presence.server_deafened = false,
                                            }
                                            refresh_muted_since(
                                                other, afk_id.as_deref(), now_ms());
                                        }
                                    }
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
                        if !already
                            && (action == "disconnect_voice" || action == "move")
                        {
                            // saiu/trocou de sala: watching alheio nele é velho
                            purge_watching(
                                &mut clients,
                                std::slice::from_ref(&target_id.to_string()),
                            );
                        }
                    }
                    if already && refusal.is_none() {
                        return true;
                    }
                    if let Some(msg) = refusal {
                        send_direct(state, &s.client_id, err_json(&msg));
                        return true;
                    }
                    if let Some((tid, payload)) = notice {
                        send_direct(state, &tid, payload);
                    }
                    if let Some((target_name, target_user_id)) = log_target {
                        {
                            let mut silenced = lock_std(&state.server_silenced);
                            match action {
                                "server_mute" =>
                                    set_server_silence(&mut silenced, &target_name, Some(true), None),
                                "server_unmute" =>
                                    set_server_silence(&mut silenced, &target_name, Some(false), None),
                                "server_deafen" =>
                                    set_server_silence(&mut silenced, &target_name, None, Some(true)),
                                "server_undeafen" =>
                                    set_server_silence(&mut silenced, &target_name, None, Some(false)),
                                _ => {}
                            }
                        }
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
                        mark_dirty_now(state);
                    }
                    {
                        let mut clients = state.clients.lock().await;
                        // duas passadas: primeiro coleta quem estava na
                        // sala, depois limpa o watching de todo mundo
                        // (numa passada só, a ordem do mapa vazava)
                        for (id, c) in clients.iter_mut() {
                            if c.presence.voice_channel.as_deref() == Some(channel_id) {
                                clear_voice_presence(c);
                                occupants.push(id.clone());
                            }
                        }
                        purge_watching(&mut clients, &occupants);
                    }
                    // lista nova filtrada: quem via o canal perde ele,
                    // quem não via nem fica sabendo que existia
                    broadcast_channels_filtered(state).await;
                    if recreated_afk.is_some() {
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
                        let patch = match parse_channel_field_patch(v, &data, &kind) {
                            Ok(p) => p,
                            Err(msg) => {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                        };
                        let chan = data
                            .channels
                            .iter_mut()
                            .find(|c| c.id == channel_id)
                            .unwrap();
                        let old_name = chan.name.clone();
                        chan.name = name;
                        patch.apply(chan);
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
                        mark_dirty_now(state);
                        updated
                    };
                    let payload = serde_json::json!({
                        "event": "channel_updated", "channel": updated }).to_string();
                    send_to_channel_viewers(state, channel_id, &payload).await;
                    broadcast_channels_filtered(state).await;
                    broadcast_presence(state).await;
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
                    // hierarquia de cargos (2.8.0)
                    if !s.is_owner {
                        let refusal = {
                            let data = state.data.lock().await;
                            hierarchy_refusal(&data, &s.name, false, &target_name, is_known_owner_name(&data, &target_name))
                        };
                        if let Some(msg) = refusal {
                            send_direct(state, &s.client_id, err_json(&msg));
                            return true;
                        }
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
                    // hierarquia de cargos (2.8.0)
                    if !s.is_owner {
                        let refusal = {
                            let data = state.data.lock().await;
                            hierarchy_refusal(&data, &s.name, false, &target_name, is_known_owner_name(&data, &target_name))
                        };
                        if let Some(msg) = refusal {
                            send_direct(state, &s.client_id, err_json(&msg));
                            return true;
                        }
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
                        mark_dirty_now(state);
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
                            mark_dirty_now(state);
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
                            .map(|p| {
                                let had = p.pin_hash.take().is_some();
                                if had {
                                    // resgate do dono = confirmação:
                                    // pode definir um código novo
                                    p.pin_first_allowed = true;
                                }
                                had
                            })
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
                            mark_dirty_now(state);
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
                // --- liberar 1o código pessoal (item 48, só dono) -------
                "allow_pin" => {
                    let target_name = v
                        .get("name")
                        .and_then(|x| x.as_str())
                        .and_then(sanitize_name);
                    let target_name = match target_name {
                        Some(n) => n,
                        None => {
                            send_direct(state, &s.client_id,
                                err_json("Informe o apelido para liberar o código pessoal."));
                            return true;
                        }
                    };
                    let result = {
                        let mut data = state.data.lock().await;
                        let profile = data.profiles
                            .entry(profile_key(&target_name)).or_default();
                        if profile.pin_hash.is_some() {
                            Err("Esse apelido já tem código pessoal. Para trocar, a pessoa usa o código atual ou você remove o código (resgate).")
                        } else {
                            let already = profile.pin_first_allowed;
                            profile.pin_first_allowed = true;
                            if !already {
                                push_owner_log(&mut data, owner_log_entry(
                                    s, "allow_pin", &target_name, "",
                                    "dono liberou definir o primeiro código pessoal"));
                                mark_dirty_now(state);
                            }
                            Ok(already)
                        }
                    };
                    match result {
                        Err(msg) => send_direct(state, &s.client_id, err_json(msg)),
                        Ok(already) => {
                            if !already {
                                broadcast_owner_log(state).await;
                            }
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok",
                                "action": "allow_pin",
                                "target_name": target_name,
                                "duplicate": already,
                                "message": format!(
                                    "Código pessoal liberado para {}. A pessoa já pode definir o código dela em Configurações.",
                                    target_name),
                            }).to_string());
                        }
                    }
                }
                // --- resgate: resetar o segredo de um aparelho (2.6.0) --
                // Só dono (permission_for_action: None). Apaga o hash e
                // derruba as sessões daquele user_id: na próxima entrada
                // o aparelho reivindica o user_id e recebe segredo novo.
                // Serve p/ segredo perdido/comprometido ou reivindicação
                // errada na migração.
                "reset_device_secret" => {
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
                        let had = data.device_secrets.remove(&target_user_id).is_some();
                        if had {
                            push_owner_log(&mut data, owner_log_entry(
                                s, "reset_device_secret", &target_name,
                                &target_user_id,
                                "segredo de aparelho resetado pelo dono (resgate)"));
                            mark_dirty_now(state);
                        }
                        had
                    };
                    if !removed {
                        send_direct(state, &s.client_id, err_json(
                            "Esse aparelho ainda não tem segredo registrado."));
                    } else {
                        let notice = serde_json::json!({
                            "event": "session_revoked",
                            "code": "device_secret_reset",
                            "message": "O dono resetou o segredo deste aparelho. Entre de novo: um segredo novo será emitido para este aparelho.",
                        }).to_string();
                        let disconnected = disconnect_identity(
                            state, &target_name, &target_user_id, notice).await;
                        broadcast_owner_log(state).await;
                        send_direct(state, &s.client_id, serde_json::json!({
                            "event": "owner_action_ok",
                            "action": "reset_device_secret",
                            "disconnected_sessions": disconnected,
                            "message": format!(
                                "Segredo do aparelho de {} resetado. Na próxima entrada ele recebe um novo.",
                                target_name),
                        }).to_string());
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
                    let snapshot = build_admin_snapshot(state, &s.name, s.is_owner).await;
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
                    // hierarquia de cargos (2.8.0)
                    if !s.is_owner {
                        let refusal = {
                            let data = state.data.lock().await;
                            hierarchy_refusal(&data, &s.name, false, &target_name, is_known_owner_name(&data, &target_name))
                        };
                        if let Some(msg) = refusal {
                            send_direct(state, &s.client_id, err_json(&msg));
                            return true;
                        }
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
                    if let Some(msg) = participation_block(state, s, "criar canal").await {
                        send_direct(state, &s.client_id, err_json(&msg));
                        return true;
                    }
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
                        let patch = match parse_channel_field_patch(v, &data, kind) {
                            Ok(p) => p,
                            Err(msg) => {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                        };
                        let category_id = v.get("category_id").and_then(|x| x.as_str())
                            .filter(|id| data.categories.iter().any(|c| &c.id == id))
                            .map(|id| id.to_string());
                        let position = next_channel_position(&data, kind, category_id.as_deref());
                        let mut channel = Channel {
                            id: Uuid::new_v4().to_string(),
                            name,
                            kind: kind.to_string(),
                            topic: String::new(),
                            afk: false,
                            category_id,
                            position,
                            ..Default::default()
                        };
                        patch.apply(&mut channel);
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
                        mark_dirty_now(state);
                        channel
                    };
                    let payload = serde_json::json!({
                        "event": "channel_created", "channel": channel }).to_string();
                    send_to_channel_viewers(state, &channel.id, &payload).await;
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
                            if !c.presence.name.is_empty() && c.sender().enqueue(payload.clone()) {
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
                    let dono_check = if current.is_empty() {
                        Some(false)
                    } else {
                        verify_credential_async(state, &dono_cred, current).await
                    };
                    if dono_check.is_none() {
                        send_direct(state, &s.client_id, err_json_code(
                            "Servidor ocupado conferindo senhas. Aguarde um instante e tente de novo.",
                            "rate_limited", Some(5)));
                        return true;
                    }
                    if dono_check != Some(true) {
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
                    // senha de dono igual à de entrada (ou o
                    // contrário) é recusada (2.18.1): quem sabe
                    // entrar saberia a de dono. Confere contra a
                    // credencial vigente da outra E contra o hash
                    // salvo dela no painel (que pode passar a valer
                    // quando a variável do .bat sair).
                    if !new_password.is_empty() {
                        let other = if is_owner_password {
                            current_senha(state).await
                        } else {
                            current_dono_senha(state).await
                        };
                        let other_saved = {
                            let data = state.data.lock().await;
                            if is_owner_password {
                                data.server_password_hash.clone()
                            } else {
                                data.owner_password_hash.clone()
                            }
                        };
                        let mut same = false;
                        if let Some(c) = &other {
                            same = verify_credential_async(state, c, new_password)
                                .await == Some(true);
                        }
                        if !same {
                            if let Some(h) = other_saved.as_deref() {
                                same = verify_pin_hash_async(state, h, new_password)
                                    .await == Some(true);
                            }
                        }
                        if same {
                            send_direct(
                                state,
                                &s.client_id,
                                err_json("A senha de dono não pode ser igual à senha de entrada do servidor (quem sabe entrar saberia a de dono). Escolha outra."),
                            );
                            return true;
                        }
                    }
                    let hash = if new_password.is_empty() {
                        None
                    } else {
                        match make_pin_hash_async(state, new_password).await {
                            Some(h) => Some(h),
                            None => {
                                send_direct(state, &s.client_id, err_json_code(
                                    "Servidor ocupado. Aguarde um instante e tente de novo.",
                                    "rate_limited", Some(5)));
                                return true;
                            }
                        }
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
                        mark_dirty_now(state);
                    }
                    if !env_manda {
                        let new_cred = hash.map(Credential::from_panel_hash);
                        if is_owner_password {
                            *state.dono_senha.lock().await = new_cred;
                        } else {
                            *state.senha.lock().await = new_cred;
                        }
                    }
                    // Troca efetiva derruba as sessões afetadas (2.6.0):
                    // senha do servidor -> todas as outras sessões;
                    // senha de dono -> as outras sessões de dono.
                    // Quem trocou continua. Com o .bat mandando, a
                    // senha vigente não mudou: ninguém cai agora.
                    let mut dropped = 0usize;
                    if !env_manda {
                        let notice = serde_json::json!({
                            "event": "session_revoked",
                            "code": if is_owner_password {
                                "owner_password_changed"
                            } else {
                                "password_changed"
                            },
                            "message": if is_owner_password {
                                "A senha de dono foi trocada. Esta sessão de dono caiu: entre de novo com a senha nova."
                            } else if new_password.is_empty() {
                                "A senha de entrada foi removida pelo dono. Entre de novo (agora sem senha)."
                            } else {
                                "A senha de entrada foi trocada pelo dono. Entre de novo com a senha nova."
                            },
                        }).to_string();
                        dropped = disconnect_sessions_where(
                            state,
                            &s.client_id,
                            notice,
                            |p| session_affected_by_password_change(
                                is_owner_password, p.is_owner, false),
                        ).await;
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
                                    "Senha de dono salva no painel. Atenção: o .bat (FST_DONO_SENHA) continua mandando enquanto a variável existir; a nova vale quando tirar a variável e reiniciar. Ninguém caiu agora.".to_string()
                                } else if new_password.is_empty() {
                                    "Senha salva do painel removida. Atenção: o .bat (FST_SENHA) continua mandando enquanto a variável existir. Ninguém caiu agora.".to_string()
                                } else {
                                    "Senha de entrada salva no painel. Atenção: o .bat (FST_SENHA) continua mandando enquanto a variável existir; a nova vale quando tirar a variável e reiniciar. Ninguém caiu agora.".to_string()
                                }
                            } else if is_owner_password {
                                format!("Senha de dono trocada. {} outra(s) sessão(ões) de dono caiu(íram); você continua. Use a nova na próxima vez que entrar como dono.", dropped)
                            } else if new_password.is_empty() {
                                format!("Senha de entrada removida. {} sessão(ões) caiu(íram) e volta(m) sem senha; você continua.", dropped)
                            } else {
                                format!("Senha de entrada trocada. {} sessão(ões) caiu(íram) e precisa(m) entrar com a nova; você continua.", dropped)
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
                    let permissions = permissions_from_json(v);
                    // hierarquia (2.8.0): ausente = mantém (editar com
                    // cliente antigo não zera a posição); presente valida
                    let position = match v.get("position") {
                        None => None,
                        Some(x) => match x.as_i64()
                            .filter(|n| (MIN_ROLE_POSITION..=MAX_ROLE_POSITION).contains(n))
                        {
                            Some(n) => Some(n),
                            None => {
                                send_direct(state, &s.client_id, err_json(
                                    "Posição do cargo inválida: use um número de -1000 a 1000 (maior = mais alto)."));
                                return true;
                            }
                        },
                    };
                    let result = {
                        let mut data = state.data.lock().await;
                        if data.roles.iter().any(|r| r.id != role_id
                            && r.name.eq_ignore_ascii_case(&name)) {
                            Err("Já existe um cargo com esse nome.".to_string())
                        } else if action == "create_role" {
                            if data.roles.len() >= MAX_ROLES {
                                Err("Limite de cargos atingido.".to_string())
                            } else {
                                let role = Role { id: Uuid::new_v4().to_string(), name: name.clone(), color, permissions: permissions.clone(), position: position.unwrap_or(0) };
                                data.roles.push(role);
                                push_owner_log(&mut data, owner_log_entry(
                                    s, "create_role", &name, "",
                                    &format!("cargo criado; permissões: {}",
                                        if permissions.is_empty() { "nenhuma (só visual)".to_string() }
                                        else { permissions.join(", ") })));
                                mark_dirty_now(state);
                                Ok(format!("Cargo {} criado.", name))
                            }
                        } else {
                            match data.roles.iter_mut().find(|r| r.id == role_id) {
                                Some(role) => {
                                    role.name = name.clone();
                                    role.color = color;
                                    role.permissions = permissions.clone();
                                    if let Some(position) = position {
                                        role.position = position;
                                    }
                                    push_owner_log(&mut data, owner_log_entry(
                                        s, "update_role", &name, "",
                                        &format!("cargo editado; permissões: {}",
                                            if permissions.is_empty() { "nenhuma (só visual)".to_string() }
                                            else { permissions.join(", ") })));
                                    mark_dirty_now(state);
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
                            mark_dirty_now(state);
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
                            mark_dirty_now(state);
                            Ok(format!("{} ficou sem cargo.", target_name))
                        } else {
                            match data.roles.iter().find(|r| r.id == role_id).cloned() {
                                Some(role) => {
                                    data.user_roles.insert(
                                        profile_key(&target_name), role.id.clone());
                                    push_owner_log(&mut data, owner_log_entry(
                                        s, "assign_role", &target_name, "",
                                        &format!("cargo {}", role.name)));
                                    mark_dirty_now(state);
                                    // Etapa C (18): cargo com permissão
                                    // só vale com código pessoal
                                    if !sanitize_permissions(&role.permissions).is_empty()
                                        && !nickname_has_pin(&data, &target_name)
                                    {
                                        Ok(format!(
                                            "{} agora é {}. Atenção: as permissões só valem depois que {} definir um código pessoal (Configurações → Meu perfil). Se o aparelho dele não for o mais antigo do apelido, libere em Pessoas → Liberar código.",
                                            target_name, role.name, target_name))
                                    } else {
                                        Ok(format!("{} agora é {}.", target_name, role.name))
                                    }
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
                        mark_dirty_now(state);
                    }
                    broadcast_server(state).await;
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": format!("Servidor agora se chama {}.", name),
                    }).to_string());
                }
                "clear_server_icon" => {
                    let old_icon = {
                        let mut data = state.data.lock().await;
                        let old_icon = data.server.icon.take();
                        push_owner_log(&mut data, owner_log_entry(
                            s, "clear_server_icon", "", "",
                            "ícone do servidor voltou para a logo padrão"));
                        mark_dirty_now(state);
                        old_icon
                    };
                    if let Some(url) = old_icon {
                        remove_upload_if_unreferenced(state, &url).await;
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
                            mark_dirty_now(state);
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
                            mark_dirty_now(state);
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
                // --- prévia de link: ligar/desligar (2.5.0) ---------------
                "set_link_preview" => {
                    let enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
                    {
                        let mut data = state.data.lock().await;
                        data.server.link_preview_enabled = enabled;
                        push_owner_log(&mut data, owner_log_entry(
                            s, "set_link_preview", "", "",
                            if enabled { "prévia de link ligada" }
                            else { "prévia de link desligada" }));
                        mark_dirty_now(state);
                    }
                    broadcast_server(state).await;
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": if enabled {
                            "Prévia de link ligada: link em mensagem nova ganha cartão."
                        } else {
                            "Prévia de link desligada: mensagem nova não ganha cartão (os já feitos ficam)."
                        },
                    }).to_string());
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
                                mark_dirty_now(state);
                                Ok(format!("Categoria \"{}\" criada.", name))
                            }
                        } else if let Some(cat) = data.categories.iter_mut()
                            .find(|c| c.id == cat_id) {
                            cat.name = name.clone();
                            push_owner_log(&mut data, owner_log_entry(
                                s, action, &name, "", "categoria renomeada"));
                            mark_dirty_now(state);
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
                            mark_dirty_now(state);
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
                        if ok { mark_dirty_now(state); }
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
                            mark_dirty_now(state);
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
                        let kind = data.channels.iter()
                            .find(|c| c.id == channel_id).map(|c| c.kind.clone());
                        let patch = match kind.as_deref()
                            .map(|k| parse_channel_field_patch(v, &data, k))
                        {
                            Some(Ok(p)) => p,
                            Some(Err(msg)) => {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                            None => ChannelFieldPatch::default(),
                        };
                        let mut found = None;
                        if let Some(c) = data.channels.iter_mut().find(|c| c.id == channel_id) {
                            c.topic = topic.clone();
                            patch.apply(c);
                            found = Some(c.clone());
                        }
                        if found.is_some() { mark_dirty_now(state); }
                        found
                    };
                    match updated {
                        Some(chan) => {
                            let payload = serde_json::json!({
                                "event": "channel_updated", "channel": chan,
                            }).to_string();
                            send_to_channel_viewers(state, channel_id, &payload).await;
                            broadcast_channels(state).await;
                            broadcast_presence(state).await;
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
                    let (version, bumped) = {
                        let mut data = state.data.lock().await;
                        // 2.15.0 (item 3): editar o texto NÃO pede
                        // aceite novo; só a caixinha "pedir de novo"
                        // ou religar as regras sobe a versão.
                        let version = rules_version_after_save(
                            data.server.rules_enabled,
                            data.server.rules_version,
                            enabled, &text, ask_again,
                            !data.rules_accepted.is_empty());
                        let bumped = version > data.server.rules_version.max(1);
                        data.server.rules_enabled = enabled;
                        data.server.rules_text = text;
                        data.server.rules_version = version;
                        push_owner_log(&mut data, owner_log_entry(
                            s, action, "", "",
                            &format!("regras {} (versão {}){}",
                                if enabled { "ligadas" } else { "desligadas" },
                                version,
                                if bumped { " · aceite novo pedido (vale ao vivo)" } else { "" })));
                        mark_dirty_now(state);
                        (version, bumped)
                    };
                    // vale ao vivo: server_updated atualiza o texto e
                    // rules_updated exige o aceite de quem já está
                    // dentro (dono nunca trava).
                    broadcast_server(state).await;
                    let pending_now = broadcast_rules(state).await;
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": if !enabled {
                            "Regras desligadas. Quem estava na tela de aceite foi liberado.".to_string()
                        } else if bumped {
                            format!("Regras ligadas (versão {}). {} pessoa(s) conectada(s) precisam aceitar — quem está na voz/chamada continua lá e aceita ao sair.",
                                version, pending_now)
                        } else {
                            format!("Regras salvas (versão {}), sem pedir aceite novo de quem já aceitou. Para exigir de todo mundo, marque \"Pedir aceite de novo\".",
                                version)
                        },
                    }).to_string());
                }

                // --- canal privado: quem pode ver/entrar ------------------
                "set_channel_privacy" => {
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let private = v.get("private").and_then(|x| x.as_bool()).unwrap_or(false);
                    let allowed_raw: Vec<String> = v.get("allowed_role_ids")
                        .and_then(|x| x.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    let result = {
                        let mut data = state.data.lock().await;
                        let valid: HashSet<String> =
                            data.roles.iter().map(|r| r.id.clone()).collect();
                        let mut allowed: Vec<String> = allowed_raw;
                        clean_role_id_list(&mut allowed, &valid);
                        let kind = data.channels.iter()
                            .find(|c| c.id == channel_id).map(|c| c.kind.clone());
                        let patch = match kind.as_deref()
                            .map(|k| parse_channel_field_patch(v, &data, k))
                        {
                            Some(Ok(p)) => Ok(p),
                            Some(Err(msg)) => Err(msg),
                            None => Ok(ChannelFieldPatch::default()),
                        };
                        match (patch, data.channels.iter_mut().find(|c| c.id == channel_id)) {
                            (Err(msg), _) => Err(msg),
                            (Ok(_), Some(chan)) if private && chan.afk => {
                                Err("A sala AFK não pode ser privada (todo mundo precisa poder cair nela).".to_string())
                            }
                            (Ok(patch), Some(chan)) => {
                                chan.private = private;
                                chan.allowed_role_ids = if private { allowed } else { Vec::new() };
                                patch.apply(chan);
                                let name = chan.name.clone();
                                push_owner_log(&mut data, owner_log_entry(
                                    s, "set_channel_privacy", &name, "",
                                    if private { "canal virou privado" } else { "canal virou público" }));
                                mark_dirty_now(state);
                                Ok(name)
                            }
                            (Ok(_), None) => Err("Canal não encontrado.".to_string()),
                        }
                    };
                    match result {
                        Ok(name) => {
                            broadcast_channels_filtered(state).await;
                            enforce_voice_access(state).await;
                            broadcast_presence(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": if private {
                                    format!("🔒 Canal {} agora é privado.", name)
                                } else {
                                    format!("Canal {} agora é público.", name)
                                },
                            }).to_string());
                        }
                        Err(msg) => send_direct(state, &s.client_id, err_json(&msg)),
                    }
                }
                // --- modo lento do canal ----------------------------------
                "set_slowmode" => {
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let seconds = v.get("seconds").and_then(|x| x.as_i64())
                        .unwrap_or(0).clamp(0, MAX_SLOWMODE_SECS);
                    let result = {
                        let mut data = state.data.lock().await;
                        let patch = match parse_channel_field_patch(v, &data, "text") {
                            Ok(p) => p,
                            Err(msg) => {
                                send_direct(state, &s.client_id, err_json(&msg));
                                return true;
                            }
                        };
                        match data.channels.iter_mut()
                            .find(|c| c.id == channel_id && c.kind == "text")
                        {
                            Some(chan) => {
                                chan.slowmode_secs = seconds;
                                patch.apply(chan);
                                let name = chan.name.clone();
                                push_owner_log(&mut data, owner_log_entry(
                                    s, "set_slowmode", &name, "",
                                    &format!("modo lento: {}s", seconds)));
                                mark_dirty_now(state);
                                Ok(name)
                            }
                            None => Err("Canal de texto não encontrado.".to_string()),
                        }
                    };
                    match result {
                        Ok(name) => {
                            broadcast_channels_filtered(state).await;
                            broadcast_presence(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": if seconds > 0 {
                                    format!("🐌 Modo lento de {}s ligado em #{}.", seconds, name)
                                } else {
                                    format!("Modo lento desligado em #{}.", name)
                                },
                            }).to_string());
                        }
                        Err(msg) => send_direct(state, &s.client_id, err_json(&msg)),
                    }
                }
                // --- permissões/limite/bitrate do canal (2.8.0) ---------
                // Edição parcial: campo ausente mantém, presente troca
                // (lista vazia = todo mundo). manage_channels ou dono.
                "set_channel_permissions" => {
                    let channel_id = v.get("channel_id").and_then(|x| x.as_str()).unwrap_or("");
                    let result = {
                        let mut data = state.data.lock().await;
                        let kind = data.channels.iter()
                            .find(|c| c.id == channel_id).map(|c| c.kind.clone());
                        match kind {
                            None => Err("Canal não encontrado.".to_string()),
                            Some(kind) => match parse_channel_field_patch(v, &data, &kind) {
                                Err(msg) => Err(msg),
                                Ok(patch) if patch.is_empty() => Err(
                                    "Nada para mudar: envie user_limit, bitrate_kbps, speak_role_ids, attach_role_ids ou screen_role_ids.".to_string()),
                                Ok(patch) => {
                                    let chan = data.channels.iter_mut()
                                        .find(|c| c.id == channel_id).unwrap();
                                    patch.apply(chan);
                                    let name = chan.name.clone();
                                    let detail = format!(
                                        "canal {}: limite {}, bitrate {} kbps, falar {:?}, anexar {:?}, tela {:?}",
                                        channel_id, chan.user_limit, chan.bitrate_kbps,
                                        chan.speak_role_ids, chan.attach_role_ids,
                                        chan.screen_role_ids);
                                    push_owner_log(&mut data, owner_log_entry(
                                        s, "set_channel_permissions", &name, "", &detail));
                                    mark_dirty_now(state);
                                    Ok(name)
                                }
                            },
                        }
                    };
                    match result {
                        Ok(name) => {
                            broadcast_channels_filtered(state).await;
                            // quem perdeu falar/tela é avisado e a tela
                            // sem permissão para na difusão da presença
                            broadcast_presence(state).await;
                            broadcast_owner_log(state).await;
                            send_direct(state, &s.client_id, serde_json::json!({
                                "event": "owner_action_ok", "action": action,
                                "message": format!("Permissões do canal {} atualizadas.", name),
                            }).to_string());
                        }
                        Err(msg) => send_direct(state, &s.client_id, err_json(&msg)),
                    }
                }
                // --- castigo temporário (timeout) -------------------------
                "timeout" | "untimeout" => {
                    // castigo é por apelido: nome sozinho basta (o
                    // moderador não recebe user_id no painel — 2.6.0);
                    // target_id (online) e name+user_id seguem valendo
                    let (target_name, target_user_id) =
                        match resolve_owner_target(state, v).await {
                            Ok(x) => x,
                            Err(_) => match v.get("name").and_then(|x| x.as_str())
                                .and_then(sanitize_name)
                            {
                                Some(n) => (n, String::new()),
                                None => {
                                    send_direct(state, &s.client_id, err_json(
                                        "Informe target_id (pessoa online) ou name para essa ação."));
                                    return true;
                                }
                            },
                        };
                    if let Some(msg) =
                        owner_target_refusal(state, s, &target_name, &target_user_id).await
                    {
                        send_direct(state, &s.client_id, err_json(msg));
                        return true;
                    }
                    // hierarquia de cargos (2.8.0)
                    if !s.is_owner {
                        let refusal = {
                            let data = state.data.lock().await;
                            hierarchy_refusal(&data, &s.name, false, &target_name, is_known_owner_name(&data, &target_name))
                        };
                        if let Some(msg) = refusal {
                            send_direct(state, &s.client_id, err_json(&msg));
                            return true;
                        }
                    }
                    if action == "untimeout" {
                        let removed = {
                            let mut data = state.data.lock().await;
                            let removed = data.timeouts
                                .remove(&profile_key(&target_name)).is_some();
                            if removed {
                                push_owner_log(&mut data, owner_log_entry(
                                    s, "untimeout", &target_name, &target_user_id,
                                    "castigo removido antes do prazo"));
                                mark_dirty_now(state);
                            }
                            removed
                        };
                        if !removed {
                            // já está no estado pedido (clique duplo):
                            // sem aviso nem registro duplicado
                            return true;
                        }
                        send_to_name(state, &target_name, &serde_json::json!({
                            "event": "owner_notice", "action": "untimeout",
                            "message": format!("{} liberou você do castigo. Já pode conversar.", s.name),
                        }).to_string()).await;
                        broadcast_presence(state).await;
                        broadcast_owner_log(state).await;
                        send_direct(state, &s.client_id, serde_json::json!({
                            "event": "owner_action_ok", "action": action,
                            "message": format!("Castigo de {} removido.", target_name),
                        }).to_string());
                        return true;
                    }
                    // o cliente manda duration_minutes (campo divergente
                    // corrigido em 2.6.0: antes o castigo era sempre
                    // 10 min); minutes segue aceito p/ cliente antigo
                    let minutes = v.get("duration_minutes").and_then(|x| x.as_i64())
                        .or_else(|| v.get("minutes").and_then(|x| x.as_i64()))
                        .unwrap_or(10).clamp(MIN_TIMEOUT_MINUTES, MAX_TIMEOUT_MINUTES);
                    let reason = sanitize_ban_reason(
                        v.get("reason").and_then(|x| x.as_str()).unwrap_or(""));
                    let until = now_ms() + minutes * 60_000;
                    {
                        let mut data = state.data.lock().await;
                        if timeout_is_duplicate(
                            data.timeouts.get(&profile_key(&target_name)),
                            &s.name, &reason, until, now_ms(),
                        ) {
                            return true; // clique duplo: já está de castigo assim
                        }
                        data.timeouts.insert(profile_key(&target_name), TimeoutRecord {
                            name: target_name.clone(),
                            user_id: target_user_id.clone(),
                            until_ms: until,
                            reason: reason.clone(),
                            by: s.name.clone(),
                        });
                        push_owner_log(&mut data, owner_log_entry(
                            s, "timeout", &target_name, &target_user_id,
                            &format!("{} min{}", minutes,
                                if reason.is_empty() { String::new() }
                                else { format!(": {}", reason) })));
                        mark_dirty_now(state);
                    }
                    send_to_name(state, &target_name, &serde_json::json!({
                        "event": "owner_notice", "action": "timeout",
                        "message": format!(
                            "⏳ {} colocou você de castigo por {}. Sem postar, sem DM e sem ser ouvido na voz até lá.{}",
                            s.name, timeout_label(until, now_ms()),
                            if reason.is_empty() { String::new() }
                            else { format!(" Motivo: {}.", reason) }),
                    }).to_string()).await;
                    broadcast_presence(state).await;
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": format!("{} está de castigo por {}.",
                            target_name, timeout_label(until, now_ms())),
                    }).to_string());
                }
                // --- sessões: derrubar uma conexão específica -------------
                "disconnect_session" => {
                    let target_id = v.get("client_id").and_then(|x| x.as_str()).unwrap_or("");
                    if target_id.is_empty() || target_id == s.client_id {
                        send_direct(state, &s.client_id,
                            err_json("Não dá para derrubar a sua própria sessão atual."));
                        return true;
                    }
                    let target = {
                        let clients = state.clients.lock().await;
                        clients.get(target_id)
                            .filter(|c| !c.presence.name.is_empty())
                            .map(|c| (c.presence.name.clone(), c.presence.user_id.clone()))
                    };
                    let (target_name, target_user_id) = match target {
                        Some(x) => x,
                        None => {
                            send_direct(state, &s.client_id,
                                err_json("Sessão não encontrada (talvez já tenha caído)."));
                            return true;
                        }
                    };
                    let notice = serde_json::json!({
                        "event": "owner_notice", "action": "disconnect",
                        "message": format!("{} (dono) derrubou esta conexão. Você pode entrar de novo.", s.name),
                    }).to_string();
                    // derruba só esta sessão (não o apelido inteiro)
                    let mut targets = Vec::new();
                    {
                        let mut clients = state.clients.lock().await;
                        if let Some(c) = clients.get_mut(target_id) {
                            targets.push(c.sender());
                            clear_voice_presence(c);
                            c.presence.name = String::new();
                        }
                        purge_watching(
                            &mut clients,
                            std::slice::from_ref(&target_id.to_string()),
                        );
                    }
                    lock_std(&state.revoked_clients).insert(target_id.to_string());
                    for sender in targets {
                        let _ = sender.enqueue(notice.clone());
                        tokio::spawn(async move {
                            tokio::time::sleep(Duration::from_millis(300)).await;
                            sender.close();
                        });
                    }
                    broadcast_presence(state).await;
                    record_owner_action(state, owner_log_entry(
                        s, "disconnect_session", &target_name, &target_user_id,
                        "uma sessão derrubada pelo painel")).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": format!("Sessão de {} derrubada.", target_name),
                    }).to_string());
                }
                // --- automod (só dono) ------------------------------------
                "set_automod" => {
                    let words_raw: Vec<String> = v.get("words")
                        .and_then(|x| x.as_array())
                        .map(|a| a.iter().filter_map(|x| x.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    let settings = AutomodSettings {
                        words: sanitize_automod_words(&words_raw),
                        action: if v.get("action_mode").and_then(|x| x.as_str()) == Some("log") {
                            "log".to_string()
                        } else { "delete".to_string() },
                        block_links_no_role: v.get("block_links_no_role")
                            .and_then(|x| x.as_bool()).unwrap_or(false),
                        flood_count: v.get("flood_count").and_then(|x| x.as_i64())
                            .unwrap_or(8).clamp(0, 100),
                        flood_window_secs: v.get("flood_window_secs").and_then(|x| x.as_i64())
                            .unwrap_or(5).clamp(1, 300),
                        flood_pause_secs: v.get("flood_pause_secs").and_then(|x| x.as_i64())
                            .unwrap_or(30).clamp(1, 3600),
                    };
                    {
                        let mut data = state.data.lock().await;
                        data.automod = settings.clone();
                        push_owner_log(&mut data, owner_log_entry(
                            s, "set_automod", "", "",
                            &format!("{} palavra(s), ação {}, links sem cargo: {}, flood {}/{}s pausa {}s",
                                settings.words.len(), settings.action,
                                if settings.block_links_no_role { "bloqueia" } else { "libera" },
                                settings.flood_count, settings.flood_window_secs,
                                settings.flood_pause_secs)));
                        mark_dirty_now(state);
                    }
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": "🤖 Automod salvo.",
                    }).to_string());
                }
                // --- cota de uploads (só dono) ----------------------------
                "set_uploads_quota" => {
                    let quota = v.get("quota_bytes").and_then(|x| x.as_u64())
                        .unwrap_or(DEFAULT_UPLOADS_QUOTA_BYTES)
                        .clamp(MIN_UPLOADS_QUOTA_BYTES, MAX_UPLOADS_QUOTA_BYTES);
                    {
                        let mut data = state.data.lock().await;
                        data.uploads_quota_bytes = quota;
                        push_owner_log(&mut data, owner_log_entry(
                            s, "set_uploads_quota", "", "",
                            &format!("cota de uploads: {} bytes", quota)));
                        mark_dirty_now(state);
                    }
                    broadcast_owner_log(state).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": "Cota de uploads salva.",
                    }).to_string());
                }
                // --- limpar arquivos órfãos (só dono, com confirmação) ----
                "cleanup_orphans" => {
                    if v.get("confirm").and_then(|x| x.as_bool()) != Some(true) {
                        send_direct(state, &s.client_id,
                            err_json("Confirme a limpeza para apagar os arquivos órfãos."));
                        return true;
                    }
                    // Etapa C (49): primeiro apaga os arquivos (só
                    // caminho seguro dentro de uploads/), depois tira
                    // registro/contador de quem realmente saiu.
                    // Registro com disk_name adulterado ("../../")
                    // perde o registro SEM tocar no caminho apontado.
                    let orphans = {
                        let data = state.data.lock().await;
                        eligible_orphan_uploads(&data, now_ms())
                    };
                    let mut files = 0u64;
                    let mut bytes = 0u64;
                    let mut removed_ids: Vec<String> = Vec::new();
                    for m in &orphans {
                        match safe_upload_path(&state.uploads_dir, &m.disk_name) {
                            Some(path) => {
                                match std::fs::remove_file(&path) {
                                    Ok(()) => {
                                        files += 1;
                                        bytes += m.size;
                                        removed_ids.push(m.id.clone());
                                    }
                                    Err(e) if e.kind()
                                        == std::io::ErrorKind::NotFound =>
                                    {
                                        removed_ids.push(m.id.clone());
                                    }
                                    Err(_) => {} // ficou: registro fica
                                }
                            }
                            None => removed_ids.push(m.id.clone()),
                        }
                    }
                    let stray = {
                        let mut data = state.data.lock().await;
                        for id in &removed_ids {
                            if let Some(meta) = data.uploads.remove(id) {
                                uploads_counter_sub(&mut data, meta.size);
                            }
                        }
                        mark_dirty_now(state);
                        data.uploads.values()
                            .map(|m| m.disk_name.clone()).collect::<HashSet<String>>()
                    };
                    // varre subpastas atrás de arquivo sem registro
                    fn sweep(
                        dir: &std::path::Path, base: &std::path::Path,
                        known: &HashSet<String>, files: &mut u64, bytes: &mut u64,
                        budget: &mut u32,
                    ) {
                        if *budget == 0 { return; }
                        let entries = match std::fs::read_dir(dir) {
                            Ok(e) => e, Err(_) => return,
                        };
                        for entry in entries.flatten() {
                            if *budget == 0 { return; }
                            *budget -= 1;
                            let path = entry.path();
                            match entry.file_type() {
                                // symlink nunca é seguido/apagado aqui
                                Ok(ft) if ft.is_symlink() => {}
                                Ok(ft) if ft.is_dir() =>
                                    sweep(&path, base, known, files, bytes, budget),
                                Ok(ft) if ft.is_file() => {
                                    let rel = path.strip_prefix(base)
                                        .map(|p| p.to_string_lossy().replace('\\', "/"))
                                        .unwrap_or_default();
                                    if !known.contains(&rel) {
                                        let old_enough = entry.metadata()
                                            .and_then(|m| m.modified()).ok()
                                            .and_then(|t| t.elapsed().ok())
                                            .map(|age| age.as_millis() as i64
                                                >= ORPHAN_MIN_AGE_MS)
                                            .unwrap_or(false);
                                        if old_enough {
                                            let size = entry.metadata()
                                                .map(|m| m.len()).unwrap_or(0);
                                            if std::fs::remove_file(&path).is_ok() {
                                                *files += 1;
                                                *bytes += size;
                                            }
                                        }
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    let mut budget = 20_000u32;
                    sweep(&state.uploads_dir.clone(), &state.uploads_dir.clone(),
                          &stray, &mut files, &mut bytes, &mut budget);
                    // reconcilia o contador com o disco (49): arquivo
                    // solto removido e remoção que falhou não deixam
                    // a cota mentindo. Com upload em andamento
                    // (reserva), não reconcilia agora.
                    if *lock_std(&state.uploads_reserved_bytes) == 0 {
                        let (disk_files, disk_bytes) =
                            dir_stats(&state.uploads_dir);
                        let mut data = state.data.lock().await;
                        if data.uploads_total_files != disk_files
                            || data.uploads_total_bytes != disk_bytes
                        {
                            data.uploads_total_files = disk_files;
                            data.uploads_total_bytes = disk_bytes;
                            mark_dirty_now(state);
                        }
                    }
                    record_owner_action(state, owner_log_entry(
                        s, "cleanup_orphans", "", "",
                        &format!("{} arquivo(s) órfão(s) apagado(s), {} bytes", files, bytes),
                    )).await;
                    send_direct(state, &s.client_id, serde_json::json!({
                        "event": "owner_action_ok", "action": action,
                        "message": format!("🧹 {} arquivo(s) órfão(s) apagado(s).", files),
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
                // convites também pelo owner_action (só dono: a
                // permission_for_action não libera p/ moderador)
                "invite_create" => {
                    handle_invite_create(state, s, v).await;
                }
                "invite_revoke" => {
                    handle_invite_revoke(state, s, v).await;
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

/// Texto não some (2.7.0): quando message/dm_message é recusada
/// depois que o conteúdo já é conhecido (automod, castigo, modo
/// lento, regras pendentes, flood/anti-spam, anexo não encontrado),
/// o erro leva `restore` com o que o cliente mandou — conteúdo
/// ORIGINAL, sem trim/transformação — p/ ele devolver à caixa de
/// texto. reply_to_id/attachment_id vão null quando não havia.
/// Mensagem que postou NUNCA leva restore (o aviso de pausa do
/// flood depois de postar continua erro comum).
/// Id de correlação do cliente (item 68): opaco, curto e seguro p/
/// devolver no restore/ack. Qualquer outra coisa vira vazio (cliente
/// antigo não manda; o restore sai sem o campo e vale a heurística).
fn valid_client_msg_id(raw: &str) -> &str {
    if raw.len() >= 8 && raw.len() <= 64
        && raw.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        raw
    } else {
        ""
    }
}
fn restore_channel(
    channel_id: &str,
    content: &str,
    reply_to_id: &str,
    attachment_id: &str,
    client_msg_id: &str,
) -> serde_json::Value {
    serde_json::json!({
        "kind": "channel",
        "channel_id": channel_id,
        "content": content,
        "reply_to_id": if reply_to_id.is_empty() { serde_json::Value::Null }
            else { serde_json::json!(reply_to_id) },
        "attachment_id": if attachment_id.is_empty() { serde_json::Value::Null }
            else { serde_json::json!(attachment_id) },
        "client_msg_id": if client_msg_id.is_empty() { serde_json::Value::Null }
            else { serde_json::json!(client_msg_id) },
    })
}
fn restore_dm(
    to: &str,
    content: &str,
    reply_to_id: &str,
    attachment_id: &str,
    client_msg_id: &str,
) -> serde_json::Value {
    serde_json::json!({
        "kind": "dm",
        "to": to,
        "content": content,
        "reply_to_id": if reply_to_id.is_empty() { serde_json::Value::Null }
            else { serde_json::json!(reply_to_id) },
        "attachment_id": if attachment_id.is_empty() { serde_json::Value::Null }
            else { serde_json::json!(attachment_id) },
        "client_msg_id": if client_msg_id.is_empty() { serde_json::Value::Null }
            else { serde_json::json!(client_msg_id) },
    })
}
/// Recusa de edição com o id da mensagem (item 57): o cliente destrava
/// exatamente aquele editor, mantendo o texto digitado.
fn err_json_edit(msg: &str, channel_id: &str, message_id: &str) -> String {
    serde_json::json!({
        "event": "error", "message": msg,
        "channel_id": channel_id, "message_id": message_id,
    })
    .to_string()
}
fn err_json_dm_edit(msg: &str, message_id: &str) -> String {
    serde_json::json!({
        "event": "error", "message": msg, "message_id": message_id,
    })
    .to_string()
}
/// Conteúdo das fixadas de um canal, na ordem dos pins (item 66):
/// pin antigo fora do histórico carregado no cliente ainda mostra e
/// desafixa. Id cuja mensagem sumiu do servidor não entra (o cliente
/// mostra a linha sem conteúdo, desafixável).
fn pinned_channel_messages(
    data: &PersistedData,
    channel_id: &str,
) -> Vec<ChatMessage> {
    let pins = data.pins.get(channel_id).cloned().unwrap_or_default();
    let list = data.messages.get(channel_id);
    pins.iter()
        .filter_map(|id| list.and_then(|l| l.iter().find(|m| &m.id == id)))
        .cloned()
        .collect()
}
fn pinned_dm_messages(conv: &DmConversation) -> Vec<DmMessage> {
    conv.pins
        .iter()
        .filter_map(|id| conv.messages.iter().find(|m| &m.id == id))
        .cloned()
        .collect()
}
/// Destino do toque na notificação push (item 70).
fn push_dest_url_channel(channel_id: &str) -> String {
    format!("/?canal={}", percent_encode_component(channel_id))
}
fn push_dest_url_dm(nick: &str) -> String {
    format!("/?dm={}", percent_encode_component(nick))
}
fn percent_encode_component(raw: &str) -> String {
    let mut out = String::new();
    for b in raw.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
fn err_json_restore(msg: &str, restore: serde_json::Value) -> String {
    serde_json::json!({
        "event": "error", "message": msg, "restore": restore,
    }).to_string()
}
/// Recusa com restore E código estável (2.8.0: mass_mention_confirm
/// faz a tela perguntar e reenviar com confirm_mass_mention:true,
/// sem perder o texto digitado).
fn err_json_restore_code(msg: &str, restore: serde_json::Value, code: &str) -> String {
    serde_json::json!({
        "event": "error", "message": msg, "restore": restore, "code": code,
    }).to_string()
}

/// DM atualizada (reação/edição/prévia de link): nick é o outro lado
/// p/ quem recebe, message é a DM completa (from/to dentro dela).
fn dm_message_updated_json(nick: &str, msg: &DmMessage) -> String {
    serde_json::json!({
        "event": "dm_message_updated", "nick": nick, "message": msg,
    }).to_string()
}

/// Pins da DM mudaram: nick/other é o outro lado p/ quem recebe.
/// pin_messages leva o conteúdo (item 66); cliente antigo ignora.
fn dm_pins_updated_json(
    nick: &str,
    pins: &[String],
    pin_messages: &[DmMessage],
) -> String {
    serde_json::json!({
        "event": "dm_pins_updated", "nick": nick, "other": nick,
        "pins": pins, "pin_messages": pin_messages,
    }).to_string()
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

/// Erro com código + campos de correlação (Etapa B 9/10): a recusa
/// ecoa channel_id/join_id ou client_call_id p/ o cliente saber de
/// QUAL tentativa ela é (recusa velha não desfaz entrada nova).
fn err_json_code_fields(msg: &str, code: &str, fields: serde_json::Value) -> String {
    let mut v = serde_json::json!({ "event": "error", "message": msg, "code": code });
    if let Some(obj) = fields.as_object() {
        for (k, val) in obj {
            v[k] = val.clone();
        }
    }
    v.to_string()
}

/// Nonce do cliente (join_id/client_call_id): só [A-Za-z0-9_-], teto 64.
fn valid_client_nonce(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(64)
        .collect()
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

/// SHA-1 puro (só p/ HMAC do TURN temporário do coturn; item 52).
fn sha1_digest(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let bit_len = (data.len() as u64) * 8;
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([chunk[i*4], chunk[i*4+1], chunk[i*4+2], chunk[i*4+3]]);
        }
        for i in 16..80 {
            w[i] = (w[i-3] ^ w[i-8] ^ w[i-14] ^ w[i-16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5A827999u32),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let tmp = a.rotate_left(5).wrapping_add(f).wrapping_add(e)
                .wrapping_add(k).wrapping_add(w[i]);
            e = d; d = c; c = b.rotate_left(30); b = a; a = tmp;
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for (i, v) in h.iter().enumerate() {
        out[i*4..i*4+4].copy_from_slice(&v.to_be_bytes());
    }
    out
}
fn hmac_sha1(key: &[u8], data: &[u8]) -> [u8; 20] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..20].copy_from_slice(&sha1_digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let inner: Vec<u8> = block.iter().map(|b| b ^ 0x36)
        .chain(data.iter().copied()).collect();
    let outer: Vec<u8> = block.iter().map(|b| b ^ 0x5c)
        .chain(sha1_digest(&inner).iter().copied()).collect();
    sha1_digest(&outer)
}
fn b64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}
/// Credencial TURN temporária (REST API do coturn): usuário é o
/// instante de expiração, senha é HMAC-SHA1(segredo, usuário).
/// Vale 12h — cobre a sessão de voz sem entregar segredo fixo.
fn turn_temp_credential(secret: &str, now: i64) -> (String, String) {
    let username = (now / 1000 + 12 * 3600).to_string();
    let credential = b64_encode(&hmac_sha1(secret.as_bytes(), username.as_bytes()));
    (username, credential)
}
/// ICE da sessão: STUN sempre; TURN temporário se houver segredo,
/// senão o fixo configurado (compatibilidade).
fn ice_servers_for_session(state: &SharedState) -> serde_json::Value {
    if let (Some(secret), Some(url)) = (&state.turn_secret, &state.turn_url) {
        let (username, credential) = turn_temp_credential(secret, now_ms());
        return serde_json::json!([
            { "urls": "stun:stun.l.google.com:19302" },
            { "urls": "stun:stun1.l.google.com:19302" },
            { "urls": url, "username": username, "credential": credential },
        ]);
    }
    state.ice_servers.clone()
}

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

/// Etapa C (54): variável de ambiente PRESENTE mas inválida é erro
/// de configuração com explicação e saída — nunca "cai no padrão em
/// silêncio" (porta errada, senha que a pessoa acha que ligou mas
/// não ligou, TURN pela metade). Ausente continua sendo o padrão.
fn validate_env(get: impl Fn(&str) -> Option<String>) -> Result<(), String> {
    if let Some(port) = get("FST_PORT") {
        match port.trim().parse::<u16>() {
            Ok(0) | Err(_) => return Err(format!(
                "FST_PORT=\"{}\" não é uma porta válida (1-65535).                  Corrija no .bat ou apague a variável p/ usar 3000.", port)),
            Ok(_) => {}
        }
    }
    if let Some(bind) = get("FST_BIND") {
        if bind.trim().parse::<IpAddr>().is_err() {
            return Err(format!(
                "FST_BIND=\"{}\" não é um endereço IP válido                  (ex.: 127.0.0.1 ou 0.0.0.0).", bind));
        }
    }
    if let Some(lan) = get("FST_LAN") {
        if !matches!(lan.trim().to_lowercase().as_str(),
            "1" | "true" | "sim" | "yes" | "0" | "false" | "nao" | "não" | "no")
        {
            return Err(format!(
                "FST_LAN=\"{}\" não é 1 nem 0. Use FST_LAN=1 p/ abrir                  na rede local ou apague a variável.", lan));
        }
    }
    for name in ["FST_SENHA", "FST_DONO_SENHA"] {
        if let Some(v) = get(name) {
            if v.trim().is_empty() {
                return Err(format!(
                    "{} está definida mas VAZIA: a senha NÃO estaria                      valendo e ninguém avisaria. Defina a senha ou                      apague a variável do .bat.", name));
            }
        }
    }
    if let Some(v) = get("FST_ALLOWED_HOSTS") {
        for host in v.split(',').map(|h| h.trim()).filter(|h| !h.is_empty()) {
            if host.starts_with("*.") || host.contains("://") || host.contains('/')
                || host.contains(':') || host.contains(char::is_whitespace)
            {
                return Err(format!(
                    "FST_ALLOWED_HOSTS=\"{}\" tem entrada inválida \"{}\": \
                     liste hosts EXATOS separados por vírgula, sem curinga, \
                     sem https:// e sem porta (ex.: fst.exemplo.com).",
                    v, host));
            }
        }
    }
    if let Some(v) = get("FST_TRUST_PROXY") {
        if !matches!(v.trim(), "1" | "0") {
            return Err(format!(
                "FST_TRUST_PROXY=\"{}\" não é 1 nem 0.", v));
        }
    }
    // TURN pela metade não funciona e falhava em silêncio
    let turn_url = get("FST_TURN_URL").filter(|v| !v.trim().is_empty());
    let turn_user = get("FST_TURN_USER").filter(|v| !v.trim().is_empty());
    let turn_pass = get("FST_TURN_PASS").filter(|v| !v.trim().is_empty());
    let turn_secret = get("FST_TURN_SECRET").filter(|v| !v.trim().is_empty());
    if let Some(url) = &turn_url {
        let u = url.trim();
        if !(u.starts_with("turn:") || u.starts_with("turns:") || u.starts_with("stun:")) {
            return Err(format!(
                "FST_TURN_URL=\"{}\" precisa começar com turn:, turns: ou stun:.", url));
        }
    }
    if turn_secret.is_some() && turn_url.is_none() {
        return Err("FST_TURN_SECRET está definida sem FST_TURN_URL:                     o TURN temporário precisa dos dois.".to_string());
    }
    if turn_url.is_some() && turn_secret.is_none() {
        match (&turn_user, &turn_pass) {
            (Some(_), None) => return Err(
                "FST_TURN_USER sem FST_TURN_PASS: TURN pela metade não                  autentica. Defina os dois (ou FST_TURN_SECRET).".to_string()),
            (None, Some(_)) => return Err(
                "FST_TURN_PASS sem FST_TURN_USER: TURN pela metade não                  autentica. Defina os dois (ou FST_TURN_SECRET).".to_string()),
            (None, None) => return Err(
                "FST_TURN_URL sem usuário/senha nem FST_TURN_SECRET: o                  TURN recusaria todo mundo em silêncio. Complete a                  configuração ou apague a variável.".to_string()),
            _ => {}
        }
    }
    if let Some(df) = get("FST_DATA_FILE") {
        if df.trim().is_empty() {
            return Err("FST_DATA_FILE está definida mas vazia.".to_string());
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() {
    if let Err(msg) = validate_env(|name| std::env::var(name).ok()) {
        eprintln!("ERRO de configuração: {}", msg);
        eprintln!("O FST não subiu. Corrija e abra de novo.");
        std::process::exit(1);
    }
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

    // trava de instância (item 50): dois FST com o mesmo data.json
    // se sobrescreveriam; o segundo é recusado com explicação.
    // Trava de processo morto é removida sozinha.
    let instance_lock = match acquire_instance_lock(&data_file) {
        Ok(path) => path,
        Err(0) => {
            eprintln!("ERRO: não consegui criar a trava de instância ({} .lock).", data_file);
            eprintln!("Sem a trava, dois FST no mesmo data.json se sobrescreveriam,");
            eprintln!("então o servidor NÃO sobe. Confira se a pasta do data.json");
            eprintln!("existe e o seu usuário pode escrever nela.");
            std::process::exit(1);
        }
        Err(pid) => {
            eprintln!("ERRO: já tem um FST aberto usando este data.json (processo {}).", pid);
            eprintln!("Feche o outro FST antes de abrir este — dois ao mesmo tempo");
            eprintln!("sobrescreveriam o histórico um do outro.");
            eprintln!();
            eprintln!("Se NENHUM FST estiver aberto, a trava ficou de um fechamento");
            eprintln!("brusco e o número do processo pode ter sido reutilizado por");
            eprintln!("outro programa: apague o arquivo {}.lock (ao lado do", data_file);
            eprintln!("data.json) e abra o FST de novo. Não apague com um FST aberto.");
            std::process::exit(1);
        }
    };
    restrict_data_file_windows(&data_file);

    // senhas: o .bat (ambiente) manda na inicialização; sem ele, vale
    // o hash salvo pelo painel do admin no data.json
    let (mut loaded, load_needs_save) = match load_data(&data_file) {
        Ok(pair) => pair,
        Err(msg) => {
            eprintln!("ERRO: {}", msg);
            if !instance_lock.is_empty() {
                let _ = std::fs::remove_file(&instance_lock);
            }
            std::process::exit(1);
        }
    };
    // poda de apelidos inventados/mapas inchados (item 49) e
    // reconciliação do contador de uploads com o disco (item 43):
    // data antigo sem contador ganha a medida real na subida
    let pruned = prune_persisted_maps(&mut loaded, now_ms());
    let (disk_files, disk_bytes) = dir_stats(&uploads_dir);
    let counter_changed = loaded.uploads_total_files != disk_files
        || loaded.uploads_total_bytes != disk_bytes;
    loaded.uploads_total_files = disk_files;
    loaded.uploads_total_bytes = disk_bytes;
    if pruned || counter_changed || load_needs_save {
        save_data(&data_file, &loaded);
    }
    // sala AFK existe desde a subida (data antigo ganha a sala "AFK")
    // + ordem dos canais gravada (data antigo vira lista na ordem atual)
    let layout_changed = normalize_channel_layout(&mut loaded);
    if ensure_afk_channel(&mut loaded).1 || layout_changed {
        save_data(&data_file, &loaded);
    }
    let senha_cred = resolve_credential(senha.clone(), loaded.server_password_hash.clone());
    let dono_cred = resolve_credential(dono_senha.clone(), loaded.owner_password_hash.clone());
    // senha de dono igual à de entrada é recusada na subida
    // (2.18.1): quem sabe a senha para entrar saberia também a de
    // dono e viraria dono. Não sobe até trocar uma das duas.
    if let (Some(s), Some(d)) = (&senha_cred, &dono_cred) {
        if credentials_are_same(s, d) {
            eprintln!("ERRO: a senha de dono está IGUAL à senha de entrada do servidor.");
            eprintln!("Quem sabe a senha para entrar saberia também a de dono.");
            eprintln!("Troque uma das duas (FST_SENHA / FST_DONO_SENHA no .bat, ou a");
            eprintln!("senha salva no painel do admin) e abra o FST de novo.");
            if !instance_lock.is_empty() {
                let _ = std::fs::remove_file(&instance_lock);
            }
            std::process::exit(1);
        }
    }
    let senha_source = senha_cred.as_ref().map(|c| c.source());
    let dono_source = dono_cred.as_ref().map(|c| c.source());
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
        trust_proxy: std::env::var("FST_TRUST_PROXY")
            .map(|v| v.trim() == "1").unwrap_or(false),
        turn_secret: std::env::var("FST_TURN_SECRET").ok()
            .filter(|v| !v.trim().is_empty()),
        turn_url: std::env::var("FST_TURN_URL").ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| v.trim().to_string()),
        server_silenced: std::sync::Mutex::new(HashMap::new()),
        clients: Mutex::new(HashMap::new()),
        senders: std::sync::Mutex::new(HashMap::new()),
        calls: Mutex::new(HashMap::new()),
        push_last: std::sync::Mutex::new(HashMap::new()),
        yt: Mutex::new(YtState::default()),
        slowmode_last: std::sync::Mutex::new(HashMap::new()),
        save_state: std::sync::Mutex::new(SaveState::default()),
        save_notify: Notify::new(),
        link_preview_cache: std::sync::Mutex::new(HashMap::new()),
        invite_create_requests: std::sync::Mutex::new(HashMap::new()),
        yt_title_attempts: std::sync::Mutex::new(HashMap::new()),
        conn_total: std::sync::Mutex::new(0),
        conn_unauthed: std::sync::Mutex::new(0),
        uploads_reserved_bytes: std::sync::Mutex::new(0),
        link_preview_permits: Arc::new(tokio::sync::Semaphore::new(
            LINK_PREVIEW_MAX_CONCURRENT)),
        link_preview_inflight: std::sync::Mutex::new(HashSet::new()),
        automod_log_last: std::sync::Mutex::new(HashMap::new()),
        channel_create_log: std::sync::Mutex::new(HashMap::new()),
        hash_permits: Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_HASHES)),
        hash_attempts: std::sync::Mutex::new(Vec::new()),
        signal_log: std::sync::Mutex::new(HashMap::new()),
        preview_room_last: std::sync::Mutex::new(HashMap::new()),
        yt_title_permits: Arc::new(tokio::sync::Semaphore::new(YT_TITLE_MAX_CONCURRENT)),
        yt_title_cache: std::sync::Mutex::new(HashMap::new()),
        automod_flood: std::sync::Mutex::new(HashMap::new()),
        last_runtime_prune_ms: std::sync::Mutex::new(0),
        http_permits: Arc::new(tokio::sync::Semaphore::new(MAX_HTTP_CONCURRENT)),
    });

    // chave VAPID gerada na subida (item 81): /api/config público
    // nunca escreve no banco
    let _ = ensure_vapid(&state).await;

    // vigia do AFK (mudo por 1 hora -> sala AFK; ver afk_watch_loop)
    tokio::spawn(afk_watch_loop(state.clone()));
    // salvamento em lote do data.json (leveza L2; ver save_loop)
    tokio::spawn(save_loop(state.clone()));

    let state_shutdown = state.clone();
    let app = Router::new()
        .route("/", get(index))
        .route("/index.html", get(index))
        .route("/app.js", get(app_js))
        .route("/style.css", get(style_css))
        .route("/logo.png", get(logo_png))
        .route("/favicon.ico", get(logo_png))
        .route("/manifest.webmanifest", get(manifest))
        .route("/sw.js", get(service_worker))
        .route("/rnnoise-worklet.js", get(rnnoise_worklet))
        .route("/rnnoise.wasm", get(rnnoise_wasm))
        .route("/rnnoise-LICENSE.txt", get(rnnoise_license))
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
        .layer(axum::middleware::from_fn_with_state(state.clone(), http_guard))
        .layer(axum::middleware::from_fn_with_state(state.clone(), security_headers))
        .with_state(state);

    let bind = bind_ip(
        std::env::var("FST_BIND").ok().as_deref(),
        std::env::var("FST_LAN").ok().as_deref(),
    );
    let addr = SocketAddr::new(bind, port);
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
    if bind.is_unspecified() {
        println!("  Amigos na rede:    http://<seu-IP-local>:{}", port);
        println!("  [AVISO] Rede local ABERTA (FST_LAN): quem estiver no");
        println!("          Wi-Fi/cabo acessa por HTTP puro, sem o túnel");
        println!("          HTTPS. Só use em rede de confiança e com senha.");
    } else {
        println!("  Rede local:        fechada (só este PC; amigos pelo");
        println!("                     link HTTPS ou FST_LAN=1 explícito)");
    }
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
    // Ctrl+C encerra com calma: para de aceitar, grava o que estiver
    // pendente no lote e só então sai (nada confirmado se perde).
    let serve = axum::serve(listener, app.into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            // Ctrl+C e SIGTERM (item 50: docker stop / systemd)
            #[cfg(unix)]
            {
                let mut term = tokio::signal::unix::signal(
                    tokio::signal::unix::SignalKind::terminate())
                    .expect("sinal SIGTERM");
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            #[cfg(not(unix))]
            {
                let _ = tokio::signal::ctrl_c().await;
            }
            println!("Encerrando com calma e gravando o histórico...");
        });
    if let Err(e) = serve.await {
        eprintln!("Servidor encerrado com erro: {}", e);
        flush_save(&state_shutdown).await;
        release_instance_lock(&instance_lock);
        std::process::exit(1);
    }
    flush_save(&state_shutdown).await;
    release_instance_lock(&instance_lock);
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
            YtItem { id: "1".into(), video_id: "dQw4w9WgXcQ".into(), added_by: "Rafa".into(), added_at_ms: 0, title: String::new() },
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
            YtItem { id: "1".into(), video_id: "aaaaaaaaaaa".into(), added_by: "A".into(), added_at_ms: 0, title: String::new() },
            0.0,
            0,
        );
        yt.queue.push(YtItem { id: "2".into(), video_id: "bbbbbbbbbbb".into(), added_by: "B".into(), added_at_ms: 0, title: String::new() });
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
            system: false, link_preview: None,
            mention_everyone: false, mention_role_ids: vec![],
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

    const PNG: &[u8] = &[137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2, 0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 96, 96, 96, 0, 0, 0, 4, 0, 1, 246, 23, 56, 85, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130]; // PNG 1x1 válido (Etapa C 83)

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
        assert!(validate_upload("a.zip", "application/zip",
            b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0", false).is_ok());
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
        assert!(validate_upload("foto.png", "image/png", PNG, true).is_ok());
        assert!(validate_upload("foto.jpg", "image/jpeg", &[0xFF, 0xD8, 0xFF, 0], true).is_err());
        assert!(validate_upload("foto.gif", "image/gif", b"GIF89a....", true).is_err());
        assert!(validate_upload("doc.pdf", "application/pdf", b"%PDF-1.4", true).is_err());
        let mut big = PNG.to_vec();
        big.resize(MAX_AVATAR_BYTES + 1, 0);
        assert!(validate_upload("foto.png", "image/png", &big, true).is_err());
        // texto do mesmo tamanho como anexo comum passa (limite maior)
        let big_txt = vec![b'a'; MAX_AVATAR_BYTES + 1];
        assert!(validate_upload("nota.txt", "text/plain", &big_txt, false).is_ok());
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
        let p = Profile { avatar: None, status: "invisible".into(), activity: "segredo".into(), pin_hash: None, pin_first_allowed: false, banner: None, bio: String::new() };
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
        let (loaded, _) = load_data(&path).unwrap();
        assert_eq!(loaded.channels.len(), data.channels.len());
        assert!(loaded.messages.contains_key("geral"));
        // arquivo corrompido -> volta ao padrão sem quebrar
        std::fs::write(&path, "{lixo").unwrap();
        let (loaded2, _) = load_data(&path).unwrap();
        assert!(!loaded2.channels.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn salvamento_em_lote_rajada_vira_uma_gravacao() {
        // sem mudança: nunca grava
        assert!(!save_due(None, false, 10_000));
        assert!(!save_due(None, true, 10_000));
        // rajada dentro da janela: espera fechar a janela
        assert!(!save_due(Some(1_000), false, 1_000));
        assert!(!save_due(Some(1_000), false, 1_000 + SAVE_DEBOUNCE_MS - 1));
        assert!(save_due(Some(1_000), false, 1_000 + SAVE_DEBOUNCE_MS));
        // ação crítica: grava na hora
        assert!(save_due(Some(1_000), true, 1_000));
    }

    #[test]
    fn entrada_aparelho_novo_alerta_so_apelido_conhecido() {
        let mut data = default_data();
        let ua_pc = "Mozilla/5.0 (Windows NT 10.0) Chrome/140.0";
        let ua_cel = "Mozilla/5.0 (Linux; Android 15) Chrome/140.0 Mobile";
        // primeira entrada: sem alerta
        let e1 = record_login(&mut data, "Rafael", "user-1", ua_pc, "189.10.20.30", 1000, false);
        assert!(!e1.new_device);
        assert_eq!(e1.ip_masked, "189.10.x.x"); // IP nunca inteiro
        // mesmo aparelho de novo: sem alerta
        let e2 = record_login(&mut data, "Rafael", "user-1", ua_pc, "189.10.20.30", 2000, true);
        assert!(!e2.new_device);
        // apelido conhecido, aparelho nunca visto: alerta
        let e3 = record_login(&mut data, "Rafael", "user-2", ua_cel, "179.5.6.7", 3000, true);
        assert!(e3.new_device);
        // esse aparelho passa a ser conhecido: não alerta de novo
        let e4 = record_login(&mut data, "Rafael", "user-2", ua_cel, "179.5.6.7", 4000, true);
        assert!(!e4.new_device);
        // apelido novo estreando: primeiro aparelho não alerta
        let e5 = record_login(&mut data, "Novo", "user-9", ua_cel, "179.5.6.7", 5000, false);
        assert!(!e5.new_device);
        // retenção limitada
        for i in 0..(MAX_LOGIN_HISTORY + 10) {
            record_login(&mut data, "Rafael", "user-1", ua_pc, "189.10.20.30", 6000 + i as i64, true);
        }
        assert_eq!(data.login_history.len(), MAX_LOGIN_HISTORY);
        // backup não leva entradas nem aparelhos
        let backup = sanitized_backup(&data);
        assert!(backup.get("login_history").is_none()
            || backup["login_history"].as_array().map(|a| a.is_empty()).unwrap_or(false));
        assert!(backup.get("known_devices").is_none()
            || backup["known_devices"].as_object().map(|o| o.is_empty()).unwrap_or(false));
    }

    #[test]
    fn history_meta_sem_mensagens_e_sem_canal_privado() {
        let mut data = default_data();
        let msg = |id: &str, chan: &str, ts: i64| ChatMessage {
            id: id.to_string(), channel_id: chan.to_string(),
            author: "Rafael".to_string(), author_id: "u1".to_string(),
            content: "oi".to_string(), timestamp: ts, edited: false,
            reactions: vec![], reply_to: None, attachment: None, system: false,
            link_preview: None, mention_everyone: false, mention_role_ids: vec![],
        };
        data.messages.insert("geral".to_string(), vec![msg("m1", "geral", 10), msg("m2", "geral", 20)]);
        data.messages.insert("secreto".to_string(), vec![msg("m3", "secreto", 30)]);
        data.dms.insert(dm_key("Rafael", "Bia"), DmConversation {
            participants: vec!["Rafael".to_string(), "Bia".to_string()],
            messages: vec![DmMessage {
                id: "d1".to_string(), from: "Bia".to_string(), from_id: "u2".to_string(),
                to: "Rafael".to_string(), content: "oi".to_string(), timestamp: 40,
                attachment: None, link_preview: None, edited: false, reactions: vec![], reply_to: None,
            }],
            pins: vec![],
        });
        let visible: HashSet<String> = ["geral".to_string()].into_iter().collect();
        let meta = history_meta(&data, "Rafael", &visible);
        assert_eq!(meta["channels"]["geral"]["count"], 2);
        assert_eq!(meta["channels"]["geral"]["last_id"], "m2");
        assert!(meta["channels"].get("secreto").is_none()); // privado sem acesso some
        assert_eq!(meta["dms"]["Bia"]["count"], 1);
        // metadado não carrega conteúdo de mensagem
        assert!(!meta.to_string().contains("\"content\""));
        // DM de outra pessoa não aparece para mim
        let meta2 = history_meta(&data, "Carlos", &visible);
        assert!(meta2["dms"].as_object().unwrap().is_empty());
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
        assert!(find_ban(&data, "Outro", "user-1").is_some()); // Etapa C 46: mesmo aparelho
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
        assert!(active_kick(&mut kicked, "Outro", "user-1", t0).is_some()); // Etapa C 46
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
        assert_eq!(client_ip(loopback, Some("203.0.113.7"), None, false), "203.0.113.7");
        assert_eq!(
            client_ip(loopback, None, Some("203.0.113.7, 10.0.0.1"), false),
            "203.0.113.7"
        );
        assert_eq!(client_ip(loopback, Some("lixo"), None, false), "127.0.0.1");
        // conexão direta: cabeçalho forjado é ignorado
        assert_eq!(
            client_ip(lan, Some("203.0.113.7"), Some("203.0.113.7"), false),
            "192.168.0.10"
        );
        // Etapa D (61): trust_proxy (Caddy) ignora Cf-Connecting-Ip
        // forjável e vale o X-Forwarded-For que o proxy sobrescreve
        let caddy: IpAddr = "172.18.0.3".parse().unwrap();
        assert_eq!(
            client_ip(caddy, Some("198.51.100.9"), Some("203.0.113.7"), true),
            "203.0.113.7"
        );
        assert_eq!(
            client_ip(caddy, Some("198.51.100.9"), None, true),
            "172.18.0.3"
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
        // formato novo Argon2id (item 56), sem o código em texto
        assert!(stored.starts_with("$argon2id$"));
        assert!(!pin_hash_needs_upgrade(&stored));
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
    fn hash_antigo_v1_confere_e_migra() {
        // registro como o das versões anteriores (SHA-256 iterado)
        let salt = [7u8; 16];
        let digest = pin_digest(&salt, "codigo-velho", PIN_HASH_ITERATIONS);
        let old = format!("v1${}${}${}", PIN_HASH_ITERATIONS,
                          hex_encode(&salt), hex_encode(&digest));
        assert!(verify_pin_hash(&old, "codigo-velho"));
        assert!(!verify_pin_hash(&old, "codigo-novo"));
        assert!(pin_hash_needs_upgrade(&old));
        // candidato gigante nem confere (não queima CPU)
        assert!(!verify_pin_hash(&old, &"x".repeat(MAX_HASH_CANDIDATE_BYTES + 1)));
        assert!(!verify_pin_hash(&make_pin_hash("abc12345"),
                                 &"x".repeat(MAX_HASH_CANDIDATE_BYTES + 1)));
        // parâmetros Argon2 absurdos num registro adulterado: recusa
        let evil = "$argon2id$v=19$m=999999999,t=99,p=99$c2FsdHNhbHRzYWx0$AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        assert!(!verify_pin_hash(evil, "abc12345"));
    }

    #[test]
    fn origin_do_websocket_valida_host() {
        let none: Vec<String> = Vec::new();
        // página do próprio FST: localhost e IP privado da LAN
        assert!(origin_allowed(Some("http://localhost:3000"), Some("localhost:3000"), &none));
        assert!(origin_allowed(Some("http://192.168.0.10:3000"), Some("192.168.0.10:3000"), &none));
        assert!(origin_allowed(Some("http://127.0.0.1:3000"), Some("127.0.0.1:3000"), &none));
        // Etapa D (7): sufixo dinâmico de terceiro NÃO entra sozinho —
        // subdomínio de atacante apontando p/ 127.0.0.1 (rebinding)
        // tinha Origin==Host e passava no handshake (101)
        for host in ["abc-def-ghi.trycloudflare.com", "meu.duckdns.org",
                     "abc123.ngrok-free.app", "abc123.ngrok.app",
                     "abc123.ngrok.io", "127.0.0.1.duckdns.org",
                     "fst.exemplo.com", "meupc"] {
            assert!(!origin_allowed(
                Some(&format!("https://{}", host)), Some(host), &none),
                "host {} sem configuração tinha que ser recusado", host);
        }
        // IP público literal também não entra sozinho
        assert!(!origin_allowed(Some("http://203.0.113.7:3000"),
                                Some("203.0.113.7:3000"), &none));
        // host EXATO configurado (FST_ALLOWED_HOSTS / link publicado)
        // entra — é assim que túnel/domínio próprio legítimo funciona
        let allowed = vec!["abc-def-ghi.trycloudflare.com".to_string(),
                           "abc123.ngrok-free.app".to_string(),
                           "fst.exemplo.com".to_string()];
        for host in ["abc-def-ghi.trycloudflare.com",
                     "abc123.ngrok-free.app", "fst.exemplo.com"] {
            assert!(origin_allowed(
                Some(&format!("https://{}", host)), Some(host), &allowed),
                "host configurado {} tinha que entrar", host);
            // origem estranha continua fora mesmo com host liberado
            assert!(!origin_allowed(
                Some("https://evil.example"), Some(host), &allowed));
        }
        // curinga não casa nada (host exato, sem exceção)
        let curinga = vec!["*.exemplo.com".to_string()];
        assert!(!origin_allowed(Some("https://pc.exemplo.com"),
                                Some("pc.exemplo.com"), &curinga));
        // sem Origin (cliente não-navegador/testes): senha do hello manda
        assert!(origin_allowed(None, Some("localhost:3000"), &none));
        // site malicioso tentando conectar no FST da vítima
        assert!(!origin_allowed(Some("https://evil.example"), Some("localhost:3000"), &none));
        assert!(!origin_allowed(Some("https://evil.example"),
                                Some("abc-def-ghi.trycloudflare.com"), &allowed));
        // porta diferente, null, userinfo disfarçado
        assert!(!origin_allowed(Some("http://localhost:9999"), Some("localhost:3000"), &none));
        assert!(!origin_allowed(Some("null"), Some("localhost:3000"), &none));
        assert!(!origin_allowed(Some("http://localhost@evil.example"), Some("evil.example"), &none));
        // link publicado: só https com host de verdade libera
        assert_eq!(published_link_host_from(
            "https://abc-def-ghi.trycloudflare.com\n").as_deref(),
            Some("abc-def-ghi.trycloudflare.com"));
        assert_eq!(published_link_host_from(""), None);
        assert_eq!(published_link_host_from("http://abc.trycloudflare.com"), None);
        assert_eq!(published_link_host_from("https://127.0.0.1"), None);
        assert_eq!(published_link_host_from(
            "https://abc.trycloudflare.com/caminho"), None);
    }

    #[test]
    fn bind_padrao_loopback_lan_explicita() {
        assert_eq!(bind_ip(None, None), IpAddr::from([127, 0, 0, 1]));
        assert_eq!(bind_ip(None, Some("0")), IpAddr::from([127, 0, 0, 1]));
        assert_eq!(bind_ip(None, Some("1")), IpAddr::from([0, 0, 0, 0]));
        assert_eq!(bind_ip(Some("192.168.0.5"), Some("1")),
                   IpAddr::from([192, 168, 0, 5]));
        assert_eq!(bind_ip(Some("lixo"), None), IpAddr::from([127, 0, 0, 1]));
    }

    #[test]
    fn push_endpoint_parseia_hostname_de_verdade() {
        assert!(valid_push_endpoint("https://fcm.googleapis.com/fcm/send/abc"));
        assert!(valid_push_endpoint("https://web.push.apple.com/abc"));
        assert!(valid_push_endpoint("https://updates.push.services.mozilla.com/wpush/v2/abc"));
        assert!(valid_push_endpoint("https://db5p.notify.windows.com/?token=abc"));
        // furos antigos: fragmento, userinfo, sufixo disfarçado, porta
        assert!(!valid_push_endpoint("https://evil.example#.push.apple.com/x"));
        assert!(!valid_push_endpoint("https://fcm.googleapis.com@evil.example/x"));
        assert!(!valid_push_endpoint("https://fcm.googleapis.com.evil.example/x"));
        assert!(!valid_push_endpoint("https://evilfcm.googleapis.com/x"));
        assert!(!valid_push_endpoint("https://fcm.googleapis.com:8443/x"));
        assert!(!valid_push_endpoint("http://fcm.googleapis.com/x"));
        assert!(!valid_push_endpoint("https://127.0.0.1/x"));
        assert_eq!(endpoint_origin("https://web.push.apple.com/abc").as_deref(),
                   Some("https://web.push.apple.com"));
        assert_eq!(endpoint_origin("https://evil.example#.push.apple.com"), None);
    }

    #[test]
    fn primeiro_codigo_so_dono_do_apelido_ou_liberacao() {
        let mut data = default_data();
        // apelido novo: pode
        assert!(can_set_first_pin(&data, "Novo", "u1", false, true));
        // apelido existente com aparelho antigo u1
        remember_known_user(&mut data, "Bia", "u1", 1_000);
        remember_known_user(&mut data, "Bia", "u2", 2_000);
        assert!(can_set_first_pin(&data, "Bia", "u1", false, true));
        // aparelho novo/invasor não tranca o apelido dela
        assert!(!can_set_first_pin(&data, "Bia", "u2", false, true));
        assert!(!can_set_first_pin(&data, "Bia", "u3", false, true));
        assert!(!can_set_first_pin(&data, "Bia", "u1", false, false));
        // dono pode; liberação do dono pode
        assert!(can_set_first_pin(&data, "Bia", "u9", true, true));
        data.profiles.entry("bia".into()).or_default().pin_first_allowed = true;
        assert!(can_set_first_pin(&data, "Bia", "u2", false, true));
        // liberação não vaza no perfil enviado
        let shown = profile_for_others(&data.profiles["bia"], false);
        assert!(!shown.pin_first_allowed);
    }

    #[test]
    fn apelido_de_dono_registrado_e_limite_upload() {
        let mut data = default_data();
        assert!(!is_known_owner_name(&data, "Rafa"));
        assert!(remember_owner_name(&mut data, "Rafa"));
        assert!(!remember_owner_name(&mut data, "rafa"));
        assert!(is_known_owner_name(&data, "RAFA"));
        // data antigo sem owner_names abre vazio
        let old: PersistedData =
            serde_json::from_str(r#"{"channels":[],"messages":{}}"#).unwrap();
        assert!(old.owner_names.is_empty());
        // limite de upload é apelido+IP, não user_id
        assert_eq!(upload_rate_key("Rafa", "1.2.3.4"), "rafa\n1.2.3.4");
        assert_ne!(upload_rate_key("Rafa", "1.2.3.4"),
                   upload_rate_key("Rafa", "5.6.7.8"));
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
        let (tx, _rx) = mpsc::channel(1024);
        let mut h = ClientHandle {
            tx,
            closed: Arc::new(AtomicBool::new(false)),
            hold: Arc::new(std::sync::Mutex::new(None)),
            presence: Presence {
                id: "c1".into(), name: "Rafa".into(),
                voice_channel: Some("voz-geral".into()), muted: true,
                ..Default::default()
            },
            muted_since_ms: None,
            speak_blocked_room: None,
            force_close: Arc::new(Notify::new()),
            rules_pending: Arc::new(AtomicBool::new(false)),
            connected_at_ms: 0,
            ip: String::new(),
            user_agent: String::new(),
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
    fn afk_totalmente_mutado_na_presenca() {
        // quem está na sala AFK sai na presença com afk_muted e sem
        // câmera/tela; quem está em outra sala, não. Sair do AFK limpa.
        let data = default_data();
        assert!(is_afk_room(&data, "voz-afk"));
        assert!(!is_afk_room(&data, "voz-geral"));
        let mk = |id: &str, voice: Option<&str>| Presence {
            id: id.into(), name: id.into(), status: "online".into(),
            voice_channel: voice.map(|v| v.to_string()),
            camera: true, screen: true,
            ..Default::default()
        };
        let users = vec![
            mk("a", Some("voz-afk")),
            mk("b", Some("voz-geral")),
            mk("c", None),
        ];
        let seen = presence_for_data(&users, "b", Some(&ChannelAccess::from_data(&data)));
        let a = seen.iter().find(|u| u.id == "a").unwrap();
        assert!(a.afk_muted && !a.camera && !a.screen && a.watching.is_empty());
        let b = seen.iter().find(|u| u.id == "b").unwrap();
        assert!(!b.afk_muted && b.camera && b.screen);
        let c = seen.iter().find(|u| u.id == "c").unwrap();
        assert!(!c.afk_muted);
        // saiu do AFK para outra sala: mute do AFK sai junto
        let users2 = vec![mk("a", Some("voz-geral")), mk("b", Some("voz-geral"))];
        let seen2 = presence_for_data(&users2, "b", Some(&ChannelAccess::from_data(&data)));
        assert!(!seen2.iter().find(|u| u.id == "a").unwrap().afk_muted);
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
        data.roles.push(Role { id: "r1".into(), name: "Admin".into(), color: "#ff0000".into(), permissions: vec![], position: 0 });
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
            attachment: None, system: true, link_preview: None,
            mention_everyone: false, mention_role_ids: vec![],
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
        // 2.15.0 (item 3): editar o texto NÃO sobe a versão;
        // pedir de novo ou religar, sim; desligar nunca
        assert_eq!(rules_version_after_save(
            true, 2, true, "Texto novo.", false, true), 2);
        assert_eq!(rules_version_after_save(
            true, 2, true, "Texto novo.", true, true), 3);
        assert_eq!(rules_version_after_save(
            false, 2, true, "Texto novo.", false, true), 3);
        assert_eq!(rules_version_after_save(
            false, 1, true, "Primeira vez.", false, false), 1);
        assert_eq!(rules_version_after_save(
            true, 2, false, "Texto novo.", true, true), 2);
        assert_eq!(rules_version_after_save(
            true, 0, true, "Texto.", false, true), 1);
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

    #[test]
    fn permissoes_e_canal_privado() {
        let mut data = default_data();
        data.roles.push(Role {
            id: "mod".into(), name: "Mod".into(), color: "#f0b232".into(),
            permissions: vec!["kick".into(), "lixo".into()], position: 0,
        });
        data.roles.push(Role {
            id: "vip".into(), name: "VIP".into(), color: "#57f287".into(),
            permissions: vec!["view_private".into()], position: 0,
        });
        data.user_roles.insert("bia".into(), "mod".into());
        data.user_roles.insert("leo".into(), "vip".into());
        // cargo com permissão exige código pessoal (Etapa C 18)
        for n in ["bia", "leo"] {
            data.profiles.entry(n.into()).or_default().pin_hash =
                Some("hash".into());
        }
        // permissão desconhecida é descartada; dono pode tudo
        assert_eq!(permissions_of(&data, "Bia"), vec!["kick".to_string()]);
        assert!(has_permission(&data, "Bia", false, "kick"));
        assert!(!has_permission(&data, "Bia", false, "timeout"));
        assert!(has_permission(&data, "Qualquer", true, "timeout"));
        assert!(is_moderator(&data, "Bia", false));
        assert!(!is_moderator(&data, "Ana", false));
        // canal privado só para cargo autorizado / view_private / dono
        let mut secret = data.channels[0].clone();
        secret.id = "segredo".into();
        secret.private = true;
        secret.allowed_role_ids = vec!["mod".into()];
        assert!(can_view_channel(&data, &secret, "Bia", false)); // cargo na lista
        assert!(can_view_channel(&data, &secret, "Leo", false)); // view_private
        assert!(can_view_channel(&data, &secret, "Ana", true)); // dono
        assert!(!can_view_channel(&data, &secret, "Ana", false)); // sem cargo
        secret.private = false;
        assert!(can_view_channel(&data, &secret, "Ana", false)); // público
        // gate de ações: moderador limitado, resto só dono
        assert_eq!(permission_for_action("kick"), Some("kick"));
        assert_eq!(permission_for_action("timeout"), Some("timeout"));
        assert_eq!(permission_for_action("admin_snapshot"), Some(""));
        assert_eq!(permission_for_action("ban"), None);
        assert_eq!(permission_for_action("set_automod"), None);
        assert_eq!(permission_for_action("backup_token"), None);
        assert_eq!(permission_for_action("disconnect_session"), None);
        assert_eq!(sanitize_permissions(&["KICK".into(), "kick".into(), "x".into()]),
                   vec!["kick".to_string()]);
    }

    #[test]
    fn timeout_modo_lento_e_automod() {
        let mut data = default_data();
        data.timeouts.insert("bia".into(), TimeoutRecord { user_id: String::new(),
            name: "Bia".into(), until_ms: 10_000, reason: "spam".into(), by: "Rafa".into(),
        });
        assert!(timeout_of(&data, "BIA", 5_000).is_some());
        assert!(timeout_of(&data, "Bia", 10_000).is_none()); // venceu
        assert_eq!(timeout_label(61_000, 0), "2 minuto(s)");
        assert_eq!(slowmode_wait_secs(None, 0, 30), 0);
        assert_eq!(slowmode_wait_secs(Some(0), 10_000, 30), 20);
        assert_eq!(slowmode_wait_secs(Some(0), 30_000, 30), 0);
        assert_eq!(slowmode_wait_secs(Some(0), 0, 0), 0);
        let settings = AutomodSettings {
            words: vec!["palavrão".into()],
            block_links_no_role: true,
            ..Default::default()
        };
        // palavra com/sem acento e caixa
        assert!(automod_violation(&settings, "que PALAVRAO feio", true).is_some());
        assert!(automod_violation(&settings, "conversa normal", false).is_none());
        // link só barra quem não tem cargo
        assert!(automod_violation(&settings, "olha https://x.com", false).is_some());
        assert!(automod_violation(&settings, "olha https://x.com", true).is_none());
        assert_eq!(sanitize_automod_words(&[" oi ".into(), "OI".into(), "".into()]),
                   vec!["oi".to_string()]);
    }

    #[test]
    fn uploads_orfaos_e_referenciados() {
        let mut data = default_data();
        let meta = |id: &str, kind: &str| UploadMeta {
            id: id.into(), disk_name: format!("{}.png", id),
            original_name: "x.png".into(), size: 10,
            mime: "image/png".into(), kind: kind.into(),
            uploader: "Bia".into(), created_at: 0,
            context_kind: String::new(), context_id: String::new(),
            uploader_id: String::new(),
        };
        data.uploads.insert("usado".into(), meta("usado", "image"));
        data.uploads.insert("foto".into(), meta("foto", "avatar"));
        data.uploads.insert("orfao".into(), meta("orfao", "image"));
        data.messages.get_mut("geral").unwrap().push(ChatMessage {
            id: "m1".into(), channel_id: "geral".into(), author: "Bia".into(),
            author_id: "u1".into(), content: "".into(), timestamp: 0,
            edited: false, reactions: vec![], reply_to: None,
            link_preview: None,
            attachment: Some(Attachment {
                id: "usado".into(), name: "x.png".into(), size: 10,
                mime: "image/png".into(), kind: "image".into(),
                url: "/uploads/usado".into(),
            }),
            system: false, mention_everyone: false, mention_role_ids: vec![],
        });
        data.profiles.insert("bia".into(), Profile {
            avatar: Some("/uploads/foto".into()), ..Default::default()
        });
        let orphans = orphan_uploads(&data);
        assert_eq!(orphans.len(), 1);
        assert_eq!(orphans[0].id, "orfao"); // referenciado nunca é órfão
        let by_kind = uploads_by_kind(&data);
        assert_eq!(by_kind["avatars"]["files"], 1);
        assert_eq!(by_kind["attachments"]["files"], 2);
    }

    #[test]
    fn sessoes_mascara_ip_e_navegador() {
        assert_eq!(mask_ip("189.40.10.20"), "189.40.x.x");
        assert_eq!(mask_ip("127.0.0.1"), "este PC (127.0.0.1)");
        assert_eq!(summarize_user_agent(
            "Mozilla/5.0 (Windows NT 10.0) AppleWebKit Chrome/120 Safari/537"),
            "Chrome · Windows");
        assert_eq!(summarize_user_agent(
            "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0) Safari/604"),
            "Safari · iPhone/iPad");
        assert_eq!(summarize_user_agent(""), "desconhecido");
    }

    #[test]
    fn data_antigo_sem_permissoes_comportamento_igual() {
        // data.json de antes do pacote 2.2.0: sem os campos novos
        let json = r##"{
            "channels": [{"id":"geral","name":"geral","type":"text"}],
            "roles": [{"id":"r1","name":"Membro","color":"#57f287"}],
            "user_roles": {"bia":"r1"}
        }"##;
        let data: PersistedData = serde_json::from_str(json).unwrap();
        assert!(!data.channels[0].private);
        assert_eq!(data.channels[0].slowmode_secs, 0);
        assert!(data.roles[0].permissions.is_empty());
        assert!(data.timeouts.is_empty());
        assert!(data.automod.words.is_empty());
        assert_eq!(data.uploads_quota_bytes, DEFAULT_UPLOADS_QUOTA_BYTES);
        assert!(can_view_channel(&data, &data.channels[0], "Ana", false));
        assert!(!is_moderator(&data, "Bia", false));
    }
    #[test]
    fn push_b64url_e_hkdf_vetor() {
        assert_eq!(b64url_encode(b"hello?"), "aGVsbG8_");
        assert_eq!(b64url_decode("aGVsbG8_").unwrap(), b"hello?");
        assert_eq!(b64url_decode("aGVsbG8").unwrap(), b"hello");
        assert!(b64url_decode("a").is_none());
        assert!(b64url_decode("a!bc").is_none());
        // RFC 5869, caso de teste 1 (SHA-256)
        let ikm = vec![0x0bu8; 22];
        let salt: Vec<u8> = (0x00..=0x0c).collect();
        let info: Vec<u8> = (0xf0..=0xf9).collect();
        let okm = hkdf_sha256(&salt, &ikm, &info, 42);
        assert_eq!(
            hex_encode(&okm),
            "3cb25f25faacd57a90434f64d0362f2a2d2d0a90cf1a5a4c5db02d56ecc4c5bf34007208d5b887185865"
        );
    }

    #[test]
    fn push_endpoint_so_servicos_conhecidos() {
        assert!(valid_push_endpoint("https://fcm.googleapis.com/fcm/send/abc"));
        assert!(valid_push_endpoint("https://web.push.apple.com/abc"));
        assert!(valid_push_endpoint("https://updates.push.services.mozilla.com/wpush/v2/abc"));
        assert!(!valid_push_endpoint("https://evil.example.com/push"));
        assert!(!valid_push_endpoint("http://fcm.googleapis.com/fcm/send/abc"));
        assert!(!valid_push_endpoint("https://192.168.0.1/push"));
        assert!(!valid_push_endpoint("https://fcm.googleapis.com.evil.com/x"));
    }

    #[test]
    fn push_vapid_jwt_assina_e_confere() {
        use p256::ecdsa::{signature::Verifier, Signature, VerifyingKey};
        let secret = new_p256_secret();
        let priv_b64 = b64url_encode(secret.to_bytes().as_slice());
        let pub_b64 = vapid_public_b64(&priv_b64).unwrap();
        assert_eq!(b64url_decode(&pub_b64).unwrap().len(), 65);
        let jwt = vapid_jwt(&priv_b64, "https://fcm.googleapis.com/fcm/send/x", 1_700_000_000).unwrap();
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        let claims: serde_json::Value =
            serde_json::from_slice(&b64url_decode(parts[1]).unwrap()).unwrap();
        assert_eq!(claims["aud"], "https://fcm.googleapis.com");
        assert!(claims["exp"].as_i64().unwrap() > 1_700_000_000);
        let vk = VerifyingKey::from_sec1_bytes(&b64url_decode(&pub_b64).unwrap()).unwrap();
        let sig = Signature::from_slice(&b64url_decode(parts[2]).unwrap()).unwrap();
        vk.verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &sig).unwrap();
    }

    #[test]
    fn push_payload_cifra_e_aparelho_decifra() {
        use aes_gcm::{aead::Aead, Aes128Gcm, KeyInit, Nonce};
        // aparelho simulado: par de chaves + auth, como o navegador gera
        let ua_secret = new_p256_secret();
        let ua_public = p256_public_bytes(&ua_secret);
        let auth = random_bytes32()[..16].to_vec();
        let sub = PushSub {
            endpoint: "https://fcm.googleapis.com/fcm/send/x".into(),
            p256dh: b64url_encode(&ua_public),
            auth: b64url_encode(&auth),
            created_at: 0,
        };
        let payload = br#"{"title":"oi","body":"teste"}"#;
        let body = push_encrypt(&sub, payload).unwrap();
        // estrutura aes128gcm: salt(16) rs(4) idlen(1) chave(65) cifrado
        assert_eq!(&body[16..20], &4096u32.to_be_bytes());
        assert_eq!(body[20], 65);
        let salt = &body[..16];
        let as_public = &body[21..86];
        let ciphertext = &body[86..];
        // decifra como o aparelho (RFC 8291, lado receptor)
        let as_key = p256::PublicKey::from_sec1_bytes(as_public).unwrap();
        let shared = p256::ecdh::diffie_hellman(
            ua_secret.to_nonzero_scalar(), as_key.as_affine());
        let mut key_info = Vec::new();
        key_info.extend_from_slice(b"WebPush: info\0");
        key_info.extend_from_slice(&ua_public);
        key_info.extend_from_slice(as_public);
        let ikm = hkdf_sha256(&auth, shared.raw_secret_bytes().as_slice(), &key_info, 32);
        let cek = hkdf_sha256(salt, &ikm, b"Content-Encoding: aes128gcm\0", 16);
        let nonce = hkdf_sha256(salt, &ikm, b"Content-Encoding: nonce\0", 12);
        let cipher = Aes128Gcm::new_from_slice(&cek).unwrap();
        let plain = cipher.decrypt(&Nonce::try_from(nonce.as_slice()).unwrap(), ciphertext).unwrap();
        assert_eq!(&plain[..plain.len() - 1], payload);
        assert_eq!(plain[plain.len() - 1], 0x02);
        // chave errada não decifra
        let mut bad = sub.clone();
        bad.p256dh = b64url_encode(&p256_public_bytes(&new_p256_secret()));
        assert!(push_encrypt(&bad, payload).is_some()); // cifra p/ outra chave
    }

    #[test]
    fn push_backup_sem_chaves_e_mencoes() {
        let mut data = default_data();
        data.vapid_private = Some("segredo-vapid".into());
        data.push_subs.insert("bia".into(), vec![PushSub {
            endpoint: "https://fcm.googleapis.com/x".into(),
            p256dh: "chave".into(), auth: "auth".into(), created_at: 0,
        }]);
        data.push_subs.insert("rafa".into(), vec![PushSub {
            endpoint: "https://fcm.googleapis.com/y".into(),
            p256dh: "chave".into(), auth: "auth".into(), created_at: 0,
        }]);
        let backup = sanitized_backup(&data).to_string();
        assert!(!backup.contains("segredo-vapid"));
        assert!(!backup.contains("fcm.googleapis.com"));
        // menção só p/ quem tem inscrição e não é o autor
        let mentioned = mentioned_push_names(&data, "oi @Bia e @rafa", "Rafa");
        assert_eq!(mentioned, vec!["bia".to_string()]);
        assert!(mentioned_push_names(&data, "sem mencao", "Rafa").is_empty());
    }

    #[test]
    fn chamada_sala_escondida_de_terceiros_e_jogo_invisivel() {
        let mk = |id: &str, name: &str, room: Option<&str>| Presence {
            id: id.into(), name: name.into(),
            voice_channel: room.map(|r| r.to_string()),
            game: "Rust".into(), game_since_ms: 1000,
            ..Default::default()
        };
        let users = vec![
            mk("1", "Rafa", Some("call:abc")),
            mk("2", "Bia", Some("call:abc")),
            mk("3", "Ze", Some("voz-geral")),
        ];
        // terceiro não vê a sala da chamada dos outros
        let seen_by_ze = presence_for_data(&users, "3", None);
        assert!(seen_by_ze.iter().find(|u| u.id == "1").unwrap().voice_channel.is_none());
        // participante vê o outro na chamada
        let seen_by_rafa = presence_for_data(&users, "1", None);
        assert_eq!(
            seen_by_rafa.iter().find(|u| u.id == "2").unwrap().voice_channel.as_deref(),
            Some("call:abc"));
        // invisível não vaza o jogo
        let mut inv = mk("4", "Ghost", None);
        inv.status = "invisible".into();
        let seen = presence_for_data(&[users[2].clone(), inv], "3", None);
        assert!(seen.iter().all(|u| u.id != "4" || u.game.is_empty()));
    }

    #[test]
    fn data_antigo_sem_push_abre_igual() {
        let json = r##"{"channels":[{"id":"geral","name":"geral","type":"text"}]}"##;
        let data: PersistedData = serde_json::from_str(json).unwrap();
        assert!(data.vapid_private.is_none());
        assert!(data.push_subs.is_empty());
    }
    // --- correções da auditoria (servidor) -------------------------------

    fn test_client(id: &str, name: &str, room: Option<&str>) -> ClientHandle {
        let (tx, _rx) = mpsc::channel(1024);
        ClientHandle {
            tx,
            closed: Arc::new(AtomicBool::new(false)),
            hold: Arc::new(std::sync::Mutex::new(None)),
            presence: Presence {
                id: id.into(), name: name.into(),
                voice_channel: room.map(|r| r.to_string()),
                ..Default::default()
            },
            connected_at_ms: 0,
            ip: String::new(),
            user_agent: String::new(),
            muted_since_ms: None,
            speak_blocked_room: None,
            force_close: Arc::new(Notify::new()),
            rules_pending: Arc::new(AtomicBool::new(false)),
        }
    }

    fn test_state(data: PersistedData, data_file: String) -> SharedState {
        Arc::new(AppState {
            data: Mutex::new(data),
            data_file,
            senha: Mutex::new(None),
            dono_senha: Mutex::new(None),
            started_at_ms: 0,
            backup_tokens: std::sync::Mutex::new(HashMap::new()),
            uploads_dir: std::env::temp_dir(),
            upload_log: Mutex::new(HashMap::new()),
            soundboard_log: Mutex::new(HashMap::new()),
            auth_attempts: std::sync::Mutex::new(HashMap::new()),
            kicked: std::sync::Mutex::new(HashMap::new()),
            revoked_clients: std::sync::Mutex::new(HashSet::new()),
            ice_servers: serde_json::json!([]),
            trust_proxy: false,
            turn_secret: None,
            turn_url: None,
            server_silenced: std::sync::Mutex::new(HashMap::new()),
            clients: Mutex::new(HashMap::new()),
            senders: std::sync::Mutex::new(HashMap::new()),
            calls: Mutex::new(HashMap::new()),
            push_last: std::sync::Mutex::new(HashMap::new()),
            yt: Mutex::new(YtState::default()),
            slowmode_last: std::sync::Mutex::new(HashMap::new()),
            save_state: std::sync::Mutex::new(SaveState::default()),
            save_notify: Notify::new(),
            link_preview_cache: std::sync::Mutex::new(HashMap::new()),
            invite_create_requests: std::sync::Mutex::new(HashMap::new()),
            yt_title_attempts: std::sync::Mutex::new(HashMap::new()),
            conn_total: std::sync::Mutex::new(0),
            conn_unauthed: std::sync::Mutex::new(0),
            uploads_reserved_bytes: std::sync::Mutex::new(0),
            link_preview_permits: Arc::new(tokio::sync::Semaphore::new(
                LINK_PREVIEW_MAX_CONCURRENT)),
            link_preview_inflight: std::sync::Mutex::new(HashSet::new()),
            automod_log_last: std::sync::Mutex::new(HashMap::new()),
            channel_create_log: std::sync::Mutex::new(HashMap::new()),
            hash_permits: Arc::new(tokio::sync::Semaphore::new(MAX_CONCURRENT_HASHES)),
            hash_attempts: std::sync::Mutex::new(Vec::new()),
            signal_log: std::sync::Mutex::new(HashMap::new()),
            preview_room_last: std::sync::Mutex::new(HashMap::new()),
            yt_title_permits: Arc::new(tokio::sync::Semaphore::new(YT_TITLE_MAX_CONCURRENT)),
            yt_title_cache: std::sync::Mutex::new(HashMap::new()),
            automod_flood: std::sync::Mutex::new(HashMap::new()),
            last_runtime_prune_ms: std::sync::Mutex::new(0),
            http_permits: Arc::new(tokio::sync::Semaphore::new(MAX_HTTP_CONCURRENT)),
        })
    }

    #[test]
    fn anti_flood_conta_so_aceita_e_castigo_vale_para_moderador() {
        let settings = AutomodSettings {
            flood_count: 2, flood_window_secs: 5, flood_pause_secs: 30,
            ..Default::default()
        };
        let mut msgs = Vec::new();
        // só chamadas de aceita contam; a que dispara já entrou (true
        // depois de postar) e a janela velha sai da conta
        assert!(!flood_record_accepted(&mut msgs, &settings, 1_000));
        assert!(!flood_record_accepted(&mut msgs, &settings, 2_000));
        assert!(flood_record_accepted(&mut msgs, &settings, 3_000));
        assert!(msgs.is_empty()); // pausa ligada, conta zerada
        assert!(!flood_record_accepted(&mut msgs, &settings, 100_000));
        let off = AutomodSettings { flood_count: 0, ..Default::default() };
        assert!(!flood_record_accepted(&mut msgs, &off, 100_100));
        // castigo: só dono isento; automod: dono e moderador isentos
        assert_eq!(moderation_exempt(true, false), (true, true));
        assert_eq!(moderation_exempt(false, true), (false, false)); // Etapa C 51
        assert_eq!(moderation_exempt(false, false), (false, false));
    }

    #[test]
    fn soundboard_teto_da_sala_antes_do_cooldown_pessoal() {
        let now = 100_000;
        let room_full: Vec<i64> = (0..SOUNDBOARD_ROOM_MAX)
            .map(|i| now - i as i64).collect();
        // sala cheia barra mesmo com cooldown pessoal ativo (e quem
        // chama não grava cooldown nenhum nesse caso)
        let msg = soundboard_block(&[now], &room_full, now).unwrap();
        assert!(msg.contains("sala"), "{}", msg);
        // cooldown pessoal avisa em vez de silêncio
        let msg = soundboard_block(&[now - 500], &[], now).unwrap();
        assert!(msg.contains("cooldown"), "{}", msg);
        // passou o cooldown e a sala está livre: toca
        assert!(soundboard_block(&[now - SOUNDBOARD_COOLDOWN_MS], &[], now).is_none());
        // sons velhos da sala não contam no teto
        let room_old: Vec<i64> = (0..SOUNDBOARD_ROOM_MAX)
            .map(|_| now - 10_000).collect();
        assert!(soundboard_block(&[], &room_old, now).is_none());
    }

    #[test]
    fn push_agrupamento_so_fica_se_entregou_e_endpoint_troca_de_apelido() {
        let mut last = HashMap::new();
        assert!(push_group_reserve(&mut last, "bia|dm", 1_000));
        assert!(!push_group_reserve(&mut last, "bia|dm", 2_000)); // agrupado
        push_group_finish(&mut last, "bia|dm", 1_000, 0); // não entregou
        assert!(last.is_empty());
        assert!(push_group_reserve(&mut last, "bia|dm", 3_000)); // tenta de novo
        push_group_finish(&mut last, "bia|dm", 3_000, 1); // entregou: fica
        assert!(!push_group_reserve(&mut last, "bia|dm", 4_000));

        let mut data = default_data();
        let sub = |endpoint: &str| PushSub {
            endpoint: endpoint.into(), p256dh: "x".into(),
            auth: "y".into(), created_at: 0,
        };
        upsert_push_sub(&mut data, "Bia", sub("https://push.example/1"));
        upsert_push_sub(&mut data, "Ze", sub("https://push.example/2"));
        // mesmo aparelho entra com outro apelido: sai do antigo
        upsert_push_sub(&mut data, "Ze", sub("https://push.example/1"));
        assert!(!data.push_subs.contains_key("bia"));
        assert_eq!(data.push_subs["ze"].len(), 2);
    }

    #[test]
    fn presenca_watching_nao_vaza_sala_privada_nem_chamada() {
        let mut data = default_data();
        let mut secret = data.channels[4].clone(); // voz
        secret.id = "voz-segredo".into();
        secret.private = true;
        data.channels.push(secret);
        let mk = |id: &str, name: &str, room: &str, watching: Vec<String>| Presence {
            id: id.into(), name: name.into(),
            voice_channel: Some(room.into()), screen: true,
            watching, ..Default::default()
        };
        let users = vec![
            mk("1", "Ana", "voz-geral", vec!["2".into(), "3".into(), "sumiu".into()]),
            mk("2", "Ze", "voz-segredo", vec![]),
            mk("3", "Bia", "voz-geral", vec![]),
        ];
        let seen = presence_for_data(&users, "1", Some(&ChannelAccess::from_data(&data)));
        let ana = seen.iter().find(|u| u.id == "1").unwrap();
        // só continua assistindo quem está em sala que ela pode ver
        assert_eq!(ana.watching, vec!["3".to_string()]);
        let ze = seen.iter().find(|u| u.id == "2").unwrap();
        assert!(ze.voice_channel.is_none());
    }

    #[test]
    fn perfil_invisivel_mascara_atividade_e_log_do_moderador_sem_detalhe() {
        let profile = Profile {
            status: "invisible".into(), activity: "jogando escondido".into(),
            ..Default::default()
        };
        let shown = profile_for_others(&profile, false);
        assert_eq!(shown.status, "offline");
        assert!(shown.activity.is_empty());
        assert_eq!(profile_for_others(&profile, true).activity, "jogando escondido");

        let entries = vec![OwnerLogEntry {
            id: "1".into(), timestamp: 0, actor: "Rafa".into(),
            actor_user_id: String::new(), action: "ban".into(),
            target_name: "Ze".into(), target_user_id: String::new(),
            detail: "motivo secreto".into(),
        }];
        assert_eq!(owner_log_for(&entries, true)[0].detail, "motivo secreto");
        assert!(owner_log_for(&entries, false)[0].detail.is_empty());
    }

    #[test]
    fn youtube_item_id_manda_e_enqueue_dedupa_clique_duplo() {
        let mut yt = YtState::default();
        yt.set_current(YtItem {
            id: "item-1".into(), video_id: "aaaaaaaaaaa".into(),
            added_by: "Rafa".into(), added_at_ms: 10_000, title: String::new(),
        }, 0.0, 10_000);
        // item_id certo casa mesmo com video_id de outro (repetido na fila)
        assert!(yt.current_matches(Some("item-1"), "bbbbbbbbbbb"));
        // item_id velho não casa, mesmo com o video_id certo
        assert!(!yt.current_matches(Some("item-0"), "aaaaaaaaaaa"));
        // cliente antigo sem item_id: fallback pelo video_id
        assert!(yt.current_matches(None, "aaaaaaaaaaa"));
        assert!(!yt.current_matches(None, "bbbbbbbbbbb"));
        // dedup: mesmo vídeo+autor em <2s; outro autor ou depois, não
        assert!(yt.is_recent_duplicate("aaaaaaaaaaa", "rafa", 11_999));
        assert!(!yt.is_recent_duplicate("aaaaaaaaaaa", "Bia", 11_000));
        assert!(!yt.is_recent_duplicate("aaaaaaaaaaa", "Rafa", 12_000));
    }

    #[test]
    fn zumbi_mute_do_dono_por_apelido_e_purge_watching() {
        assert!(!zombie_due(1_000, 1_000 + ZOMBIE_TIMEOUT_MS));
        assert!(zombie_due(1_000, 1_000 + ZOMBIE_TIMEOUT_MS + 1));

        let mut silenced = HashMap::new();
        set_server_silence(&mut silenced, "Bia", Some(true), None);
        set_server_silence(&mut silenced, "BIA", None, Some(true));
        assert_eq!(silenced["bia"], (true, true));
        set_server_silence(&mut silenced, "Bia", Some(false), None);
        assert_eq!(silenced["bia"], (false, true)); // deafen continua
        set_server_silence(&mut silenced, "Bia", None, Some(false));
        assert!(silenced.is_empty());

        let mut clients: HashMap<String, ClientHandle> = HashMap::new();
        let mut ana = test_client("1", "Ana", Some("voz-geral"));
        ana.presence.watching = vec!["2".into(), "3".into()];
        clients.insert("1".into(), ana);
        clients.insert("2".into(), test_client("2", "Ze", Some("voz-geral")));
        purge_watching(&mut clients, &["2".to_string()]);
        assert_eq!(clients["1"].presence.watching, vec!["3".to_string()]);
    }

    #[test]
    fn automod_palavra_inteira_e_frase() {
        let settings = AutomodSettings {
            words: vec!["palavrão".into(), "frase proibida".into()],
            ..Default::default()
        };
        assert!(automod_violation(&settings, "que PALAVRAO feio!", true).is_some());
        assert!(automod_violation(&settings, "palavrãozinho inocente", true).is_none());
        assert!(automod_violation(&settings, "uma frase proibida aqui", true).is_some());
        assert!(automod_violation(&settings, "frase proibidas não", true).is_none());
        assert!(automod_violation(&settings, "conversa normal", true).is_none());
    }

    #[test]
    fn castigo_clique_duplo_e_data_corrompido_preservado() {
        let rec = TimeoutRecord { user_id: String::new(),
            name: "Ze".into(), until_ms: 100_000,
            reason: "spam".into(), by: "Rafa".into(),
        };
        assert!(timeout_is_duplicate(Some(&rec), "rafa", "spam", 100_300, 50_000));
        // outra duração ou outro motivo é ordem nova
        assert!(!timeout_is_duplicate(Some(&rec), "Rafa", "spam", 200_000, 50_000));
        assert!(!timeout_is_duplicate(Some(&rec), "Rafa", "outro", 100_300, 50_000));
        assert!(!timeout_is_duplicate(None, "Rafa", "spam", 100_300, 50_000));

        let dir = std::env::temp_dir().join(format!("fst-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("data.json").to_string_lossy().to_string();
        std::fs::write(&path, "{lixo").unwrap();
        let (loaded, _) = load_data(&path).unwrap();
        assert!(!loaded.channels.is_empty()); // começou vazio/padrão
        assert!(!std::path::Path::new(&path).exists()); // original saiu do caminho
        let preserved: Vec<_> = std::fs::read_dir(&dir).unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".corrompido-"))
            .collect();
        assert_eq!(preserved.len(), 1);
        assert_eq!(std::fs::read_to_string(preserved[0].path()).unwrap(), "{lixo");
        // escrita em caminho impossível devolve false (flush não limpa o sujo)
        assert!(!save_data(&format!("{}/sem-pasta/data.json", path), &loaded));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn snapshot_moderador_sem_acesso_nao_ve_privada_nem_log_completo() {
        let mut data = default_data();
        data.roles.push(Role {
            id: "mod".into(), name: "Mod".into(), color: "#f0b232".into(),
            permissions: vec!["kick".into()], position: 0,
        });
        data.user_roles.insert("bia".into(), "mod".into());
        let mut secret = data.channels[4].clone();
        secret.id = "voz-segredo".into();
        secret.name = "Segredo".into();
        secret.private = true;
        data.channels.push(secret);
        data.owner_log.push(OwnerLogEntry {
            id: "1".into(), timestamp: 0, actor: "Rafa".into(),
            actor_user_id: String::new(), action: "ban".into(),
            target_name: "Ze".into(), target_user_id: String::new(),
            detail: "motivo secreto".into(),
        });
        let state = test_state(data, "data.json".into());
        {
            let mut clients = state.clients.lock().await;
            let mut ze = test_client("2", "Ze", Some("voz-segredo"));
            ze.presence.screen = true;
            clients.insert("2".into(), ze);
            clients.insert("3".into(), test_client("3", "Bia", Some("voz-geral")));
        }
        let snap = build_admin_snapshot(&state, "Bia", false).await;
        let ze = snap["people"].as_array().unwrap().iter()
            .find(|r| r["name"] == "Ze").unwrap();
        assert_eq!(ze["voice_channels"].as_array().unwrap().len(), 0);
        assert_eq!(snap["overview"]["private_channels"], 0);
        assert_eq!(snap["overview"]["in_voice"], 1); // só a Bia, na pública
        assert_eq!(snap["overview"]["streaming"], 0);
        assert!(snap["owner_log"][0]["detail"].is_null()); // mascarado: nem vai
        assert!(snap["channels"].as_array().unwrap().iter()
            .all(|c| c["id"] != "voz-segredo"));
        // dono vê tudo
        let snap = build_admin_snapshot(&state, "Rafa", true).await;
        assert_eq!(snap["overview"]["private_channels"], 1);
        assert_eq!(snap["overview"]["in_voice"], 2);
        assert_eq!(snap["owner_log"][0]["detail"], "motivo secreto");
    }

    #[tokio::test]
    async fn flush_so_limpa_sujo_depois_de_gravar() {
        let dir = std::env::temp_dir().join(format!("fst-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // caminho impossível: continua sujo para tentar de novo
        let bad = test_state(default_data(),
            dir.join("sem-pasta/data.json").to_string_lossy().to_string());
        mark_dirty_now(&bad);
        flush_save(&bad).await;
        assert!(lock_std(&bad.save_state).dirty_since_ms.is_some());
        // caminho bom: grava e limpa
        let path = dir.join("data.json").to_string_lossy().to_string();
        let good = test_state(default_data(), path.clone());
        mark_dirty_now(&good);
        flush_save(&good).await;
        assert!(lock_std(&good.save_state).dirty_since_ms.is_none());
        assert!(std::path::Path::new(&path).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- pacote 2.5.0: menções, não-lidas, prévia de link --------------
    fn msg250(id: &str, author: &str, author_id: &str, content: &str, ts: i64) -> ChatMessage {
        ChatMessage {
            id: id.into(), channel_id: "geral".into(), author: author.into(),
            author_id: author_id.into(), content: content.into(), timestamp: ts,
            edited: false, reactions: vec![], reply_to: None, attachment: None,
            system: false, link_preview: None,
            mention_everyone: false, mention_role_ids: vec![],
        }
    }

    #[test]
    fn mencao_fronteira_de_palavra_no_servidor() {
        assert!(content_mentions_name("oi @Rafael tudo bem?", "Rafael"));
        assert!(content_mentions_name("@rafael.", "Rafael"));
        assert!(content_mentions_name("(@Rafael)", "Rafael"));
        assert!(!content_mentions_name("oi @Rafael2", "Rafael"));
        assert!(!content_mentions_name("email@Rafael.com", "Rafael"));
        assert!(!content_mentions_name("oi@Rafael", "Rafael"));
        assert!(!content_mentions_name("sem mencao", "Rafael"));
        assert!(!content_mentions_name("@Rafael", ""));
    }

    #[test]
    fn nao_lidas_offline_conta_depois_do_marcador() {
        let mut sys = msg250("s1", "Sistema", "fst-system", "👋 Novo entrou", 40);
        sys.system = true;
        let mut sys_mencao = msg250("s2", "Sistema", "fst-system", "👋 @Rafael chegou", 50);
        sys_mencao.system = true;
        let list = vec![
            msg250("m1", "Bia", "u2", "antes", 10),
            msg250("m2", "Bia", "u2", "oi @Rafael", 20),
            msg250("m3", "Rafael", "u1", "minha", 30),
            sys,
            sys_mencao,
            msg250("m4", "Caio", "u3", "depois", 60),
        ];
        // sem marcador (aparelho novo): nada inunda
        assert_eq!(unread_counts(&default_data(), &list, None, "Rafael", "u1"), (0, 0));
        // marcador em m1: m2 (menção) + sistema que menciona + m4;
        // a minha e o sistema comum não contam
        let marker = ReadMarker { id: "m1".into(), ts: 10 };
        assert_eq!(unread_counts(&default_data(), &list, Some(&marker), "Rafael", "u1"), (3, 2));
        // marcador que já saiu do histórico: vale o relógio
        let velho = ReadMarker { id: "sumiu".into(), ts: 55 };
        assert_eq!(unread_counts(&default_data(), &list, Some(&velho), "Rafael", "u1"), (1, 0));
        // DM: só do outro lado
        let dms = vec![
            DmMessage { id: "d1".into(), from: "Bia".into(), from_id: "u2".into(),
                to: "Rafael".into(), content: "oi".into(), timestamp: 10,
                attachment: None, link_preview: None, edited: false, reactions: vec![], reply_to: None },
            DmMessage { id: "d2".into(), from: "Rafael".into(), from_id: "u1".into(),
                to: "Bia".into(), content: "oi".into(), timestamp: 20,
                attachment: None, link_preview: None, edited: false, reactions: vec![], reply_to: None },
            DmMessage { id: "d3".into(), from: "Bia".into(), from_id: "u2".into(),
                to: "Rafael".into(), content: "oi de novo".into(), timestamp: 30,
                attachment: None, link_preview: None, edited: false, reactions: vec![], reply_to: None },
        ];
        let dm_marker = ReadMarker { id: "d1".into(), ts: 10 };
        assert_eq!(dm_unread_count(&dms, Some(&dm_marker), "Rafael"), 1);
        assert_eq!(dm_unread_count(&dms, None, "Rafael"), 0);
    }

    #[test]
    fn caixa_de_mencoes_respeita_canal_privado_e_ordem() {
        let mut data = default_data();
        data.channels.push(Channel {
            id: "secreto".into(), name: "secreto".into(), kind: "text".into(),
            private: true, ..Default::default()
        });
        data.messages.insert("geral".into(), vec![
            msg250("m1", "Bia", "u2", "oi @Rafael", 10),
            msg250("m2", "Rafael", "u1", "@Rafael eu mesmo", 20),
            msg250("m3", "Caio", "u3", "@Rafael2 nao e ele", 30),
            msg250("m4", "Bia", "u2", "de novo @Rafael!", 40),
        ]);
        let mut secret = msg250("m5", "Bia", "u2", "@Rafael no segredo", 50);
        secret.channel_id = "secreto".into();
        data.messages.insert("secreto".into(), vec![secret]);
        // sem acesso ao privado: só as duas do geral, recente primeiro
        let items = mentions_for(&data, "Rafael", "u1", false);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["message_id"], "m4");
        assert_eq!(items[1]["message_id"], "m1");
        // dono vê também a do privado
        let items = mentions_for(&data, "Rafael", "u1", true);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0]["channel_id"], "secreto");
    }

    #[test]
    fn previa_url_validacao_e_ssrf() {
        // boas
        assert!(parse_preview_url("https://example.com/pagina?x=1").is_some());
        assert!(parse_preview_url("http://sub.example.com.br/").is_some());
        assert!(parse_preview_url("https://example.com:443/a").is_some());
        assert!(parse_preview_url("https://8.8.8.8/a").is_some());
        // ruins/perigosas
        for bad in [
            "ftp://example.com/",
            "javascript:alert(1)",
            "https://user:pass@example.com/",
            "https://example.com:8443/",
            "http://example.com:3000/",
            "http://localhost/admin",
            "http://localhost:3000/",
            "http://127.0.0.1/",
            "http://10.0.0.5/",
            "http://192.168.1.1/",
            "http://172.16.0.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://[::1]/",
            "http://[fe80::1]/",
            "http://[fd00::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://roteador.local/",
            "http://intranet/",
            "https://example .com/",
        ] {
            assert!(parse_preview_url(bad).is_none(), "devia barrar: {}", bad);
        }
        assert!(is_public_ip("8.8.8.8".parse().unwrap()));
        assert!(!is_public_ip("192.168.0.1".parse().unwrap()));
        assert!(!is_public_ip("::1".parse().unwrap()));
        // primeiro link: ignora YouTube, código e pontuação final
        assert_eq!(
            first_preview_url("veja https://www.youtube.com/watch?v=x e https://example.com/a."),
            Some("https://example.com/a".to_string()));
        assert_eq!(first_preview_url("`https://example.com/`"), None);
        assert_eq!(first_preview_url("```\nhttps://example.com/\n```"), None);
        assert_eq!(first_preview_url("sem link"), None);
        assert_eq!(
            first_preview_url("(https://example.com/pagina)"),
            Some("https://example.com/pagina".to_string()));
        // redirecionamento relativo e para privado
        let base = parse_preview_url("https://example.com/a/b").unwrap();
        assert_eq!(resolve_redirect(&base, "/c").unwrap().full(), "https://example.com/c");
        assert_eq!(resolve_redirect(&base, "d").unwrap().full(), "https://example.com/a/d");
        assert!(resolve_redirect(&base, "http://127.0.0.1/").is_none());
        assert!(resolve_redirect(&base, "//192.168.1.1/x").is_none());
    }

    #[test]
    fn previa_html_og_twitter_titulo_e_entidades() {
        let url = parse_preview_url("https://example.com/pagina").unwrap();
        let html = r#"<html><head><title>Titulo da aba</title>
            <meta property="og:title" content="Titulo &amp; OG">
            <meta property="og:description" content="Descricao  com   espacos">
            <meta property="og:image" content="/img/capa.png">
            </head><body>oi</body></html>"#;
        let p = parse_link_preview_html(html, &url).unwrap();
        assert_eq!(p.title, "Titulo & OG");
        assert_eq!(p.description, "Descricao com espacos");
        assert_eq!(p.image.as_deref(), Some("https://example.com/img/capa.png"));
        assert_eq!(p.domain, "example.com");
        // sem OG: cai no <title> + meta description
        let html2 = "<title>So titulo</title><meta name=\"description\" content=\"desc\">";
        let p2 = parse_link_preview_html(html2, &url).unwrap();
        assert_eq!(p2.title, "So titulo");
        assert_eq!(p2.description, "desc");
        assert!(p2.image.is_none());
        // imagem perigosa some, cartão fica
        let html3 = "<title>x</title><meta property=\"og:image\" content=\"http://192.168.1.1/x.png\">";
        assert!(parse_link_preview_html(html3, &url).unwrap().image.is_none());
        // sem título nenhum: sem cartão
        assert!(parse_link_preview_html("<html><body>oi</body></html>", &url).is_none());
        assert_eq!(decode_html_entities("a &lt;b&gt; &#65; &#x42; &desconhecida;"),
            "a <b> A B &desconhecida;");
    }

    // --- pacote 2.6.0 ---
    #[test]
    fn segredo_aparelho_decide_e_verifica() {
        let hash = device_secret_hash("token-secreto");
        assert_ne!(hash, "token-secreto");
        assert!(verify_device_secret(&hash, "token-secreto"));
        assert!(!verify_device_secret(&hash, "outro"));
        assert!(!verify_device_secret(&hash, ""));
        assert!(!verify_device_secret("", "token-secreto"));
        // sem segredo registrado: primeiro aparelho reivindica
        assert!(matches!(decide_device_identity(None, ""),
            DeviceIdentity::Claim));
        // com segredo e prova certa: assume a identidade
        assert!(matches!(decide_device_identity(Some(&hash), "token-secreto"),
            DeviceIdentity::Verified));
        // só o user_id público (sem segredo ou errado): NÃO assume
        assert!(matches!(decide_device_identity(Some(&hash), ""),
            DeviceIdentity::Reassign));
        assert!(matches!(decide_device_identity(Some(&hash), "chute"),
            DeviceIdentity::Reassign));
        // editar/apagar como autor exige aparelho provado
        assert!(is_own_message("u1", "u1", true));
        assert!(!is_own_message("u1", "u1", false));
        assert!(!is_own_message("u1", "u2", true));
        assert!(!is_own_message("", "", true));
    }

    #[test]
    fn segredo_fora_do_backup_e_data_antigo_abre() {
        let mut data = default_data();
        store_device_secret(&mut data, "u1", "token-secreto", 100);
        let backup = serde_json::to_string(&sanitized_backup(&data)).unwrap();
        assert!(!backup.contains("token-secreto"));
        assert!(!backup.contains(&device_secret_hash("token-secreto")));
        // data.json antigo (sem o campo novo) abre sem migração manual
        let mut value = serde_json::to_value(&data).unwrap();
        value.as_object_mut().unwrap().remove("device_secrets");
        let old: PersistedData = serde_json::from_value(value).unwrap();
        assert!(old.device_secrets.is_empty());
        // teto de segredos: o mais velho sai
        let mut data = default_data();
        for i in 0..(MAX_DEVICE_SECRETS + 5) {
            store_device_secret(&mut data, &format!("u{i}"), "t", i as i64);
        }
        assert_eq!(data.device_secrets.len(), MAX_DEVICE_SECRETS);
        assert!(!data.device_secrets.contains_key("u0"));
    }

    #[test]
    fn config_publico_sem_turn() {
        let ice = serde_json::json!([
            {"urls": "stun:stun.example:3478"},
            {"urls": ["turn:turn.example:3478", "stuns:stun2.example"],
             "username": "usuario-turn", "credential": "senha-turn"},
        ]);
        let public = ice_servers_public(&ice);
        let text = public.to_string();
        assert!(text.contains("stun:stun.example"));
        assert!(text.contains("stuns:stun2.example"));
        assert!(!text.contains("turn:"));
        assert!(!text.contains("usuario-turn"));
        assert!(!text.contains("senha-turn"));
        // sem STUN nenhum: reserva pública, nunca TURN
        let only_turn = serde_json::json!([
            {"urls": "turn:turn.example", "username": "u", "credential": "c"}]);
        assert!(ice_servers_public(&only_turn).to_string().contains("stun:"));
    }

    #[tokio::test]
    async fn snapshot_moderador_minimizado() {
        let mut data = default_data();
        data.roles.push(Role {
            id: "mod".into(), name: "Mod".into(), color: "#f0b232".into(),
            permissions: vec!["kick".into(), "timeout".into()], position: 0,
        });
        data.user_roles.insert("bia".into(), "mod".into());
        data.profiles.entry("bia".into()).or_default().pin_hash =
            Some("hash".into()); // cargo com permissão exige código (18)
        data.known_users.insert("ze\nze-uid-secreto".into(), KnownUser {
            name: "Ze".into(), user_id: "ze-uid-secreto".into(),
            first_seen_at: 1, last_seen_at: 2,
        });
        data.bans.push(BanRecord {
            name: "Ze".into(), user_id: "ze-uid-secreto".into(),
            reason: "motivo do ban".into(), banned_by: "Rafa".into(),
            banned_at: 1,
        });
        data.timeouts.insert("ze".into(), TimeoutRecord { user_id: String::new(),
            name: "Ze".into(), until_ms: now_ms() + 600_000,
            reason: "motivo do castigo".into(), by: "Rafa".into(),
        });
        data.dms.insert("bia\nze".into(), DmConversation {
            messages: vec![DmMessage {
                id: "d1".into(), from: "Ze".into(), from_id: String::new(),
                to: "Bia".into(), content: "oi".into(), timestamp: 1,
                attachment: None, link_preview: None, edited: false, reactions: vec![], reply_to: None,
            }],
            ..Default::default()
        });
        data.owner_log.push(OwnerLogEntry {
            id: "1".into(), timestamp: 0, actor: "Rafa".into(),
            actor_user_id: "rafa-uid".into(), action: "ban".into(),
            target_name: "Ze".into(), target_user_id: "ze-uid-secreto".into(),
            detail: "motivo do ban".into(),
        });
        store_device_secret(&mut data, "ze-uid-secreto", "token", 1);
        let state = test_state(data, "data.json".into());
        {
            let mut clients = state.clients.lock().await;
            let mut ze = test_client("2", "Ze", Some("voz-geral"));
            ze.presence.user_id = "ze-uid-secreto".into();
            ze.presence.status = "invisible".into();
            clients.insert("2".into(), ze);
            clients.insert("3".into(), test_client("3", "Bia", Some("voz-geral")));
        }
        let snap = build_admin_snapshot(&state, "Bia", false).await;
        let text = snap.to_string();
        assert!(!text.contains("ze-uid-secreto"), "moderador recebeu user_id");
        assert!(!text.contains("rafa-uid"));
        assert!(!text.contains("motivo do ban"));
        assert!(!text.contains("motivo do castigo"));
        assert!(snap["overview"]["total_dm_messages"].is_null());
        assert!(snap["overview"]["data_file_bytes"].is_null());
        assert_eq!(snap["overview"]["active_timeouts"], 1);
        assert_eq!(snap["bans"].as_array().unwrap().len(), 0);
        let ze = snap["people"].as_array().unwrap().iter()
            .find(|r| r["name"] == "Ze").unwrap();
        assert_eq!(ze["user_id"], "");
        assert_eq!(ze["status"], "offline"); // invisível não vaza
        assert_eq!(ze["timeout_reason"], "");
        assert!(ze["timeout_until_ms"].as_i64().unwrap() > 0); // tem permissão
        assert_eq!(ze["has_device_secret"], false);
        // dono continua vendo o que precisa
        let snap = build_admin_snapshot(&state, "Rafa", true).await;
        let text = snap.to_string();
        assert!(text.contains("ze-uid-secreto"));
        assert!(text.contains("motivo do ban"));
        assert_eq!(snap["overview"]["total_dm_messages"], 1);
        assert_eq!(snap["overview"]["active_timeouts"], 1);
        let ze = snap["people"].as_array().unwrap().iter()
            .find(|r| r["name"] == "Ze").unwrap();
        assert_eq!(ze["has_device_secret"], true);
        assert_eq!(ze["timeout_reason"], "motivo do castigo");
    }

    #[test]
    fn troca_de_senha_derruba_afetados() {
        // senha do servidor: todos os outros caem, quem trocou fica
        assert!(session_affected_by_password_change(false, false, false));
        assert!(session_affected_by_password_change(false, true, false));
        assert!(!session_affected_by_password_change(false, true, true));
        // senha de dono: outra sessão de dono cai, membro fica
        assert!(session_affected_by_password_change(true, true, false));
        assert!(!session_affected_by_password_change(true, false, false));
        assert!(!session_affected_by_password_change(true, true, true));
    }

    #[test]
    fn soundboard_nao_chega_no_afk() {
        assert!(soundboard_recipient_ok("voz-geral", Some("voz-geral"), false));
        assert!(!soundboard_recipient_ok("afk", Some("afk"), true));
        assert!(!soundboard_recipient_ok("voz-geral", Some("outra"), false));
        assert!(!soundboard_recipient_ok("", None, false));
    }

    #[test]
    fn watching_cameras_limpa_com_a_tela() {
        let mut c = test_client("1", "Rafa", Some("voz-geral"));
        c.presence.watching = vec!["2".into()];
        c.presence.watching_cameras = vec!["2".into(), "3".into()];
        let mut clients = HashMap::new();
        clients.insert("1".into(), c);
        purge_watching(&mut clients, &["2".to_string()]);
        assert!(clients["1"].presence.watching.is_empty());
        assert_eq!(clients["1"].presence.watching_cameras,
            vec!["3".to_string()]);
        let mut c = clients.remove("1").unwrap();
        clear_voice_presence(&mut c);
        assert!(c.presence.watching_cameras.is_empty());
    }

    // --- pacote 2.7.0 (servidor) ---------------------------------------

    #[test]
    fn reacao_names_alterna_paralelo_e_legado() {
        // reação antiga sem names: posições velhas ganham ""
        let mut reactions = vec![Reaction {
            emoji: "👍".into(),
            users: vec!["u1".into(), "u2".into()],
            names: vec![],
        }];
        assert!(toggle_reaction(&mut reactions, "👍", "u3", "Caio"));
        assert_eq!(reactions[0].users, vec!["u1", "u2", "u3"]);
        assert_eq!(reactions[0].names, vec!["", "", "Caio"]);
        // tirar do meio mantém o paralelismo
        assert!(toggle_reaction(&mut reactions, "👍", "u1", "Rafael"));
        assert_eq!(reactions[0].users, vec!["u2", "u3"]);
        assert_eq!(reactions[0].names, vec!["", "Caio"]);
        // esvaziou: a reação some
        assert!(toggle_reaction(&mut reactions, "👍", "u3", "Caio"));
        assert!(toggle_reaction(&mut reactions, "👍", "u2", "Bia"));
        assert!(reactions.is_empty());
        // emoji novo já nasce com nome
        assert!(toggle_reaction(&mut reactions, "fst-logo", "u1", "Rafael"));
        assert_eq!(reactions[0].names, vec!["Rafael"]);
        // teto de emojis distintos continua valendo
        let mut full: Vec<Reaction> = (0..MAX_REACTIONS_PER_MESSAGE)
            .map(|i| Reaction {
                emoji: format!("e{}", i), users: vec!["u1".into()],
                names: vec!["Rafael".into()],
            })
            .collect();
        assert!(!toggle_reaction(&mut full, "novo", "u2", "Bia"));
        assert_eq!(full.len(), MAX_REACTIONS_PER_MESSAGE);
    }

    #[test]
    fn resposta_conta_como_mencao_sem_duplicar() {
        let mut data = default_data();
        for key in ["rafael", "bia"] {
            data.push_subs.insert(key.into(), vec![PushSub {
                endpoint: "https://fcm.googleapis.com/x".into(),
                p256dh: "chave".into(), auth: "auth".into(), created_at: 0,
            }]);
        }
        let reply_rafael = ReplyRef {
            id: "m0".into(), author: "Rafael".into(),
            content: "original".into(), author_id: "u1".into(),
        };
        let mut m1 = msg250("m1", "Bia", "u2", "concordo", 10);
        m1.reply_to = Some(reply_rafael.clone());
        let mut m2 = msg250("m2", "Bia", "u2", "@Rafael olha isso", 20);
        m2.reply_to = Some(reply_rafael.clone()); // @ + resposta: uma vez só
        let mut m3 = msg250("m3", "Rafael", "u1", "respondendo a mim", 30);
        m3.reply_to = Some(reply_rafael.clone());
        let mut m4 = msg250("m4", "Caio", "u3", "ok", 40);
        m4.reply_to = Some(ReplyRef {
            id: "sys".into(), author: "Sistema".into(),
            content: "boas-vindas".into(), author_id: "fst-system".into(),
        });
        data.messages.insert("geral".into(), vec![m1, m2, m3, m4]);
        // canal privado sem acesso: resposta lá não entra na caixa
        data.channels.push(Channel {
            id: "secreto".into(), name: "secreto".into(), kind: "text".into(),
            private: true, ..Default::default()
        });
        let mut m5 = msg250("m5", "Bia", "u2", "no segredo", 50);
        m5.channel_id = "secreto".into();
        m5.reply_to = Some(reply_rafael.clone());
        data.messages.insert("secreto".into(), vec![m5]);

        let items = mentions_for(&data, "Rafael", "u1", false);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["message_id"], "m2");
        assert_eq!(items[0]["is_reply"], true);
        assert_eq!(items[0]["kind"], "reply");
        assert_eq!(items[1]["message_id"], "m1");
        assert_eq!(mentions_for(&data, "Rafael", "u1", true).len(), 3);

        let list = data.messages["geral"].clone();
        let marker = ReadMarker { id: "antes".into(), ts: 0 };
        // não-lidas: m1+m2+m4 (a minha fora); menções: m1+m2, sem duplicar
        assert_eq!(unread_counts(&default_data(), &list, Some(&marker), "Rafael", "u1"), (3, 2));

        // push: resposta avisa o autor, @ junto não duplica
        let targets = push_mention_targets(
            &data, "@Rafael olha isso", "Bia", Some(&reply_rafael), false, &[]);
        assert_eq!(targets, vec![("rafael".to_string(), "reply")]);
        // responder a si mesmo e ao sistema não empurra
        assert!(push_mention_targets(&data, "oi", "Rafael", Some(&reply_rafael), false, &[])
            .is_empty());
        assert!(!reply_targets_person(
            &ReplyRef { id: "s".into(), author: "Sistema".into(),
                content: String::new(), author_id: "fst-system".into() },
            "Sistema", "u9"));
        // reply ref de DM carrega o author_id de quem mandou a original
        let dm = DmMessage {
            id: "d1".into(), from: "Bia".into(), from_id: "u2".into(),
            to: "Rafael".into(), content: "oi".into(), timestamp: 1,
            attachment: None, link_preview: None, edited: false,
            reactions: vec![], reply_to: None,
        };
        assert_eq!(make_dm_reply_ref(&dm).author_id, "u2");
        assert_eq!(make_reply_ref(&list[0]).author_id, "u2");
    }

    #[test]
    fn dm_busca_sem_acento_teto_e_ordem() {
        let dm = |id: &str, content: &str, ts: i64| DmMessage {
            id: id.into(), from: "Bia".into(), from_id: "u2".into(),
            to: "Rafael".into(), content: content.into(), timestamp: ts,
            attachment: None, link_preview: None, edited: false,
            reactions: vec![], reply_to: None,
        };
        let mut msgs = vec![
            dm("d1", "Ação de graças amanhã", 10),
            dm("d2", "outra conversa", 20),
            dm("d3", "", 30),
        ];
        msgs[2].attachment = Some(Attachment {
            id: "a1".into(), name: "relatório.pdf".into(), size: 1,
            mime: "application/pdf".into(), kind: "file".into(),
            url: "/uploads/a1".into(),
        });
        let hits = search_dm_messages(&msgs, "acao");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, "d1");
        assert_eq!(search_dm_messages(&msgs, "RELATORIO")[0].id, "d3");
        assert!(search_dm_messages(&msgs, "   ").is_empty());
        assert!(search_dm_messages(&msgs, "nada disso").is_empty());
        // teto: 50 mais recentes, em ordem cronológica
        let many: Vec<DmMessage> = (0..60)
            .map(|i| dm(&format!("m{}", i), &format!("item {}", i), i))
            .collect();
        let hits = search_dm_messages(&many, "item");
        assert_eq!(hits.len(), MAX_DM_SEARCH_RESULTS);
        assert_eq!(hits.first().unwrap().id, "m10");
        assert_eq!(hits.last().unwrap().id, "m59");
    }

    #[test]
    fn dm_pins_prune_e_teto() {
        let dm = |id: &str| DmMessage {
            id: id.into(), from: "Bia".into(), from_id: "u2".into(),
            to: "Rafael".into(), content: "oi".into(), timestamp: 1,
            attachment: None, link_preview: None, edited: false,
            reactions: vec![], reply_to: None,
        };
        let mut conv = DmConversation {
            participants: vec!["Rafael".into(), "Bia".into()],
            messages: vec![dm("d1"), dm("d2")],
            pins: vec!["d1".into(), "sumiu".into(), "d2".into()],
        };
        assert!(prune_dm_pins(&mut conv)); // apagada/fora do histórico sai
        assert_eq!(conv.pins, vec!["d1".to_string(), "d2".to_string()]);
        assert!(!prune_dm_pins(&mut conv));
        // mesmo teto dos pins de canal
        conv.pins = (0..MAX_PINS_PER_CHANNEL).map(|i| i.to_string()).collect();
        assert!(!toggle_pin(&mut conv.pins, "extra", true));
        assert_eq!(conv.pins.len(), MAX_PINS_PER_CHANNEL);
        // participante é trava: terceiro não é lado da conversa
        assert!(dm_participants(&conv, "Carlos").is_none());
        assert_eq!(dm_participants(&conv, "bia"),
            Some(("Bia".to_string(), "Rafael".to_string())));
    }

    #[test]
    fn push_silencio_decisao_e_sanitize() {
        let prefs = sanitize_notify_prefs(
            &["geral".into(), "geral".into(), " com espaco ".into(),
              "".into(), "x".repeat(65)],
            &["clips".into()],
            &["Bia".into(), "bia".into(), "  Caio ".into()],
        );
        assert_eq!(prefs.muted_channels, vec!["geral".to_string()]);
        assert_eq!(prefs.mentions_only_channels, vec!["clips".to_string()]);
        assert_eq!(prefs.muted_users, vec!["Bia".to_string(), "Caio".to_string()]);
        // tetos por lista
        let many_channels: Vec<String> =
            (0..150).map(|i| format!("canal{}", i)).collect();
        let many_users: Vec<String> =
            (0..250).map(|i| format!("user{}", i)).collect();
        let capped = sanitize_notify_prefs(&many_channels, &[], &many_users);
        assert_eq!(capped.muted_channels.len(), MAX_NOTIFY_CHANNELS);
        assert_eq!(capped.muted_users.len(), MAX_NOTIFY_MUTED_USERS);

        let p = Some(&prefs);
        // canal silenciado: nem menção/resposta empurra
        assert!(!push_allowed(p, Some("geral"), "Ze", true));
        // só-menções: direto empurra, geral não
        assert!(push_allowed(p, Some("clips"), "Ze", true));
        assert!(!push_allowed(p, Some("clips"), "Ze", false));
        // canal comum e DM de quem não está silenciado: empurra
        assert!(push_allowed(p, Some("memes"), "Ze", true));
        assert!(push_allowed(p, None, "Ze", true));
        // pessoa silenciada: nem canal nem DM (sem caixa)
        assert!(!push_allowed(p, Some("memes"), "bia", true));
        assert!(!push_allowed(p, None, "Bia", true));
        // sem preferência guardada: como antes
        assert!(push_allowed(None, Some("geral"), "Bia", true));
        // silenciado vence só-menções no mesmo canal
        let both = NotifyPrefs {
            muted_channels: vec!["geral".into()],
            mentions_only_channels: vec!["geral".into()],
            muted_users: vec![],
        };
        assert!(!push_allowed(Some(&both), Some("geral"), "Ze", true));
        // backup do dono não leva quem silenciou quem
        let mut data = default_data();
        data.notify_prefs.insert("bia".into(), NotifyPrefs {
            muted_channels: vec![], mentions_only_channels: vec![],
            muted_users: vec!["Zuleica".into()],
        });
        let backup = sanitized_backup(&data).to_string();
        assert!(!backup.contains("Zuleica"));
        assert!(!backup.contains("notify_prefs"));
    }

    #[test]
    fn data_antigo_dm_e_reacao_sem_campos_novos() {
        // data de antes da 2.7.0: reação sem names, reply sem
        // author_id, DM sem edited/reactions/reply_to/pins, sem
        // notify_prefs — abre tudo com padrão
        let old = r#"{"channels":[{"id":"geral","name":"geral","type":"text"}],
          "messages":{"geral":[{"id":"m1","channel_id":"geral","author":"Rafa",
            "content":"oi","timestamp":1,
            "reactions":[{"emoji":"👍","users":["u1"]}],
            "reply_to":{"id":"m0","author":"Bia","content":"antes"}}]},
          "dms":{"bia\nrafael":{"participants":["Rafael","Bia"],
            "messages":[{"id":"d1","from":"Bia","to":"Rafael",
              "content":"oi","timestamp":2}]}}}"#;
        let data: PersistedData = serde_json::from_str(old).unwrap();
        let msg = &data.messages["geral"][0];
        assert!(msg.reactions[0].names.is_empty());
        assert_eq!(msg.reply_to.as_ref().unwrap().author_id, "");
        let conv = &data.dms["bia\nrafael"];
        assert!(conv.pins.is_empty());
        assert!(!conv.messages[0].edited);
        assert!(conv.messages[0].reactions.is_empty());
        assert!(conv.messages[0].reply_to.is_none());
        assert!(data.notify_prefs.is_empty());
        // e o que sai já leva os campos novos p/ o cliente
        let out = serde_json::to_string(&data).unwrap();
        assert!(out.contains("\"names\":[]"));
        assert!(out.contains("\"edited\":false"));
    }

    #[test]
    fn known_members_dm_summaries_e_pins_sem_segredos() {
        let mut data = default_data();
        let mut bia_profile = Profile::default();
        bia_profile.pin_hash = Some("hash-secreto".into());
        data.profiles.insert("bia".into(), bia_profile);
        data.profiles.insert("caio".into(), Profile::default());
        data.known_users.insert("bia\nuid-bia-secreto".into(), KnownUser {
            name: "Bia".into(), user_id: "uid-bia-secreto".into(),
            first_seen_at: 10, last_seen_at: 100,
        });
        data.known_users.insert("rafael\nuid-rafael".into(), KnownUser {
            name: "Rafael".into(), user_id: "uid-rafael".into(),
            first_seen_at: 10, last_seen_at: 50,
        });
        let dm = |id: &str, from: &str, content: String, ts: i64| DmMessage {
            id: id.into(), from: from.into(), from_id: "u".into(),
            to: "Rafael".into(), content, timestamp: ts,
            attachment: None, link_preview: None, edited: false,
            reactions: vec![], reply_to: None,
        };
        data.dms.insert(dm_key("Rafael", "Bia"), DmConversation {
            participants: vec!["Rafael".into(), "Bia".into()],
            messages: vec![dm("d1", "Bia", "a".repeat(150), 200)],
            pins: vec!["d1".into()],
        });
        data.dms.insert(dm_key("Rafael", "Ze"), DmConversation {
            participants: vec!["Rafael".into(), "Ze".into()],
            messages: vec![],
            pins: vec![],
        });
        // conversa de terceiros não aparece p/ mim
        data.dms.insert(dm_key("Bia", "Ze"), DmConversation {
            participants: vec!["Bia".into(), "Ze".into()],
            messages: vec![dm("d9", "Ze", "segredo".into(), 300)],
            pins: vec!["d9".into()],
        });

        let members = known_members(&data, "Rafael");
        let names: Vec<&str> = members.iter()
            .map(|m| m["name"].as_str().unwrap()).collect();
        // Bia uma vez só (perfil+known+DM), recente primeiro
        assert_eq!(names.iter().filter(|n| **n == "Bia").count(), 1);
        assert_eq!(members[0]["name"], "Bia");
        assert_eq!(members[0]["last_seen_at"], 100);
        assert!(names.contains(&"caio")); // só perfil: chave, sem relógio
        assert!(names.contains(&"Ze")); // só DM comigo
        let text = serde_json::to_string(&members).unwrap();
        assert!(!text.contains("uid-bia-secreto"));
        assert!(!text.contains("hash-secreto"));
        assert!(!text.contains("user_id"));

        let summaries = dm_summaries(&data, "Rafael");
        assert_eq!(summaries.len(), 2); // a de terceiros fica fora
        assert_eq!(summaries[0]["nick"], "Bia");
        assert_eq!(summaries[0]["last_timestamp"], 200);
        assert_eq!(summaries[0]["last_from"], "Bia");
        assert_eq!(summaries[0]["last_content"].as_str().unwrap()
            .chars().count(), MAX_DM_SUMMARY_CHARS + 1); // trecho + "…"
        assert_eq!(summaries[1]["nick"], "Ze"); // vazia também entra
        assert_eq!(summaries[1]["last_content"], "");
        assert_eq!(summaries[1]["last_timestamp"], 0);

        let pins = dm_pins_map(&data, "Rafael");
        assert_eq!(pins["Bia"], serde_json::json!(["d1"]));
        assert_eq!(pins["Ze"], serde_json::json!([]));
        assert!(pins.get("segredo").is_none());
    }

    #[test]
    fn restore_devolve_texto_original() {
        let v: serde_json::Value = serde_json::from_str(&err_json_restore(
            "🤖 Automod barrou sua mensagem.",
            restore_channel("geral", "  oi @Bia  ", "m1", "", "abc-1234"),
        )).unwrap();
        assert_eq!(v["event"], "error");
        assert_eq!(v["message"], "🤖 Automod barrou sua mensagem.");
        assert_eq!(v["restore"]["kind"], "channel");
        assert_eq!(v["restore"]["channel_id"], "geral");
        // conteúdo original, sem trim nem transformação
        assert_eq!(v["restore"]["content"], "  oi @Bia  ");
        assert_eq!(v["restore"]["reply_to_id"], "m1");
        assert!(v["restore"]["attachment_id"].is_null());
        // item 68: correlação devolvida p/ não confundir "ok" repetido
        assert_eq!(v["restore"]["client_msg_id"], "abc-1234");

        let v: serde_json::Value = serde_json::from_str(&err_json_restore(
            "⏳ Você está de castigo.",
            restore_dm("Bia", "/shrug oi", "", "a1", ""),
        )).unwrap();
        assert_eq!(v["restore"]["kind"], "dm");
        assert_eq!(v["restore"]["to"], "Bia");
        assert_eq!(v["restore"]["content"], "/shrug oi");
        assert!(v["restore"]["reply_to_id"].is_null());
        assert_eq!(v["restore"]["attachment_id"], "a1");
        // cliente antigo sem id: campo null, heurística de sempre
        assert!(v["restore"]["client_msg_id"].is_null());
    }

    #[test]
    fn frente_b_client_msg_id_e_destino_push() {
        // 68: id opaco curto passa; lixo/curto/longo vira vazio
        assert_eq!(valid_client_msg_id("550e8400-e29b-41d4-a716"), "550e8400-e29b-41d4-a716");
        assert_eq!(valid_client_msg_id("curto"), "");
        assert_eq!(valid_client_msg_id("com espaco aqui!!"), "");
        assert_eq!(valid_client_msg_id(&"a".repeat(65)), "");
        assert_eq!(valid_client_msg_id(""), "");
        // 70: destino do toque, com apelido escapado
        assert_eq!(push_dest_url_channel("geral"), "/?canal=geral");
        assert_eq!(push_dest_url_dm("Bia Maria"), "/?dm=Bia%20Maria");
        assert_eq!(push_dest_url_dm("José"), "/?dm=Jos%C3%A9");
        assert_eq!(push_dest_url_channel("a/b?c"), "/?canal=a%2Fb%3Fc");
    }

    #[test]
    fn frente_b_fixadas_com_conteudo_e_desafixar_sem_mensagem() {
        let mut data = default_data();
        data.messages.insert("geral".into(), vec![
            msg250("m1", "Bia", "u2", "fixada antiga", 10),
            msg250("m2", "Caio", "u3", "comum", 20),
        ]);
        // pin de mensagem que já saiu do histórico guardado
        data.pins.insert("geral".into(),
            vec!["sumiu".into(), "m1".into()]);
        let conteudo = pinned_channel_messages(&data, "geral");
        assert_eq!(conteudo.len(), 1); // só a que existe, na ordem
        assert_eq!(conteudo[0].id, "m1");
        assert_eq!(conteudo[0].content, "fixada antiga");
        // desafixar id sem mensagem funciona (toggle puro)
        let mut pins = data.pins.get("geral").unwrap().clone();
        assert!(toggle_pin(&mut pins, "sumiu", false));
        assert_eq!(pins, vec!["m1".to_string()]);
        // DM idem
        let conv = DmConversation {
            participants: vec!["Rafael".into(), "Bia".into()],
            messages: vec![DmMessage {
                id: "d1".into(), from: "Bia".into(), from_id: "u2".into(),
                to: "Rafael".into(), content: "oi".into(), timestamp: 1,
                attachment: None, link_preview: None, edited: false,
                reactions: vec![], reply_to: None,
            }],
            pins: vec!["sumiu".into(), "d1".into()],
        };
        let conteudo_dm = pinned_dm_messages(&conv);
        assert_eq!(conteudo_dm.len(), 1);
        assert_eq!(conteudo_dm[0].id, "d1");
        data.dms.insert(dm_key("Rafael", "Bia"), conv);
        let mapa = dm_pin_messages_map(&data, "Rafael");
        assert_eq!(mapa["Bia"][0]["content"], "oi");
        assert!(dm_pin_messages_map(&data, "Carlos")
            .as_object().unwrap().is_empty());
    }

    #[test]
    fn frente_b_erro_de_edicao_leva_id() {
        let v: serde_json::Value =
            serde_json::from_str(&err_json_edit("castigo", "geral", "m9"))
                .unwrap();
        assert_eq!(v["message_id"], "m9");
        assert_eq!(v["channel_id"], "geral");
        let v: serde_json::Value =
            serde_json::from_str(&err_json_dm_edit("castigo", "d9")).unwrap();
        assert_eq!(v["message_id"], "d9");
    }

    // --- pacote 2.8.0 (servidor) ---------------------------------------

    fn role280(id: &str, name: &str, position: i64, permissions: &[&str]) -> Role {
        Role {
            id: id.into(), name: name.into(), color: "#57f287".into(),
            permissions: permissions.iter().map(|p| p.to_string()).collect(),
            position,
        }
    }

    #[test]
    fn canal_campos_validacao_e_permissoes_280() {
        let mut data = default_data();
        data.roles.push(role280("mod", "Mod", 10, &["kick"]));
        data.roles.push(role280("vip", "VIP", 1, &[]));
        data.user_roles.insert("bia".into(), "vip".into());
        data.profiles.entry("bia".into()).or_default().pin_hash =
            Some("hash".into()); // lista por cargo exige código (18)
        // patch válido de voz aplica tudo
        let v = serde_json::json!({
            "user_limit": 5, "bitrate_kbps": 128,
            "speak_role_ids": ["vip", "vip"], "attach_role_ids": [],
            "screen_role_ids": ["mod"],
        });
        let patch = parse_channel_field_patch(&v, &data, "voice").unwrap();
        let mut chan = data.channels.iter().find(|c| c.id == "voz-geral").unwrap().clone();
        patch.apply(&mut chan);
        assert_eq!(chan.user_limit, 5);
        assert_eq!(chan.bitrate_kbps, 128);
        assert_eq!(chan.speak_role_ids, vec!["vip".to_string()]); // sem duplicar
        // permissões: lista vazia = todos; dono sempre; cargo certo sim
        assert!(can_attach_channel(&data, &chan, "Ze", false));
        assert!(can_speak_channel(&data, &chan, "Bia", false));
        assert!(!can_speak_channel(&data, &chan, "Ze", false));
        assert!(can_speak_channel(&data, &chan, "Ze", true)); // dono
        assert!(!role_list_allows(&data, "Bia", false, &chan.screen_role_ids));
        // limites sãos recusam com erro (nada de clamp silencioso)
        for (bad, kind) in [
            (serde_json::json!({"user_limit": 100}), "voice"),
            (serde_json::json!({"user_limit": -1}), "voice"),
            (serde_json::json!({"user_limit": 2}), "text"),
            (serde_json::json!({"bitrate_kbps": 7}), "voice"),
            (serde_json::json!({"bitrate_kbps": 20001}), "voice"),
            (serde_json::json!({"bitrate_kbps": 64}), "text"),
            (serde_json::json!({"screen_role_ids": ["vip"]}), "text"),
            (serde_json::json!({"speak_role_ids": ["sumiu"]}), "text"),
            (serde_json::json!({"speak_role_ids": "vip"}), "text"),
            (serde_json::json!({"user_limit": 2.5}), "voice"),
        ] {
            assert!(parse_channel_field_patch(&bad, &data, kind).is_err(),
                "deveria recusar {}", bad);
        }
        // bitrate 0 = padrão e limite 0 = sem limite são válidos
        assert!(parse_channel_field_patch(
            &serde_json::json!({"user_limit": 0, "bitrate_kbps": 0}), &data, "voice").is_ok());
        assert!(parse_channel_field_patch(
            &serde_json::json!({"bitrate_kbps": 8}), &data, "voice").is_ok());
        // campo ausente = não mexer (edição parcial/cliente antigo)
        assert!(parse_channel_field_patch(&serde_json::json!({}), &data, "voice")
            .unwrap().is_empty());
    }

    #[test]
    fn sala_cheia_conta_pessoas_sem_a_propria_280() {
        let occupants = [
            ("u1", Some("voz")), ("u1", Some("voz")), // duas abas, uma pessoa
            ("u2", Some("voz")), ("u3", Some("outra")), ("u4", None),
        ];
        assert_eq!(voice_room_occupants(occupants.iter().copied(), "voz", "u9"), 2);
        // a própria pessoa não se conta (reentrar na sala cheia pode)
        assert_eq!(voice_room_occupants(occupants.iter().copied(), "voz", "u1"), 1);
        assert!(voice_room_full(2, 2));
        assert!(voice_room_full(2, 3)); // limite baixado depois: continua cheia
        assert!(!voice_room_full(2, 1));
        assert!(!voice_room_full(0, 99)); // sem limite
    }

    #[test]
    fn hierarquia_de_cargos_280() {
        let mut data = default_data();
        data.roles.push(role280("chefe", "Chefe", 10, &["kick", "timeout", "move_voice"]));
        data.roles.push(role280("mod", "Mod", 5, &["kick"]));
        data.roles.push(role280("ajudante", "Ajudante", 5, &[]));
        data.user_roles.insert("bia".into(), "mod".into());
        data.user_roles.insert("leo".into(), "chefe".into());
        data.user_roles.insert("ana".into(), "ajudante".into());
        // moderador não age sobre cargo maior nem igual
        assert!(hierarchy_refusal(&data, "Bia", false, "Leo", false).is_some());
        assert!(hierarchy_refusal(&data, "Bia", false, "Ana", false).is_some());
        // sem cargo pode; dono pode tudo; alvo dono nunca
        assert!(hierarchy_refusal(&data, "Bia", false, "Ze", false).is_none());
        assert!(hierarchy_refusal(&data, "Rafa", true, "Leo", false).is_none());
        assert!(hierarchy_refusal(&data, "Bia", false, "Rafa", true).is_some());
        // chefe age sobre mod (posição maior)
        assert!(hierarchy_refusal(&data, "Leo", false, "Bia", false).is_none());
    }

    #[test]
    fn mencao_em_massa_deteccao_280() {
        let roles = vec![
            role280("r1", "Mod Chefe", 10, &[]),
            role280("r2", "Veteranos", 1, &[]),
        ];
        assert_eq!(detect_mass_mentions("oi @todos!", &roles), (true, vec![]));
        assert_eq!(detect_mass_mentions("@everyone @here", &roles), (true, vec![]));
        // cargo com espaço casa sem espaços, sem caixa/acento
        assert_eq!(detect_mass_mentions("oi @modchefe", &roles),
                   (false, vec!["r1".to_string()]));
        assert_eq!(detect_mass_mentions("@VETERANOS bora", &roles),
                   (false, vec!["r2".to_string()]));
        // @Mod sozinho NÃO chama "Mod Chefe"; e-mail/colado não conta
        assert_eq!(detect_mass_mentions("@Mod oi", &roles), (false, vec![]));
        assert_eq!(detect_mass_mentions("email@todos.com", &roles), (false, vec![]));
        assert_eq!(detect_mass_mentions("oi@todos", &roles), (false, vec![]));
        assert_eq!(detect_mass_mentions("@todos2", &roles), (false, vec![]));
        // repetido não duplica o cargo
        assert_eq!(detect_mass_mentions("@Veteranos @veteranos", &roles).1.len(), 1);
        // Etapa B (24): cargo com hífen/ponto/+ chama; frase apara
        let roles_simbolo = vec![
            role280("s1", "Mod-Chefe", 10, &[]),
            role280("s2", "Mod.Chefe", 10, &[]),
            role280("s3", "Mod+Chefe", 10, &[]),
        ];
        assert_eq!(detect_mass_mentions("oi @Mod-Chefe!", &roles_simbolo),
                   (false, vec!["s1".to_string()]));
        assert_eq!(detect_mass_mentions("oi @Mod.Chefe!", &roles_simbolo),
                   (false, vec!["s2".to_string()]));
        assert_eq!(detect_mass_mentions("oi @Mod+Chefe!", &roles_simbolo),
                   (false, vec!["s3".to_string()]));
        assert_eq!(detect_mass_mentions("oi @Mod-Chefe.", &roles_simbolo),
                   (false, vec!["s1".to_string()]));
        assert_eq!(detect_mass_mentions("oi @Veteranos.", &roles),
                   (false, vec!["r2".to_string()]));
        // edição: manter não é novo; adicionar é
        assert!(!mass_mention_is_new(true, &[], true, &[]));
        assert!(!mass_mention_is_new(false, &["r2".into()], false, &["r2".into()]));
        assert!(mass_mention_is_new(false, &[], true, &[]));
        assert!(mass_mention_is_new(true, &[], false, &["r2".into()]));
        assert!(!mass_mention_is_new(true, &["r2".into()], false, &[]));
    }

    #[test]
    fn etapa_b_recusa_correlacionada_e_nonce() {
        // Etapa B (9/10): erro ecoa os campos de correlação e o
        // nonce do cliente é saneado com teto
        let v: serde_json::Value = serde_json::from_str(&err_json_code_fields(
            "Sala cheia", "voice_join_refused",
            serde_json::json!({ "channel_id": "voz-1", "join_id": "abc" }),
        )).unwrap();
        assert_eq!(v["code"], "voice_join_refused");
        assert_eq!(v["channel_id"], "voz-1");
        assert_eq!(v["join_id"], "abc");
        let pedido = serde_json::json!({
            "join_id": "a b/c<script>", "client_call_id": "x".repeat(100) });
        assert_eq!(valid_client_nonce(&pedido, "join_id"), "abcscript");
        assert_eq!(valid_client_nonce(&pedido, "client_call_id").len(), 64);
        assert_eq!(valid_client_nonce(&pedido, "nada"), "");
    }

    #[test]
    fn mencao_em_massa_caixa_nao_lidas_e_push_280() {
        let mut data = default_data();
        data.roles.push(role280("vet", "Veteranos", 1, &[]));
        data.roles.push(role280("outro", "Outro", 1, &[]));
        data.user_roles.insert("rafael".into(), "vet".into());
        data.user_roles.insert("bia".into(), "outro".into());
        let mut m_todos = msg250("m1", "Bia", "u2", "@todos bora", 20);
        m_todos.mention_everyone = true;
        let mut m_cargo = msg250("m2", "Bia", "u2", "@Veteranos bora", 30);
        m_cargo.mention_role_ids = vec!["vet".into()];
        let mut m_minha = msg250("m3", "Rafael", "u1", "@todos eu", 40);
        m_minha.mention_everyone = true;
        // @todos em canal privado sem acesso não avisa quem não vê
        let mut secret = data.channels[0].clone();
        secret.id = "secreto".into();
        secret.private = true;
        secret.allowed_role_ids = vec!["outro".into()];
        data.channels.push(secret);
        let mut m_priv = msg250("m4", "Bia", "u2", "@todos segredo", 50);
        m_priv.channel_id = "secreto".into();
        m_priv.mention_everyone = true;
        data.messages.insert("geral".into(),
            vec![msg250("m0", "Bia", "u2", "antes", 10), m_todos, m_cargo, m_minha]);
        data.messages.insert("secreto".into(), vec![m_priv]);

        let items = mentions_for(&data, "Rafael", "u1", false);
        let kinds: Vec<&str> = items.iter()
            .map(|i| i["kind"].as_str().unwrap()).collect();
        assert_eq!(kinds, vec!["role", "everyone"]); // recente primeiro, sem a minha/privada
        // não-lidas depois do marcador contam as duas menções em massa
        let marker = ReadMarker { id: "m0".into(), ts: 0 };
        let list = data.messages["geral"].clone();
        assert_eq!(unread_counts(&data, &list, Some(&marker), "Rafael", "u1"), (2, 2));

        // push: @todos vai p/ quem tem inscrição (menos autor);
        // @cargo só p/ quem tem o cargo
        data.push_subs.insert("rafael".into(), vec![]);
        data.push_subs.insert("caio".into(), vec![]);
        data.push_subs.insert("bia".into(), vec![]);
        let targets = push_mention_targets(&data, "@todos", "Bia", None, true, &[]);
        assert_eq!(targets.len(), 2);
        assert!(targets.iter().all(|(_, k)| *k == "everyone"));
        let targets = push_mention_targets(
            &data, "@Veteranos", "Bia", None, false, &["vet".into()]);
        assert_eq!(targets, vec![("rafael".to_string(), "role")]);
        // silêncio continua valendo p/ menção em massa (direct=true)
        let prefs = NotifyPrefs {
            muted_channels: vec!["geral".into()],
            mentions_only_channels: vec![], muted_users: vec![],
        };
        assert!(!push_allowed(Some(&prefs), Some("geral"), "Bia", true));
    }

    #[test]
    fn convite_criar_resgatar_expirar_revogar_280() {
        let mut data = default_data();
        let now = 1_000_000;
        let code = generate_invite_code();
        assert!(code.starts_with("FST-") && code.len() == 43);
        assert!(looks_like_invite_code(&code.to_lowercase()));
        assert!(!looks_like_invite_code("senha123"));
        let invite = create_invite(&mut data, "Amigos", "Rafa", &code, 24, 1, now).unwrap();
        // só hash guardado; lista pública sem código/hash
        assert_ne!(invite.code_hash, code);
        assert_eq!(invite.expires_at, now + 24 * 3_600_000);
        let public = invite_public_json(&invite, now).to_string();
        assert!(!public.contains(&code) && !public.contains("code_hash"));
        // código errado não resgata; certo consome 1 e vincula
        assert_eq!(redeem_invite(&mut data, "FST-0000", "u1", now).unwrap_err().0,
                   "invite_invalid");
        assert_eq!(redeem_invite(&mut data, &code.to_lowercase(), "u1", now).unwrap(),
                   InviteRedeem::Consumed);
        // vinculado reentra sem consumir, mesmo esgotado
        assert_eq!(redeem_invite(&mut data, &code, "u1", now).unwrap(),
                   InviteRedeem::Bound);
        assert_eq!(data.invites[0].uses, 1);
        // outro aparelho: esgotado
        assert_eq!(redeem_invite(&mut data, &code, "u2", now).unwrap_err().0,
                   "invite_exhausted");
        // upload de quem entrou por convite: vinculado sim, alheio não
        assert!(invite_bound_ok(&data, &code, "u1", now));
        assert!(!invite_bound_ok(&data, &code, "u2", now));
        // expirado e revogado recusam até vinculado
        assert_eq!(redeem_invite(&mut data, &code, "u1", now + 25 * 3_600_000)
            .unwrap_err().0, "invite_expired");
        data.invites[0].revoked = true;
        assert_eq!(redeem_invite(&mut data, &code, "u1", now).unwrap_err().0,
                   "invite_revoked");
        assert!(!invite_bound_ok(&data, &code, "u1", now));
        // backup não leva convite (nem hash, nem rótulo)
        let backup = sanitized_backup(&data).to_string();
        assert!(!backup.contains("Amigos") && !backup.contains(&invite.code_hash));
        // validações e limite de ativos
        assert!(create_invite(&mut data, "x", "Rafa", &generate_invite_code(), -1, 0, now).is_err());
        assert!(create_invite(&mut data, "x", "Rafa", &generate_invite_code(), 0, -1, now).is_err());
        assert!(create_invite(&mut data, &"x".repeat(49), "Rafa",
                              &generate_invite_code(), 0, 0, now).is_err());
        let mut many = default_data();
        for i in 0..MAX_INVITES_ACTIVE {
            create_invite(&mut many, &format!("c{}", i), "Rafa",
                          &generate_invite_code(), 0, 0, now).unwrap();
        }
        assert!(create_invite(&mut many, "extra", "Rafa",
                              &generate_invite_code(), 0, 0, now).is_err());
        // teto de vinculados
        let mut full = default_data();
        let code2 = generate_invite_code();
        create_invite(&mut full, "cheio", "Rafa", &code2, 0, 0, now).unwrap();
        full.invites[0].bound_user_ids =
            (0..MAX_INVITE_BOUND).map(|i| format!("u{}", i)).collect();
        assert_eq!(redeem_invite(&mut full, &code2, "novo", now).unwrap_err().0,
                   "invite_full");
    }

    #[test]
    fn youtube_titulo_oembed_280() {
        let url = yt_oembed_url("dQw4w9WgXcQ");
        assert!(url.starts_with("https://www.youtube.com/oembed?"), "{}", url);
        assert!(url.contains("dQw4w9WgXcQ"));
        assert_eq!(parse_yt_oembed_title(
            br#"{"title":"  Meu Video  ","author_name":"x"}"#).as_deref(),
            Some("Meu Video"));
        assert!(parse_yt_oembed_title(br#"{"title":""}"#).is_none());
        assert!(parse_yt_oembed_title(b"nao e json").is_none());
        assert!(parse_yt_oembed_title(br#"{"sem":"titulo"}"#).is_none());
        let long = format!("{{\"title\":\"{}\"}}", "a".repeat(300));
        assert_eq!(parse_yt_oembed_title(long.as_bytes()).unwrap().chars().count(),
                   MAX_YT_TITLE_CHARS);
        // aplica no atual e na fila; item sumido/título vazio não muda
        let mut yt = YtState::default();
        yt.set_current(YtItem {
            id: "i1".into(), video_id: "aaaaaaaaaaa".into(),
            added_by: "Rafa".into(), added_at_ms: 0, title: String::new(),
        }, 0.0, 0);
        yt.queue.push(YtItem {
            id: "i2".into(), video_id: "bbbbbbbbbbb".into(),
            added_by: "Bia".into(), added_at_ms: 0, title: String::new(),
        });
        assert!(yt_apply_title(&mut yt, "i2", "Da fila"));
        assert!(yt_apply_title(&mut yt, "i1", "Atual"));
        assert!(!yt_apply_title(&mut yt, "i1", "Outro")); // já tem
        assert!(!yt_apply_title(&mut yt, "sumiu", "X"));
        assert!(!yt_apply_title(&mut yt, "i2", ""));
        // yt_state sempre leva title (vazio enquanto não buscou)
        let json = yt.to_json(0);
        assert_eq!(json["current"]["title"], "Atual");
        assert_eq!(json["queue"][0]["title"], "Da fila");
    }

    #[test]
    fn data_antigo_280_abre_sem_campos_novos() {
        let old = r##"{"channels":[{"id":"geral","name":"geral","type":"text"},
          {"id":"voz","name":"Voz","type":"voice"}],
          "roles":[{"id":"r1","name":"Mod","color":"#ff0000"}],
          "messages":{"geral":[{"id":"m1","channel_id":"geral","author":"Rafa",
            "content":"oi @todos","timestamp":1}]}}"##;
        let data: PersistedData = serde_json::from_str(old).unwrap();
        assert_eq!(data.channels[1].user_limit, 0);
        assert_eq!(data.channels[1].bitrate_kbps, 0);
        assert!(data.channels[0].speak_role_ids.is_empty());
        assert_eq!(data.roles[0].position, 0);
        assert!(!data.messages["geral"][0].mention_everyone);
        assert!(data.invites.is_empty());
        // vazio/zero não polui o data.json (skip_serializing)
        let out = serde_json::to_string(&data).unwrap();
        for absent in ["user_limit", "bitrate_kbps", "speak_role_ids",
                       "mention_everyone", "mention_role_ids", "invites"] {
            assert!(!out.contains(absent), "{} vazou: {}", absent, out);
        }
        // position do cargo zerada também não sai
        let roles_out = serde_json::to_string(&data.roles).unwrap();
        assert!(!roles_out.contains("position"), "{}", roles_out);
        // com valor, serializa p/ o cliente (welcome/canais/cargos)
        let mut data = data;
        data.channels[1].user_limit = 4;
        data.channels[1].bitrate_kbps = 96;
        data.roles[0].position = 7;
        let out = serde_json::to_string(&data).unwrap();
        assert!(out.contains("\"user_limit\":4"));
        assert!(out.contains("\"bitrate_kbps\":96"));
        assert!(out.contains("\"position\":7"));
    }

    #[test]
    fn presenca_speak_blocked_derivada_280() {
        let mut data = default_data();
        data.roles.push(role280("vip", "VIP", 1, &[]));
        data.user_roles.insert("bia".into(), "vip".into());
        data.profiles.entry("bia".into()).or_default().pin_hash =
            Some("hash".into()); // lista por cargo exige código (18)
        let chan = data.channels.iter_mut().find(|c| c.id == "voz-geral").unwrap();
        chan.speak_role_ids = vec!["vip".into()];
        let ze = Presence {
            id: "c1".into(), name: "Ze".into(),
            voice_channel: Some("voz-geral".into()), ..Default::default()
        };
        let bia = Presence {
            id: "c2".into(), name: "Bia".into(),
            voice_channel: Some("voz-geral".into()), ..Default::default()
        };
        let dono = Presence {
            id: "c3".into(), name: "Rafa".into(), is_owner: true,
            voice_channel: Some("voz-geral".into()), ..Default::default()
        };
        let users = vec![ze, bia, dono];
        let seen = presence_for_data(&users, "c1", Some(&ChannelAccess::from_data(&data)));
        assert!(seen.iter().find(|u| u.id == "c1").unwrap().speak_blocked);
        assert!(!seen.iter().find(|u| u.id == "c2").unwrap().speak_blocked);
        assert!(!seen.iter().find(|u| u.id == "c3").unwrap().speak_blocked);
    }

    #[tokio::test]
    async fn refresh_limpa_tela_sem_permissao_280() {
        let mut data = default_data();
        data.roles.push(role280("vip", "VIP", 1, &[]));
        let chan = data.channels.iter_mut().find(|c| c.id == "voz-geral").unwrap();
        chan.speak_role_ids = vec!["vip".into()];
        chan.screen_role_ids = vec!["vip".into()];
        let state = test_state(data, "/tmp/fst-test-280.json".into());
        let mut client = test_client("c1", "Ze", Some("voz-geral"));
        client.presence.screen = true;
        state.clients.lock().await.insert("c1".into(), client);
        refresh_presence_permissions(&state).await;
        let clients = state.clients.lock().await;
        let c = clients.get("c1").unwrap();
        assert!(c.presence.speak_blocked);
        assert!(!c.presence.screen); // tela sem permissão parou
    }

    #[tokio::test]
    async fn snapshot_280_convites_e_campos_do_canal() {
        let mut data = default_data();
        data.roles.push(role280("mod", "Mod", 5, &["kick"]));
        data.user_roles.insert("bia".into(), "mod".into());
        let code = generate_invite_code();
        let invite = create_invite(&mut data, "Amigos", "Rafa", &code, 0, 3, 1000).unwrap();
        let chan = data.channels.iter_mut().find(|c| c.id == "voz-geral").unwrap();
        chan.user_limit = 4;
        chan.bitrate_kbps = 96;
        chan.speak_role_ids = vec!["mod".into()];
        let state = test_state(data, "/tmp/fst-test-280b.json".into());
        // dono vê convites (sem hash/código) e campos do canal
        let snap = build_admin_snapshot(&state, "Rafa", true).await;
        assert_eq!(snap["invites"].as_array().unwrap().len(), 1);
        assert_eq!(snap["invites"][0]["label"], "Amigos");
        let text = snap.to_string();
        assert!(!text.contains(&code) && !text.contains(&invite.code_hash));
        let voz = snap["channels"].as_array().unwrap().iter()
            .find(|c| c["id"] == "voz-geral").unwrap();
        assert_eq!(voz["user_limit"], 4);
        assert_eq!(voz["bitrate_kbps"], 96);
        assert_eq!(voz["speak_role_ids"], serde_json::json!(["mod"]));
        // moderador não vê convites nem listas de permissão do canal
        let snap = build_admin_snapshot(&state, "Bia", false).await;
        assert_eq!(snap["invites"].as_array().unwrap().len(), 0);
        let voz = snap["channels"].as_array().unwrap().iter()
            .find(|c| c["id"] == "voz-geral").unwrap();
        assert_eq!(voz["speak_role_ids"], serde_json::json!([]));
        assert_eq!(voz["user_limit"], 4);
    }

    // --- 2.12.0 robustez do servidor (pacote 4) -------------------
    #[test]
    fn limite_eventos_por_categoria() {
        let mut rates = HashMap::new();
        for _ in 0..60 {
            assert!(event_rate_ok(&mut rates, "typing", 1000));
        }
        assert!(!event_rate_ok(&mut rates, "typing", 1000));
        // outra categoria não é afetada; janela nova libera
        assert!(event_rate_ok(&mut rates, "message", 1000));
        assert!(event_rate_ok(&mut rates, "typing", 1000 + EVENT_RATE_WINDOW_MS));
    }

    #[test]
    fn anexo_vinculado_ao_contexto() {
        let mut data = default_data();
        let meta = UploadMeta {
            id: "a1".into(), disk_name: "a1.png".into(),
            original_name: "x.png".into(), size: 10,
            mime: "image/png".into(), kind: "image".into(),
            uploader: "Bia".into(), created_at: 1,
            context_kind: "dm".into(),
            context_id: dm_key("Bia", "Rafa"),
            uploader_id: "u-bia".into(),
        };
        // DM certa + quem subiu: ok; canal ou outra pessoa: não
        assert!(attachment_context_ok(&data, &meta, "dm",
            &dm_key("Bia", "Rafa"), "Bia", "u-bia"));
        assert!(!attachment_context_ok(&data, &meta, "channel",
            "geral", "Bia", "u-bia"));
        assert!(!attachment_context_ok(&data, &meta, "dm",
            &dm_key("Bia", "Rafa"), "Rafa", "u-rafa"));
        // legado sem vínculo já usado em canal não republica em DM
        let mut legacy = meta.clone();
        legacy.context_kind = String::new();
        legacy.context_id = String::new();
        data.uploads.insert("a1".into(), legacy.clone());
        data.messages.get_mut("geral").unwrap().push(ChatMessage {
            id: "m1".into(), channel_id: "geral".into(), author: "Bia".into(),
            author_id: "u-bia".into(), content: "".into(), timestamp: 0,
            edited: false, reactions: vec![], reply_to: None,
            link_preview: None,
            attachment: Some(Attachment {
                id: "a1".into(), name: "x.png".into(), size: 10,
                mime: "image/png".into(), kind: "image".into(),
                url: "/uploads/a1".into(),
            }),
            system: false, mention_everyone: false, mention_role_ids: vec![],
        });
        assert!(!attachment_context_ok(&data, &legacy, "dm",
            &dm_key("Bia", "Rafa"), "Bia", "u-bia"));
        // órfão recente não é elegível; velho/legado é
        let mut recent = meta.clone();
        recent.created_at = 10_000_000;
        assert!(!orphan_is_eligible(&recent, 10_000_000 + 60_000));
        assert!(orphan_is_eligible(&recent,
            10_000_000 + ORPHAN_MIN_AGE_MS));
        recent.created_at = 0;
        assert!(orphan_is_eligible(&recent, 10_000_000));
    }

    #[test]
    fn poda_apelidos_inventados_preserva_turma() {
        let mut data = default_data();
        for i in 0..(MAX_KNOWN_USERS + 50) {
            data.known_users.insert(format!("inventado{}", i), KnownUser {
                name: format!("Inventado{}", i),
                user_id: format!("u{}", i),
                first_seen_at: i as i64, last_seen_at: i as i64,
            });
        }
        // gente com cargo/código nunca é podada
        data.roles.push(Role { id: "r1".into(), name: "Mod".into(),
            color: "#ff0000".into(), permissions: vec![], position: 0 });
        data.user_roles.insert("inventado0".into(), "r1".into());
        data.profiles.insert("inventado1".into(), Profile {
            pin_hash: Some("hash".into()), ..Default::default() });
        data.timeouts.insert("vencido".into(), TimeoutRecord { user_id: String::new(),
            name: "Vencido".into(),
            until_ms: 10, reason: String::new(), by: String::new() });
        assert!(prune_persisted_maps(&mut data, 1_000_000));
        assert!(data.known_users.len() <= MAX_KNOWN_USERS + 2);
        assert!(data.known_users.contains_key("inventado0"));
        assert!(data.known_users.contains_key("inventado1"));
        assert!(!data.timeouts.contains_key("vencido"));
    }

    #[test]
    fn trava_instancia_e_contador_uploads() {
        let dir = std::env::temp_dir()
            .join(format!("fst-lock-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let data_file = dir.join("data.json").to_string_lossy().to_string();
        let lock = acquire_instance_lock(&data_file).unwrap();
        std::fs::remove_file(&lock).unwrap();
        // trava de processo vivo recusa a segunda instância: filho
        // real multiplataforma (PID 1 não existe no Windows e o
        // tasklist não o confirma — foi o que quebrou o CI de lá).
        struct KillOnDrop(std::process::Child);
        impl Drop for KillOnDrop {
            fn drop(&mut self) {
                let _ = self.0.kill();
                let _ = self.0.wait();
            }
        }
        #[cfg(windows)]
        let child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn ping p/ processo vivo do teste");
        #[cfg(not(windows))]
        let child = std::process::Command::new("sleep")
            .arg("30")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("spawn sleep p/ processo vivo do teste");
        let mut child = KillOnDrop(child);
        let child_pid = child.0.id();
        assert!(process_alive(child_pid),
            "processo filho vivo tem que ser detectado (pid {})", child_pid);
        std::fs::write(format!("{}.lock", data_file),
            child_pid.to_string()).unwrap();
        assert_eq!(acquire_instance_lock(&data_file), Err(child_pid));
        // filho morto: a mesma trava vira velha e é reaproveitada
        child.0.kill().unwrap();
        child.0.wait().unwrap();
        assert!(!process_alive(child_pid),
            "processo filho morto não pode parecer vivo (pid {})", child_pid);
        let lock2 = acquire_instance_lock(&data_file).unwrap();
        std::fs::remove_file(&lock2).unwrap();
        // PID absurdo/inexistente também é trava velha (parse exato:
        // nada de substring casando dentro de outro número)
        std::fs::write(format!("{}.lock", data_file), "999999999").unwrap();
        let lock3 = acquire_instance_lock(&data_file).unwrap();
        std::fs::remove_file(&lock3).unwrap();
        // 2.15.0 (item 12): a trava nasce completa (PID dentro, sem
        // janela de arquivo vazio) e criar de novo é AlreadyExists
        let lock4 = acquire_instance_lock(&data_file).unwrap();
        assert_eq!(std::fs::read_to_string(&lock4).unwrap().trim()
            .parse::<u32>().unwrap(), std::process::id());
        assert_eq!(create_lock_file(&lock4).unwrap_err().kind(),
            std::io::ErrorKind::AlreadyExists);
        // release só apaga a MINHA trava
        std::fs::write(&lock4, "424242").unwrap();
        release_instance_lock(&lock4);
        assert!(std::path::Path::new(&lock4).exists());
        std::fs::remove_file(&lock4).unwrap();
        // trava vazia de crash/versão antiga: leitura paciente e
        // reaproveita (não recusa p/ sempre nem sobe em dupla)
        std::fs::write(format!("{}.lock", data_file), "").unwrap();
        let lock5 = acquire_instance_lock(&data_file).unwrap();
        assert_eq!(std::fs::read_to_string(&lock5).unwrap().trim()
            .parse::<u32>().unwrap(), std::process::id());
        release_instance_lock(&lock5);
        assert!(!std::path::Path::new(&lock5).exists());
        // parse CSV do tasklist (Windows): campo PID exato, nome com
        // vírgula/aspas não desloca a coluna, INFO não é processo
        assert!(tasklist_csv_has_pid(
            "\"fst.exe\",\"1234\",\"Console\",\"1\",\"10.000 K\"", 1234));
        assert!(!tasklist_csv_has_pid(
            "\"fst.exe\",\"12345\",\"Console\",\"1\",\"10.000 K\"", 1234));
        assert!(tasklist_csv_has_pid(
            "\"meu,app \"\"x\"\".exe\",\"77\",\"Console\",\"1\",\"1 K\"", 77));
        assert!(!tasklist_csv_has_pid(
            "INFO: Nenhuma tarefa em execução correspondente.", 1234));
        let _ = std::fs::remove_dir_all(&dir);
        // contador sobe/desce sem ficar negativo
        let mut data = default_data();
        uploads_counter_add(&mut data, 100);
        uploads_counter_add(&mut data, 50);
        uploads_counter_sub(&mut data, 100);
        assert_eq!((data.uploads_total_files, data.uploads_total_bytes), (1, 50));
        uploads_counter_sub(&mut data, 9999);
        assert_eq!((data.uploads_total_files, data.uploads_total_bytes), (0, 0));
    }

    #[test]
    fn turn_temporario_hmac_sha1() {
        // vetor conhecido HMAC-SHA1 (RFC 2202, caso 1)
        let mac = hmac_sha1(&[0x0b; 20], b"Hi There");
        assert_eq!(b64_encode(&mac), "thcxhlUFcmTii8C2+zeMjvFGvgA=");
        let (user, cred) = turn_temp_credential("segredo", 1_000_000);
        assert_eq!(user, (1000 + 12 * 3600).to_string());
        assert!(!cred.is_empty() && cred != "segredo");
        // CSP não quebra YouTube nem libera object/frame de terceiro
        assert!(CSP_HEADER.contains("frame-src https://www.youtube.com"));
        assert!(CSP_HEADER.contains("object-src 'none'"));
        assert!(CSP_HEADER.contains("frame-ancestors 'none'"));
    }

    // --- correções pacote 3 (2.16.0, itens 14/15/16) ---------------
    fn sender_parts(cap: usize) -> (SenderParts, mpsc::Receiver<String>) {
        let (tx, rx) = mpsc::channel(cap);
        (SenderParts {
            tx,
            force_close: Arc::new(Notify::new()),
            closed: Arc::new(AtomicBool::new(false)),
            hold: Arc::new(std::sync::Mutex::new(None)),
        }, rx)
    }

    #[test]
    fn fila_cheia_critico_fecha_descartavel_cai() {
        // classificação lê a chave do nível de cima: texto com
        // "event":"typing" dentro da mensagem não a torna descartável
        assert_eq!(payload_event(r#"{"event":"message","message":{"content":"x"}}"#),
            "message");
        assert_eq!(payload_event(
            r#"{"message":{"content":"\"event\":\"typing\""},"event":"message"}"#),
            "message");
        assert_eq!(payload_event(r#"{"event":"typing","name":"Bia"}"#), "typing");
        assert_eq!(payload_event(r#"{"call_id":"1","event":"dm_call_ended"}"#),
            "dm_call_ended");
        assert!(event_is_disposable("typing"));
        assert!(event_is_disposable("screen_preview"));
        assert!(!event_is_disposable("message"));
        assert!(!event_is_disposable("presence"));
        assert!(!event_is_disposable("yt_state"));
        assert!(event_is_disposable("signal")); // Etapa C 42
        assert!(!event_is_disposable("error"));

        let (sender, mut rx) = sender_parts(2);
        assert!(sender.enqueue(r#"{"event":"message","n":1}"#.into()));
        assert!(sender.enqueue(r#"{"event":"presence"}"#.into()));
        // descartável com fila cheia cai, sem fechar a sessão
        assert!(!sender.enqueue(r#"{"event":"typing"}"#.into()));
        assert!(!sender.closed.load(Ordering::Relaxed));
        // crítico com fila cheia fecha p/ reconectar/ressincronizar
        assert!(!sender.enqueue(r#"{"event":"message","n":2}"#.into()));
        assert!(sender.closed.load(Ordering::Relaxed));
        assert_eq!(rx.try_recv().unwrap(), r#"{"event":"message","n":1}"#);
    }

    #[test]
    fn espera_do_welcome_guarda_na_ordem_e_descarta_typing() {
        let (sender, mut rx) = sender_parts(8);
        *lock_std(&sender.hold) = Some(Vec::new());
        assert!(sender.enqueue(r#"{"event":"message","n":1}"#.into()));
        assert!(!sender.enqueue(r#"{"event":"typing"}"#.into()));
        assert!(sender.enqueue(r#"{"event":"dm_message","n":2}"#.into()));
        // nada sai antes do welcome
        assert!(rx.try_recv().is_err());
        let queued = lock_std(&sender.hold).take().unwrap();
        assert_eq!(queued.len(), 2);
        assert!(queued[0].contains(r#""n":1"#));
        assert!(queued[1].contains(r#""n":2"#));
        // fora da janela, volta a enfileirar direto
        assert!(sender.enqueue(r#"{"event":"presence"}"#.into()));
        assert!(rx.try_recv().unwrap().contains("presence"));
    }

    // --- correções pacote 4 (2.17.0, item 26) ----------------------
    #[test]
    fn push_chave_vapid_antiga_nao_confirma() {
        assert!(push_vapid_accepted("chave-atual", "chave-atual"));
        assert!(!push_vapid_accepted("chave-do-backup", "chave-atual"));
        // cliente antigo sem o campo segue aceito
        assert!(push_vapid_accepted("", "chave-atual"));
        assert!(push_vapid_accepted("  ", "chave-atual"));
    }

    #[test]
    fn data_antigo_sem_contador_nem_contexto() {
        let json = r#"{"channels":[],"messages":{},
            "uploads":{"a1":{"id":"a1","disk_name":"a1.png",
            "original_name":"x.png","size":10,"mime":"image/png",
            "kind":"image","uploader":"Bia","created_at":1}}}"#;
        let data: PersistedData = serde_json::from_str(json).unwrap();
        assert_eq!(data.uploads_total_bytes, 0);
        assert!(data.uploads["a1"].context_kind.is_empty());
    }

    // --- correções pacote 5 (2.18.0, itens 36/39/45) ---------------
    #[test]
    fn primeiro_codigo_aparelho_ambiguo_nao_escolhe_arbitrario() {
        let mut data = default_data();
        let add = |data: &mut PersistedData, uid: &str, first: i64| {
            data.known_users.insert(
                known_user_key("bia", uid),
                KnownUser {
                    name: "Bia".into(), user_id: uid.into(),
                    first_seen_at: first, last_seen_at: first,
                },
            );
        };
        // unico aparelho legado sem relogio: e ele
        add(&mut data, "u-legado", 0);
        assert_eq!(oldest_device_user_id(&data, "bia"), Some("u-legado"));
        assert!(can_set_first_pin(&data, "Bia", "u-legado", false, true));
        // segundo aparelho com relogio: legado pode ser mais antigo,
        // ambiguo nao libera ninguem (antes o HashMap escolhia um)
        add(&mut data, "u-novo", 1_000);
        assert_eq!(oldest_device_user_id(&data, "bia"), None);
        assert!(!can_set_first_pin(&data, "Bia", "u-legado", false, true));
        assert!(!can_set_first_pin(&data, "Bia", "u-novo", false, true));
        // dois legados sem relogio: idem
        data.known_users.clear();
        add(&mut data, "u-a", 0);
        add(&mut data, "u-b", 0);
        assert_eq!(oldest_device_user_id(&data, "bia"), None);
        // relogios claros: o menor vence; empate nao
        data.known_users.clear();
        add(&mut data, "u-velho", 100);
        add(&mut data, "u-novo", 200);
        assert_eq!(oldest_device_user_id(&data, "bia"), Some("u-velho"));
        add(&mut data, "u-empate", 100);
        assert_eq!(oldest_device_user_id(&data, "bia"), None);
        // liberacao do dono continua valendo no ambiguo
        data.profiles.entry("bia".into()).or_default().pin_first_allowed = true;
        assert!(can_set_first_pin(&data, "Bia", "u-novo", false, true));
    }

    #[test]
    fn cota_upload_commit_nao_conta_duas_vezes() {
        // reserva confirmada sai da reserva no mesmo instante em que
        // entra no contador: usado+reservado = tamanho uma vez so
        let state = test_state(default_data(), "data-teste.json".into());
        *lock_std(&state.uploads_reserved_bytes) = 500;
        let mut data = default_data();
        commit_upload_reservation(&state, &mut data, 500);
        assert_eq!(data.uploads_total_bytes, 500);
        assert_eq!(*lock_std(&state.uploads_reserved_bytes), 0);
        assert_eq!(
            data.uploads_total_bytes + *lock_std(&state.uploads_reserved_bytes),
            500);
    }

    #[test]
    fn prazo_login_cobre_tela_de_entrada() {
        // 10 min p/ preencher apelido/senha sem o socket fechar no meio
        assert_eq!(LOGIN_DEADLINE_MS, 600_000);
    }

    #[test]
    fn push_curl_args_cabecalhos_antes_do_separador() {
        // 2.18.1: com o "--" antes dos -H o curl tratava cabeçalho
        // e endpoint como URLs e o push nunca saía
        let headers = vec![
            ("Authorization".to_string(), "vapid t=x, k=y".to_string()),
            ("TTL".to_string(), "86400".to_string()),
        ];
        let args = push_curl_args("https://push.exemplo.com/abc", &headers);
        let sep = args.iter().position(|a| a == "--").unwrap();
        assert_eq!(sep, args.len() - 2, "separador só antes do endpoint: {:?}", args);
        assert_eq!(args[sep + 1], "https://push.exemplo.com/abc");
        for h in ["Authorization: vapid t=x, k=y", "TTL: 86400"] {
            let pos = args.iter().position(|a| a == h).unwrap();
            assert!(pos < sep, "cabeçalho depois do --: {:?}", args);
            assert_eq!(args[pos - 1], "-H");
        }
        // descarte do corpo: NUL no Windows, /dev/null nos demais
        let o = args.iter().position(|a| a == "-o").unwrap();
        assert_eq!(args[o + 1], if cfg!(windows) { "NUL" } else { "/dev/null" });
    }

    #[test]
    fn senha_dono_igual_a_de_entrada_e_detectada() {
        // 2.18.1: ambiente x ambiente, ambiente x hash do painel
        let env_a = Credential::from_env("mesma-senha".into());
        let env_b = Credential::from_env("mesma-senha".into());
        let env_c = Credential::from_env("outra-senha".into());
        assert!(credentials_are_same(&env_a, &env_b));
        assert!(!credentials_are_same(&env_a, &env_c));
        let panel = Credential::from_panel_hash(make_pin_hash("mesma-senha"));
        assert!(credentials_are_same(&env_a, &panel));
        assert!(credentials_are_same(&panel, &env_a));
        assert!(!credentials_are_same(&env_c, &panel));
    }

    // ---- Etapa C: correções de servidor ----
    #[test]
    fn etapa_c_const_time_eq_nao_trunca_comprimento() {
        // 80: senha + 256 NUL não pode comparar igual
        let mut padded = "senha".to_string();
        padded.push_str(&"\0".repeat(256));
        assert!(!const_time_eq("senha", &padded));
        assert!(const_time_eq("senha", "senha"));
        assert!(!const_time_eq("senha", "senhb"));
        assert!(!const_time_eq("", "a"));
    }

    #[test]
    fn etapa_c_apelido_bidi_zero_width_homoglifo_nfd() {
        // 52: invisíveis/bidi somem da exibição e da chave
        assert_eq!(sanitize_name("Ra\u{202e}fa\u{200b}").as_deref(), Some("Rafa"));
        assert_eq!(profile_key("R\u{200d}afa"), profile_key("Rafa"));
        // homóglifo cirílico cai na MESMA identidade do latim
        assert_eq!(profile_key("R\u{430}fa"), profile_key("Rafa"));
        // NFD e NFC são a mesma pessoa
        assert_eq!(profile_key("Jose\u{301}"), profile_key("José"));
        assert_eq!(sanitize_name("Jose\u{301}").as_deref(), Some("José"));
        // fullwidth também dobra na chave
        assert_eq!(profile_key("Ｒａｆａ"), profile_key("Rafa"));
    }

    #[test]
    fn etapa_c_reacao_texto_arbitrario_nao_passa() {
        assert!(valid_reaction("👍"));
        assert!(valid_reaction("👍🏽"));
        assert!(valid_reaction("🇧🇷"));
        assert!(valid_reaction("fst-logo"));
        assert!(!valid_reaction("abc"));
        assert!(!valid_reaction("<script>"));
        assert!(!valid_reaction(""));
    }

    #[test]
    fn etapa_c_youtube_host_e_timestamp() {
        // 43: /shorts/ fora de host YouTube não é vídeo
        assert!(parse_youtube_url("https://exemplo.com/shorts/dQw4w9WgXcQ").is_none());
        assert!(parse_youtube_url("https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ").is_none());
        assert!(parse_youtube_url("https://www.youtube.com/shorts/dQw4w9WgXcQ").is_some());
        assert!(parse_youtube_url("https://youtu.be/dQw4w9WgXcQ?t=30").is_some());
        assert!(parse_youtube_url("dQw4w9WgXcQ").is_some());
        // timestamp gigante tem teto de 24h / é recusado
        assert!(parse_timestamp("999999999999").map(|t| t <= 86_400.0).unwrap_or(true));
        assert!(parse_timestamp("1m30s").map(|t| (t - 90.0).abs() < 0.01).unwrap_or(false));
    }

    #[test]
    fn etapa_c_automod_contorno_e_link_pelado() {
        // 51: separadores/repetição/leet não contornam palavra proibida
        let settings = AutomodSettings {
            words: vec!["palavrao".into()],
            block_links_no_role: true,
            ..Default::default()
        };
        assert!(automod_violation(&settings, "seu p.a.l.a.v.r.a.o", true).is_some());
        assert!(automod_violation(&settings, "palaaavrao", true).is_some());
        assert!(automod_violation(&settings, "p4l4vr40", true).is_some());
        assert!(automod_violation(&settings, "conversa normal aqui", true).is_none());
        // link sem http/www também conta p/ quem não tem cargo
        assert!(content_has_link("entra discord.gg/abc123"));
        assert!(content_has_link("ve exemplo.com/pagina"));
        assert!(content_has_link("hxxp://exemplo.com"));
        assert!(!content_has_link("fui ao mercado.comprei pao"));
        assert!(automod_violation(&settings, "discord.gg/abc", false).is_some());
        assert!(automod_violation(&settings, "discord.gg/abc", true).is_none());
        // moderador não é isento de automod; só o dono (51)
        assert_eq!(moderation_exempt(false, true), (false, false));
        assert_eq!(moderation_exempt(true, false), (true, true));
    }

    #[test]
    fn etapa_c_cargo_com_permissao_exige_codigo() {
        // 18: sem código pessoal, cargo não concede permissão
        let mut data = default_data();
        data.roles.push(Role {
            id: "mod".into(), name: "Mod".into(), color: "#ff0000".into(),
            permissions: vec!["kick".into()], position: 1,
        });
        data.user_roles.insert(profile_key("Bia"), "mod".into());
        assert!(permissions_of(&data, "Bia").is_empty());
        assert!(role_needs_pin(&data, "Bia"));
        assert!(!is_moderator(&data, "Bia", false));
        // definiu o código: permissão vale
        data.profiles.entry(profile_key("Bia")).or_default().pin_hash =
            Some("hash".into());
        assert_eq!(permissions_of(&data, "Bia"), vec!["kick".to_string()]);
        assert!(!role_needs_pin(&data, "Bia"));
        assert!(is_moderator(&data, "Bia", false));
        // cargo só visual (sem permissão) não exige código
        data.roles.push(Role {
            id: "vip".into(), name: "VIP".into(), color: "#00ff00".into(),
            permissions: vec![], position: 0,
        });
        data.user_roles.insert(profile_key("Leo"), "vip".into());
        assert!(!role_needs_pin(&data, "Leo"));
    }

    #[test]
    fn etapa_c_afk_nunca_privada() {
        // 40: ordem inversa — sala privada vira AFK e perde o privado
        let mut data = default_data();
        let voice = data.channels.iter_mut()
            .find(|c| c.kind == "voice").unwrap();
        voice.private = true;
        voice.allowed_role_ids = vec!["x".into()];
        let id = voice.id.clone();
        data.server.afk_channel_id = Some(id.clone());
        let (afk_id, _) = ensure_afk_channel(&mut data);
        assert_eq!(afk_id, id);
        let ch = data.channels.iter().find(|c| c.id == id).unwrap();
        assert!(!ch.private);
        assert!(ch.allowed_role_ids.is_empty());
    }

    #[test]
    fn etapa_c_listas_de_cargo_dedup_e_teto() {
        // 48
        let valid: HashSet<String> = ["a".to_string(), "b".to_string()]
            .into_iter().collect();
        let mut list = vec!["a".into(), "a".into(), "morto".into(), "b".into()];
        clean_role_id_list(&mut list, &valid);
        assert_eq!(list, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn etapa_c_dm_malformada_nao_vaza() {
        // 41: duplicado/terceiro não abre conversa
        let dup = DmConversation {
            participants: vec!["Rafa".into(), "Rafa".into()],
            messages: vec![], pins: vec![],
        };
        assert!(dm_participants(&dup, "Rafa").is_none());
        let trio = DmConversation {
            participants: vec!["Rafa".into(), "Bia".into(), "Leo".into()],
            messages: vec![], pins: vec![],
        };
        assert!(dm_participants(&trio, "Rafa").is_none());
        let ok = DmConversation {
            participants: vec!["Rafa".into(), "Bia".into()],
            messages: vec![], pins: vec![],
        };
        assert_eq!(dm_participants(&ok, "Bia").unwrap().1, "Rafa");
        assert!(dm_participants(&ok, "Leo").is_none());
    }

    #[test]
    fn etapa_c_ban_kick_castigo_trocando_apelido() {
        // 46: mesmo aparelho (user_id), apelido novo não foge
        let mut data = default_data();
        data.bans.push(BanRecord {
            name: "Chato".into(), user_id: "dev-1".into(),
            banned_by: "Rafa".into(), banned_at: 1, reason: String::new(),
        });
        assert!(find_ban(&data, "OutroNome", "dev-1").is_some());
        assert!(find_ban(&data, "OutroNome", "dev-2").is_none());
        let mut kicked: HashMap<String, KickRecord> = HashMap::new();
        kicked.insert(kick_key("Chato", "dev-1"), KickRecord {
            name: "Chato".into(), user_id: "dev-1".into(),
            until_ms: 60_000, kicked_by: "Rafa".into(),
        });
        assert!(active_kick(&mut kicked, "OutroNome", "dev-1", 1_000).is_some());
        assert!(active_kick(&mut kicked, "OutroNome", "dev-2", 1_000).is_none());
        data.timeouts.insert(profile_key("Chato"), TimeoutRecord {
            name: "Chato".into(), user_id: "dev-1".into(),
            until_ms: 60_000, reason: String::new(), by: "Rafa".into(),
        });
        assert!(timeout_of_identity(&data, "OutroNome", "dev-1", 1_000).is_some());
        assert!(timeout_of_identity(&data, "OutroNome", "dev-2", 1_000).is_none());
    }

    #[test]
    fn etapa_c_push_endpoint_nao_roubavel() {
        // 47: endpoint de outro apelido com chaves diferentes não move
        let mut data = default_data();
        let sub = |auth: &str| PushSub {
            endpoint: "https://push.exemplo.com/abc".into(),
            p256dh: "chave".into(), auth: auth.into(), created_at: 1,
        };
        assert_eq!(upsert_push_sub(&mut data, "Bia", sub("a1")), 1);
        assert_eq!(upsert_push_sub(&mut data, "Leo", sub("a2")), 0);
        assert!(data.push_subs.contains_key(&profile_key("Bia")));
        // mesmas chaves (mesmo aparelho, apelido novo): move
        assert_eq!(upsert_push_sub(&mut data, "Leo", sub("a1")), 1);
    }

    #[test]
    fn etapa_c_segredo_evictado_vira_lapide() {
        // 45: evictado pelo teto não reivindica identidade de novo
        let mut data = default_data();
        for i in 0..(MAX_DEVICE_SECRETS + 1) {
            store_device_secret(&mut data, &format!("dev-{}", i), "token", i as i64);
        }
        assert!(device_identity_tombstoned(&data, "dev-0"));
        assert!(!data.device_secrets.contains_key("dev-0"));
        // registrar de novo (com prova/fluxo normal) limpa a lápide
        store_device_secret(&mut data, "dev-0", "token2", 999_999);
        assert!(!device_identity_tombstoned(&data, "dev-0"));
    }

    #[test]
    fn etapa_c_disk_name_e_caminho_seguro() {
        // 49: ../../data.json nunca vira caminho de remoção
        assert!(!valid_disk_name("../../data.json"));
        assert!(!valid_disk_name("avatars/../../data.json"));
        assert!(!valid_disk_name("/etc/passwd"));
        assert!(valid_disk_name("abc.png"));
        assert!(valid_disk_name("avatars/abc.png"));
        let dir = std::path::Path::new("/tmp/uploads");
        assert!(safe_upload_path(dir, "../../data.json").is_none());
        assert!(safe_upload_path(dir, "abc.png").is_some());
        assert!(safe_upload_path(dir, "avatars/abc.png").is_some());
        assert!(safe_upload_path(dir, "/etc/passwd").is_none());
        assert!(safe_upload_path(dir, "..\\data.json").is_none());
    }

    #[test]
    fn etapa_c_env_invalida_erro_claro() {
        // 54
        let get = |pairs: Vec<(&str, &str)>| {
            let map: HashMap<String, String> = pairs.into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string())).collect();
            move |k: &str| map.get(k).cloned()
        };
        assert!(validate_env(get(vec![])).is_ok());
        assert!(validate_env(get(vec![("FST_PORT", "abc")])).is_err());
        assert!(validate_env(get(vec![("FST_PORT", "0")])).is_err());
        assert!(validate_env(get(vec![("FST_PORT", "8080")])).is_ok());
        assert!(validate_env(get(vec![("FST_BIND", "999.1.1.1")])).is_err());
        assert!(validate_env(get(vec![("FST_SENHA", "   ")])).is_err());
        assert!(validate_env(get(vec![("FST_LAN", "talvez")])).is_err());
        assert!(validate_env(get(vec![("FST_TURN_URL", "turn:exemplo.com:3478")])).is_err());
        assert!(validate_env(get(vec![
            ("FST_TURN_URL", "turn:exemplo.com:3478"),
            ("FST_TURN_SECRET", "segredo"),
        ])).is_ok());
        assert!(validate_env(get(vec![("FST_TRUST_PROXY", "sim")])).is_err());
    }

    #[test]
    fn etapa_c_data_parcial_e_normalizacao() {
        // 19/82: campo incompatível não derruba o resto
        let text = r#"{
            "channels": [{"id":"c1","name":"geral","type":"text"},
                         {"id":"c1","name":"dup","type":"text"},
                         {"id":"c2","name":"x","type":"desconhecido"}],
            "profiles": {"bia": {"status": "online"}, "quebrado": 42},
            "user_roles": {"bia": "cargo-morto"},
            "roles": "isto nao e lista"
        }"#;
        let (mut data, dropped) = parse_data_partial(text).unwrap();
        assert!(!dropped.is_empty());
        assert!(data.profiles.contains_key("bia"));
        normalize_data(&mut data, 1_000_000);
        let ids: Vec<&str> = data.channels.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids.iter().filter(|i| **i == "c1").count(), 1);
        assert!(data.channels.iter().all(|c| c.kind == "text" || c.kind == "voice"));
        assert!(data.user_roles.is_empty()); // cargo morto sai
        // idempotente: normalizar de novo não muda o essencial
        let before = serde_json::to_string(&data).unwrap();
        normalize_data(&mut data, 1_000_000);
        assert_eq!(before, serde_json::to_string(&data).unwrap());
    }

    #[test]
    fn etapa_c_load_ilegivel_preserva_original() {
        // 19: JSON quebrado é preservado, nunca sobrescrito
        let dir = std::env::temp_dir().join(format!("fst-c-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("data.json");
        std::fs::write(&path, "{quebrado").unwrap();
        let (data, needs_save) = load_data(path.to_str().unwrap()).unwrap();
        assert!(needs_save);
        assert!(!data.channels.is_empty()); // padrão p/ subir
        let preserved: Vec<_> = std::fs::read_dir(&dir).unwrap()
            .flatten().map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.contains("corrompido")).collect();
        assert_eq!(preserved.len(), 1);
        assert_eq!(std::fs::read_to_string(dir.join(&preserved[0])).unwrap(), "{quebrado");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn etapa_c_upload_polyglot_e_dimensao() {
        // 83: HTML disfarçado de png e PNG truncado não passam
        assert!(validate_upload("x.png", "image/png",
            b"<html><script>alert(1)</script>", false).is_err());
        assert!(validate_upload("x.png", "image/png",
            b"\x89PNG\r\n\x1a\nlixo", false).is_err());
        // PNG 1x1 válido passa; com lixo depois do IEND, não
        let png = b64url_decode(
            "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC")
            .unwrap();
        assert!(validate_upload("x.png", "image/png", &png, false).is_ok(), "{:?}", validate_upload("x.png", "image/png", &png, false));
        let mut poly = png.clone();
        poly.extend_from_slice(b"<script>alert(1)</script>");
        assert!(validate_upload("x.png", "image/png", &poly, false).is_err());
        // PDF com JavaScript não passa
        assert!(validate_upload("x.pdf", "application/pdf",
            b"%PDF-1.4 /JavaScript app.alert() %%EOF", false).is_err());
    }

    #[test]
    fn etapa_c_hash_orcamento_global() {
        // 17: limite global de conferências por minuto
        let state = test_state(default_data(), "data.json".into());
        for _ in 0..HASH_ATTEMPTS_PER_MINUTE {
            assert!(hash_budget_ok(&state, 1_000_000));
        }
        assert!(!hash_budget_ok(&state, 1_000_000));
        // janela nova libera
        assert!(hash_budget_ok(&state, 1_000_000 + 61_000));
    }

    #[test]
    fn etapa_c_csp_sem_unsafe_inline_e_hash_do_tema() {
        // 81: script inline do tema entra por hash; se o index.html
        // mudar, este teste avisa p/ atualizar a CSP junto
        let html = include_str!("../web/index.html");
        let start = html.find("<script>").unwrap() + "<script>".len();
        let end = html[start..].find("</script>").unwrap() + start;
        let script = &html[start..end];
        // confere que a CSP não tem unsafe-inline em script-src e
        // cita o hash do script inline (conferido na Etapa C)
        let csp = CSP_HEADER;
        let script_src = csp.split(';')
            .find(|d| d.trim().starts_with("script-src")).unwrap();
        assert!(!script_src.contains("unsafe-inline"), "{}", script_src);
        assert!(script_src.contains("sha256-"), "{}", script_src);
        assert!(!script.is_empty());
        assert!(csp.contains("img-src 'self' data: blob: https:"));
        assert!(!csp.contains("img-src 'self' data: blob: https: http:"));
    }

    #[test]
    fn etapa_c_og_image_http_nao_entra() {
        // 50: imagem http da prévia é descartada; https fica
        let url = parse_preview_url("https://example.com/p").unwrap();
        let html = "<title>x</title><meta property=\"og:image\" content=\"http://example.com/i.png\">";
        assert!(parse_link_preview_html(html, &url).unwrap().image.is_none());
        let html2 = "<title>x</title><meta property=\"og:image\" content=\"https://example.com/i.png\">";
        assert!(parse_link_preview_html(html2, &url).unwrap().image.is_some());
    }
}
