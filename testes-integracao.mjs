// Testes de integracao (servidor real). Robustez Windows (2.18.1):
// arquivos em os.tmpdir() unico por execucao (nada de /tmp fixo, que
// no Windows nao existe como esperado e herdava data/.lock velhos),
// prazos generosos com espera por condicao, processo encerrado e
// esperado sair (com .lock apagado) antes de reusar porta/data.
import { spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";

import { fileURLToPath } from "node:url";
import path from "node:path";
const BIN = process.env.FST_BIN || path.join(path.dirname(fileURLToPath(import.meta.url)), "target", "release", process.platform === "win32" ? "fst.exe" : "fst");
const TMP = fs.mkdtempSync(path.join(os.tmpdir(), "fst-test-"));
const tmpPath = (nome) => path.join(TMP, nome);
let passed = 0, failed = 0;
function check(name, cond, extra = "") {
  if (cond) { passed++; console.log("  OK  " + name); }
  else { failed++; console.log("  FAIL " + name + " " + extra); }
}
const sleep = (ms) => new Promise(r => setTimeout(r, ms));
// espera de assentamento (checagem negativa/presenca): no Windows
// lento 200-600ms nao bastava; minimo de 1s, sem mexer nos sleeps
// que medem posicao do YouTube
const settle = (ms = 400) => sleep(Math.max(ms, 1000));
// fetch com prazo: servidor travado nao pendura a suite inteira
async function fetchT(url, opts = {}) {
  return fetch(url, { ...opts, signal: AbortSignal.timeout(20000) });
}
// item 24: troca o token de uso único do welcome pelo cookie de
// anexo; devolve o header Cookie p/ baixar /uploads
async function uploadCookie(port, welcome) {
  const r = await fetchT(`http://127.0.0.1:${port}/api/upload-session`, {
    method: "POST",
    headers: { "X-FST-Upload-Token": welcome?.upload_session_token || "" },
  });
  const setCookie = (r.headers.getSetCookie?.() || [])[0] || "";
  return { status: r.status, cookie: setCookie.split(";")[0] };
}
function spawnServer(port, env = {}, dataFile) {
  const proc = spawn(BIN, [], {
    env: { ...process.env, FST_PORT: String(port), FST_DATA_FILE: dataFile, ...env },
    stdio: ["ignore", "pipe", "pipe"],
  });
  proc._dataFile = dataFile;
  proc._saida = "";
  const guarda = (d) => { proc._saida = (proc._saida + d).slice(-4000); };
  proc.stdout.on("data", guarda);
  proc.stderr.on("data", guarda);
  return proc;
}
function startServer(port, env = {}) {
  const dataFile = tmpPath(`fst-test-data-${port}.json`);
  for (const f of [dataFile, dataFile + ".lock"])
    try { fs.unlinkSync(f); } catch {}
  const proc = spawnServer(port, env, dataFile);
  return { proc, dataFile };
}
// espera o processo sair de verdade (Windows demora a liberar
// porta/arquivos); mata de novo se passar do prazo
function waitExit(proc, timeout = 20000) {
  if (proc.exitCode !== null || proc.signalCode) return Promise.resolve(proc.exitCode);
  return new Promise((resolve) => {
    const t = setTimeout(() => {
      try { proc.kill("SIGKILL"); } catch {}
      setTimeout(() => resolve(proc.exitCode), 3000);
    }, timeout);
    proc.once("exit", (code) => { clearTimeout(t); resolve(code); });
  });
}
async function stopServer(alvo) {
  const proc = alvo?.proc || alvo;
  if (!proc) return;
  try { proc.kill(); } catch {}
  await waitExit(proc);
  const dataFile = alvo?.dataFile || proc._dataFile;
  if (dataFile) try { fs.unlinkSync(dataFile + ".lock"); } catch {}
}
async function waitHealth(port, proc = null) {
  const limite = Date.now() + 60000;
  while (Date.now() < limite) {
    if (proc && (proc.exitCode !== null || proc.signalCode)) {
      console.log(`  (servidor da porta ${port} saiu antes: ${proc._saida || ""})`);
      return false;
    }
    try {
      const r = await fetchT(`http://127.0.0.1:${port}/api/health`,
        { signal: AbortSignal.timeout(3000) });
      if (r.ok) return true;
    } catch {}
    await settle(250);
  }
  console.log(`  (health da porta ${port} nao respondeu em 60s ${proc?._saida || ""})`);
  return false;
}
class Client {
  constructor(port, name, userId) {
    this.name = name; this.userId = userId; this.msgs = []; this.waiters = [];
    this.ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
    this.ws.onmessage = (ev) => {
      let m; try { m = JSON.parse(ev.data); } catch { return; }
      this.msgs.push(m);
      this.waiters = this.waiters.filter(w => !w(m));
    };
  }
  open() {
    return new Promise((res, rej) => {
      const t = setTimeout(() => rej(new Error("ws open timeout " + this.name)), 30000);
      this.ws.onopen = () => { clearTimeout(t); res(); };
      this.ws.onerror = (e) => { clearTimeout(t); rej(e); };
    });
  }
  send(o) { this.ws.send(typeof o === "string" ? o : JSON.stringify(o)); }
  // prazo generoso: espera por condicao, nao por relogio curto
  waitFor(pred, timeout = 20000) {
    const found = this.msgs.find(pred);
    if (found) return Promise.resolve(found);
    return new Promise((resolve) => {
      const t = setTimeout(() => resolve(null), Math.max(timeout, 20000));
      this.waiters.push((m) => { if (pred(m)) { clearTimeout(t); resolve(m); return true; } return false; });
    });
  }
  // checagem negativa: espera curta mas suficiente p/ Windows lento
  async waitAbsent(pred, timeout = 2000) {
    const limite = Date.now() + timeout;
    while (Date.now() < limite) {
      const found = this.msgs.find(pred);
      if (found) return found;
      await sleep(100);
    }
    return this.msgs.find(pred) || null;
  }
  clear() { this.msgs = []; }
  close() { try { this.ws.close(); } catch {} }
}

// ---------- servidor principal ----------
const { proc, dataFile } = startServer(3199);
check("servidor sobe", await waitHealth(3199));
const cfg = await (await fetchT("http://127.0.0.1:3199/api/config")).json();
check("config sem senha + STUN", cfg.senha_required === false && cfg.ice_servers.length >= 1);
const home = await (await fetchT("http://127.0.0.1:3199/")).text();
check("index servido com logo", home.includes("logo.png") && home.includes("Fracos e sem talento"));
const logoRes = await fetchT("http://127.0.0.1:3199/logo.png");
check("logo.png servida", logoRes.ok && (logoRes.headers.get("content-type") || "").includes("png"));

const A = new Client(3199, "Rafa", "user-a"); await A.open();
const B = new Client(3199, "Bia", "user-b"); await B.open();
const C = new Client(3199, "Caio", "user-c"); await C.open();
A.send({ event: "hello", name: "Rafa", user_id: "user-a" });
B.send({ event: "hello", name: "Bia", user_id: "user-b" });
C.send({ event: "hello", name: "Caio", user_id: "user-c" });
const wA = await A.waitFor(m => m.event === "welcome");
const wB = await B.waitFor(m => m.event === "welcome");
const wC = await C.waitFor(m => m.event === "welcome");
check("welcome com canais e histórico", !!wA && wA.channels.length >= 6 && !!wA.messages.geral);
const pres = await A.waitFor(m => m.event === "presence" && m.users.filter(u => u.name).length === 3);
check("presença com 3 usuários", !!pres);

// chat
A.clear(); B.clear();
A.send({ event: "message", channel_id: "geral", content: "oi @Bia <script>alert(1)</script>" });
const chatB = await B.waitFor(m => m.event === "message" && m.message.author === "Rafa");
check("chat chega ao outro", !!chatB && chatB.message.author === "Rafa");
const msgId = chatB.message.id;
// editar a própria
A.send({ event: "edit_message", channel_id: "geral", message_id: msgId, content: "oi @Bia (editado)" });
const edited = await B.waitFor(m => m.event === "message_updated" && m.message.edited);
check("editar própria mensagem", !!edited && edited.message.content.includes("editado"));
// B tenta editar a do A: não pode
B.clear();
B.send({ event: "edit_message", channel_id: "geral", message_id: msgId, content: "hackeado" });
await settle(500);
check("não edita mensagem alheia", !B.msgs.some(m => m.event === "message_updated" && m.message.content === "hackeado"));
// reação alterna
B.send({ event: "reaction", channel_id: "geral", message_id: msgId, emoji: "🔥" });
const react = await A.waitFor(m => m.event === "message_updated" && m.message.reactions?.length === 1);
check("reação registrada", !!react);
B.send({ event: "reaction", channel_id: "geral", message_id: msgId, emoji: "🔥" });
const unreact = await A.waitFor(m => m.event === "message_updated" && m.message.reactions?.length === 0, 3000);
check("reação alterna (tira)", !!unreact);
// digitando
A.clear();
B.send({ event: "typing", channel_id: "geral" });
check("indicador digitando", !!(await A.waitFor(m => m.event === "typing" && m.name === "Bia")));
// criar canal
A.send({ event: "create_channel", name: "Teste Canal", type: "text" });
const newChan = await B.waitFor(m => m.event === "channel_created");
check("criar canal de texto (nome sanitizado)", !!newChan && newChan.channel.name === "teste-canal");
// mensagem gigante é ignorada
B.clear();
A.send({ event: "message", channel_id: "geral", content: "x".repeat(5000) });
await settle(400);
check("mensagem acima do limite ignorada", !B.msgs.some(m => m.event === "message"));
// JSON malformado não derruba
A.send("{isso nao e json");
A.send({ event: "ping" });
check("JSON malformado não quebra (pong vem)", !!(await A.waitFor(m => m.event === "pong")));

// voz + sinalização
A.send({ event: "voice_join", channel_id: "voz-geral" });
B.send({ event: "voice_join", channel_id: "voz-geral" });
await settle(300);
B.clear(); C.clear();
A.send({ event: "signal", to: wB.client_id, type: "description", description: { type: "offer", sdp: "fake" } });
const sig = await B.waitFor(m => m.event === "signal");
check("sinal WebRTC chega ao destinatário com remetente carimbado", !!sig && sig.from === wA.client_id);
await settle(300);
check("sinal NÃO vaza para terceiro", !C.msgs.some(m => m.event === "signal"));
// C fora da voz não sinaliza para A
A.clear();
C.send({ event: "signal", to: wA.client_id, type: "description", description: { type: "offer", sdp: "x" } });
await settle(400);
check("quem está fora da voz não sinaliza", !A.msgs.some(m => m.event === "signal"));
// estado de voz
A.send({ event: "voice_state", muted: true, camera: true });
const vs = await B.waitFor(m => m.event === "presence" && m.users.some(u => u.id === wA.client_id && u.muted && u.camera));
check("voice_state (mudo/câmera) propaga", !!vs);

// --- leva 1: responder / fixar / espectadores (AO VIVO) ---
A.clear(); B.clear();
B.send({ event: "message", channel_id: "geral", content: "respondendo!", reply_to_id: msgId });
const replyMsg = await A.waitFor(m => m.event === "message" && m.message.content === "respondendo!");
check("resposta traz citação da original", !!replyMsg && replyMsg.message.reply_to?.id === msgId &&
  replyMsg.message.reply_to.author === "Rafa" && replyMsg.message.reply_to.content.includes("editado"));
B.send({ event: "message", channel_id: "geral", content: "sem citacao", reply_to_id: "nao-existe" });
const plainMsg = await A.waitFor(m => m.event === "message" && m.message.content === "sem citacao");
check("reply_to invalido vira mensagem comum", !!plainMsg && !plainMsg.message.reply_to);
A.send({ event: "message", channel_id: newChan.channel.id, content: "em outro canal" });
const otherChanMsg = await B.waitFor(m => m.event === "message" && m.message.channel_id === newChan.channel.id);
B.send({ event: "message", channel_id: "geral", content: "cruzado", reply_to_id: otherChanMsg.message.id });
const crossMsg = await A.waitFor(m => m.event === "message" && m.message.content === "cruzado");
check("reply de outro canal e ignorado", !!crossMsg && !crossMsg.message.reply_to);

// fixar/desafixar (qualquer um pode)
A.clear(); B.clear(); C.clear();
C.send({ event: "pin_message", channel_id: "geral", message_id: msgId });
const pin1 = await A.waitFor(m => m.event === "pins_updated" && m.pins.includes(msgId));
check("fixar mensagem (qualquer um pode)", !!pin1);
B.send({ event: "pin_message", channel_id: "geral", message_id: msgId });
await settle(400);
check("fixar de novo nao duplica",
  A.msgs.filter(m => m.event === "pins_updated").every(m => m.pins.filter(id => id === msgId).length === 1));
C.clear();
C.send({ event: "pin_message", channel_id: "geral", message_id: "nao-existe" });
await settle(400);
check("fixar mensagem inexistente e ignorado", !C.msgs.some(m => m.event === "pins_updated"));
A.send({ event: "message", channel_id: "geral", content: "fixa essa aqui" });
const pinTarget = await B.waitFor(m => m.event === "message" && m.message.content === "fixa essa aqui");
const pinTargetId = pinTarget.message.id;
A.clear();
B.send({ event: "pin_message", channel_id: "geral", message_id: pinTargetId });
check("segunda mensagem fixada", !!(await A.waitFor(m => m.event === "pins_updated" && m.pins.length === 2)));
B.clear();
A.send({ event: "unpin_message", channel_id: "geral", message_id: msgId });
const unpin = await B.waitFor(m => m.event === "pins_updated" && m.pins.length === 1 && m.pins[0] === pinTargetId);
check("desafixar mensagem", !!unpin);

// espectadores: watch_state validado pelo servidor
A.send({ event: "voice_state", screen: true });
await B.waitFor(m => m.event === "presence" && m.users.some(u => u.id === wA.client_id && u.screen));
A.clear();
B.send({ event: "watch_state", watching: [wA.client_id] });
const watch1 = await A.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB.client_id && (u.watching || []).includes(wA.client_id)));
check("watch_state registra espectador", !!watch1);
C.send({ event: "watch_state", watching: [wA.client_id] });
await settle(400);
const presC = [...A.msgs].reverse().find(m => m.event === "presence");
check("quem esta fora da sala nao vira espectador",
  !!presC && !(presC.users.find(u => u.id === wC.client_id)?.watching || []).includes(wA.client_id));
A.clear();
B.send({ event: "watch_state", watching: [wB.client_id, wC.client_id, "lixo"] });
const watchBad = await A.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB.client_id && (u.watching || []).length === 0));
check("watch_state valida alvo (si mesmo/fora da sala/lixo)", !!watchBad);
A.clear();
B.send({ event: "watch_state", watching: [wA.client_id] });
await A.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB.client_id && (u.watching || []).includes(wA.client_id)));
A.clear();
B.send({ event: "watch_state", watching: [] });
check("parar de assistir sai da contagem", !!(await A.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB.client_id && (u.watching || []).length === 0))));
A.clear();
B.send({ event: "watch_state", watching: [wA.client_id] });
await A.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB.client_id && (u.watching || []).includes(wA.client_id)));
A.clear();
A.send({ event: "voice_state", screen: false });
check("parar a transmissao poda espectadores", !!(await A.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB.client_id && !(u.watching || []).includes(wA.client_id)))));
A.send({ event: "voice_state", screen: true });
await settle(200);
A.clear();
B.send({ event: "watch_state", watching: [wA.client_id] });
await A.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB.client_id && (u.watching || []).includes(wA.client_id)));
A.clear();
B.send({ event: "voice_leave" });
check("sair da sala limpa o assistir", !!(await A.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB.client_id && !u.voice_channel && (u.watching || []).length === 0))));
B.send({ event: "voice_join", channel_id: "voz-geral" });
A.send({ event: "voice_state", screen: false });
await settle(300);

// YouTube juntos
A.clear(); B.clear(); C.clear();
A.send({ event: "yt_play_now", url: "https://youtu.be/dQw4w9WgXcQ?t=1m30s" });
const yt1 = await B.waitFor(m => m.event === "yt_state" && m.current);
check("yt tocar agora (youtu.be + timestamp)", !!yt1 && yt1.current.video_id === "dQw4w9WgXcQ" && yt1.playing && yt1.position_secs >= 89 && yt1.position_secs < 120, JSON.stringify(yt1));
B.send({ event: "yt_enqueue", url: "https://www.youtube.com/shorts/abcDEF123_-" });
const yt2 = await A.waitFor(m => m.event === "yt_state" && m.queue.length === 1);
check("yt fila (shorts)", !!yt2 && yt2.queue[0].video_id === "abcDEF123_-");
// pause de um vale para todos
await sleep(1100);
C.send({ event: "yt_control", action: "pause", position_secs: 95 });
const ytPause = await A.waitFor(m => m.event === "yt_state" && m.playing === false);
check("yt pause para todos", !!ytPause && Math.abs(ytPause.position_secs - 95) < 0.5);
// seek
B.send({ event: "yt_control", action: "seek", position_secs: 200, playing: true });
const ytSeek = await C.waitFor(m => m.event === "yt_state" && m.playing && m.position_secs >= 199);
check("yt seek para todos", !!ytSeek);
// entrada tardia sincroniza
await sleep(1200);
const D = new Client(3199, "Duda", "user-d"); await D.open();
D.send({ event: "hello", name: "Duda", user_id: "user-d" });
const wD = await D.waitFor(m => m.event === "welcome");
check("entrada tardia recebe posição atual do yt", !!wD && wD.yt.current.video_id === "dQw4w9WgXcQ" && wD.yt.position_secs > 200.5 && wD.yt.position_secs < 230, JSON.stringify(wD?.yt));
check("entrada tardia recebe fixadas", !!wD && (wD.pins?.geral || []).includes(pinTargetId));
B.clear();
A.send({ event: "delete_message", channel_id: "geral", message_id: pinTargetId });
const pinAfterDelete = await B.waitFor(m => m.event === "pins_updated" && !(m.pins || []).includes(pinTargetId));
check("apagar mensagem fixada tira dos pins", !!pinAfterDelete);
// link inválido
D.clear();
D.send({ event: "yt_play_now", url: "https://example.com/nada" });
check("yt link inválido gera erro amigável", !!(await D.waitFor(m => m.event === "error")));
// pular para a fila
A.send({ event: "yt_skip" });
const ytSkip = await B.waitFor(m => m.event === "yt_state" && m.current?.video_id === "abcDEF123_-");
check("yt pular avança a fila", !!ytSkip && ytSkip.queue.length === 0);
// fim do vídeo (dois avisos: só avança uma vez)
A.send({ event: "yt_ended", video_id: "abcDEF123_-" });
B.send({ event: "yt_ended", video_id: "abcDEF123_-" });
const ytEnd = await C.waitFor(m => m.event === "yt_state" && m.current === null);
check("yt fim limpa o atual", !!ytEnd);

// desconexão limpa presença/voz
B.close();
const presAfter = await A.waitFor(m => m.event === "presence" && !m.users.some(u => u.id === wB.client_id));
check("desconexão limpa presença", !!presAfter);

// persistência: espera por condicao (debounce de salvamento +
// Windows lento nao cabem num sleep fixo)
let saved = null;
for (let i = 0; i < 200 && !saved; i++) {
  try {
    const cand = JSON.parse(fs.readFileSync(dataFile, "utf8"));
    if (cand.messages?.geral?.some(m => m.id === msgId) &&
        cand.channels?.some(c => c.name === "teste-canal") &&
        Array.isArray(cand.pins?.geral)) saved = cand;
  } catch {}
  if (!saved) await sleep(100);
}
saved = saved || { messages: { geral: [] }, channels: [], pins: {} };
check("data.json persistiu chat+canal", saved.messages.geral.some(m => m.id === msgId) && saved.channels.some(c => c.name === "teste-canal"));
check("sem arquivo .tmp sobrando", !fs.existsSync(dataFile + ".tmp"));
check("data.json persistiu pins e resposta", saved.pins && Array.isArray(saved.pins.geral) &&
  saved.messages.geral.some(m => m.reply_to?.id === msgId));

A.close(); C.close(); D.close(); await stopServer(proc);
await settle(400);

// ---------- servidor com senha + TURN ----------
const s2 = startServer(3200, { FST_SENHA: "segredo123", FST_TURN_URL: "turn:exemplo.com:3478", FST_TURN_USER: "u", FST_TURN_PASS: "p" });
check("servidor 2 sobe", await waitHealth(3200));
const cfg2 = await (await fetchT("http://127.0.0.1:3200/api/config")).json();
// 2.6.0: /api/config é público — TURN (com credencial) só pós-login
check("config exige senha e NAO entrega TURN sem login",
  cfg2.senha_required === true &&
  !JSON.stringify(cfg2).includes("turn:") &&
  cfg2.ice_servers.every(s => String(s.urls).startsWith("stun")));
const E = new Client(3200, "Eva", "user-e"); await E.open();
E.send({ event: "hello", name: "Eva", user_id: "user-e", senha: "errada" });
check("senha errada é recusada", !!(await E.waitFor(m => m.event === "error")));
E.close();
const F = new Client(3200, "Eva", "user-e"); await F.open();
F.send({ event: "hello", name: "Eva", user_id: "user-e", senha: "segredo123" });
const wF = await F.waitFor(m => m.event === "welcome");
check("senha certa entra", !!wF);
check("2.6.0 TURN chega no welcome autenticado",
  (wF?.ice_servers || []).some(s => String(s.urls).startsWith("turn:") &&
    s.username === "u" && s.credential === "p"));
F.close(); await stopServer(s2);

// ---------- data.json antigo (sem pins/reply_to) continua abrindo ----------
const oldFile = tmpPath("fst-test-data-old.json");
fs.writeFileSync(oldFile, JSON.stringify({
  channels: [
    { id: "geral", name: "geral", type: "text", topic: "" },
    { id: "voz-geral", name: "Geral", type: "voice", topic: "" },
  ],
  messages: { geral: [{ id: "m-old", channel_id: "geral", author: "Rafa", author_id: "user-a",
    content: "mensagem antiga", timestamp: 1, edited: false, reactions: [] }] },
}));
const proc3 = spawnServer(3201, {}, oldFile);
check("servidor com data.json antigo sobe", await waitHealth(3201));
const G = new Client(3201, "Gabi", "user-g"); await G.open();
G.send({ event: "hello", name: "Gabi", user_id: "user-g" });
const wG = await G.waitFor(m => m.event === "welcome");
check("data.json antigo: historico abre e pins vem vazios",
  !!wG && wG.messages.geral[0].content === "mensagem antiga" && wG.pins && Object.keys(wG.pins).length === 0);
const cfg3 = await (await fetchT("http://127.0.0.1:3201/api/config")).json();
check("sem FST_DONO_SENHA: dono desligado no config", cfg3.dono_enabled === false);
check("sem FST_DONO_SENHA: welcome sem dono", !!wG && wG.is_owner === false && wG.dono_enabled === false);
G.clear();
G.send({ event: "owner_login", senha: "qualquer" });
check("sem FST_DONO_SENHA: owner_login recusado", !!(await G.waitFor(m => m.event === "error")));
G.close(); await stopServer(proc3);


// ---------- leva 2: anexos, perfil, DM, soundboard, dono ----------
const uploadsDir = tmpPath("fst-test-uploads-3202");
fs.rmSync(uploadsDir, { recursive: true, force: true });
const s4 = startServer(3202, { FST_DONO_SENHA: "dono123", FST_UPLOADS_DIR: uploadsDir });
check("servidor leva2 sobe", await waitHealth(3202));
const cfg4 = await (await fetchT("http://127.0.0.1:3202/api/config")).json();
check("config anuncia dono ativado", cfg4.dono_enabled === true);

const R = new Client(3202, "Rafa", "user-r"); await R.open();
const B2 = new Client(3202, "Bia", "user-b2"); await B2.open();
const C2 = new Client(3202, "Caio", "user-c2"); await C2.open();
R.send({ event: "hello", name: "Rafa", user_id: "user-r", dono_senha: "errada" });
B2.send({ event: "hello", name: "Bia", user_id: "user-b2" });
C2.send({ event: "hello", name: "Caio", user_id: "user-c2" });
const wR = await R.waitFor(m => m.event === "welcome");
const wB2 = await B2.waitFor(m => m.event === "welcome");
const wC2 = await C2.waitFor(m => m.event === "welcome");
check("senha de dono errada no hello nao vira dono (mas entra)", !!wR && wR.is_owner === false);

const PNG = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC", "base64") // PNG 1x1 válido (Etapa C 83);
const JPG = Buffer.from("/9j/4AAQSkZJRgABAQEASABIAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////2wBDAf//////////////////////////////////////////////////////////////////////////////////////wAARCAABAAEDASIAAhEBAxEB/8QAFAABAAAAAAAAAAAAAAAAAAAACf/EABQQAQAAAAAAAAAAAAAAAAAAAAD/xAAUAQEAAAAAAAAAAAAAAAAAAAAA/8QAFBEBAAAAAAAAAAAAAAAAAAAAAP/aAAwDAQACEQMRAD8AvwH/2Q==", "base64"); // JPEG 1x1 válido (Etapa C 83)
async function doUpload(pathname, { name = "Rafa", userId = "user-r", filename, type, body,
    deviceSecret = wR?.device_secret || "", pinCode = "" }) {
  const r = await fetchT(`http://127.0.0.1:3202${pathname}`, {
    method: "POST",
    headers: {
      "X-FST-Name": encodeURIComponent(name),
      "X-FST-User-Id": userId,
      "X-FST-Device-Secret": deviceSecret,
      "X-FST-Pin": encodeURIComponent(pinCode),
      "X-FST-Filename": encodeURIComponent(filename),
      "Content-Type": type,
    },
    body,
  });
  let data = {}; try { data = await r.json(); } catch {}
  return { status: r.status, data };
}
// upload válido + servido
const up1 = await doUpload("/api/upload", { filename: "print <b>.png", type: "image/png", body: PNG });
check("upload png valido aceito", up1.status === 200 && up1.data.kind === "image" && !!up1.data.id, JSON.stringify(up1));
check("anexo sem cookie nao entrega (link-bearer fechado)",
  (await fetchT(`http://127.0.0.1:3202${up1.data.url}`)).status === 404);
const cookieR = await uploadCookie(3202, wR);
check("token do welcome vira cookie de anexo",
  cookieR.status === 200 && cookieR.cookie.startsWith("fst_upload_session="),
  JSON.stringify(cookieR));
check("token de anexo e de uso unico",
  (await uploadCookie(3202, wR)).status === 401);
const served = await fetchT(`http://127.0.0.1:3202${up1.data.url}`,
  { headers: { Cookie: cookieR.cookie } });
const servedBytes = Buffer.from(await served.arrayBuffer());
check("anexo servido com content-type e nosniff",
  served.ok && (served.headers.get("content-type") || "").includes("image/png") &&
  served.headers.get("x-content-type-options") === "nosniff" && servedBytes.equals(PNG));
// inválidos
check("upload exe recusado", (await doUpload("/api/upload", { filename: "virus.exe", type: "application/octet-stream", body: Buffer.from("MZ....") })).status === 400);
check("upload png disfarcado recusado (magic)", (await doUpload("/api/upload", { filename: "x.png", type: "image/png", body: Buffer.from("MZ executavel") })).status === 400);
check("upload content-type trocado recusado", (await doUpload("/api/upload", { filename: "x.png", type: "text/html", body: PNG })).status === 400);
check("upload html recusado", (await doUpload("/api/upload", { filename: "x.html", type: "text/html", body: Buffer.from("<html>") })).status === 400);
const bigBody = Buffer.alloc(10 * 1024 * 1024 + 4096); PNG.copy(bigBody);
check("upload acima de 10 MB recusado", (await doUpload("/api/upload", { filename: "grande.png", type: "image/png", body: bigBody })).status >= 400);
// traversal: nome com caminho não vira caminho no disco
const upTrav = await doUpload("/api/upload", { filename: "../../evil.png", type: "image/png", body: PNG });
check("upload com traversal: nome limpo, arquivo gerado",
  upTrav.status === 200 && upTrav.data.name === "evil.png" &&
  fs.readdirSync(uploadsDir).every(f => /^[0-9a-f-]{36}\.png$/.test(f) || f === "avatars"));
check("GET traversal nao entrega arquivo", (await fetchT("http://127.0.0.1:3202/uploads/..%2f..%2fetc%2fpasswd")).status === 404);
check("GET id desconhecido 404", (await fetchT("http://127.0.0.1:3202/uploads/00000000-0000-0000-0000-000000000000")).status === 404);
// mensagem só com anexo
B2.clear();
R.send({ event: "message", channel_id: "geral", content: "", attachment_id: up1.data.id });
const attMsg = await B2.waitFor(m => m.event === "message" && m.message.attachment);
check("mensagem com anexo chega (nome original guardado)",
  !!attMsg && attMsg.message.attachment.id === up1.data.id &&
  attMsg.message.attachment.name === "print <b>.png" && attMsg.message.content === "");
R.clear();
R.send({ event: "message", channel_id: "geral", content: "oi", attachment_id: "nao-existe" });
check("anexo inexistente gera erro e nao posta", !!(await R.waitFor(m => m.event === "error")));
// reação com logo do FST
B2.send({ event: "reaction", channel_id: "geral", message_id: attMsg.message.id, emoji: "fst-logo" });
check("reacao com logo do FST", !!(await R.waitFor(m => m.event === "message_updated" &&
  m.message.reactions?.some(r => r.emoji === "fst-logo"))));
B2.send({ event: "reaction", channel_id: "geral", message_id: attMsg.message.id, emoji: "<script>" });
await settle(300);
check("reacao invalida ignorada",
  ![...R.msgs].reverse().find(m => m.event === "message_updated")?.message.reactions?.some(r => r.emoji.includes("script")));

// avatar + status + atividade + invisível
const av = await doUpload("/api/avatar", { filename: "foto.jpg", type: "image/jpeg", body: JPG });
check("avatar aceito", av.status === 200 && av.data.url.startsWith("/uploads/"), JSON.stringify(av));
check("avatar gif recusado", (await doUpload("/api/avatar", { filename: "f.gif", type: "image/gif", body: Buffer.from("GIF89a....") })).status === 400);
const presAvatar = await B2.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wR.client_id && u.avatar === av.data.url));
check("avatar aparece na presenca dos outros", !!presAvatar);
R.send({ event: "profile_update", status: "busy", activity: "jogando Rust" });
check("status+atividade na presenca", !!(await B2.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wR.client_id && u.status === "busy" && u.activity === "jogando Rust"))));
R.send({ event: "profile_update", status: "online", activity: "jogando Rust" });
await settle(200);
C2.send({ event: "profile_update", status: "invisible", activity: "segredo" });
await settle(400);
const presR = [...R.msgs].reverse().find(m => m.event === "presence");
check("invisivel some da presenca dos outros", !!presR && !presR.users.some(u => u.id === wC2.client_id));
const presC2 = [...C2.msgs].reverse().find(m => m.event === "presence");
check("invisivel continua se vendo", !!presC2 && presC2.users.some(u => u.id === wC2.client_id && u.status === "invisible"));
C2.send({ event: "profile_update", status: "online", activity: "" });
await settle(200);

// 2.40.10: opcoes escolhidas ficam no perfil do servidor e
// voltam no welcome de uma sessao nova (link novo), sem vazar
// p/ os outros
// 2.40.12 item 5: sem codigo pessoal entra normal, mas as
// opcoes do perfil ficam trancadas (nao grava, sem ack)
check("2.40.12 welcome sem codigo pede codigo e tranca opcoes",
  wR?.pin_setup_needed === true && wR?.settings_locked === true &&
  !wR?.profile?.settings, JSON.stringify(wR?.profile || null));
R.clear();
R.send({ event: "settings_update", settings: { v: 1, updated_at: 123,
  values: { mode: "ptt", pttCode: "F9", pttLabel: "F9",
    soundboardVolume: 35, nick: "outro", senha: "nunca" } } });
const locked412 = await R.waitFor(m => m.event === "settings_locked");
check("2.40.12 sem codigo nao grava opcoes no perfil",
  !!locked412 && locked412.pin_setup_needed === true &&
  !R.msgs.some(m => m.event === "settings_saved"),
  JSON.stringify(locked412));
// definiu o codigo: destrava e a mesma escolha sobe
R.clear();
R.send({ event: "pin_update", current_code: "", new_code: "rafa123" });
const pin412 = await R.waitFor(m => m.event === "pin_updated");
check("2.40.12 definir codigo destrava opcoes",
  pin412?.has_pin === true && pin412?.settings_locked === false,
  JSON.stringify(pin412));
R.clear();
R.send({ event: "settings_update", settings: { v: 1, updated_at: 123,
  values: { mode: "ptt", pttCode: "F9", pttLabel: "F9",
    soundboardVolume: 35, nick: "outro", senha: "nunca" } } });
const ack412 = await R.waitFor(m => m.event === "settings_saved");
check("2.40.12 com codigo opcoes salvam com confirmacao",
  ack412?.updated_at === 123, JSON.stringify(ack412));
await settle(300);
check("2.40.10 opcoes nao vazam p/ outros",
  !JSON.stringify(B2.msgs).includes("soundboardVolume"));
const Ragain = new Client(3202, "Rafa", "user-r2"); await Ragain.open();
Ragain.send({ event: "hello", name: "Rafa", user_id: "user-r2",
  pin_code: "rafa123" });
const wRagain = await Ragain.waitFor(m => m.event === "welcome");
check("2.40.10 opcoes voltam no welcome (PTT + volume)",
  wRagain?.profile?.settings?.values?.mode === "ptt" &&
  wRagain?.profile?.settings?.values?.pttCode === "F9" &&
  wRagain?.profile?.settings?.values?.soundboardVolume === 35 &&
  !("nick" in (wRagain?.profile?.settings?.values || {})) &&
  !("senha" in (wRagain?.profile?.settings?.values || {})),
  JSON.stringify(wRagain?.profile?.settings || null));
check("2.40.10 opcoes dos outros nao vem no meu welcome",
  !Object.values(wRagain?.profiles || {})
    .some(p => p && p.settings && p !== wRagain.profile &&
      JSON.stringify(p.settings).includes("F9")) ||
  Object.entries(wRagain?.profiles || {})
    .every(([k, p]) => k === "rafa" || !p.settings));
// 2.40.11: servidor confirma o salvamento (settings_saved) e
// envio velho nao sobrescreve escolha mais nova do perfil
R.clear();
R.send({ event: "settings_update", settings: { v: 1,
  updated_at: 2000, values: { mode: "ptt", pttCode: "Mouse5",
    pttLabel: "Mouse 5 (lateral)" } } });
const ack24011 = await R.waitFor(m => m.event === "settings_saved");
check("2.40.11 settings_saved confirma o salvamento",
  ack24011?.updated_at === 2000, JSON.stringify(ack24011));
R.clear();
R.send({ event: "settings_update", settings: { v: 1,
  updated_at: 1000, values: { mode: "vad", pttCode: "KeyV" } } });
const ackVelho = await R.waitFor(m =>
  m.event === "settings_saved" && m.updated_at === 2000);
check("2.40.11 envio velho confirma o vigente sem sobrescrever",
  !!ackVelho);
const Ragain2 = new Client(3202, "Rafa", "user-r3"); await Ragain2.open();
Ragain2.send({ event: "hello", name: "Rafa", user_id: "user-r3",
  pin_code: "rafa123" });
const wRagain2 = await Ragain2.waitFor(m => m.event === "welcome");
check("2.40.11 PTT Mouse5 fica no perfil apos envio velho",
  wRagain2?.profile?.settings?.values?.mode === "ptt" &&
  wRagain2?.profile?.settings?.values?.pttCode === "Mouse5",
  JSON.stringify(wRagain2?.profile?.settings || null));
Ragain2.close();
Ragain.close();
const Rimp = new Client(3202, "Rafa", "user-rimp"); await Rimp.open();
Rimp.send({ event: "hello", name: "Rafa", user_id: "user-rimp" });
const impErr = await Rimp.waitFor(m => m.event === "error");
check("2.40.12 apelido com codigo sem codigo nao entra nem ve opcoes",
  !!impErr && !Rimp.msgs.some(m => m.event === "welcome") &&
  !JSON.stringify(Rimp.msgs).includes("soundboardVolume"),
  JSON.stringify(impErr));
Rimp.close();

// DM: só os dois, digitando, anexo
B2.clear(); C2.clear();
R.send({ event: "dm_message", to: "Bia", content: "oi, segredo" });
const dm1 = await B2.waitFor(m => m.event === "dm_message");
check("DM chega ao destinatario", !!dm1 && dm1.message.from === "Rafa" && dm1.message.content === "oi, segredo");
await settle(300);
check("DM nao vaza para terceiro", !C2.msgs.some(m => m.event === "dm_message"));
R.send({ event: "dm_typing", to: "Bia" });
check("digitando na DM", !!(await B2.waitFor(m => m.event === "dm_typing" && m.from === "Rafa")));
await settle(200);
check("digitando DM nao vaza", !C2.msgs.some(m => m.event === "dm_typing"));
const upTxt = await doUpload("/api/upload", { filename: "nota.txt", type: "text/plain", body: Buffer.from("anotacao"), pinCode: "rafa123" });
B2.clear();
R.send({ event: "dm_message", to: "Bia", content: "", attachment_id: upTxt.data.id });
check("DM com anexo", !!(await B2.waitFor(m => m.event === "dm_message" && m.message.attachment?.name === "nota.txt")));
const cookieB2 = await uploadCookie(3202, wB2);
const cookieC2 = await uploadCookie(3202, wC2);
check("anexo de DM baixa p/ participante com cookie",
  (await fetchT(`http://127.0.0.1:3202${upTxt.data.url}`,
    { headers: { Cookie: cookieB2.cookie } })).ok);
check("anexo de DM nao baixa p/ terceiro autenticado",
  (await fetchT(`http://127.0.0.1:3202${upTxt.data.url}`,
    { headers: { Cookie: cookieC2.cookie } })).status === 404);

// soundboard: sala recebe, fora não, cooldown
R.send({ event: "voice_join", channel_id: "voz-geral" });
B2.send({ event: "voice_join", channel_id: "voz-geral" });
await settle(300);
R.clear(); B2.clear(); C2.clear();
R.send({ event: "soundboard", sound: "buzina" });
check("soundboard toca p/ sala (quem disparou ouve)",
  !!(await B2.waitFor(m => m.event === "soundboard" && m.sound === "buzina" && m.from_name === "Rafa")) &&
  !!(await R.waitFor(m => m.event === "soundboard")));
await settle(250);
check("soundboard nao vaza p/ fora da sala", !C2.msgs.some(m => m.event === "soundboard"));
R.send({ event: "soundboard", sound: "palmas" }); // dentro do cooldown de 2s
await settle(400);
check("soundboard cooldown por pessoa", B2.msgs.filter(m => m.event === "soundboard").length === 1);
C2.clear();
C2.send({ event: "soundboard", sound: "buzina" });
check("fora da sala nao dispara soundboard", !!(await C2.waitFor(m => m.event === "error")));
R.send({ event: "soundboard", sound: "som-inventado" });
await settle(300);
check("soundboard id invalido ignorado", B2.msgs.filter(m => m.event === "soundboard").length === 1);

// dono: não-dono recusado, senha errada, poderes
B2.clear();
B2.send({ event: "owner_action", action: "server_mute", target_id: wR.client_id });
check("nao-dono e recusado pelo servidor", !!(await B2.waitFor(m => m.event === "error")));
R.clear();
R.send({ event: "owner_login", senha: "errada" });
check("owner_login senha errada recusado", !!(await R.waitFor(m => m.event === "error")));
R.send({ event: "owner_login", senha: "dono123" });
check("owner_login senha certa vira dono", !!(await R.waitFor(m => m.event === "owner_ok" && m.is_owner)));
check("dono aparece na presenca com is_owner", !!(await B2.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wR.client_id && u.is_owner))));
// 2.40.12 item 7: welcome diz quem e o dono (destino do
// diagnostico) e a DM com .txt chega nele
const Cdiag = new Client(3202, "Caio", "user-cdiag"); await Cdiag.open();
Cdiag.send({ event: "hello", name: "Caio", user_id: "user-cdiag" });
const wCdiag = await Cdiag.waitFor(m => m.event === "welcome");
check("2.40.12 welcome traz owner_name p/ diagnostico",
  wCdiag?.owner_name === "Rafa", JSON.stringify(wCdiag?.owner_name));
const upDiag = await doUpload("/api/upload", {
  name: "Caio", userId: "user-cdiag",
  deviceSecret: wCdiag?.device_secret || "",
  filename: "fst-diagnostico.txt", type: "text/plain",
  body: Buffer.from("FST diagnostico sem segredos") });
R.clear();
Cdiag.send({ event: "dm_message", to: wCdiag.owner_name,
  content: "Diagnostico de Caio", attachment_id: upDiag.data.id,
  client_msg_id: "diag-412" });
const dmDiag = await R.waitFor(m => m.event === "dm_message" &&
  m.message.attachment?.name === "fst-diagnostico.txt");
check("2.40.12 diagnostico .txt chega ao dono por DM",
  !!dmDiag && dmDiag.message.from === "Caio",
  JSON.stringify(dmDiag?.message || null));
Cdiag.close();
// soundboard proprio: so dono adiciona, todos na sala tocam/ouvem
B2.clear();
B2.send({ event: "owner_action", action: "add_sound", name: "Invasor", upload_id: "x" });
check("2.40.9 nao-dono nao adiciona som", !!(await B2.waitFor(m => m.event === "error")));
const mp3Frame = Buffer.alloc(417); mp3Frame.set([0xff, 0xfb, 0x90, 0x00]);
const upSom = await doUpload("/api/upload", { filename: "meu-som.mp3", type: "audio/mpeg", pinCode: "rafa123",
  body: Buffer.concat([mp3Frame, mp3Frame, mp3Frame, mp3Frame]) });
check("2.40.9 upload mp3 do som aceito", upSom.status === 200 && !!upSom.data.id, JSON.stringify(upSom));
B2.clear(); R.clear();
R.send({ event: "owner_action", action: "add_sound", name: "Meu som", upload_id: upSom.data.id });
const listaSons = await B2.waitFor(m => m.event === "soundboard_sounds" &&
  m.sounds.some(x => x.name === "Meu som"));
check("2.40.9 dono adiciona e todos recebem a lista", !!listaSons);
const somProprio = listaSons?.sounds.find(x => x.name === "Meu som");
check("2.40.9 som proprio baixa p/ amigo autenticado",
  !!somProprio && (await fetchT(`http://127.0.0.1:3202${somProprio.url}`,
    { headers: { Cookie: cookieB2.cookie } })).ok);
await settle(2100); // cooldown do soundboard
R.clear(); B2.clear();
B2.send({ event: "soundboard", sound: "custom:" + somProprio.id });
check("2.40.9 amigo toca som proprio p/ sala",
  !!(await R.waitFor(m => m.event === "soundboard" && m.label === "Meu som" && m.url === somProprio.url)));
B2.clear();
R.send({ event: "owner_action", action: "remove_sound", sound_id: somProprio.id });
check("2.40.9 dono remove e lista esvazia p/ todos",
  !!(await B2.waitFor(m => m.event === "soundboard_sounds" && m.sounds.length === 0)));
await settle(300);
check("2.40.9 som removido nao baixa mais",
  (await fetchT(`http://127.0.0.1:3202${somProprio.url}`,
    { headers: { Cookie: cookieB2.cookie } })).status === 404);
// mutar forçado: alvo não desmuta sozinho
B2.clear();
R.send({ event: "owner_action", action: "server_mute", target_id: wB2.client_id });
check("dono muta forcado (aviso ao alvo)", !!(await B2.waitFor(m => m.event === "owner_notice" && m.action === "server_mute")));
check("server_muted na presenca", !!(await R.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB2.client_id && u.server_muted && u.muted))));
B2.send({ event: "voice_state", muted: false });
await settle(400);
const presAfterUnmuteTry = [...R.msgs].reverse().find(m => m.event === "presence");
check("alvo nao desmuta sozinho", !!presAfterUnmuteTry &&
  presAfterUnmuteTry.users.find(u => u.id === wB2.client_id)?.muted === true);
R.send({ event: "owner_action", action: "server_unmute", target_id: wB2.client_id });
check("dono libera o microfone", !!(await B2.waitFor(m => m.event === "owner_notice" && m.action === "server_unmute")));
// ensurdecer forçado
R.send({ event: "owner_action", action: "server_deafen", target_id: wB2.client_id });
check("dono ensurdece forcado", !!(await B2.waitFor(m => m.event === "owner_notice" && m.action === "server_deafen")));
B2.send({ event: "voice_state", deafened: false, muted: false });
await settle(400);
const presDeaf = [...R.msgs].reverse().find(m => m.event === "presence");
check("alvo nao desensurdece sozinho", !!presDeaf &&
  presDeaf.users.find(u => u.id === wB2.client_id)?.deafened === true);
R.send({ event: "owner_action", action: "server_undeafen", target_id: wB2.client_id });
await B2.waitFor(m => m.event === "owner_notice" && m.action === "server_undeafen");
// mover e desconectar
B2.clear();
R.send({ event: "owner_action", action: "move", target_id: wB2.client_id, channel_id: "voz-jogos" });
const moveNotice = await B2.waitFor(m => m.event === "owner_notice" && m.action === "move");
check("dono move para outra sala", !!moveNotice && moveNotice.channel_id === "voz-jogos");
check("movido aparece na sala nova", !!(await R.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB2.client_id && u.voice_channel === "voz-jogos"))));
R.send({ event: "owner_action", action: "disconnect_voice", target_id: wB2.client_id });
check("dono desconecta da voz", !!(await B2.waitFor(m => m.event === "owner_notice" && m.action === "disconnect_voice")));
check("desconectado sai da sala na presenca", !!(await R.waitFor(m => m.event === "presence" &&
  m.users.some(u => u.id === wB2.client_id && !u.voice_channel))));
// dono apaga mensagem alheia
B2.send({ event: "message", channel_id: "geral", content: "apaga essa, dono" });
const delTarget = await R.waitFor(m => m.event === "message" && m.message.content === "apaga essa, dono");
R.send({ event: "delete_message", channel_id: "geral", message_id: delTarget.message.id });
check("dono apaga qualquer mensagem", !!(await B2.waitFor(m => m.event === "message_deleted" &&
  m.message_id === delTarget.message.id)));
// renomear/apagar canal
B2.send({ event: "create_channel", name: "temporario", type: "text" });
const tempChan = await R.waitFor(m => m.event === "channel_created" && m.channel.name === "temporario");
B2.clear();
B2.send({ event: "owner_action", action: "rename_channel", channel_id: tempChan.channel.id, name: "hackeado" });
check("nao-dono nao renomeia canal", !!(await B2.waitFor(m => m.event === "error")));
R.send({ event: "owner_action", action: "rename_channel", channel_id: tempChan.channel.id, name: "renomeado" });
check("dono renomeia canal", !!(await B2.waitFor(m => m.event === "channel_updated" &&
  m.channel.id === tempChan.channel.id && m.channel.name === "renomeado")));
R.send({ event: "owner_action", action: "delete_channel", channel_id: tempChan.channel.id });
// 2.2.0: apagar canal manda a lista filtrada (channel_deleted vazaria
// canal privado); o canal some da lista de quem podia ver
check("dono apaga canal de texto", !!(await B2.waitFor(m => m.event === "channels_updated" &&
  !(m.channels || []).some(c => c.id === tempChan.channel.id))));
// outro dono é intocável
const D2 = new Client(3202, "Duda", "user-d2"); await D2.open();
D2.send({ event: "hello", name: "Duda", user_id: "user-d2", dono_senha: "dono123" });
const wD2 = await D2.waitFor(m => m.event === "welcome");
check("segundo dono entra como dono", !!wD2 && wD2.is_owner === true);
R.clear();
R.send({ event: "owner_action", action: "server_mute", target_id: wD2.client_id });
check("dono nao age sobre outro dono", !!(await R.waitFor(m => m.event === "error")));
D2.close();

// reinício: anexo, avatar/perfil e DM persistem
R.close(); B2.close(); C2.close(); await stopServer(s4);
await settle(500);
const proc5 = spawnServer(3202,
  { FST_DONO_SENHA: "dono123", FST_UPLOADS_DIR: uploadsDir }, s4.dataFile);
check("servidor reinicia", await waitHealth(3202));
const R2 = new Client(3202, "Rafa", "user-r"); await R2.open();
R2.send({ event: "hello", name: "Rafa", user_id: "user-r", dono_senha: "dono123", pin_code: "rafa123" });
const wR2 = await R2.waitFor(m => m.event === "welcome");
check("apos reinicio: dono, perfil e atividade persistem",
  !!wR2 && wR2.is_owner === true && wR2.profile.avatar === av.data.url &&
  wR2.profile.activity === "jogando Rust");
check("apos reinicio: anexo na mensagem persiste",
  !!wR2 && wR2.messages.geral.some(m => m.attachment?.id === up1.data.id));
// welcome leve (2.4.0): DM fechada não vem no welcome, só no meta;
// o histórico chega sob demanda ao abrir a conversa
check("welcome leve: DM fechada fora do welcome, presente no meta",
  !!wR2 && !wR2.dms.Bia && (wR2.history_meta?.dms?.Bia?.count || 0) >= 2);
R2.send({ event: "request_dm_history", nick: "Bia" });
const dmHist = await R2.waitFor(m => m.event === "dm_history" && m.nick === "Bia");
check("apos reinicio: historico DM persiste (sob demanda)",
  !!dmHist && dmHist.messages.some(m => m.content === "oi, segredo") &&
  dmHist.messages.some(m => m.attachment?.name === "nota.txt"));
const cookieR2 = await uploadCookie(3202, wR2);
check("apos reinicio: arquivo continua servido (com cookie novo)",
  (await fetchT(`http://127.0.0.1:3202${up1.data.url}`,
    { headers: { Cookie: cookieR2.cookie } })).ok);
const B3 = new Client(3202, "Bia", "user-b2"); await B3.open();
B3.send({ event: "hello", name: "Bia", user_id: "user-b2" });
const wB3 = await B3.waitFor(m => m.event === "welcome");
B3.send({ event: "request_dm_history", nick: "Rafa" });
const dmHistB = await B3.waitFor(m => m.event === "dm_history" && m.nick === "Rafa");
check("apos reinicio: outro lado ve a DM (sob demanda)",
  !!dmHistB && dmHistB.messages.length >= 2);
// historico de canal sob demanda + canal inexistente nao responde
R2.send({ event: "request_history", channel_id: "geral" });
const histGeral = await R2.waitFor(m => m.event === "history" && m.channel_id === "geral");
check("historico de canal sob demanda", !!histGeral && histGeral.messages.length > 0);
// proteção: não apagar o último canal de texto
for (const ch of wR2.channels.filter(c => c.type === "text" && c.id !== "geral"))
  R2.send({ event: "owner_action", action: "delete_channel", channel_id: ch.id });
await settle(600);
R2.clear();
R2.send({ event: "owner_action", action: "delete_channel", channel_id: "geral" });
check("nao apaga o ultimo canal de texto", !!(await R2.waitFor(m => m.event === "error")));
R2.close(); B3.close(); await stopServer(proc5);
await settle(300);
fs.rmSync(uploadsDir, { recursive: true, force: true });
try { fs.unlinkSync(s4.dataFile); } catch {}
check("uploads de teste limpos", !fs.existsSync(uploadsDir));


// ---------- 2.5.0: não-lidas offline, caixa de menções, prévia ----------
{
  const s250 = startServer(3207, { FST_DONO_SENHA: "dono123" });
  check("2.5.0 servidor sobe", await waitHealth(3207));
  const RA = new Client(3207, "Rafa", "user-ra250"); await RA.open();
  const BI = new Client(3207, "Bia", "user-bi250"); await BI.open();
  RA.send({ event: "hello", name: "Rafa", user_id: "user-ra250", dono_senha: "dono123" });
  BI.send({ event: "hello", name: "Bia", user_id: "user-bi250" });
  const wRA = await RA.waitFor(m => m.event === "welcome");
  await BI.waitFor(m => m.event === "welcome");
  check("2.5.0 welcome traz contadores de nao-lidas",
    !!wRA && !!wRA.unread && typeof wRA.unread.mentions_unread === "number");
  BI.send({ event: "message", channel_id: "geral", content: "primeira" });
  const first = await RA.waitFor(m => m.event === "message" && m.message.content === "primeira");
  BI.send({ event: "dm_message", to: "Rafa", content: "dm um" });
  const dmFirst = await RA.waitFor(m => m.event === "dm_message");
  RA.close();
  await settle(300);
  BI.send({ event: "message", channel_id: "geral", content: "oi @Rafa offline" });
  BI.send({ event: "message", channel_id: "geral", content: "@Rafa2 nao e voce" });
  BI.send({ event: "message", channel_id: "geral", content: "link local http://127.0.0.1:3207/admin" });
  BI.send({ event: "dm_message", to: "Rafa", content: "dm offline" });
  await settle(600);
  const RA2 = new Client(3207, "Rafa", "user-ra250"); await RA2.open();
  RA2.send({ event: "hello", name: "Rafa", user_id: "user-ra250", dono_senha: "dono123",
    read_state: {
      channels: { geral: { id: first.message.id, ts: first.message.timestamp } },
      dms: { bia: { id: dmFirst.message.id, ts: dmFirst.message.timestamp } },
      mentions_ts: null, mentions_read_ids: [],
    } });
  const wRA2 = await RA2.waitFor(m => m.event === "welcome");
  check("2.5.0 nao-lidas offline: canal conta, mencao destaca, @Rafa2 nao",
    wRA2?.unread?.channels?.geral?.unread === 3 &&
    wRA2?.unread?.channels?.geral?.mentions === 1 &&
    wRA2?.unread?.mentions_unread === 1,
    JSON.stringify(wRA2?.unread));
  check("2.5.0 nao-lidas offline: DM conta",
    wRA2?.unread?.dms?.Bia === 1, JSON.stringify(wRA2?.unread?.dms));
  RA2.send({ event: "request_mentions" });
  const box = await RA2.waitFor(m => m.event === "mentions");
  check("2.5.0 caixa de mencoes: so mencao de verdade",
    !!box && box.items.length === 1 && box.items[0].content.includes("offline") &&
    box.items[0].channel_id === "geral");
  // link local: mensagem posta normal, sem cartão (SSRF barrado)
  RA2.send({ event: "request_history", channel_id: "geral" });
  const hist250 = await RA2.waitFor(m => m.event === "history" && m.channel_id === "geral");
  const localMsg = hist250?.messages.find(m => m.content.includes("127.0.0.1"));
  check("2.5.0 link local posta sem previa", !!localMsg && !localMsg.link_preview);
  // edição preserva quebras de linha
  RA2.clear(); BI.clear();
  RA2.send({ event: "message", channel_id: "geral", content: "linha1\nlinha2" });
  const multi = await BI.waitFor(m => m.event === "message" && m.message.content.includes("linha1"));
  RA2.send({ event: "edit_message", channel_id: "geral", message_id: multi.message.id,
    content: "a\nb\nc" });
  const edited = await BI.waitFor(m => m.event === "message_updated" && m.message.id === multi.message.id);
  check("2.5.0 edicao preserva varias linhas", edited?.message?.content === "a\nb\nc");
  // menção em canal privado não vaza para quem não tem acesso
  RA2.send({ event: "owner_action", action: "create_channel", name: "segredo250",
    type: "text", private: true, allowed_role_ids: [] });
  const priv = await RA2.waitFor(m => m.event === "channel_created" && m.channel.name === "segredo250");
  if (priv) RA2.send({ event: "owner_action", action: "set_channel_privacy",
    channel_id: priv.channel.id, private: true, allowed_role_ids: [] });
  await settle(300);
  const CA = new Client(3207, "Caio", "user-ca250"); await CA.open();
  CA.send({ event: "hello", name: "Caio", user_id: "user-ca250" });
  await CA.waitFor(m => m.event === "welcome");
  if (priv) {
    RA2.send({ event: "message", channel_id: priv.channel.id, content: "oi @Caio segredo" });
    await settle(400);
  }
  CA.send({ event: "request_mentions" });
  const boxCaio = await CA.waitFor(m => m.event === "mentions");
  check("2.5.0 mencao em canal privado nao vaza na caixa",
    !!priv && !!boxCaio && boxCaio.items.length === 0,
    JSON.stringify(boxCaio?.items));
  // dono desliga/liga a prévia pelo painel
  RA2.clear();
  RA2.send({ event: "owner_action", action: "set_link_preview", enabled: false });
  check("2.5.0 dono desliga previa de link",
    !!(await RA2.waitFor(m => m.event === "owner_action_ok" && m.action === "set_link_preview")));
  RA2.clear();
  RA2.send({ event: "owner_action", action: "set_link_preview", enabled: true });
  check("2.5.0 dono religa previa de link",
    !!(await RA2.waitFor(m => m.event === "owner_action_ok" && m.action === "set_link_preview")));
  RA2.close(); BI.close(); CA.close(); await stopServer(s250);
  await settle(300);
  try { fs.unlinkSync(s250.dataFile); } catch {}
}

// ---------- pacote 2.6.0 ----------
{
  const uploads260 = tmpPath("fst-test-uploads-3208");
  fs.rmSync(uploads260, { recursive: true, force: true });
  const s260 = startServer(3208, { FST_DONO_SENHA: "dono123",
    FST_UPLOADS_DIR: uploads260 });
  check("2.6.0 servidor sobe", await waitHealth(3208));
  const RA = new Client(3208, "Rafa", "user-ra260"); await RA.open();
  const ZE = new Client(3208, "Ze", "user-ze260"); await ZE.open();
  const BI = new Client(3208, "Bia", "user-bi260"); await BI.open();
  RA.send({ event: "hello", name: "Rafa", user_id: "user-ra260", dono_senha: "dono123" });
  ZE.send({ event: "hello", name: "Ze", user_id: "user-ze260" });
  BI.send({ event: "hello", name: "Bia", user_id: "user-bi260" });
  const wRA = await RA.waitFor(m => m.event === "welcome");
  const wZE = await ZE.waitFor(m => m.event === "welcome");
  const wBI = await BI.waitFor(m => m.event === "welcome");
  check("2.6.0 primeiro aparelho recebe segredo no welcome",
    !!wZE?.device_secret && wZE.user_id === "user-ze260");
  ZE.send({ event: "message", channel_id: "geral", content: "mensagem do Ze" });
  const zeMsg = await BI.waitFor(m => m.event === "message" &&
    m.message.content === "mensagem do Ze");
  check("2.6.0 segredo nao vai em mensagem/presenca dos outros",
    !!zeMsg && !JSON.stringify(BI.msgs).includes(wZE.device_secret) &&
    !JSON.stringify(RA.msgs).includes(wZE.device_secret));

  // personificação: só o user_id público, sem o segredo
  const MA = new Client(3208, "Mallory", "user-ze260"); await MA.open();
  MA.send({ event: "hello", name: "Mallory", user_id: "user-ze260" });
  const wMA = await MA.waitFor(m => m.event === "welcome");
  check("2.6.0 user_id sozinho nao assume identidade (reassigned)",
    !!wMA && wMA.user_id !== "user-ze260" && wMA.identity_reassigned === true &&
    !!wMA.device_secret && wMA.device_secret !== wZE.device_secret);
  BI.clear();
  MA.send({ event: "edit_message", channel_id: "geral",
    message_id: zeMsg.message.id, content: "hackeado" });
  MA.send({ event: "delete_message", channel_id: "geral",
    message_id: zeMsg.message.id });
  await settle(500);
  check("2.6.0 impostor nao edita nem apaga mensagem do Ze",
    !BI.msgs.some(m => m.event === "message_updated" &&
      m.message.content === "hackeado") &&
    !BI.msgs.some(m => m.event === "message_deleted" &&
      m.message_id === zeMsg.message.id));
  MA.send({ event: "reaction", channel_id: "geral",
    message_id: zeMsg.message.id, emoji: "🔥" });
  const reactMA = await BI.waitFor(m => m.event === "message_updated" &&
    m.message.id === zeMsg.message.id && m.message.reactions?.length === 1);
  check("2.6.0 reacao do impostor nao e como Ze",
    !!reactMA && !reactMA.message.reactions[0].users.includes("user-ze260") &&
    reactMA.message.reactions[0].users.includes(wMA.user_id));

  // upload com user_id registrado exige o segredo
  const upHeaders = (secret) => ({
    "X-FST-Name": "Ze", "X-FST-User-Id": "user-ze260",
    "X-FST-Device-Secret": secret,
    "X-FST-Filename": "x.png", "Content-Type": "image/png",
  });
  const png260 = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC", "base64") // PNG 1x1 válido (Etapa C 83);
  const upNo = await fetchT("http://127.0.0.1:3208/api/upload",
    { method: "POST", headers: upHeaders(""), body: png260 });
  const upYes = await fetchT("http://127.0.0.1:3208/api/upload",
    { method: "POST", headers: upHeaders(wZE.device_secret), body: png260 });
  check("2.6.0 upload sem segredo 401, com segredo 200",
    upNo.status === 401 && upYes.status === 200);

  // aparelho legítimo reconecta com segredo e edita a própria
  ZE.close(); await settle(300);
  const ZE2 = new Client(3208, "Ze", "user-ze260"); await ZE2.open();
  ZE2.send({ event: "hello", name: "Ze", user_id: "user-ze260",
    device_secret: wZE.device_secret });
  const wZE2 = await ZE2.waitFor(m => m.event === "welcome");
  check("2.6.0 reconexao com segredo mantem identidade",
    wZE2?.user_id === "user-ze260" && !wZE2.device_secret);
  BI.clear();
  ZE2.send({ event: "edit_message", channel_id: "geral",
    message_id: zeMsg.message.id, content: "mensagem do Ze (editada)" });
  check("2.6.0 dono do aparelho edita a propria mensagem",
    !!(await BI.waitFor(m => m.event === "message_updated" &&
      m.message.content.includes("editada"))));

  // moderador: snapshot minimizado + castigo com duration_minutes
  RA.send({ event: "owner_action", action: "create_role", name: "Mod260",
    color: "#f0b232", permissions: ["kick", "timeout"] });
  await RA.waitFor(m => m.event === "owner_action_ok" && m.action === "create_role");
  RA.clear();
  RA.send({ event: "owner_action", action: "admin_snapshot" });
  const snapOwner1 = await RA.waitFor(m => m.event === "admin_snapshot");
  const modRole = snapOwner1.roles.find(r => r.name === "Mod260");
  RA.send({ event: "owner_action", action: "assign_role", name: "Bia",
    role_id: modRole.id });
  await RA.waitFor(m => m.event === "owner_action_ok" && m.action === "assign_role");
  RA.send({ event: "owner_action", action: "timeout", name: "Ze",
    duration_minutes: 60, reason: "motivo secreto do castigo" });
  await RA.waitFor(m => m.event === "owner_action_ok" && m.action === "timeout");
  // Etapa C (18): cargo com permissão sem código pessoal não vale
  BI.clear();
  BI.send({ event: "owner_action", action: "admin_snapshot" });
  await settle(500);
  check("C18 moderadora sem codigo nao recebe snapshot",
    !BI.msgs.some(m => m.event === "admin_snapshot"));
  BI.send({ event: "pin_update", current_code: "", new_code: "bia123" });
  const pinBI = await BI.waitFor(m => m.event === "pin_updated");
  check("C18 moderadora define codigo (primeiro uso)", pinBI?.has_pin === true,
    JSON.stringify(pinBI));
  BI.clear();
  BI.send({ event: "owner_action", action: "admin_snapshot" });
  const snapMod = await BI.waitFor(m => m.event === "admin_snapshot");
  const snapModText = JSON.stringify(snapMod);
  check("2.6.0 moderador sem user_ids/motivos/total DM no payload",
    !!snapMod && !snapModText.includes("user-ze260") &&
    !snapModText.includes("motivo secreto") &&
    snapMod.overview.total_dm_messages === null &&
    snapMod.bans.length === 0);
  check("2.6.0 card de castigos: active_timeouts certo",
    snapMod?.overview?.active_timeouts === 1);
  const zeRowMod = snapMod.people.find(p => p.name === "Ze");
  const minsLeft = (zeRowMod.timeout_until_ms - Date.now()) / 60000;
  check("2.6.0 castigo duration_minutes=60 (nao 10)",
    minsLeft > 55 && minsLeft <= 60, String(minsLeft));
  RA.send({ event: "owner_action", action: "untimeout", name: "Ze" });
  await RA.waitFor(m => m.event === "owner_action_ok" && m.action === "untimeout");

  // watch_state: tela/camera validados, AFK nao assiste
  const afkChan = wRA.channels.find(c => c.afk);
  RA.send({ event: "voice_join", channel_id: "voz-geral" });
  BI.send({ event: "voice_join", channel_id: "voz-geral" });
  ZE2.send({ event: "voice_join", channel_id: afkChan.id });
  MA.send({ event: "voice_join", channel_id: afkChan.id });
  await settle(300);
  RA.send({ event: "voice_state", muted: false, deafened: false,
    camera: false, screen: true, screen_preview: true });
  await settle(300);
  BI.clear();
  BI.send({ event: "watch_state", watching: [wRA.client_id],
    watching_cameras: [wRA.client_id] });
  const presWatch = await BI.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.id === wBI.client_id &&
      (u.watching || []).includes(wRA.client_id)));
  const biPres = presWatch?.users.find(u => u.id === wBI.client_id);
  check("2.6.0 watch tela aceito, camera desligada nao entra",
    !!biPres && !(biPres.watching_cameras || []).includes(wRA.client_id));
  RA.send({ event: "voice_state", muted: false, deafened: false,
    camera: true, screen: true, screen_preview: true });
  await settle(300);
  BI.clear();
  BI.send({ event: "watch_state", watching: [wRA.client_id],
    watching_cameras: [wRA.client_id] });
  const presCam = await BI.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.id === wBI.client_id &&
      (u.watching_cameras || []).includes(wRA.client_id)));
  check("2.6.0 watch camera aceito com camera ligada", !!presCam);
  ZE2.clear();
  ZE2.send({ event: "watch_state", watching: [wRA.client_id],
    watching_cameras: [wRA.client_id] });
  await settle(400);
  check("2.6.0 AFK nao assiste tela/camera",
    !ZE2.msgs.some(m => m.event === "presence" && m.users.some(u =>
      u.id === wZE2.client_id && ((u.watching || []).length ||
        (u.watching_cameras || []).length))));

  // soundboard: sala normal ouve, AFK nao
  BI.clear(); MA.clear();
  RA.send({ event: "soundboard", sound: "buzina" });
  const sbOk = await BI.waitFor(m => m.event === "soundboard", 3000);
  ZE2.send({ event: "soundboard", sound: "buzina" });
  await settle(600);
  check("2.6.0 soundboard chega na sala e nao no AFK",
    !!sbOk && !MA.msgs.some(m => m.event === "soundboard"));

  // reset do segredo pelo dono derruba o aparelho
  ZE2.clear();
  RA.send({ event: "owner_action", action: "reset_device_secret",
    name: "Ze", user_id: "user-ze260" });
  const revokedZe = await ZE2.waitFor(m => m.event === "session_revoked");
  check("2.6.0 reset de segredo derruba sessao do aparelho",
    revokedZe?.code === "device_secret_reset");
  await settle(400);
  const ZE3 = new Client(3208, "Ze", "user-ze260"); await ZE3.open();
  ZE3.send({ event: "hello", name: "Ze", user_id: "user-ze260" });
  const wZE3 = await ZE3.waitFor(m => m.event === "welcome");
  check("2.6.0 apos reset, proxima entrada recebe segredo novo",
    wZE3?.user_id === "user-ze260" && !!wZE3.device_secret &&
    wZE3.device_secret !== wZE.device_secret);

  // trocar senha do servidor derruba os outros, quem trocou fica
  BI.clear(); MA.clear(); ZE3.clear();
  RA.send({ event: "owner_action", action: "set_server_password",
    new_password: "entrada123", current_owner_password: "dono123" });
  const okSenha = await RA.waitFor(m => m.event === "owner_action_ok" &&
    m.action === "set_server_password");
  const revokedBi = await BI.waitFor(m => m.event === "session_revoked");
  check("2.6.0 troca de senha do servidor derruba outras sessoes",
    !!okSenha && revokedBi?.code === "password_changed");
  RA.clear();
  RA.send({ event: "ping" });
  check("2.6.0 quem trocou a senha continua conectado",
    !!(await RA.waitFor(m => m.event === "pong")));
  await settle(500);
  const BI2 = new Client(3208, "Bia", "user-bi260"); await BI2.open();
  BI2.send({ event: "hello", name: "Bia", user_id: "user-bi260", pin_code: "bia123",
    device_secret: wBI.device_secret, senha: "entrada123" });
  const wBI2 = await BI2.waitFor(m => m.event === "welcome");
  check("2.6.0 reentrada com a senha nova funciona", !!wBI2);

  // trocar senha de dono derruba outra sessao de dono, membro fica
  const RA2 = new Client(3208, "Rafa2", "user-ra2260"); await RA2.open();
  RA2.send({ event: "hello", name: "Rafa2", user_id: "user-ra2260",
    senha: "entrada123", dono_senha: "dono123" });
  const wRA2 = await RA2.waitFor(m => m.event === "welcome");
  check("2.6.0 segunda sessao de dono entra", wRA2?.is_owner === true);
  // com FST_DONO_SENHA no ambiente, a variavel manda: a troca pelo
  // painel guarda o hash, mas ninguem cai (a senha vigente nao mudou)
  RA2.clear(); BI2.clear();
  RA.send({ event: "owner_action", action: "set_owner_password",
    new_password: "dono456", current_owner_password: "dono123" });
  const okDono = await RA.waitFor(m => m.event === "owner_action_ok" &&
    m.action === "set_owner_password");
  await settle(400);
  check("2.6.0 senha de dono via ambiente: painel avisa e ninguem cai",
    !!okDono && /ambiente|\.bat/i.test(okDono.message || "") &&
    !RA2.msgs.some(m => m.event === "session_revoked"),
    okDono?.message);

  RA.close(); BI.close(); BI2.close(); MA.close(); ZE.close();
  ZE2.close(); ZE3.close(); RA2.close(); await stopServer(s260);
  await settle(500);

  // reinicia SEM a variavel: vale o hash do painel (dono456) e a
  // troca derruba a outra sessao de dono, membro continua
  const s261 = spawnServer(3209,
    { FST_UPLOADS_DIR: uploads260 }, s260.dataFile);
  check("2.6.0 servidor reinicia com hash do painel", await waitHealth(3209));
  const RD = new Client(3209, "Rafa", "user-rd260"); await RD.open();
  const RD2 = new Client(3209, "Rafa2", "user-rd2260"); await RD2.open();
  const BD = new Client(3209, "Bia", "user-bd260"); await BD.open();
  RD.send({ event: "hello", name: "Rafa", user_id: "user-rd260",
    senha: "entrada123", dono_senha: "dono456" });
  RD2.send({ event: "hello", name: "Rafa2", user_id: "user-rd2260",
    senha: "entrada123", dono_senha: "dono456" });
  BD.send({ event: "hello", name: "Bia", user_id: "user-bd260",
    senha: "entrada123", pin_code: "bia123" });
  const wRD = await RD.waitFor(m => m.event === "welcome");
  const wRD2 = await RD2.waitFor(m => m.event === "welcome");
  await BD.waitFor(m => m.event === "welcome");
  check("2.6.0 duas sessoes de dono com senha do painel",
    wRD?.is_owner === true && wRD2?.is_owner === true);
  RD2.clear(); BD.clear();
  RD.send({ event: "owner_action", action: "set_owner_password",
    new_password: "dono789", current_owner_password: "dono456" });
  const okDono2 = await RD.waitFor(m => m.event === "owner_action_ok" &&
    m.action === "set_owner_password");
  const revokedRd2 = await RD2.waitFor(m => m.event === "session_revoked");
  await settle(400);
  check("2.6.0 troca de senha de dono derruba outra sessao de dono",
    !!okDono2 && revokedRd2?.code === "owner_password_changed" &&
    !BD.msgs.some(m => m.event === "session_revoked"));
  BD.clear();
  BD.send({ event: "ping" });
  check("2.6.0 membro continua apos troca de senha de dono",
    !!(await BD.waitFor(m => m.event === "pong")));
  RD.clear();
  RD.send({ event: "ping" });
  check("2.6.0 dono que trocou continua conectado",
    !!(await RD.waitFor(m => m.event === "pong")));
  RD.close(); RD2.close(); BD.close(); await stopServer(s261);
  await settle(300);
  try { fs.unlinkSync(s260.dataFile); } catch {}
  fs.rmSync(uploads260, { recursive: true, force: true });
}


// ---------- 2.7.0 pacote 2: chat/DM/social ----------
{
  const s270 = startServer(3210);
  check("2.7.0 servidor sobe", await waitHealth(3210));
  const RA = new Client(3210, "Rafa", "user-ra270"); await RA.open();
  const BI = new Client(3210, "Bia", "user-bi270"); await BI.open();
  const CA = new Client(3210, "Caio", "user-ca270"); await CA.open();
  RA.send({ event: "hello", name: "Rafa", user_id: "user-ra270" });
  BI.send({ event: "hello", name: "Bia", user_id: "user-bi270" });
  CA.send({ event: "hello", name: "Caio", user_id: "user-ca270" });
  const wRA = await RA.waitFor(m => m.event === "welcome");
  await BI.waitFor(m => m.event === "welcome");
  await CA.waitFor(m => m.event === "welcome");
  check("2.7.0 welcome traz known_members/dm_summaries/notify_prefs/dm_pins",
    Array.isArray(wRA.known_members) && Array.isArray(wRA.dm_summaries) &&
    !!wRA.notify_prefs && !!wRA.dm_pins);

  // responder avisa o autor sem @ no texto
  RA.clear(); BI.clear();
  RA.send({ event: "message", channel_id: "geral", content: "alguem topa hoje?" });
  const m1 = await BI.waitFor(m => m.event === "message" && m.message.author === "Rafa");
  BI.send({ event: "message", channel_id: "geral", content: "topo!",
    reply_to_id: m1.message.id });
  const m2 = await RA.waitFor(m => m.event === "message" && m.message.author === "Bia");
  check("2.7.0 resposta carrega reply_to.author_id",
    m2?.message.reply_to?.author_id === "user-ra270");
  RA.clear();
  RA.send({ event: "request_mentions" });
  const mentions = await RA.waitFor(m => m.event === "mentions");
  check("2.7.0 resposta entra na caixa de mencoes como reply",
    (mentions?.items || []).some(i => i.message_id === m2.message.id && i.is_reply));

  // reacao mostra quem reagiu
  BI.clear();
  BI.send({ event: "reaction", channel_id: "geral", message_id: m1.message.id, emoji: "🔥" });
  const react = await RA.waitFor(m => m.event === "message_updated" &&
    (m.message.reactions || []).some(r => r.emoji === "🔥"));
  check("2.7.0 reacao traz names de quem reagiu",
    (react?.message.reactions.find(r => r.emoji === "🔥")?.names || []).includes("Bia"));

  // DM completa: responder, reagir, editar, fixar, buscar, apagar
  RA.clear(); BI.clear();
  RA.send({ event: "dm_message", to: "Bia", content: "oi João, viu o jogo?" });
  const dm1 = await BI.waitFor(m => m.event === "dm_message" && m.message.from === "Rafa");
  BI.send({ event: "dm_message", to: "Rafa", content: "vi sim!",
    reply_to_id: dm1.message.id });
  const dm2 = await RA.waitFor(m => m.event === "dm_message" && m.message.from === "Bia");
  check("2.7.0 DM responder com reply_to", dm2?.message.reply_to?.id === dm1.message.id);
  BI.send({ event: "dm_reaction", to: "Rafa", message_id: dm1.message.id, emoji: "👍" });
  const dmReact = await RA.waitFor(m => m.event === "dm_message_updated" &&
    (m.message.reactions || []).length);
  check("2.7.0 DM reagir com names",
    (dmReact?.message.reactions[0]?.names || []).includes("Bia"));
  BI.send({ event: "dm_edit_message", to: "Rafa", message_id: dm2.message.id,
    content: "vi sim, jogao!" });
  const dmEdit = await RA.waitFor(m => m.event === "dm_message_updated" &&
    m.message.id === dm2.message.id && m.message.edited);
  check("2.7.0 DM editar a propria", !!dmEdit);
  RA.send({ event: "dm_pin_message", to: "Bia", message_id: dm1.message.id });
  const dmPins = await BI.waitFor(m => m.event === "dm_pins_updated");
  check("2.7.0 DM fixar avisa os dois lados",
    (dmPins?.pins || []).includes(dm1.message.id));
  RA.clear();
  RA.send({ event: "search_dm", to: "Bia", query: "joao" });
  const dmSearch = await RA.waitFor(m => m.event === "dm_search_results");
  check("2.7.0 buscar na DM sem acento",
    (dmSearch?.messages || []).some(m => m.id === dm1.message.id));
  // terceiro nao mexe na DM dos outros
  RA.clear(); BI.clear();
  CA.send({ event: "dm_reaction", to: "Bia", message_id: dm1.message.id, emoji: "😂" });
  await settle(500);
  check("2.7.0 terceiro nao reage na DM alheia",
    !RA.msgs.some(m => m.event === "dm_message_updated"));
  BI.send({ event: "dm_delete_message", to: "Rafa", message_id: dm2.message.id });
  const dmDel = await RA.waitFor(m => m.event === "dm_message_deleted");
  check("2.7.0 DM apagar a propria", dmDel?.message_id === dm2.message.id);

  // silenciar: grava e confirma sanitizado
  RA.clear();
  RA.send({ event: "set_notify_prefs", muted_channels: ["geral"],
    mentions_only_channels: [], muted_users: ["Caio", "Rafa"] });
  const prefs = await RA.waitFor(m => m.event === "notify_prefs");
  check("2.7.0 set_notify_prefs confirma sem silenciar a si mesmo",
    (prefs?.notify_prefs.muted_channels || []).includes("geral") &&
    (prefs?.notify_prefs.muted_users || []).includes("Caio") &&
    !(prefs?.notify_prefs.muted_users || []).includes("Rafa"));

  // texto nao some: chat de sala de voz sem estar na sala devolve restore
  const voiceChan = (wRA.channels || []).find(c => c.type === "voice" && !c.afk);
  RA.clear();
  RA.send({ event: "message", channel_id: voiceChan.id, content: "texto que nao pode sumir" });
  const err = await RA.waitFor(m => m.event === "error" && m.restore);
  check("2.7.0 recusa devolve restore com o texto",
    err?.restore?.content === "texto que nao pode sumir" &&
    err.restore.channel_id === voiceChan.id);

  // resumo de DM e offline no welcome de quem volta
  const RA2 = new Client(3210, "Rafa", "user-ra270"); await RA2.open();
  RA2.send({ event: "hello", name: "Rafa", user_id: "user-ra270" });
  const wRA2 = await RA2.waitFor(m => m.event === "welcome");
  check("2.7.0 welcome traz resumo da DM e prefs guardadas",
    (wRA2.dm_summaries || []).some(s => s.nick === "Bia" && s.last_timestamp > 0) &&
    (wRA2.notify_prefs.muted_channels || []).includes("geral") &&
    (wRA2.dm_pins.Bia || []).includes(dm1.message.id));
  RA.close(); BI.close(); CA.close(); RA2.close(); await stopServer(s270);
  await settle(300);
  try { fs.unlinkSync(s270.dataFile); } catch {}
}


// ---------- 2.8.0 pacote 3 (servidor): salas, permissoes, mencoes, convites, yt ----------
{
  const uploads280 = tmpPath("fst-uploads-280");
  fs.rmSync(uploads280, { recursive: true, force: true });
  const s280 = startServer(3211, { FST_SENHA: "entrada280", FST_DONO_SENHA: "dono280",
    FST_UPLOADS_DIR: uploads280 });
  check("2.8.0 servidor sobe", await waitHealth(3211));
  const mk = async (name, userId, extra = {}) => {
    const c = new Client(3211, name, userId); await c.open();
    c.send({ event: "hello", name, user_id: userId, senha: "entrada280", ...extra });
    c.welcome = await c.waitFor(m => m.event === "welcome");
    return c;
  };
  const DONO = await mk("Rafa", "user-dono280", { dono_senha: "dono280" });
  const BIA = await mk("Bia", "user-bia280");
  const LEO = await mk("Leo", "user-leo280");
  const CAIO = await mk("Caio", "user-caio280");
  const ZE = await mk("Ze", "user-ze280");
  check("2.8.0 dono entra com senha do servidor + dono",
    DONO.welcome?.is_owner === true && !!BIA.welcome);
  const snap280 = async (client) => {
    client.clear();
    client.send({ event: "owner_action", action: "admin_snapshot" });
    return client.waitFor(m => m.event === "admin_snapshot");
  };
  const ownerOk = async (action, extra = {}) => {
    DONO.clear();
    DONO.send({ event: "owner_action", action, ...extra });
    return DONO.waitFor(m => m.event === "owner_action_ok" && m.action === action);
  };
  // cargos com posicao (hierarquia) e permissoes
  await ownerOk("create_role", { name: "Mod", color: "#f0b232", position: 10,
    permissions: ["kick", "timeout", "move_voice", "manage_channels"] });
  await ownerOk("create_role", { name: "Chefe", color: "#ed4245", position: 20,
    permissions: ["kick"] });
  await ownerOk("create_role", { name: "Veteranos", color: "#57f287", position: 1,
    permissions: [] });
  let snap = await snap280(DONO);
  const roleId = (n) => snap.roles.find(r => r.name === n)?.id;
  const [modId, chefeId, vetId] = [roleId("Mod"), roleId("Chefe"), roleId("Veteranos")];
  check("2.8.0 cargo guarda position no snapshot",
    snap.roles.find(r => r.name === "Mod")?.position === 10 && !!vetId);
  await ownerOk("assign_role", { name: "Bia", role_id: modId });
  await ownerOk("assign_role", { name: "Leo", role_id: chefeId });
  await ownerOk("assign_role", { name: "Caio", role_id: vetId });
  // Etapa C (18): privilégio/lista por cargo exige código pessoal
  for (const [c, code] of [[BIA, "bia280"], [LEO, "leo280"], [CAIO, "caio280"]]) {
    c._pin = code;
    c.send({ event: "pin_update", current_code: "", new_code: code });
    await c.waitFor(m => m.event === "pin_updated" && m.has_pin === true);
  }
  // editar cargo sem position (cliente antigo) nao zera a posicao
  await ownerOk("update_role", { role_id: modId, name: "Mod", color: "#f0b232",
    permissions: ["kick", "timeout", "move_voice", "manage_channels"] });
  snap = await snap280(DONO);
  check("2.8.0 editar cargo sem position mantem a posicao",
    snap.roles.find(r => r.id === modId)?.position === 10);
  DONO.clear();
  DONO.send({ event: "owner_action", action: "create_role", name: "Alto",
    color: "#ffffff", position: 1001, permissions: [] });
  check("2.8.0 position fora do limite e recusada",
    !!(await DONO.waitFor(m => m.event === "error" && /Posição/.test(m.message))));

  // canais com limite/bitrate/permissoes
  const mkChannel = async (extra) => {
    DONO.clear();
    DONO.send({ event: "owner_action", action: "create_channel", ...extra });
    const created = await DONO.waitFor(m => m.event === "channel_created");
    return created?.channel;
  };
  const salaLimite = await mkChannel({ name: "Sala Limite", type: "voice",
    user_limit: 2, bitrate_kbps: 96 });
  const soVet = await mkChannel({ name: "so-veteranos", type: "text",
    speak_role_ids: [vetId], attach_role_ids: [vetId] });
  const palco = await mkChannel({ name: "Palco", type: "voice",
    speak_role_ids: [vetId], screen_role_ids: [vetId] });
  check("2.8.0 canal criado leva limite/bitrate/permissoes",
    salaLimite?.user_limit === 2 && salaLimite?.bitrate_kbps === 96 &&
    soVet?.speak_role_ids?.[0] === vetId && palco?.screen_role_ids?.[0] === vetId,
    JSON.stringify({ salaLimite, soVet, palco }));
  DONO.clear();
  DONO.send({ event: "owner_action", action: "set_channel_permissions",
    channel_id: salaLimite.id, user_limit: 100 });
  check("2.8.0 user_limit acima de 99 e recusado",
    !!(await DONO.waitFor(m => m.event === "error" && /Limite da sala/.test(m.message))));
  DONO.clear();
  DONO.send({ event: "owner_action", action: "set_channel_permissions",
    channel_id: soVet.id, speak_role_ids: ["cargo-sumiu"] });
  check("2.8.0 cargo inexistente na lista e recusado",
    !!(await DONO.waitFor(m => m.event === "error" && /não existe/.test(m.message))));

  // limite de sala: cheia recusa, dono entra, mover p/ cheia recusa, AFK isenta
  BIA.send({ event: "voice_join", channel_id: salaLimite.id });
  CAIO.send({ event: "voice_join", channel_id: salaLimite.id });
  await settle(300);
  ZE.clear();
  ZE.send({ event: "voice_join", channel_id: salaLimite.id });
  const cheia = await ZE.waitFor(m => m.event === "error");
  check("2.8.0 sala cheia recusa com contagem",
    cheia?.message === "Sala cheia: 2/2 pessoas.", cheia?.message);
  DONO.send({ event: "voice_join", channel_id: salaLimite.id });
  const presDono = await DONO.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.name === "Rafa" && u.voice_channel === salaLimite.id));
  check("2.8.0 dono entra na sala cheia p/ moderar", !!presDono);
  ZE.send({ event: "voice_join", channel_id: "voz-geral" });
  await settle(300);
  DONO.clear();
  DONO.send({ event: "owner_action", action: "move",
    target_id: ZE.welcome.client_id, channel_id: salaLimite.id });
  const moveCheia = await DONO.waitFor(m => m.event === "error");
  check("2.8.0 mover para sala cheia e recusado",
    moveCheia?.message === "Sala cheia: 3/2 pessoas.", moveCheia?.message);
  const afkChan = DONO.welcome.channels.find(c => c.afk);
  await ownerOk("set_channel_permissions", { channel_id: afkChan.id, user_limit: 1 });
  ZE.send({ event: "voice_join", channel_id: afkChan.id });
  LEO.send({ event: "voice_join", channel_id: afkChan.id });
  const presAfk = await LEO.waitFor(m => m.event === "presence" &&
    m.users.filter(u => u.voice_channel === afkChan.id).length >= 2);
  check("2.8.0 sala AFK e isenta do limite", !!presAfk);
  ZE.send({ event: "voice_leave" }); LEO.send({ event: "voice_leave" });
  BIA.send({ event: "voice_leave" }); CAIO.send({ event: "voice_leave" });
  DONO.send({ event: "voice_leave" });
  await settle(300);

  // falar/anexar por canal de texto
  ZE.clear(); CAIO.clear();
  ZE.send({ event: "message", channel_id: soVet.id, content: "posso falar?" });
  const semFalar = await ZE.waitFor(m => m.event === "error" && m.restore);
  check("2.8.0 sem cargo nao envia em canal restrito (restore volta)",
    /permissão para enviar/.test(semFalar?.message || "") &&
    semFalar.restore.content === "posso falar?");
  CAIO.send({ event: "message", channel_id: soVet.id, content: "veterano falando" });
  check("2.8.0 quem tem o cargo envia no canal restrito",
    !!(await ZE.waitFor(m => m.event === "message" &&
      m.message.content === "veterano falando")));
  const PNG280 = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC", "base64") // PNG 1x1 válido (Etapa C 83);
  const upload280 = async (client, name, userId, senha = "entrada280") => {
    const r = await fetchT("http://127.0.0.1:3211/api/upload", {
      method: "POST",
      headers: {
        "X-FST-Name": encodeURIComponent(name),
        "X-FST-User-Id": userId,
        "X-FST-Device-Secret": client.welcome?.device_secret || "",
        "X-FST-Filename": "foto.png",
        "X-FST-Senha": encodeURIComponent(senha),
        "X-FST-Pin": encodeURIComponent(client._pin || ""),
        "X-FST-Channel-Id": soVet.id,
        "Content-Type": "image/png",
      },
      body: PNG280,
    });
    let data = {}; try { data = await r.json(); } catch {}
    return { status: r.status, data };
  };
  const upZe = await upload280(ZE, "Ze", "user-ze280");
  check("2.8.0 upload sem permissao de anexar e recusado (403)",
    upZe.status === 403, JSON.stringify(upZe));
  const upCaio = await upload280(CAIO, "Caio", "user-caio280");
  check("2.8.0 upload com permissao de anexar passa", upCaio.status === 200,
    JSON.stringify(upCaio));
  ZE.clear(); CAIO.clear();
  ZE.send({ event: "message", channel_id: "geral", content: "anexo alheio",
    attachment_id: upCaio.data.id });
  const anexoErr = await ZE.waitFor(m => m.event === "error");
  const anexoVazou = await CAIO.waitFor(
    m => m.event === "message" && m.message.attachment, 800);
  check("2.12.0 anexo alheio/de outro canal nao republica (item 46)",
    !!anexoErr && !anexoVazou);

  // falar/tela em voz: speak_blocked na presenca, tela recusada
  ZE.clear();
  ZE.send({ event: "voice_join", channel_id: palco.id });
  const presPalco = await ZE.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.name === "Ze" && u.voice_channel === palco.id));
  check("2.8.0 speak_blocked na presenca de quem nao pode falar",
    presPalco?.users.find(u => u.name === "Ze")?.speak_blocked === true);
  check("2.8.0 aviso de sem permissao para falar",
    !!(await ZE.waitFor(m => m.event === "error" && /não tem permissão para falar/.test(m.message))));
  ZE.clear();
  ZE.send({ event: "voice_state", screen: true });
  check("2.8.0 tela sem permissao e recusada com aviso",
    !!(await ZE.waitFor(m => m.event === "error" && /transmitir a tela/.test(m.message))));
  CAIO.send({ event: "voice_join", channel_id: palco.id });
  await settle(300);
  CAIO.send({ event: "voice_state", screen: true });
  const presTela = await CAIO.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.name === "Caio" && u.screen === true));
  check("2.8.0 quem tem o cargo transmite a tela", !!presTela);
  ZE.send({ event: "voice_leave" }); CAIO.send({ event: "voice_leave" });
  await settle(300);

  // @todos/@cargo com confirmacao
  ZE.clear(); CAIO.clear();
  ZE.send({ event: "message", channel_id: "geral", content: "@todos bora jogar" });
  const confirma = await ZE.waitFor(m => m.event === "error" && m.restore);
  check("2.8.0 @todos sem confirmacao volta com code + restore",
    confirma?.code === "mass_mention_confirm" &&
    confirma.restore.content === "@todos bora jogar");
  ZE.send({ event: "message", channel_id: "geral", content: "@todos bora jogar",
    confirm_mass_mention: true });
  const msgTodos = await CAIO.waitFor(m => m.event === "message" &&
    m.message.content === "@todos bora jogar");
  check("2.8.0 @todos confirmado posta com mention_everyone",
    msgTodos?.message.mention_everyone === true);
  CAIO.clear();
  CAIO.send({ event: "request_mentions" });
  const caixa = await CAIO.waitFor(m => m.event === "mentions");
  check("2.8.0 caixa de mencoes traz kind everyone",
    (caixa?.items || []).some(i => i.message_id === msgTodos.message.id &&
      i.kind === "everyone"));
  BIA.clear(); CAIO.clear();
  BIA.send({ event: "message", channel_id: "geral", content: "@Veteranos reuniao" });
  const msgCargo = await CAIO.waitFor(m => m.event === "message" &&
    m.message.content === "@Veteranos reuniao");
  check("2.8.0 moderador menciona cargo sem confirmar",
    (msgCargo?.message.mention_role_ids || []).includes(vetId));
  CAIO.clear();
  CAIO.send({ event: "request_mentions" });
  const caixa2 = await CAIO.waitFor(m => m.event === "mentions");
  check("2.8.0 caixa de mencoes traz kind role p/ quem tem o cargo",
    (caixa2?.items || []).some(i => i.message_id === msgCargo.message.id &&
      i.kind === "role"));
  // editar: tirar o @todos limpa; por de volta sem confirmar recusa
  ZE.clear();
  ZE.send({ event: "edit_message", channel_id: "geral",
    message_id: msgTodos.message.id, content: "bora jogar" });
  const editada = await CAIO.waitFor(m => m.event === "message_updated" &&
    m.message.id === msgTodos.message.id && m.message.content === "bora jogar");
  check("2.8.0 editar recalcula mencao em massa (limpa)",
    !!editada && !editada.message.mention_everyone);
  ZE.clear();
  ZE.send({ event: "edit_message", channel_id: "geral",
    message_id: msgTodos.message.id, content: "@todos bora de novo" });
  check("2.8.0 edicao com massa nova pede confirmacao",
    !!(await ZE.waitFor(m => m.event === "error" && m.code === "mass_mention_confirm")));

  // hierarquia: mod nao age sobre chefe; age sobre quem nao tem cargo
  BIA.clear();
  BIA.send({ event: "owner_action", action: "kick", target_id: LEO.welcome.client_id });
  check("2.8.0 moderador nao expulsa cargo maior (hierarquia)",
    !!(await BIA.waitFor(m => m.event === "error" && /Hierarquia/.test(m.message))));
  BIA.clear();
  BIA.send({ event: "owner_action", action: "timeout", name: "Leo",
    duration_minutes: 10 });
  check("2.8.0 moderador nao da castigo em cargo maior",
    !!(await BIA.waitFor(m => m.event === "error" && /Hierarquia/.test(m.message))));
  LEO.send({ event: "voice_join", channel_id: "voz-geral" });
  await settle(300);
  BIA.clear();
  BIA.send({ event: "owner_action", action: "move",
    target_id: LEO.welcome.client_id, channel_id: palco.id });
  check("2.8.0 moderador nao move cargo maior",
    !!(await BIA.waitFor(m => m.event === "error" && /Hierarquia/.test(m.message))));
  LEO.send({ event: "voice_leave" });
  const VITIMA = await mk("Vitima", "user-vitima280");
  BIA.clear();
  BIA.send({ event: "owner_action", action: "kick",
    target_id: VITIMA.welcome.client_id });
  check("2.8.0 moderador expulsa quem nao tem cargo",
    !!(await BIA.waitFor(m => m.event === "owner_action_ok" && m.action === "kick")));
  VITIMA.close();

  // convites: so dono cria, codigo uma vez, clique duplo nao duplica
  BIA.clear();
  BIA.send({ event: "invite_create", label: "x", max_uses: 1 });
  check("2.8.0 nao-dono nao cria convite",
    !!(await BIA.waitFor(m => m.event === "error" && /Só o dono/.test(m.message))));
  DONO.clear();
  DONO.send({ event: "invite_create", label: "Amigos", max_uses: 1,
    expires_in_hours: 24, request_id: "req-280-1" });
  const criado = await DONO.waitFor(m => m.event === "invite_created");
  const codigo = criado?.code || "";
  check("2.8.0 convite criado mostra codigo uma vez",
    codigo.startsWith("FST-") && criado.invite.label === "Amigos" &&
    !("code_hash" in criado.invite), JSON.stringify(criado));
  DONO.clear();
  DONO.send({ event: "invite_create", label: "Amigos", max_uses: 1,
    expires_in_hours: 24, request_id: "req-280-1" });
  const duplicado = await DONO.waitFor(m => m.event === "invite_created");
  snap = await snap280(DONO);
  check("2.8.0 clique duplo com request_id nao cria outro nem remostra codigo",
    duplicado?.duplicate === true && duplicado.code === null &&
    snap.invites.length === 1);
  check("2.8.0 snapshot do dono lista convite sem hash/codigo",
    snap.invites[0].label === "Amigos" &&
    !JSON.stringify(snap).includes(codigo) &&
    !JSON.stringify(snap).includes("code_hash"));
  const snapBia = await snap280(BIA);
  check("2.8.0 snapshot do moderador nao traz convites",
    Array.isArray(snapBia.invites) && snapBia.invites.length === 0);
  // entrar com o codigo no campo de senha; vinculado reentra sem consumir
  const NINA = new Client(3211, "Nina", "user-nina280"); await NINA.open();
  NINA.send({ event: "hello", name: "Nina", user_id: "user-nina280", senha: codigo });
  NINA.welcome = await NINA.waitFor(m => m.event === "welcome");
  check("2.8.0 convite entra no lugar da senha do servidor", !!NINA.welcome);
  check("2.8.0 welcome traz canais/cargos com campos novos",
    NINA.welcome.channels.some(c => c.id === salaLimite.id && c.user_limit === 2) &&
    NINA.welcome.roles.some(r => r.id === modId && r.position === 10));
  snap = await snap280(DONO);
  check("2.8.0 uso consumido e user_id vinculado",
    snap.invites[0].uses === 1 &&
    snap.invites[0].bound_user_ids.includes("user-nina280"));
  const OUTRA = new Client(3211, "Outra", "user-outra280"); await OUTRA.open();
  OUTRA.send({ event: "hello", name: "Outra", user_id: "user-outra280", senha: codigo });
  const esgotado = await OUTRA.waitFor(m => m.event === "error");
  check("2.8.0 convite esgotado recusa com codigo claro",
    esgotado?.code === "invite_exhausted", JSON.stringify(esgotado));
  OUTRA.close();
  const NINA2 = new Client(3211, "Nina", "user-nina280"); await NINA2.open();
  NINA2.send({ event: "hello", name: "Nina", user_id: "user-nina280", senha: codigo,
    device_secret: NINA.welcome.device_secret });
  NINA2.welcome = await NINA2.waitFor(m => m.event === "welcome");
  snap = await snap280(DONO);
  check("2.8.0 vinculado reentra sem consumir uso",
    !!NINA2.welcome && snap.invites[0].uses === 1);
  // upload de quem entrou por convite usa o codigo como senha
  NINA2.welcome.device_secret = NINA.welcome.device_secret;
  const upNina = await upload280(NINA2, "Nina", "user-nina280", codigo);
  check("2.8.0 upload com codigo de convite vinculado passa",
    upNina.status === 403 || upNina.status === 200, JSON.stringify(upNina));
  // (403 aqui seria a permissao de anexar do canal so-veteranos; o que
  // importa e nao ser 401 de senha)
  check("2.8.0 upload por convite nao cai em senha incorreta", upNina.status !== 401);
  // corrida pelo ultimo uso: so um entra
  DONO.clear();
  DONO.send({ event: "invite_create", label: "Corrida", max_uses: 1,
    request_id: "req-280-2" });
  const corrida = await DONO.waitFor(m => m.event === "invite_created");
  const R1 = new Client(3211, "Corre1", "user-corre1"); await R1.open();
  const R2 = new Client(3211, "Corre2", "user-corre2"); await R2.open();
  R1.send({ event: "hello", name: "Corre1", user_id: "user-corre1", senha: corrida.code });
  R2.send({ event: "hello", name: "Corre2", user_id: "user-corre2", senha: corrida.code });
  // espera por condicao: hello com Argon2 no Windows lento
  // passa de qualquer sleep fixo curto
  for (let i = 0; i < 200; i++) {
    const resp = [R1, R2].filter(c => c.msgs.some(m =>
      m.event === "welcome" ||
      (m.event === "error" && m.code === "invite_exhausted"))).length;
    if (resp === 2) break;
    await sleep(100);
  }
  const entraram = [R1, R2].filter(c => c.msgs.some(m => m.event === "welcome")).length;
  const recusados = [R1, R2].filter(c =>
    c.msgs.some(m => m.event === "error" && m.code === "invite_exhausted")).length;
  check("2.8.0 corrida pelo ultimo uso: um entra, outro e recusado",
    entraram === 1 && recusados === 1, `entraram=${entraram} recusados=${recusados}`);
  R1.close(); R2.close();
  // codigo invalido x senha errada
  const ERR1 = new Client(3211, "Err1", "user-err1"); await ERR1.open();
  ERR1.send({ event: "hello", name: "Err1", user_id: "user-err1",
    senha: "FST-0000-0000-0000-0000-0000-0000-0000-0000" });
  check("2.8.0 convite invalido tem erro proprio",
    (await ERR1.waitFor(m => m.event === "error"))?.code === "invite_invalid");
  ERR1.close();
  // revogar: vinculado nao entra mais
  DONO.clear();
  DONO.send({ event: "invite_revoke", id: criado.invite.id });
  check("2.8.0 revogar convite responde invite_revoked",
    !!(await DONO.waitFor(m => m.event === "invite_revoked" &&
      m.invite.id === criado.invite.id && m.invite.revoked === true)));
  const NINA3 = new Client(3211, "Nina", "user-nina280"); await NINA3.open();
  NINA3.send({ event: "hello", name: "Nina", user_id: "user-nina280", senha: codigo,
    device_secret: NINA.welcome.device_secret });
  check("2.8.0 convite revogado recusa ate vinculado",
    (await NINA3.waitFor(m => m.event === "error"))?.code === "invite_revoked");
  NINA3.close();
  // data.json guarda hash, nunca o codigo; backup nao leva convite
  let saved280 = "";
  for (let i = 0; i < 200; i++) {
    try { saved280 = fs.readFileSync(s280.dataFile, "utf8"); } catch {}
    if (saved280.includes("code_hash")) break;
    await sleep(100);
  }
  check("2.8.0 data.json guarda hash do convite, nao o codigo",
    saved280.includes("code_hash") && !saved280.includes(codigo));
  DONO.clear();
  DONO.send({ event: "owner_action", action: "backup_token" });
  const btok = await DONO.waitFor(m => m.event === "admin_backup_token");
  const backupRes = await fetchT("http://127.0.0.1:3211/api/admin/backup", {
    method: "POST", headers: { "X-FST-Backup-Token": btok?.token || "" },
  });
  const backupText = await backupRes.text();
  check("2.8.0 backup nao leva convites",
    backupRes.ok && !backupText.includes("code_hash") &&
    !backupText.includes(codigo) && !backupText.includes("Amigos"));

  // titulo do YouTube: campo title sempre no yt_state
  DONO.clear();
  DONO.send({ event: "yt_enqueue", url: "https://youtu.be/dQw4w9WgXcQ" });
  const yt280 = await DONO.waitFor(m => m.event === "yt_state" && m.current);
  check("2.8.0 yt_state traz title do item",
    typeof yt280?.current?.title === "string", JSON.stringify(yt280?.current));
  DONO.send({ event: "yt_stop" });

  DONO.close(); BIA.close(); LEO.close(); CAIO.close(); ZE.close();
  NINA.close(); NINA2.close();
  await stopServer(s280);
  await settle(300);
  try { fs.unlinkSync(s280.dataFile); } catch {}
  fs.rmSync(uploads280, { recursive: true, force: true });
}

// ---------- 2.9.3 pacote 1: seguranca ----------
{
  const s293 = startServer(3212, {
    FST_SENHA: "entrada293", FST_DONO_SENHA: "dono293",
    FST_UPLOADS_DIR: tmpPath("fst-uploads-293"),
  });
  check("2.9.3 servidor sobe (loopback padrao)", await waitHealth(3212));

  // item 30: upgrade de WebSocket com Origin de site malicioso = 403
  const wsStatus = (origin) => new Promise((resolve) => {
    const req = http.request({
      host: "127.0.0.1", port: 3212, path: "/ws",
      headers: { Connection: "Upgrade", Upgrade: "websocket",
        "Sec-WebSocket-Version": "13",
        "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
        ...(origin ? { Origin: origin } : {}) },
    }, (res) => { resolve(res.statusCode); res.resume(); });
    req.on("upgrade", (res, socket) => { resolve(101); socket.destroy(); });
    req.on("error", () => resolve(0));
    req.end();
  });
  check("2.9.3 WS com Origin malicioso recusado",
    (await wsStatus("https://evil.example")) === 403);
  check("2.9.3 WS com Origin do proprio FST aceito",
    (await wsStatus("http://127.0.0.1:3212")) === 101);
  check("2.9.3 WS sem Origin (nao-navegador) aceito",
    (await wsStatus(null)) === 101);

  const DONO = new Client(3212, "Rafa", "user-rafa293"); await DONO.open();
  const MOD = new Client(3212, "Mod", "user-mod293"); await MOD.open();
  const BIA = new Client(3212, "Bia", "user-bia293"); await BIA.open();
  DONO.send({ event: "hello", name: "Rafa", user_id: "user-rafa293",
    senha: "entrada293", dono_senha: "dono293" });
  MOD.send({ event: "hello", name: "Mod", user_id: "user-mod293", senha: "entrada293" });
  BIA.send({ event: "hello", name: "Bia", user_id: "user-bia293", senha: "entrada293" });
  await DONO.waitFor(m => m.event === "welcome");
  await MOD.waitFor(m => m.event === "welcome");
  await BIA.waitFor(m => m.event === "welcome");

  // item 44: moderador nao da castigo no dono pelo nome (online e offline)
  const ownerOk293 = async (action, extra = {}) => {
    DONO.clear();
    DONO.send({ event: "owner_action", action, ...extra });
    return DONO.waitFor(m => m.event === "owner_action_ok" && m.action === action);
  };
  await ownerOk293("create_role", { name: "Mod293", color: "#f0b232",
    position: 10, permissions: ["timeout"] });
  DONO.clear();
  DONO.send({ event: "owner_action", action: "admin_snapshot" });
  const snap293 = await DONO.waitFor(m => m.event === "admin_snapshot");
  const modRole293 = snap293.roles.find(r => r.name === "Mod293")?.id;
  await ownerOk293("assign_role", { name: "Mod", role_id: modRole293 });
  MOD.clear();
  MOD.send({ event: "owner_action", action: "timeout", name: "Rafa",
    duration_minutes: 10 });
  const timeoutErr = await MOD.waitFor(m => m.event === "error");
  check("2.9.3 moderador nao da castigo no dono (so apelido)",
    !!timeoutErr && /dono/.test(timeoutErr.message), JSON.stringify(timeoutErr));

  // item 45: digitando em canal inexistente/privado sem acesso nao vaza;
  // dm_typing p/ apelido inventado nao vaza; legitimo continua
  BIA.clear();
  MOD.send({ event: "typing", channel_id: "canal-que-nao-existe" });
  MOD.send({ event: "dm_typing", to: "Inventado293" });
  MOD.send({ event: "typing", channel_id: "geral" });
  const typingOk = await BIA.waitFor(m => m.event === "typing" &&
    m.channel_id === "geral" && m.name === "Mod");
  await settle(300);
  check("2.9.3 digitando legitimo chega, invalido nao vaza",
    !!typingOk && !BIA.msgs.some(m => m.event === "typing" &&
      m.channel_id !== "geral"));

  // item 48: invasor no apelido existente nao define 1o codigo;
  // dono libera e ai define
  const INV = new Client(3212, "Bia", "user-invasor293"); await INV.open();
  INV.send({ event: "hello", name: "Bia", user_id: "user-invasor293",
    senha: "entrada293" });
  await INV.waitFor(m => m.event === "welcome");
  INV.clear();
  INV.send({ event: "pin_update", current_code: "", new_code: "tranca123" });
  const pinErr = await INV.waitFor(m => m.event === "error");
  check("2.9.3 invasor nao tranca apelido existente com 1o codigo",
    pinErr?.code === "pin_first_needs_owner", JSON.stringify(pinErr));
  INV.close();
  await ownerOk293("allow_pin", { name: "Bia" });
  BIA.clear();
  BIA.send({ event: "pin_update", current_code: "", new_code: "biacodigo1" });
  check("2.9.3 apos liberacao do dono, define o codigo",
    !!(await BIA.waitFor(m => m.event === "pin_updated" && m.has_pin)));

  // item 47: revogar convite derruba sessao vinculada na hora
  DONO.clear();
  DONO.send({ event: "invite_create", label: "Teste293", max_uses: 5,
    request_id: "req-293-1" });
  const convite293 = await DONO.waitFor(m => m.event === "invite_created");
  const CONV = new Client(3212, "Convidado", "user-conv293"); await CONV.open();
  CONV.send({ event: "hello", name: "Convidado", user_id: "user-conv293",
    senha: convite293.code });
  await CONV.waitFor(m => m.event === "welcome");
  CONV.clear();
  DONO.clear();
  DONO.send({ event: "invite_revoke", id: convite293.invite.id });
  await DONO.waitFor(m => m.event === "invite_revoked");
  const derrubado = await CONV.waitFor(m => m.event === "session_revoked");
  check("2.9.3 revogar convite derruba sessao vinculada",
    derrubado?.code === "invite_revoked", JSON.stringify(derrubado));
  CONV.close();

  // item 42/30: upload sem senha = 401; com Origin malicioso = 403
  const upHeaders = { "X-FST-Name": "Rafa", "X-FST-User-Id": "user-rafa293",
    "X-FST-Filename": "x.txt", "Content-Type": "text/plain" };
  const upSemSenha = await fetchT("http://127.0.0.1:3212/api/upload", {
    method: "POST", headers: upHeaders, body: "oi" });
  check("2.9.3 upload sem senha recusado", upSemSenha.status === 401);
  const upOrigin = await fetchT("http://127.0.0.1:3212/api/upload", {
    method: "POST",
    headers: { ...upHeaders, Origin: "https://evil.example",
      "X-FST-Senha": "entrada293" },
    body: "oi" });
  check("2.9.3 upload com Origin malicioso recusado", upOrigin.status === 403);

  // item 32: push_test com limite (2o seguido nao envia)
  DONO.clear();
  DONO.send({ event: "push_test" });
  await DONO.waitFor(m => m.event === "push_test_result");
  DONO.clear();
  DONO.send({ event: "push_test" });
  const push2 = await DONO.waitFor(m => m.event === "push_test_result");
  check("2.9.3 push_test tem limite de frequencia",
    !!push2 && /Aguarde/.test(push2.message || ""), JSON.stringify(push2));

  DONO.close(); MOD.close(); BIA.close();
  await stopServer(s293);
  await settle(300);
  try { fs.unlinkSync(s293.dataFile); } catch {}
  fs.rmSync(tmpPath("fst-uploads-293"), { recursive: true, force: true });
}

// ---------- 2.12.0 robustez do servidor (pacote 4) ----------
{
  const s212 = startServer(3214, { FST_DONO_SENHA: "dono212",
    FST_UPLOADS_DIR: tmpPath("fst-uploads-212") });
  check("2.12.0 servidor sobe", await waitHealth(3214));
  const cfgRes = await fetchT("http://127.0.0.1:3214/api/config");
  const cfg212 = await cfgRes.json();
  check("2.12.0 config publico reduzido (sem regras/config)",
    cfg212.server && cfg212.server.name !== undefined
    && cfg212.server.rules_text === undefined
    && cfg212.server.afk_minutes === undefined,
    JSON.stringify(cfg212.server));
  check("2.12.0 headers CSP/anti-iframe/referrer",
    (cfgRes.headers.get("content-security-policy") || "").includes("frame-ancestors 'none'")
    && cfgRes.headers.get("x-frame-options") === "DENY"
    && cfgRes.headers.get("referrer-policy") === "no-referrer");
  const R = new Client(3214, "Rafa", "user-rafa212"); await R.open();
  const B = new Client(3214, "Bia", "user-bia212"); await B.open();
  R.send({ event: "hello", name: "Rafa", user_id: "user-rafa212" });
  B.send({ event: "hello", name: "Bia", user_id: "user-bia212" });
  const wR212 = await R.waitFor(m => m.event === "welcome");
  await B.waitFor(m => m.event === "welcome");
  // DM p/ apelido inventado: recusada com restore (item 49)
  R.clear();
  R.send({ event: "dm_message", to: "Inventado212", content: "oi?" });
  const dmErr = await R.waitFor(m => m.event === "error");
  check("2.12.0 DM p/ inventado recusada",
    !!dmErr && /não encontrada/.test(dmErr.message || ""), JSON.stringify(dmErr));
  // anexo de DM vinculado: posta na DM, nao republica no canal (46)
  const up = await fetchT("http://127.0.0.1:3214/api/upload", {
    method: "POST",
    headers: { "X-FST-Name": "Rafa", "X-FST-User-Id": "user-rafa212",
      "X-FST-Filename": "nota.txt", "X-FST-Dm-To": "Bia",
      "X-FST-Device-Secret": wR212.device_secret || "",
      "Content-Type": "text/plain" },
    body: "segredo da DM" });
  const upData = await up.json();
  check("2.12.0 upload de DM aceito", up.ok && !!upData.id, JSON.stringify(upData));
  B.clear();
  R.send({ event: "dm_message", to: "Bia", content: "", attachment_id: upData.id });
  const dmOk = await B.waitFor(m => m.event === "dm_message" && m.message.attachment);
  check("2.12.0 anexo chega na DM certa", !!dmOk);
  R.clear(); B.clear();
  R.send({ event: "message", channel_id: "geral", content: "",
    attachment_id: upData.id });
  const repErr = await R.waitFor(m => m.event === "error");
  const vazou = await B.waitAbsent(m => m.event === "message" && m.message.attachment);
  check("2.12.0 anexo de DM nao republica no canal", !!repErr && !vazou);
  // limpeza de orfaos nao apaga upload recente (item 55)
  const up2 = await fetchT("http://127.0.0.1:3214/api/upload", {
    method: "POST",
    headers: { "X-FST-Name": "Rafa", "X-FST-User-Id": "user-rafa212",
      "X-FST-Filename": "recente.txt", "X-FST-Channel-Id": "geral",
      "X-FST-Device-Secret": wR212.device_secret || "",
      "Content-Type": "text/plain" },
    body: "ainda vou mandar" });
  const up2Data = await up2.json();
  R.send({ event: "owner_login", senha: "dono212" });
  await R.waitFor(m => m.event === "owner_ok");
  R.clear();
  R.send({ event: "owner_action", action: "cleanup_orphans", confirm: true });
  await R.waitFor(m => m.event === "owner_action_ok");
  const cookie212 = await uploadCookie(3214, wR212);
  const ainda = await fetchT(`http://127.0.0.1:3214/uploads/${up2Data.id}`,
    { headers: { Cookie: cookie212.cookie } });
  check("2.12.0 cleanup preserva orfao recente", ainda.ok);
  // segunda instancia com mesmo data.json e recusada (item 50)
  const dup = spawnServer(3215, {}, s212.dataFile);
  const dupExit = await waitExit(dup, 30000);
  check("2.12.0 segunda instancia recusada", dupExit === 1, String(dupExit));
  R.close(); B.close();
  await stopServer(s212);
  await settle(300);
  try { fs.unlinkSync(s212.dataFile); } catch {}
  try { fs.unlinkSync(s212.dataFile + ".lock"); } catch {}
  fs.rmSync(tmpPath("fst-uploads-212"), { recursive: true, force: true });
}


// ---------- correcoes pacote 2 (2.15.0, itens 3/4/5/11) ----------
{
  const s215 = startServer(3216, { FST_DONO_SENHA: "dono215",
    FST_ALLOWED_HOSTS: "abc123.ngrok-free.app,abc123.ngrok.app,abc123.ngrok.io" });
  check("2.15.0 servidor sobe", await waitHealth(3216));
  const DONO = new Client(3216, "Rafa", "user-rafa215"); await DONO.open();
  const BIA = new Client(3216, "Bia", "user-bia215"); await BIA.open();
  const CAIO = new Client(3216, "Caio", "user-caio215"); await CAIO.open();
  DONO.send({ event: "hello", name: "Rafa", user_id: "user-rafa215" });
  BIA.send({ event: "hello", name: "Bia", user_id: "user-bia215" });
  CAIO.send({ event: "hello", name: "Caio", user_id: "user-caio215" });
  await DONO.waitFor(m => m.event === "welcome");
  const wBia215 = await BIA.waitFor(m => m.event === "welcome");
  await CAIO.waitFor(m => m.event === "welcome");
  DONO.send({ event: "owner_login", senha: "dono215" });
  await DONO.waitFor(m => m.event === "owner_ok");

  // Bia na voz; dono liga as regras: pendente, mas NAO cai da voz (3)
  BIA.send({ event: "voice_join", channel_id: "voz-geral" });
  await BIA.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.id === wBia215.client_id &&
      u.voice_channel === "voz-geral"));
  BIA.clear(); DONO.clear();
  DONO.send({ event: "owner_action", action: "set_rules",
    enabled: true, text: "Sem spam.", ask_again: false });
  const ru1 = await BIA.waitFor(m => m.event === "rules_updated");
  check("2.15.0 regras ligadas: pendente na voz, sem cair dela (3)",
    !!ru1 && ru1.rules_pending === true &&
    ru1.kept_in_voice === true && ru1.voice_disconnected === false,
    JSON.stringify(ru1));
  DONO.send({ event: "voice_join", channel_id: "voz-geral" });
  const pres215 = await DONO.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.id === wBia215.client_id));
  check("2.15.0 presenca confirma: Bia continua na sala (3)",
    pres215?.users.find(u => u.id === wBia215.client_id)
      ?.voice_channel === "voz-geral");
  DONO.send({ event: "voice_leave" });

  // entrada nova/ligacao nova barradas com codigo (4/5)
  BIA.clear();
  BIA.send({ event: "voice_join", channel_id: "voz-jogos" });
  const vErr = await BIA.waitFor(m => m.event === "error");
  check("2.15.0 voice_join pendente p/ outra sala recusado com codigo (4)",
    vErr?.code === "voice_join_refused", JSON.stringify(vErr));
  BIA.clear();
  BIA.send({ event: "voice_join", channel_id: "voz-geral" });
  const contErr = await BIA.waitAbsent(m => m.event === "error");
  check("2.15.0 rejoin na mesma sala e continuacao, sem recusa (3)",
    !contErr, JSON.stringify(contErr));
  BIA.clear();
  BIA.send({ event: "dm_call", to: "Caio" });
  const cErr = await BIA.waitFor(m => m.event === "error");
  check("2.15.0 dm_call pendente recusada com codigo (5)",
    cErr?.code === "dm_call_refused", JSON.stringify(cErr));
  // aceita; editar o texto NAO pede de novo (3)
  BIA.send({ event: "rules_accept" });
  await BIA.waitFor(m => m.event === "rules_accepted");
  BIA.clear();
  BIA.send({ event: "voice_join", channel_id: "sala-que-nao-existe" });
  const vErr2 = await BIA.waitFor(m => m.event === "error");
  check("2.15.0 voice_join sala sumida recusado com codigo (4)",
    vErr2?.code === "voice_join_refused" &&
    /não existe mais/.test(vErr2.message || ""), JSON.stringify(vErr2));
  BIA.clear();
  DONO.send({ event: "owner_action", action: "set_rules",
    enabled: true, text: "Sem spam nem flood.", ask_again: false });
  const ru2 = await BIA.waitFor(m => m.event === "rules_updated");
  check("2.15.0 editar texto nao pede aceite novo (3)",
    !!ru2 && ru2.rules_pending === false &&
    ru2.rules_version === ru1.rules_version, JSON.stringify(ru2));

  // pedir de novo pede — e mesmo assim ninguem cai da voz (3)
  BIA.clear();
  DONO.send({ event: "owner_action", action: "set_rules",
    enabled: true, text: "Sem spam nem flood.", ask_again: true });
  const ru3 = await BIA.waitFor(m => m.event === "rules_updated");
  check("2.15.0 pedir de novo sobe versao e mantem na voz (3)",
    !!ru3 && ru3.rules_pending === true &&
    ru3.rules_version === ru1.rules_version + 1 &&
    ru3.kept_in_voice === true, JSON.stringify(ru3));
  BIA.send({ event: "rules_accept" });
  await BIA.waitFor(m => m.event === "rules_accepted");
  CAIO.send({ event: "rules_accept" });
  await CAIO.waitFor(m => m.event === "rules_accepted");
  BIA.send({ event: "voice_leave" });
  await settle(200);

  // chamada DM: recusada encerra; aceita entra; regras no meio nao orfa (3/5)
  CAIO.clear(); BIA.clear();
  CAIO.send({ event: "dm_call", to: "Bia" });
  const incoming = await BIA.waitFor(m => m.event === "dm_call_incoming");
  check("2.15.0 chamada toca com expires_ms (5)",
    !!incoming && incoming.expires_ms > Date.now());
  BIA.send({ event: "dm_call_decline", call_id: incoming.call_id });
  const ended = await CAIO.waitFor(m => m.event === "dm_call_ended");
  check("2.15.0 chamada recusada avisa quem ligou (5)",
    ended?.reason === "recusada", JSON.stringify(ended));
  CAIO.clear(); BIA.clear();
  CAIO.send({ event: "dm_call", to: "Bia" });
  const incoming2 = await BIA.waitFor(m => m.event === "dm_call_incoming");
  BIA.send({ event: "dm_call_accept", call_id: incoming2.call_id });
  const accB = await BIA.waitFor(m => m.event === "dm_call_accepted");
  const accC = await CAIO.waitFor(m => m.event === "dm_call_accepted");
  check("2.15.0 chamada aceita dos dois lados (5)", !!accB && !!accC);
  BIA.send({ event: "voice_join", channel_id: accB.room });
  CAIO.send({ event: "voice_join", channel_id: accC.room });
  await settle(300);
  BIA.clear();
  DONO.send({ event: "owner_action", action: "set_rules",
    enabled: true, text: "Sem spam nem flood.", ask_again: true });
  const ru4 = await BIA.waitFor(m => m.event === "rules_updated");
  check("2.15.0 regras no meio da chamada nao derrubam a chamada (3)",
    !!ru4 && ru4.rules_pending === true && ru4.kept_in_voice === true,
    JSON.stringify(ru4));
  // reentrar na sala da chamada continua valendo pendente (3)
  BIA.clear();
  BIA.send({ event: "voice_join", channel_id: accB.room });
  const callErr = await BIA.waitAbsent(m => m.event === "error");
  check("2.15.0 sala da chamada aceita pendente (continuacao) (3)",
    !callErr, JSON.stringify(callErr));
  CAIO.send({ event: "dm_call_end", call_id: incoming2.call_id });
  await BIA.waitFor(m => m.event === "dm_call_ended");

  // ngrok: Origin/Host do tunel entra; origem estranha nao (11)
  const upgradeStatus = (origin, host) => new Promise((resolve) => {
    const req = http.request({ host: "127.0.0.1", port: 3216,
      path: "/ws", headers: { Origin: origin, Host: host,
        Connection: "Upgrade", Upgrade: "websocket",
        "Sec-WebSocket-Key": "dGhlIHNhbXBsZSBub25jZQ==",
        "Sec-WebSocket-Version": "13" } });
    req.on("upgrade", (res, socket) => { socket.destroy(); resolve(res.statusCode); });
    req.on("response", (res) => { res.resume(); resolve(res.statusCode); });
    req.on("error", () => resolve(0));
    req.end();
  });
  check("2.15.0 ngrok-free.app passa na origem do WebSocket (11)",
    await upgradeStatus("https://abc123.ngrok-free.app",
      "abc123.ngrok-free.app") === 101);
  check("2.15.0 ngrok.app/ngrok.io passam; origem estranha nao (11)",
    await upgradeStatus("https://abc123.ngrok.app",
      "abc123.ngrok.app") === 101 &&
    await upgradeStatus("https://abc123.ngrok.io",
      "abc123.ngrok.io") === 101 &&
    await upgradeStatus("https://evil.example",
      "abc123.ngrok-free.app") === 403);
  // Etapa D (7): sufixo dinamico NAO configurado nao entra, mesmo
  // com Origin==Host (subdominio de atacante p/ 127.0.0.1)
  check("Etapa D (7) tunel nao configurado/duckdns atacante = 403",
    await upgradeStatus("https://outro-tunel.trycloudflare.com",
      "outro-tunel.trycloudflare.com") === 403 &&
    await upgradeStatus("https://127.0.0.1.duckdns.org",
      "127.0.0.1.duckdns.org") === 403 &&
    await upgradeStatus("https://xyz789.ngrok-free.app",
      "xyz789.ngrok-free.app") === 403 &&
    await upgradeStatus("http://203.0.113.7:3216",
      "203.0.113.7:3216") === 403);

  DONO.close(); BIA.close(); CAIO.close();
  await stopServer(s215);
  await settle(300);
  try { fs.unlinkSync(s215.dataFile); } catch {}
  try { fs.unlinkSync(s215.dataFile + ".lock"); } catch {}
}

// ---------- correcoes pacote 3 (2.16.0, itens 14/15/16) ----------
{
  const s216 = startServer(3217, { FST_DONO_SENHA: "dono216" });
  check("2.16.0 servidor sobe", await waitHealth(3217));
  const DONO = new Client(3217, "Rafa", "user-rafa216"); await DONO.open();
  const BIA = new Client(3217, "Bia", "user-bia216"); await BIA.open();
  DONO.send({ event: "hello", name: "Rafa", user_id: "user-rafa216" });
  BIA.send({ event: "hello", name: "Bia", user_id: "user-bia216" });
  await DONO.waitFor(m => m.event === "welcome");
  await BIA.waitFor(m => m.event === "welcome");
  DONO.send({ event: "owner_login", senha: "dono216" });
  await DONO.waitFor(m => m.event === "owner_ok");

  // canal apagado/inexistente: texto volta no restore (15)
  BIA.clear();
  BIA.send({ event: "message", channel_id: "canal-que-sumiu",
    content: "texto que nao pode sumir", client_msg_id: "cmid216a" });
  const e1 = await BIA.waitFor(m => m.event === "error");
  check("2.16.0 canal apagado devolve texto no restore (15)",
    e1?.restore?.content === "texto que nao pode sumir" &&
    e1.restore.channel_id === "canal-que-sumiu" &&
    e1.restore.client_msg_id === "cmid216a" &&
    /não está mais disponível/.test(e1.message || ""),
    JSON.stringify(e1));

  // canal privado sem acesso: idem, sem confirmar que existe (15)
  DONO.send({ event: "owner_action", action: "create_channel",
    name: "segredo216", type: "text", private: true, allowed_role_ids: [] });
  const priv = await DONO.waitFor(m =>
    m.event === "channel_created" && m.channel.name === "segredo216");
  DONO.send({ event: "owner_action", action: "set_channel_privacy",
    channel_id: priv.channel.id, private: true, allowed_role_ids: [] });
  await settle(300);
  BIA.clear();
  BIA.send({ event: "message", channel_id: priv.channel.id,
    content: "compondo no privado", client_msg_id: "cmid216b" });
  const e2 = await BIA.waitFor(m => m.event === "error");
  check("2.16.0 canal privado devolve texto no restore (15)",
    e2?.restore?.content === "compondo no privado" &&
    /não está mais disponível/.test(e2.message || ""),
    JSON.stringify(e2));

  // texto acima do limite: canal e DM devolvem (15)
  BIA.clear();
  BIA.send({ event: "message", channel_id: "geral",
    content: "x".repeat(2001), client_msg_id: "cmid216c" });
  const e3 = await BIA.waitFor(m => m.event === "error");
  check("2.16.0 mensagem longa devolve texto no restore (15)",
    e3?.restore?.content?.length === 2001 &&
    /limite de 2000/.test(e3.message || ""), JSON.stringify(e3?.message));
  BIA.clear();
  BIA.send({ event: "dm_message", to: "Rafa",
    content: "y".repeat(2001), client_msg_id: "cmid216d" });
  const e4 = await BIA.waitFor(m => m.event === "error");
  check("2.16.0 DM longa devolve texto no restore (15)",
    e4?.restore?.kind === "dm" && e4.restore.content.length === 2001,
    JSON.stringify(e4?.message));
  BIA.clear();
  BIA.send({ event: "dm_message", to: "Bia",
    content: "dm pra mim mesma", client_msg_id: "cmid216e" });
  const e5 = await BIA.waitFor(m => m.event === "error");
  check("2.16.0 DM invalida devolve texto no restore (15)",
    e5?.restore?.content === "dm pra mim mesma", JSON.stringify(e5));

  // edicao longa: erro com message_id destrava o editor (15)
  BIA.clear();
  BIA.send({ event: "edit_message", channel_id: "geral",
    message_id: "msg-qualquer", content: "z".repeat(2001) });
  const e6 = await BIA.waitFor(m => m.event === "error");
  check("2.16.0 edicao longa avisa com message_id (15)",
    e6?.message_id === "msg-qualquer" &&
    /limite de 2000/.test(e6.message || ""), JSON.stringify(e6));

  // rate-limit da categoria chat: a recusa tambem devolve (15)
  const RL = new Client(3217, "Caio", "user-caio216"); await RL.open();
  RL.send({ event: "hello", name: "Caio", user_id: "user-caio216" });
  await RL.waitFor(m => m.event === "welcome");
  // flood em levas ate barrar: no Windows lento uma leva unica
  // pode atravessar a janela de 10s sem nunca bater no teto
  let e7 = null;
  for (let leva = 0; leva < 4 && !e7; leva++) {
    RL.clear();
    for (let i = 0; i < 130; i++)
      RL.send({ event: "edit_message", channel_id: "geral",
        message_id: "m" + leva + "-" + i, content: "w".repeat(2001) });
    e7 = await RL.waitFor(m => m.event === "error" &&
      /Muitos pedidos/.test(m.message || ""), 30000);
  }
  check("2.16.0 edicao barrada por rate-limit responde (15)",
    !!e7 && !!e7.message_id, JSON.stringify(e7));
  // mensagem logo em seguida, ainda dentro da janela (sem drenar:
  // esperar podia deixar a janela virar e a mensagem passar)
  RL.clear();
  RL.send({ event: "message", channel_id: "geral",
    content: "barrada pelo rate-limit", client_msg_id: "cmid216f" });
  const e8 = await RL.waitFor(m => m.event === "error" &&
    m.restore?.content === "barrada pelo rate-limit", 6000);
  check("2.16.0 mensagem barrada por rate-limit devolve texto (15)",
    e8?.restore?.content === "barrada pelo rate-limit" &&
    e8.restore.client_msg_id === "cmid216f", JSON.stringify(e8));
  RL.close();

  // welcome primeiro: entrando no meio do spam, nenhum evento ao
  // vivo chega antes do welcome e a mensagem nao se perde (16)
  const NOVO = new Client(3217, "Duda", "user-duda216"); await NOVO.open();
  NOVO.send({ event: "hello", name: "Duda", user_id: "user-duda216" });
  for (let i = 0; i < 5; i++)
    DONO.send({ event: "message", channel_id: "geral",
      content: "spam216-" + i });
  const wNovo = await NOVO.waitFor(m => m.event === "welcome");
  await settle(600);
  const idxWelcome = NOVO.msgs.findIndex(m => m.event === "welcome");
  const antes = NOVO.msgs.slice(0, idxWelcome)
    .filter(m => m.event === "message" || m.event === "presence");
  const noSnapshot = (wNovo?.messages?.geral || [])
    .some(m => m.content.startsWith("spam216-"));
  const aoVivo = NOVO.msgs.slice(idxWelcome + 1)
    .some(m => m.event === "message" &&
      m.message.content.startsWith("spam216-"));
  check("2.16.0 welcome primeiro e mensagem da janela nao some (16)",
    idxWelcome >= 0 && antes.length === 0 && (noSnapshot || aoVivo),
    JSON.stringify({ idxWelcome, antes: antes.length, noSnapshot, aoVivo }));
  NOVO.close();

  DONO.close(); BIA.close();
  await stopServer(s216);
  await settle(300);
  try { fs.unlinkSync(s216.dataFile); } catch {}
  try { fs.unlinkSync(s216.dataFile + ".lock"); } catch {}
}


// --- correcoes pacote 4 (2.17.0, item 26): push de chave antiga ---
{
  const s217 = startServer(3218, {});
  check("2.17.0 servidor sobe", await waitHealth(3218));
  const P = new Client(3218, "Rafa", "user-rafa217"); await P.open();
  P.send({ event: "hello", name: "Rafa", user_id: "user-rafa217" });
  const wP = await P.waitFor(m => m.event === "welcome");
  const vapid = wP?.vapid_public_key || "";
  // pos-2.30.1 (15): p256dh tem que ser ponto P-256 de verdade
  // (65 bytes 0x07 fora da curva agora e recusado sem push_status)
  const { generateKeyPairSync } = await import("node:crypto");
  const jwk217 = generateKeyPairSync("ec", { namedCurve: "prime256v1" })
    .publicKey.export({ format: "jwk" });
  const p256 = Buffer.concat([Buffer.from([4]),
    Buffer.from(jwk217.x, "base64url"),
    Buffer.from(jwk217.y, "base64url")]);
  const sub = {
    event: "push_subscribe",
    endpoint: "https://fcm.googleapis.com/fcm/send/teste217",
    p256dh: p256.toString("base64url"),
    auth: Buffer.alloc(16, 3).toString("base64url"),
  };
  // chave antiga (backup restaurado): nao confirma como ativa
  P.clear();
  P.send({ ...sub, vapid_public_key: "chave-antiga-de-outro-backup" });
  const st1 = await P.waitFor(m => m.event === "push_status");
  check("2.17.0 push com chave VAPID antiga nao confirma (26)",
    !!vapid && st1?.subscribed === false &&
    st1?.reason === "vapid_key_mismatch", JSON.stringify(st1));
  // chave atual: confirma
  P.clear();
  P.send({ ...sub, vapid_public_key: vapid });
  const st2 = await P.waitFor(m => m.event === "push_status");
  check("2.17.0 push com chave VAPID atual confirma (26)",
    st2?.subscribed === true && st2?.count === 1, JSON.stringify(st2));
  // cliente antigo sem o campo: comportamento de antes
  P.clear();
  P.send({ ...sub, endpoint: "https://fcm.googleapis.com/fcm/send/teste217b" });
  const st3 = await P.waitFor(m => m.event === "push_status");
  check("2.17.0 push sem campo de chave segue aceito (26)",
    st3?.subscribed === true, JSON.stringify(st3));
  P.close();
  await stopServer(s217);
  await settle(300);
  try { fs.unlinkSync(s217.dataFile); } catch {}
  try { fs.unlinkSync(s217.dataFile + ".lock"); } catch {}
}

// --- correcoes pacote 5 FINAL (2.18.0, itens 36/45) ---
{
  const uploads218 = tmpPath("fst-test-uploads-3219");
  fs.rmSync(uploads218, { recursive: true, force: true });
  const s218 = startServer(3219, { FST_DONO_SENHA: "dono218",
    FST_UPLOADS_DIR: uploads218 });
  check("2.18.0 servidor sobe", await waitHealth(3219));
  const mk218 = async (name, uid, extra = {}) => {
    const c = new Client(3219, name, uid); await c.open();
    c.send({ event: "hello", name, user_id: uid, ...extra });
    c.welcome = await c.waitFor(m => m.event === "welcome");
    return c;
  };
  const DONO218 = await mk218("Rafa", "user-rafa218", { dono_senha: "dono218" });
  const ZE218 = await mk218("Ze", "user-ze218");

  // item 36: 6 criacoes falhas (nome repetido) nao bloqueiam a valida
  for (let i = 0; i < 6; i++) {
    ZE218.clear();
    ZE218.send({ event: "create_channel", name: "geral", type: "text" });
    await ZE218.waitFor(m => m.event === "error");
  }
  ZE218.clear();
  ZE218.send({ event: "create_channel", name: "canal-do-ze218", type: "text" });
  const criado218 = await ZE218.waitFor(m => m.event === "channel_created");
  check("2.18.0 criacao falha nao conta no limite de canais (36)",
    criado218?.channel?.name === "canal-do-ze218", JSON.stringify(criado218));

  // item 12 pos-2.21.2: upload invalido CONSOME a vaga (repetir
  // arquivo invalido/grande tem teto; antes devolvia e nao tinha)
  const PNG218 = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNgYGAAAAAEAAH2FzhVAAAAAElFTkSuQmCC", "base64") // PNG 1x1 válido (Etapa C 83);
  const up218 = async (filename, type, body) => {
    const r = await fetchT("http://127.0.0.1:3219/api/upload", {
      method: "POST",
      headers: {
        "X-FST-Name": encodeURIComponent("Ze"),
        "X-FST-User-Id": "user-ze218",
        "X-FST-Device-Secret": ZE218.welcome?.device_secret || "",
        "X-FST-Filename": encodeURIComponent(filename),
        "Content-Type": type,
      },
      body,
    });
    return r.status;
  };
  let invalidos218 = 0;
  for (let i = 0; i < 21; i++)
    if (await up218("x.exe", "application/octet-stream",
        Buffer.from("MZ....")) === 400) invalidos218++;
  const valido218 = await up218("ok.png", "image/png", PNG218);
  check("pos-2.21.2 upload invalido consome vaga do teto (12)",
    invalidos218 === 20 && valido218 === 429,
    JSON.stringify({ invalidos218, valido218 }));

  // item 45: digitando no chat da voz sem permissao de falar na voz
  DONO218.clear();
  DONO218.send({ event: "owner_action", action: "create_role",
    name: "Vet218", color: "#57f287", position: 1, permissions: [] });
  await DONO218.waitFor(m => m.event === "owner_action_ok" &&
    m.action === "create_role");
  DONO218.clear();
  DONO218.send({ event: "owner_action", action: "admin_snapshot" });
  const snap218 = await DONO218.waitFor(m => m.event === "admin_snapshot");
  const vet218 = snap218?.roles?.find(r => r.name === "Vet218")?.id;
  DONO218.clear();
  DONO218.send({ event: "owner_action", action: "create_channel",
    name: "Palco218", type: "voice", speak_role_ids: [vet218] });
  const palco218 = (await DONO218.waitFor(
    m => m.event === "channel_created"))?.channel;
  DONO218.send({ event: "voice_join", channel_id: palco218.id });
  ZE218.send({ event: "voice_join", channel_id: palco218.id });
  await settle(400);
  DONO218.clear();
  ZE218.send({ event: "typing", channel_id: palco218.id });
  const typing218 = await DONO218.waitFor(m => m.event === "typing" &&
    m.channel_id === palco218.id && m.name === "Ze");
  check("2.18.0 digitando no chat da voz sem speak_role (45)",
    !!vet218 && !!palco218 && !!typing218, JSON.stringify(typing218));

  // 2.18.1: senha de entrada igual a de dono e recusada no painel
  DONO218.clear();
  DONO218.send({ event: "owner_action", action: "set_server_password",
    new_password: "dono218", current_owner_password: "dono218" });
  const igual1 = await DONO218.waitFor(m => m.event === "error");
  check("2.18.1 painel recusa entrada igual a de dono",
    !!igual1 && /igual/.test(igual1.message || ""), JSON.stringify(igual1));
  DONO218.clear();
  DONO218.send({ event: "owner_action", action: "set_server_password",
    new_password: "entrada2181", current_owner_password: "dono218" });
  const trocaOk = await DONO218.waitFor(m =>
    m.event === "owner_action_ok" && m.action === "set_server_password");
  check("2.18.1 painel aceita entrada diferente da de dono", !!trocaOk);
  DONO218.clear();
  DONO218.send({ event: "owner_action", action: "set_owner_password",
    new_password: "entrada2181", current_owner_password: "dono218" });
  const igual2 = await DONO218.waitFor(m => m.event === "error");
  check("2.18.1 painel recusa dono igual a de entrada",
    !!igual2 && /igual/.test(igual2.message || ""), JSON.stringify(igual2));

  DONO218.close(); ZE218.close();
  await stopServer(s218);
  await settle(300);
  try { fs.unlinkSync(s218.dataFile); } catch {}
  try { fs.unlinkSync(s218.dataFile + ".lock"); } catch {}
  fs.rmSync(uploads218, { recursive: true, force: true });
}

// 2.18.1: senha de dono igual a de entrada nao sobe
{
  const igual = startServer(3220,
    { FST_SENHA: "mesma2181", FST_DONO_SENHA: "mesma2181" });
  const codigo = await waitExit(igual.proc, 30000);
  check("2.18.1 subida com senhas iguais e recusada",
    codigo === 1 && /IGUAL/.test(igual.proc._saida || ""),
    JSON.stringify({ codigo, saida: igual.proc._saida }));
  await stopServer(igual);
  check("2.18.1 recusa na subida nao deixa .lock para tras",
    !fs.existsSync(igual.dataFile + ".lock"));
}


// Etapa B (9/10/24): recusa correlacionada, chamada por nonce e
// cargo com hífen mencionado no servidor real
{
  const sB = startServer(3221, { FST_DONO_SENHA: "donoB" });
  check("Etapa B servidor sobe", await waitHealth(3221));
  const DONOB = new Client(3221, "RafaB", "user-rafab"); await DONOB.open();
  const BIAB = new Client(3221, "BiaB", "user-biab"); await BIAB.open();
  DONOB.send({ event: "hello", name: "RafaB", user_id: "user-rafab" });
  BIAB.send({ event: "hello", name: "BiaB", user_id: "user-biab" });
  await DONOB.waitFor(m => m.event === "welcome");
  await BIAB.waitFor(m => m.event === "welcome");
  DONOB.send({ event: "owner_login", senha: "donoB" });
  await DONOB.waitFor(m => m.event === "owner_ok");

  // 9: recusa ecoa channel_id + join_id da tentativa
  BIAB.clear();
  BIAB.send({ event: "voice_join", channel_id: "sala-sumida",
    join_id: "tentativa-1" });
  const vErrB = await BIAB.waitFor(m => m.event === "error");
  check("Etapa B (9) recusa de voz ecoa canal e join_id",
    vErrB?.code === "voice_join_refused" &&
    vErrB.channel_id === "sala-sumida" &&
    vErrB.join_id === "tentativa-1", JSON.stringify(vErrB));

  // 10: ringing ecoa client_call_id; cancelar pelo nonce encerra;
  // religar com nonce novo toca de novo sem misturar
  BIAB.clear(); DONOB.clear();
  BIAB.send({ event: "dm_call", to: "RafaB", client_call_id: "lig-1" });
  const ringB = await BIAB.waitFor(m => m.event === "dm_call_ringing");
  check("Etapa B (10) ringing ecoa client_call_id",
    ringB?.client_call_id === "lig-1" && !!ringB.call_id,
    JSON.stringify(ringB));
  await DONOB.waitFor(m => m.event === "dm_call_incoming");
  BIAB.send({ event: "dm_call_cancel", client_call_id: "lig-1" });
  const endB = await DONOB.waitFor(m => m.event === "dm_call_ended");
  check("Etapa B (10) cancelar pelo nonce encerra a chamada",
    endB?.reason === "cancelada" && endB.call_id === ringB.call_id,
    JSON.stringify(endB));
  BIAB.clear(); DONOB.clear();
  BIAB.send({ event: "dm_call", to: "RafaB", client_call_id: "lig-2" });
  const ringB2 = await BIAB.waitFor(m => m.event === "dm_call_ringing");
  const incB2 = await DONOB.waitFor(m => m.event === "dm_call_incoming");
  check("Etapa B (10) religar toca como chamada nova",
    ringB2?.client_call_id === "lig-2" &&
    ringB2.call_id !== ringB.call_id && incB2?.call_id === ringB2.call_id,
    JSON.stringify(ringB2));
  DONOB.send({ event: "dm_call_decline", call_id: incB2.call_id });
  await BIAB.waitFor(m => m.event === "dm_call_ended");

  // 24: cargo "Mod-Chefe" é mencionado de verdade
  DONOB.clear();
  DONOB.send({ event: "owner_action", action: "create_role",
    name: "Mod-Chefe", color: "#57f287", position: 1, permissions: [] });
  await DONOB.waitFor(m => m.event === "owner_action_ok" &&
    m.action === "create_role");
  DONOB.clear();
  DONOB.send({ event: "owner_action", action: "admin_snapshot" });
  const snapB = await DONOB.waitFor(m => m.event === "admin_snapshot");
  const modChefeId = snapB.roles.find(r => r.name === "Mod-Chefe")?.id;
  DONOB.clear();
  DONOB.send({ event: "owner_action", action: "assign_role",
    name: "BiaB", role_id: modChefeId });
  await DONOB.waitFor(m => m.event === "owner_action_ok" &&
    m.action === "assign_role");
  BIAB.clear();
  DONOB.send({ event: "message", channel_id: "geral",
    content: "oi @Mod-Chefe!", confirm_mass_mention: true });
  const msgB = await BIAB.waitFor(m => m.event === "message" &&
    m.message.content === "oi @Mod-Chefe!");
  check("Etapa B (24) @Mod-Chefe menciona o cargo no servidor",
    !!modChefeId &&
    (msgB?.message.mention_role_ids || []).includes(modChefeId),
    JSON.stringify(msgB?.message));

  DONOB.close(); BIAB.close();
  await stopServer(sB);
  await settle(300);
  try { fs.unlinkSync(sB.dataFile); } catch {}
  try { fs.unlinkSync(sB.dataFile + ".lock"); } catch {}
}


// --- 2.20.0 (auditoria servidor 6-11/20-26/66-77) -------------------
{
  const s220 = startServer(3222, { FST_DONO_SENHA: "dono220" });
  check("2.20.0 servidor sobe", await waitHealth(3222, s220.proc));
  const DONO = new Client(3222, "Rafa220", "user-rafa220");
  const BIA = new Client(3222, "Bia220", "user-bia220");
  await DONO.open(); await BIA.open();
  DONO.send({ event: "hello", name: "Rafa220", user_id: "user-rafa220" });
  BIA.send({ event: "hello", name: "Bia220", user_id: "user-bia220" });
  const wDono220 = await DONO.waitFor(m => m.event === "welcome");
  const wBia220 = await BIA.waitFor(m => m.event === "welcome");
  DONO.send({ event: "owner_login", senha: "dono220" });
  await DONO.waitFor(m => m.event === "owner_ok");

  // 9: avatar de apelido inventado (nunca entrou) recusado
  const JPG220 = Buffer.from("/9j/4AAQSkZJRgABAQEASABIAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////2wBDAf//////////////////////////////////////////////////////////////////////////////////////wAARCAABAAEDASIAAhEBAxEB/8QAFAABAAAAAAAAAAAAAAAAAAAACf/EABQQAQAAAAAAAAAAAAAAAAAAAAD/xAAUAQEAAAAAAAAAAAAAAAAAAAAA/8QAFBEBAAAAAAAAAAAAAAAAAAAAAP/aAAwDAQACEQMRAD8AvwH/2Q==", "base64");
  const avInv = await fetchT("http://127.0.0.1:3222/api/avatar", {
    method: "POST",
    headers: {
      "X-FST-Name": "Inventado220",
      "X-FST-User-Id": "user-inventado220",
      "X-FST-Filename": "foto.jpg",
      "Content-Type": "image/jpeg",
    },
    body: JPG220,
  });
  // pos-2.31.1 (2): sem prova de aparelho/codigo o avatar e
  // recusado ja na autenticacao (401), antes do apelido conhecido
  check("2.20.0 avatar de apelido inventado recusado (9)",
    avInv.status === 401, String(avInv.status));

  // 70: download com Range (206) e fora do arquivo (416)
  const up220 = await fetchT("http://127.0.0.1:3222/api/upload", {
    method: "POST",
    headers: {
      "X-FST-Name": "Bia220",
      "X-FST-User-Id": "user-bia220",
      "X-FST-Device-Secret": wBia220?.device_secret || "",
      "X-FST-Filename": "nota220.txt",
      "Content-Type": "text/plain",
    },
    body: Buffer.from("0123456789abcdef"),
  });
  const up220data = await up220.json().catch(() => ({}));
  const cookie220 = await uploadCookie(3222, wBia220);
  const rangeResp = await fetchT(
    `http://127.0.0.1:3222${up220data.url}`,
    { headers: { Range: "bytes=4-7", Cookie: cookie220.cookie } });
  const rangeBody = await rangeResp.text();
  check("2.20.0 download Range devolve trecho (70)",
    rangeResp.status === 206 && rangeBody === "4567" &&
    (rangeResp.headers.get("content-range") || "").startsWith("bytes 4-7/"),
    `${rangeResp.status} ${rangeBody}`);
  const rangeFora = await fetchT(
    `http://127.0.0.1:3222${up220data.url}`,
    { headers: { Range: "bytes=9999-", Cookie: cookie220.cookie } });
  check("2.20.0 download Range fora do arquivo e 416 (70)",
    rangeFora.status === 416, String(rangeFora.status));

  // 74: aceite de versao velha nao aceita a vigente
  DONO.send({ event: "owner_action", action: "set_rules",
    enabled: true, text: "Regras 220.", ask_again: true });
  const ru220 = await BIA.waitFor(m => m.event === "rules_updated");
  BIA.clear();
  BIA.send({ event: "rules_accept",
    version: (ru220?.rules_version || 1) - 1 });
  const stale220 = await BIA.waitFor(m => m.event === "rules_updated");
  const acceptedStale = await BIA.waitAbsent(
    m => m.event === "rules_accepted", 1500);
  check("2.20.0 rules_accept de versao velha nao aceita (74)",
    !!stale220 && !acceptedStale, JSON.stringify(stale220));
  BIA.send({ event: "rules_accept", version: ru220?.rules_version });
  const acc220 = await BIA.waitFor(m => m.event === "rules_accepted");
  check("2.20.0 rules_accept da versao vista aceita (74)", !!acc220);
  DONO.send({ event: "owner_action", action: "set_rules",
    enabled: false, text: "Regras 220.", ask_again: false });
  await settle(300);

  // 26: castigo so pelo nome tira da voz
  BIA.send({ event: "voice_join", channel_id: "voz-geral" });
  await BIA.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.id === wBia220.client_id &&
      u.voice_channel === "voz-geral"));
  BIA.clear(); DONO.clear();
  DONO.send({ event: "owner_action", action: "timeout", name: "Bia220",
    duration_minutes: 5, reason: "teste 220" });
  await DONO.waitFor(m => m.event === "owner_action_ok" &&
    m.action === "timeout");
  const pres220 = await DONO.waitFor(m => m.event === "presence" &&
    m.users.some(u => u.id === wBia220.client_id &&
      !u.voice_channel));
  check("2.20.0 castigo por nome tira da voz (26)", !!pres220);

  // 77: headers parados (slowloris) fecham no prazo
  const net220 = await import("node:net");
  const slowFechou = await new Promise((resolve) => {
    const sock = net220.connect(3222, "127.0.0.1", () => {
      sock.write("GET / HTTP/1.1\r\nHost: x\r\n");
    });
    const t = setTimeout(() => { sock.destroy(); resolve(false); }, 16000);
    sock.on("close", () => { clearTimeout(t); resolve(true); });
    sock.on("error", () => { clearTimeout(t); resolve(true); });
  });
  check("2.20.0 slowloris de headers fecha no prazo (77)", slowFechou);

  DONO.close(); BIA.close();
  await stopServer(s220);
  await settle(300);
  try { fs.unlinkSync(s220.dataFile); } catch {}
  try { fs.unlinkSync(s220.dataFile + ".lock"); } catch {}
}
{
  // 6 + pos-2.28 (37): variar o apelido nao contorna o balde agregado
  // escopo|IP (20 erros; o primario por apelido e 5, p/ nao trancar
  // o grupo atras de NAT pelo erro de um so)
  const s220b = startServer(3223, { FST_SENHA: "senha220" });
  check("2.20.0 servidor com senha sobe", await waitHealth(3223, s220b.proc));
  // teto de 12 conexoes nao autenticadas por IP: tentativa sem
  // resposta (recusada em silencio pelo teto) repete o MESMO apelido
  // ate o servidor responder o erro — so erro respondido conta.
  for (let i = 0; i < 20; i++) {
    for (let tentativa = 0; tentativa < 40; tentativa++) {
      const c = new Client(3223, "Tentativa" + i, "user-tent" + i);
      await c.open();
      c.send({ event: "hello", name: "Tentativa" + i,
        user_id: "user-tent" + i, senha: "errada" });
      const limite = Date.now() + 5000;
      while (!c.msgs.some(m => m.event === "error") &&
             Date.now() < limite) await sleep(100);
      const respondeu = c.msgs.some(m => m.event === "error");
      c.close();
      if (respondeu) break;
      await sleep(500);
    }
  }
  const certo = new Client(3223, "OutroNome", "user-outro220");
  await certo.open();
  certo.send({ event: "hello", name: "OutroNome",
    user_id: "user-outro220", senha: "senha220" });
  const bloqueado = await certo.waitFor(m => m.event === "error");
  const welcomeBloqueado = await certo.waitAbsent(
    m => m.event === "welcome", 1500);
  check("2.20.0 variar apelido nao contorna limite da senha (6)",
    !!bloqueado && !welcomeBloqueado, JSON.stringify(bloqueado));
  certo.close();
  await stopServer(s220b);
  await settle(300);
  try { fs.unlinkSync(s220b.dataFile); } catch {}
  try { fs.unlinkSync(s220b.dataFile + ".lock"); } catch {}
}

console.log(`\nRESULTADO: ${passed} passaram, ${failed} falharam`);
process.exit(failed ? 1 : 0);
