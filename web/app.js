"use strict";
/* FST v2 — Discord caseiro (Fracos e sem talento)
   Chat + presença + voz/vídeo/tela (WebRTC malha P2P, perfect negotiation)
   + YouTube juntos sincronizado pelo servidor. */

const $ = (id) => document.getElementById(id);
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));

// 2.17.0 (item 28): storage bloqueado (cookies de terceiros, iframe
// sem permissão, modo privado antigo) fazia o PRÓPRIO acesso a
// localStorage/sessionStorage lançar no topo do script — o app
// morria sem mensagem nenhuma. Agora todo acesso passa por um
// invólucro com memória de reserva: lê o que der, grava em memória
// quando o navegador barra, e o init avisa que nada fica salvo
// neste aparelho. Nenhum outro lugar toca localStorage direto.
let storageBlocked = false;
function makeSafeStorage(kind) {
  let real = null;
  try { real = window[kind] || null; } catch { real = null; }
  if (real) {
    try {
      real.setItem("__fst_probe__", "1");
      real.removeItem("__fst_probe__");
    } catch { storageBlocked = true; } // lê, mas não grava (cota/barra)
  } else storageBlocked = true;
  const mem = new Map();
  return {
    getItem(k) {
      if (mem.has(k)) return mem.get(k);
      try { return real ? real.getItem(k) : null; }
      catch { storageBlocked = true; return null; }
    },
    setItem(k, v) {
      mem.set(k, String(v));
      try { if (real) real.setItem(k, String(v)); }
      catch { storageBlocked = true; }
    },
    removeItem(k) {
      mem.delete(k);
      // memória precisa lembrar a remoção mesmo se o real ainda
      // tiver o valor velho e a remoção real for barrada
      mem.set(k, null);
      try { if (real) real.removeItem(k); }
      catch { storageBlocked = true; }
    },
    // outra aba gravou (evento storage): o cache em memória desta
    // aba precisa acompanhar, senão a próxima leitura/gravação daqui
    // reverte o que a outra aba acabou de salvar
    noteExternal(k, v) {
      mem.set(k, v == null ? null : String(v));
    },
  };
}
const fstStorage = makeSafeStorage("localStorage");
const fstSessionStorage = makeSafeStorage("sessionStorage");

// 2.17.0 (item 27): rede de segurança do cliente. Exceção num evento
// do servidor ou ao aplicar configurações caía só no console e a
// tela ficava meio aplicada, sem aviso. Agora avisa (com trava
// anti-spam) e, em evento do servidor, reconecta p/ ressincronizar
// pelo welcome — no máximo 2 reconexões por minuto, p/ um defeito
// determinístico não virar loop de reconexão.
const clientErrorTimes = [];
let clientErrorToastAt = 0;
function reportClientError(where, err, opts = {}) {
  try { console.error("[FST]", where, err); } catch {}
  const now = Date.now();
  while (clientErrorTimes.length && now - clientErrorTimes[0] > 60000)
    clientErrorTimes.shift();
  const plan = clientErrorPlan(clientErrorTimes.length, !!opts.resync);
  clientErrorTimes.push(now);
  try {
    if (plan.warn && now - clientErrorToastAt > 8000) {
      clientErrorToastAt = now;
      toast(plan.resync
        ? "⚠️ Algo falhou ao processar uma atualização do servidor — reconectando para ressincronizar a tela…"
        : "⚠️ Algo falhou aqui (" + where + ") e pode não ter aplicado por inteiro. Confira e tente de novo; se repetir, recarregue a página.", 9000);
    }
  } catch {}
  if (plan.resync) {
    try {
      if (typeof state !== "undefined" && state.ws &&
          state.ws.readyState === WebSocket.OPEN)
        state.ws.close(); // onclose reconecta e o welcome ressincroniza
    } catch {}
  }
  return plan;
}
window.addEventListener("error", (e) => {
  if (!e || (!e.error && !e.message)) return; // erro de recurso, não de código
  if (/ResizeObserver loop/.test(String(e.message || ""))) return;
  reportClientError("erro inesperado", e.error || e.message);
});
window.addEventListener("unhandledrejection", (e) => {
  reportClientError("tarefa em segundo plano", e && e.reason);
});

function colorFor(name) {
  return avatarInitialColor(name); // 2.20.0 (58): inicial >=4,5:1
}
function avatarUrlFor(name) {
  const prof = state.profiles[String(name || "").trim().toLowerCase()];
  return (prof && prof.avatar) || null;
}
function avatarHtml(name, cls = "avatar", avatarUrl) {
  const url = safeMediaUrl(avatarUrl || avatarUrlFor(name), "image");
  const initial = escapeHtml(avatarInitial(name)); // pós-2.21.2 (18)
  // imagem externa: sem referrer, lazy, e se falhar (http bloqueado,
  // host fora do ar) o ouvinte global de erro troca pela inicial —
  // handler inline não roda (CSP sem unsafe-inline)
  if (url) return `<div class="${cls}" style="background:${colorFor(name)}"><img src="${escapeHtml(url)}" alt="" decoding="async" loading="lazy" referrerpolicy="no-referrer" data-avatar-initial="${initial}"></div>`;
  return `<div class="${cls}" style="background:${colorFor(name)}">${initial}</div>`;
}
function statusDotHtml(status) {
  const st = ["online", "away", "busy", "invisible", "offline"].includes(status) ? status : "online";
  return `<span class="status-dot ${st}" role="img" aria-label="${escapeHtml(statusLabel(st))}" title="${escapeHtml(statusLabel(st))}"></span>`;
}
function avatarWithStatusHtml(user, cls = "avatar") {
  return `<span class="avatar-wrap">${avatarHtml(user.name, cls, user.avatar)}${statusDotHtml(user.status)}</span>`;
}
// Cargo de um apelido (um por pessoa; pode ter permissões).
function roleForName(name) {
  return roleForNameFrom(state.roles, state.userRoles, name);
}
function roleBadgeHtml(name) {
  const role = roleForName(name);
  if (!role || !validRoleColor(role.color)) return "";
  return ` <span class="role-badge" data-role-color-src="${escapeHtml(role.color)}" style="--role-color:${readableRoleColor(role.color)}" title="Cargo: ${escapeHtml(role.name)}${role.permissions && role.permissions.length ? " (moderador)" : ""}">${escapeHtml(role.name)}</span>`;
}
// Nome com coroa/dourado quando é o dono; senão, na cor do cargo (se
// tiver), sempre com a etiqueta do cargo ao lado.
function nameHtml(name, isOwner) {
  const badge = roleBadgeHtml(name);
  if (isOwner)
    return `<span class="owner-name" title="${escapeHtml(name)} — dono do servidor">${icon("crown","ic-inline")} ${escapeHtml(name)}</span>${badge}`;
  const role = roleForName(name);
  if (role && validRoleColor(role.color))
    return `<span class="role-name" data-role-color-src="${escapeHtml(role.color)}" style="--role-color:${readableRoleColor(role.color)}" title="${escapeHtml(name)}">${escapeHtml(name)}</span>${badge}`;
  return `<span class="plain-name" title="${escapeHtml(name)}">${escapeHtml(name)}</span>` + badge;
}
function can(perm) { return hasPerm(state.myPermissions, state.isOwner, perm); }
function myRoleId() {
  return (state.userRoles || {})[String(state.name || "").trim().toLowerCase()] || null;
}
// Permissão por canal p/ mim (item 56): a lista vem no canal
// (welcome/channels_updated); servidor continua mandando de verdade.
function iCanInChannel(channel, kind) {
  return channelPermAllows(channel, kind, myRoleId(), state.isOwner);
}
function currentTextChannel() {
  return state.dmCurrent ? null : channelById(state.currentChannel);
}
function isMod() { return isModeratorClient(state.myPermissions, state.isOwner); }
function isOwnerName(name) {
  const u = state.users.find((x) => x.name.toLowerCase() === String(name || "").toLowerCase());
  return !!(u && u.is_owner);
}

// Ícones de voz (SVG, estilo Discord): mutado/ensurdecido levam o corte vermelho.
const _svg = (inner) => `<svg class="vicon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${inner}</svg>`;
const _slash = `<line x1="3" y1="3" x2="21" y2="21" stroke="#ed4245" stroke-width="2.6"/>`;
const ICON_MIC = _svg(`<rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 10a7 7 0 0 0 14 0"/><line x1="12" y1="19" x2="12" y2="22"/>`);
const ICON_MIC_OFF = _svg(`<rect x="9" y="2" width="6" height="12" rx="3"/><path d="M5 10a7 7 0 0 0 14 0"/><line x1="12" y1="19" x2="12" y2="22"/>${_slash}`);
const ICON_HEADSET = _svg(`<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="2.5" y="14" width="4.5" height="7" rx="1.8"/><rect x="17" y="14" width="4.5" height="7" rx="1.8"/>`);
const ICON_HEADSET_OFF = _svg(`<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="2.5" y="14" width="4.5" height="7" rx="1.8"/><rect x="17" y="14" width="4.5" height="7" rx="1.8"/>${_slash}`);


// Ícones da interface (2.9.0, item 63): um conjunto só, SVG de traço
// uniforme, cor herdada — nada de emoji colorido nos controles.
const ICON_PATHS = {
  hash: '<line x1="9" y1="4" x2="7" y2="20"/><line x1="17" y1="4" x2="15" y2="20"/><line x1="4" y1="9" x2="20" y2="9"/><line x1="3" y1="15" x2="19" y2="15"/>',
  vol: '<path d="M11 5 6 9H3v6h3l5 4z"/><path d="M15.5 8.5a5 5 0 0 1 0 7"/><path d="M18.5 5.5a9 9 0 0 1 0 13"/>',
  gear: '<circle cx="12" cy="12" r="3.2"/><path d="M19.4 15a1.7 1.7 0 0 0 .34 1.87l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06A1.7 1.7 0 0 0 15 19.4a1.7 1.7 0 0 0-1 1.55V21a2 2 0 1 1-4 0v-.09A1.7 1.7 0 0 0 9 19.4a1.7 1.7 0 0 0-1.87.34l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06A1.7 1.7 0 0 0 4.6 15a1.7 1.7 0 0 0-1.55-1H3a2 2 0 1 1 0-4h.09A1.7 1.7 0 0 0 4.6 9a1.7 1.7 0 0 0-.34-1.87l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.55V3a2 2 0 1 1 4 0v.09a1.7 1.7 0 0 0 1 1.51 1.7 1.7 0 0 0 1.87-.34l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06A1.7 1.7 0 0 0 19.4 9c.24.6.86 1 1.51 1H21a2 2 0 1 1 0 4h-.09a1.7 1.7 0 0 0-1.51 1z"/>',
  pin: '<path d="M12 17v5"/><path d="M9 3h6l-1 7 3 3H7l3-3z"/>',
  users: '<circle cx="9" cy="8" r="3.5"/><path d="M3 20c0-3.3 2.7-5.5 6-5.5s6 2.2 6 5.5"/><path d="M16 5.2a3.5 3.5 0 0 1 0 6.1"/><path d="M17.5 14.8c2.1.7 3.5 2.6 3.5 5.2"/>',
  at: '<circle cx="12" cy="12" r="4"/><path d="M16 12v1.5a2.5 2.5 0 0 0 5 0V12a9 9 0 1 0-3.5 7.1"/>',
  search: '<circle cx="11" cy="11" r="7"/><line x1="16.5" y1="16.5" x2="21" y2="21"/>',
  play: '<path d="M7 4.5v15l13-7.5z"/>',
  smile: '<circle cx="12" cy="12" r="9"/><path d="M8.5 14.5a4.5 4.5 0 0 0 7 0"/><line x1="9" y1="9.5" x2="9.01" y2="9.5" stroke-width="2.6"/><line x1="15" y1="9.5" x2="15.01" y2="9.5" stroke-width="2.6"/>',
  clip: '<path d="m21 12.5-8.5 8.5a5.5 5.5 0 0 1-7.8-7.8L13 5a3.7 3.7 0 0 1 5.2 5.2l-8.2 8.2a1.85 1.85 0 0 1-2.6-2.6L14 9.2"/>',
  bell: '<path d="M18 9a6 6 0 1 0-12 0c0 6-2.5 7-2.5 7h17S18 15 18 9"/><path d="M10 20a2.2 2.2 0 0 0 4 0"/>',
  bellOff: '<path d="M8.7 4.6A6 6 0 0 1 18 9c0 6 2.5 7 2.5 7H12"/><path d="M6.3 6.3C6.1 7.1 6 8 6 9c0 6-2.5 7-2.5 7h6"/><path d="M10 20a2.2 2.2 0 0 0 4 0"/><line x1="3" y1="3" x2="21" y2="21"/>',
  video: '<rect x="2.5" y="6" width="13" height="12" rx="2.5"/><path d="m15.5 10.5 6-3.5v10l-6-3.5"/>',
  monitor: '<rect x="3" y="4" width="18" height="12.5" rx="2"/><path d="M9 20.5h6M12 16.5v4"/>',
  phone: '<path d="M5 4h4l1.5 4.5L8 10a12 12 0 0 0 6 6l1.5-2.5L20 15v4a2 2 0 0 1-2.2 2A17.5 17.5 0 0 1 3 6.2 2 2 0 0 1 5 4z"/>',
  x: '<line x1="5" y1="5" x2="19" y2="19"/><line x1="19" y1="5" x2="5" y2="19"/>',
  menu: '<line x1="4" y1="6" x2="20" y2="6"/><line x1="4" y1="12" x2="20" y2="12"/><line x1="4" y1="18" x2="20" y2="18"/>',
  plus: '<line x1="12" y1="5" x2="12" y2="19"/><line x1="5" y1="12" x2="19" y2="12"/>',
  check: '<path d="m4.5 12.5 5 5 10-11"/>',
  copy: '<rect x="9" y="9" width="12" height="12" rx="2"/><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1"/>',
  eye: '<path d="M2.5 12S6 5 12 5s9.5 7 9.5 7-3.5 7-9.5 7-9.5-7-9.5-7z"/><circle cx="12" cy="12" r="3"/>',
  msg: '<path d="M21 12a8 8 0 0 1-8 8H4l2.3-2.9A8 8 0 1 1 21 12z"/>',
  send: '<path d="M21 3 10.5 13.5"/><path d="M21 3 14 21l-3.5-7.5L3 10z"/>',
  crown: '<path d="m3 8 4.5 4L12 5l4.5 7L21 8l-1.8 10H4.8z"/>',
  sliders: '<line x1="5" y1="7" x2="19" y2="7"/><circle cx="9" cy="7" r="2.2"/><line x1="5" y1="12" x2="19" y2="12"/><circle cx="15" cy="12" r="2.2"/><line x1="5" y1="17" x2="19" y2="17"/><circle cx="7" cy="17" r="2.2"/>',
  chev: '<path d="m6 9 6 6 6-6"/>',
  lock: '<rect x="5" y="11" width="14" height="9.5" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
  reply: '<path d="M9 17 4 12l5-5"/><path d="M4 12h9a7 7 0 0 1 7 7v1"/>',
  edit: '<path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L8 18l-4 1 1-4z"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6.5 7l1 13h9l1-13"/><path d="M10 11v6M14 11v6"/>',
  file: '<path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"/><path d="M14 3v5h5"/>',
  download: '<path d="M12 4v11M7 11l5 5 5-5"/><path d="M4 20h16"/>',
  grid: '<rect x="4" y="4" width="7" height="7" rx="1.5"/><rect x="13" y="4" width="7" height="7" rx="1.5"/><rect x="4" y="13" width="7" height="7" rx="1.5"/><rect x="13" y="13" width="7" height="7" rx="1.5"/>',
  expand: '<path d="M9 4H4v5M15 4h5v5M9 20H4v-5M15 20h5v-5"/>',
  skip: '<path d="M6 5.5v13l8-6.5z"/><line x1="17" y1="5" x2="17" y2="19"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="2"/>',
  mic: '<rect x="9" y="2.5" width="6" height="11" rx="3"/><path d="M5.5 11a6.5 6.5 0 0 0 13 0"/><line x1="12" y1="17.5" x2="12" y2="21"/>',
  head: '<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="2.5" y="14" width="4.5" height="7" rx="1.8"/><rect x="17" y="14" width="4.5" height="7" rx="1.8"/>',
  dots: '<circle cx="5" cy="12" r="1.7" fill="currentColor" stroke="none"/><circle cx="12" cy="12" r="1.7" fill="currentColor" stroke="none"/><circle cx="19" cy="12" r="1.7" fill="currentColor" stroke="none"/>',
  chevL: '<path d="m14.5 5.5-6.5 6.5 6.5 6.5"/>',
  chevR: '<path d="m9.5 5.5 6.5 6.5-6.5 6.5"/>',
  user: '<circle cx="12" cy="8" r="4"/><path d="M4 21c.9-4 4.2-6 8-6s7.1 2 8 6"/>',
  palette: '<circle cx="12" cy="12" r="9"/><circle cx="8" cy="9" r="1.1" fill="currentColor" stroke="none"/><circle cx="12" cy="7" r="1.1" fill="currentColor" stroke="none"/><circle cx="16" cy="9.5" r="1.1" fill="currentColor" stroke="none"/><path d="M12 21a2.5 2.5 0 0 1 0-5h2.5A5.5 5.5 0 0 0 21 10.5"/>',
  info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v6"/><circle cx="12" cy="7.5" r=".8" fill="currentColor" stroke="none"/>',
  keyboard: '<rect x="3" y="6" width="18" height="12" rx="2"/><path d="M7 10h.01M11 10h.01M15 10h.01M7 14h10"/>',
  shield: '<path d="M12 3l7 3v5c0 4.5-3 8.5-7 10-4-1.5-7-5.5-7-10V6z"/>',
};
function icon(name, cls = "") {
  const inner = ICON_PATHS[name] || "";
  const fill = name === "play" ? ' fill="currentColor" stroke="none"' :
    ' fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"';
  return `<svg class="ic ${cls}" viewBox="0 0 24 24"${fill} aria-hidden="true">${inner}</svg>`;
}
function themeIsLight() {
  const meta = THEMES.find((x) => x.id === resolveTheme(settings.theme));
  return !!(meta && meta.light);
}
// 2.20.0 (1): pior fundo onde nome/cargo aparece, por família de
// tema — degradê usa a parada mais clara/escura sob o vidro e a
// linha ativa, não o fundo "típico" (cargo sumia no degradê).
function roleBgLuminance() {
  const id = resolveTheme(settings.theme);
  if (["menta", "por-do-sol", "lavanda", "algodao-doce", "limao",
      "ceu", "areia", "rosa-pastel"].includes(id)) return 0.42;
  if (id === "claro") return 0.70;
  if (["crepusculo", "neon", "floresta", "vinho", "oceano",
      "ametista", "terra", "azul-royal"].includes(id)) return 0.055;
  if (id === "cinza") return 0.085;
  if (id === "escuro") return 0.055;
  return 0.018; // Ônix
}
function readableRoleColor(color) {
  return readableNameColor(color, themeIsLight(), roleBgLuminance());
}
// Auditoria pós-2.30.1 (5): a cor do cargo é calculada p/ a
// família do tema (claro escurece, escuro clareia) e fica inline;
// trocar de tema sem redesenhar deixava nome/selo ilegível até o
// próximo render. Cada elemento guarda a cor ORIGINAL em
// data-role-color-src e a troca de tema recalcula no lugar — sem
// reconstruir listas (foco, rolagem e edição do admin ficam).
// mode: "" = variável --role-color; "color" = color inline;
// "color-border" = color + border-color inline.
function refreshRoleColors() {
  if (typeof document === "undefined" || !document.querySelectorAll)
    return;
  for (const el of document.querySelectorAll("[data-role-color-src]")) {
    const src = el.getAttribute("data-role-color-src");
    if (!validRoleColor(src)) continue;
    const cor = readableRoleColor(src);
    const mode = el.getAttribute("data-role-color-mode") || "";
    if (mode === "color" || mode === "color-border")
      el.style.color = cor;
    if (mode === "color-border") el.style.borderColor = cor;
    if (!mode) el.style.setProperty("--role-color", cor);
  }
}

let toastTimer = null;
let toastRemainingMs = 0;
let toastStartedAt = 0;
// pós-2.31.1 (13): pausa por hover/foco tem teto — cursor parado
// sobre o aviso não o prende na tela (cobrindo o rodapé) p/ sempre
let toastPauseCapTimer = null;
let toastReturnFocus = null; // foco de antes de entrar no toast (9)
function clearToastPauseCap() {
  clearTimeout(toastPauseCapTimer);
  toastPauseCapTimer = null;
}
function toastHasFocus() {
  const el = $("toast");
  return !!(el && el.contains(document.activeElement));
}
function armToastTimer() {
  clearTimeout(toastTimer);
  toastTimer = null;
  clearToastPauseCap();
  if (toastRemainingMs <= 0) return;
  // Auditoria pós-2.32.0 (9): com o foco dentro (ex.: "Fechar
  // aviso"), o prazo NÃO corre — expirar escondia o botão focado e
  // derrubava o foco p/ o body. Retoma no focusout (resume).
  if (toastHasFocus()) return;
  // 61: aba oculta nao consome o prazo — pausa e retoma ao voltar,
  // senao o aviso expirava sem ninguem ver
  if (toastExpiryPlan(document.hidden, toastRemainingMs).action === "pause")
    return;
  toastStartedAt = Date.now();
  toastTimer = setTimeout(() => {
    toastTimer = null;
    advanceToastQueue(); // próximo da fila, ou some
  }, toastRemainingMs);
}
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    clearToastPauseCap();
    pauseToastTimer();
  } else if (toastRemainingMs > 0 &&
      !$("toast").classList.contains("hidden")) {
    armToastTimer(); // voltou: o aviso ainda esta la, prazo retoma
  }
});
let toastGeneration = 0;
let toastCurrent = null; // {msg, ms, important}
let toastQueue = [];
let toastShownAt = 0;
// pós-2.29.0 (24): toast selecionável e dispensável — texto pode
// ser selecionado/copiado e o ✕ fecha já (antes pointer-events:
// none: nem selecionar nem fechar). Passar o mouse/focar pausa o
// prazo p/ não sumir no meio da seleção/leitura.
function pauseToastTimer(opts = {}) {
  // (9) foco dentro derruba até o teto do hover já armado
  if (opts.focus) clearToastPauseCap();
  if (!toastTimer) return;
  toastRemainingMs = Math.max(0,
    toastRemainingMs - (Date.now() - toastStartedAt));
  clearTimeout(toastTimer);
  toastTimer = null;
  // (13) só o HOVER ganha teto (cursor parado não prende o aviso);
  // foco dentro nunca expira (9) e aba oculta continua pausada sem
  // prazo (ninguém está vendo o aviso p/ ele expirar)
  if (opts.cap && !document.hidden && !toastPauseCapTimer) {
    toastPauseCapTimer = setTimeout(() => {
      toastPauseCapTimer = null;
      if (toastHasFocus()) return; // (9) foco chegou: não some
      advanceToastQueue(); // teto vencido: some mesmo sob o cursor
    }, 12000);
  }
}
function dismissToast() {
  if (!toastCurrent) return;
  clearTimeout(toastTimer);
  toastTimer = null;
  clearToastPauseCap();
  toastGeneration++; // frame pendente não repõe o texto
  advanceToastQueue();
}
function wireToastOnce(el) {
  if (!el || el.dataset.wired) return;
  el.dataset.wired = "1";
  el.querySelector("#toast-close")
    ?.addEventListener("click", dismissToast);
  el.addEventListener("mouseenter", () => pauseToastTimer({ cap: true }));
  el.addEventListener("focusin", (e) => {
    // (9) guarda de onde o foco veio p/ devolver ao fechar
    if (e.relatedTarget && !el.contains(e.relatedTarget))
      toastReturnFocus = e.relatedTarget;
    pauseToastTimer({ focus: true });
  });
  const resume = () => {
    if (toastCurrent && !toastTimer &&
        !el.contains(document.activeElement) &&
        !el.matches(":hover")) {
      toastRemainingMs = Math.max(toastRemainingMs, 1500);
      armToastTimer();
    }
  };
  el.addEventListener("mouseleave", resume);
  el.addEventListener("focusout", resume);
}
function showToastItem(item) {
  toastCurrent = item;
  toastShownAt = Date.now();
  const generation = ++toastGeneration; // 2.20.0 (56)
  const el = $("toast");
  wireToastOnce(el);
  el.classList.toggle("toast-important", !!item.important);
  // Etapa A (68): aria-live so anuncia se o texto entra com a
  // regiao ja visivel — limpa, mostra e preenche no proximo frame.
  // Auditoria pós-2.32.0 (8): visual (#toast-text, aria-hidden) e
  // live region (#toast-live) separados — progresso de download
  // atualiza só o visual e não fala a cada 500ms.
  const textEl = $("toast-text") || el;
  const liveEl = $("toast-live");
  textEl.textContent = "";
  if (liveEl) liveEl.textContent = "";
  el.classList.remove("hidden");
  requestAnimationFrame(() => {
    if (generation !== toastGeneration) return;
    textEl.textContent = item.msg;
    if (liveEl) liveEl.textContent = item.msg;
  });
  toastRemainingMs = item.ms;
  armToastTimer(); // (9) com foco dentro, não arma
}
function advanceToastQueue() {
  const next = toastQueue.shift() || null;
  if (next) { showToastItem(next); return; }
  toastCurrent = null;
  toastRemainingMs = 0;
  clearToastPauseCap();
  const el = $("toast");
  const hadFocus = el.contains(document.activeElement);
  el.classList.add("hidden");
  // (9) fechar com o foco no ✕ devolve o foco p/ onde ele estava
  // (se ainda existir e estiver visível), nunca p/ o body/invisível
  if (hadFocus) {
    const back = toastReturnFocus;
    toastReturnFocus = null;
    if (back && document.contains(back) && back.focus &&
        typeof isVisibleFocusable === "function" &&
        isVisibleFocusable(back))
      back.focus({ preventScroll: true });
    else if (document.activeElement === document.body ||
        el.contains(document.activeElement))
      $("msg-input")?.focus({ preventScroll: true });
  }
}
// Pós-2.30.1 (12): progresso de download atualiza o toast que
// já está na tela (marcado com downloadName) em vez de enfileirar
// um aviso por pedaço; se outro aviso importante está na tela,
// não rouba — o próximo progresso (ou o fim) avisa.
// Auditoria pós-2.32.0 (8): o progresso mexe só no texto VISUAL;
// a live region só ouve início, marcos de 25/50/75% (milestone),
// fim e erro — nada de percentual/bytes a cada 500ms.
function updateDownloadToast(name, text, milestone = 0) {
  if (toastCurrent && toastCurrent.downloadName === name) {
    toastCurrent.msg = text;
    const textEl = $("toast-text");
    if (textEl) textEl.textContent = text;
    if (milestone &&
        milestone > (toastCurrent.downloadMilestone || 0)) {
      toastCurrent.downloadMilestone = milestone;
      const liveEl = $("toast-live");
      if (liveEl) liveEl.textContent = text;
    }
    toastRemainingMs = Math.max(toastRemainingMs, 8000);
    if (!document.hidden) armToastTimer();
    return;
  }
  if (!toastCurrent) {
    toast(text, 8000); // início: anunciado uma vez
    if (toastCurrent) {
      toastCurrent.downloadName = name;
      toastCurrent.downloadMilestone = milestone || 0;
    }
  }
}
// (8) fim/erro substituem o toast de progresso na hora (antes
// enfileiravam atrás dele por até 8s); outro aviso na tela não é
// roubado — o fim entra na fila normal.
function finishDownloadToast(name, text, ms = 4200) {
  if (toastCurrent && toastCurrent.downloadName === name) {
    clearTimeout(toastTimer);
    toastTimer = null;
    clearToastPauseCap();
    showToastItem({ msg: String(text ?? ""),
      ms: Math.max(1200, Number(ms) || 4200),
      important: toastIsImportant(text, ms) });
    return;
  }
  toast(text, ms);
}
function toast(msg, ms = 4200) {
  const item = { msg: String(msg ?? ""), ms: Math.max(1200, Number(ms) || 4200),
    important: toastIsImportant(msg, ms) };
  if (!item.msg.trim()) return;
  if (!toastCurrent) { showToastItem(item); return; }
  if (toastCurrent.msg === item.msg) return; // já está na tela
  // importante não espera atrás de aviso comum já lido (600ms+):
  // toma a tela; o comum descartado já teve seu tempo mínimo
  if (item.important && !toastCurrent.important &&
      Date.now() - toastShownAt >= 600) {
    showToastItem(item);
    return;
  }
  toastQueue = toastEnqueue(toastQueue, item);
}

// Etapa B (29): pergunta de texto em modal próprio. O prompt nativo não
// funciona no WebView do app de PC (renomear canal/categoria,
// castigo, modo lento, privacidade e motivo do ban eram função
// morta lá). Devolve Promise<string|null> (null = cancelou).
// Auditoria pós-2.32.0 (17): UMA fila p/ pergunta E confirmação —
// filas separadas deixavam as duas abertas/sobrepostas e a que
// fechava devolvia o foco p/ trás da outra (ou p/ invisível).
let dialogQueue = Promise.resolve();
let activeAskCancel = null; // (1) fechar por fora também resolve
function askText(title, initial = "", hint = "") {
  const run = () => new Promise((resolve) => {
    const box = $("ask-modal"), input = $("ask-input");
    if (!box || !input) { resolve(null); return; }
    $("ask-title").textContent = title;
    // pós-2.21.2 (20): campo dinâmico com o rótulo da pergunta
    input.setAttribute("aria-label",
      String(title || "Resposta").replace(/:\s*$/, ""));
    const hintEl = $("ask-hint");
    hintEl.textContent = hint || "";
    hintEl.classList.toggle("hidden", !hint);
    input.value = initial ?? "";
    const returnFocus = document.activeElement;
    box.classList.remove("hidden");
    let settled = false;
    const done = (value) => {
      if (settled) return;
      settled = true;
      if (activeAskCancel === cancel) activeAskCancel = null;
      box.classList.add("hidden");
      $("ask-ok").onclick = null;
      $("ask-cancel").onclick = null;
      box.onclick = null;
      box.onkeydown = null;
      input.onkeydown = null;
      // (17) só devolve p/ elemento ainda visível (o de origem pode
      // ter sumido com layout/painel enquanto o diálogo estava aberto)
      if (returnFocus && document.contains(returnFocus) &&
          returnFocus.focus &&
          typeof isVisibleFocusable === "function" &&
          isVisibleFocusable(returnFocus))
        returnFocus.focus({ preventScroll: true });
      resolve(value);
    };
    const cancel = () => done(null);
    activeAskCancel = cancel;
    $("ask-ok").onclick = () => done(input.value);
    $("ask-cancel").onclick = () => done(null);
    box.onclick = (e) => { if (e.target === box) done(null); };
    input.onkeydown = (e) => {
      if (e.key === "Enter") { e.preventDefault(); done(input.value); }
      else if (e.key === "Escape") {
        e.preventDefault(); e.stopPropagation(); done(null);
      }
    };
    // foco nos botões/fundo do modal: Esc cancela igual (o global
    // cobre o foco fora; ver activeAskCancel no Esc/watchModals)
    box.onkeydown = (e) => {
      if (e.key === "Escape") {
        e.preventDefault(); e.stopPropagation(); done(null);
      }
    };
    input.focus();
    input.select();
  });
  const result = dialogQueue.then(run, run);
  dialogQueue = result.catch(() => {});
  return result;
}

// Pós-2.27.0 (cliente): confirmação em modal próprio no lugar do
// confirm nativo (quebra o visual, não existe direito no WebView
// do app e não dá p/ focar o Cancelar em ação destrutiva).
// Promise<boolean>, na MESMA fila do askText (17).
let activeConfirmCancel = null; // (1) idem p/ confirmação
const askConfirmPending = new Map();
function askConfirm(text, opts = {}) {
  // pós-2.31.1 (30): dedup não é só pelo texto — mesmo texto com
  // rótulo/neutralidade diferentes é outra pergunta (antes a
  // segunda chamada recebia a resposta da primeira sem ver a tela)
  const key = [String(text || ""), opts.okLabel || "",
    opts.cancelLabel || "", opts.neutral ? "1" : "0"].join("\u0000");
  if (askConfirmPending.has(key)) return askConfirmPending.get(key);
  const run = () => new Promise((resolve) => {
    const box = $("confirm-modal");
    if (!box) { resolve(false); return; } // sem modal: não confirma nada
    const plan = confirmDialogPlan(text);
    $("confirm-text").textContent = String(text || "");
    const ok = $("confirm-ok"), cancel = $("confirm-cancel");
    ok.textContent = opts.okLabel || plan.okLabel;
    ok.classList.toggle("btn-danger", plan.danger && !opts.neutral);
    ok.classList.toggle("btn-primary", !(plan.danger && !opts.neutral));
    cancel.textContent = opts.cancelLabel || "Cancelar";
    const returnFocus = document.activeElement;
    box.classList.remove("hidden");
    let settled = false;
    const done = (value) => {
      if (settled) return;
      settled = true;
      if (activeConfirmCancel === cancelActive)
        activeConfirmCancel = null;
      box.classList.add("hidden");
      ok.onclick = null; cancel.onclick = null; box.onclick = null;
      box.onkeydown = null;
      // (17) só devolve p/ elemento ainda visível (o de origem pode
      // ter sumido com layout/painel enquanto o diálogo estava aberto)
      if (returnFocus && document.contains(returnFocus) &&
          returnFocus.focus &&
          typeof isVisibleFocusable === "function" &&
          isVisibleFocusable(returnFocus))
        returnFocus.focus({ preventScroll: true });
      resolve(value);
    };
    const cancelActive = () => done(false);
    activeConfirmCancel = cancelActive;
    ok.onclick = () => done(true);
    cancel.onclick = () => done(false);
    box.onclick = (e) => { if (e.target === box) done(false); };
    box.onkeydown = (e) => {
      if (e.key === "Escape") {
        e.preventDefault(); e.stopPropagation(); done(false);
      }
    };
    (plan.focusCancel && !opts.neutral ? cancel : ok).focus();
  });
  const result = dialogQueue.then(run, run);
  dialogQueue = result.catch(() => {});
  askConfirmPending.set(key, result);
  result.finally(() => {
    if (askConfirmPending.get(key) === result)
      askConfirmPending.delete(key);
  }).catch(() => {});
  return result;
}

// ---------------------------------------------------------------------------
// Configurações (salvas neste navegador)
// ---------------------------------------------------------------------------
const SETTINGS_KEY = "fst-settings-v2";
const defaultSettings = {
  nick: "", micId: "", speakerId: "", cameraId: "",
  inputVol: 100, outputVol: 100,
  echo: true, noise: true, agc: true,
  mode: "vad",            // "vad" | "ptt"
  pttCode: "KeyV", pttLabel: "V",
  pttDelayMs: 200,        // atraso ao soltar o apertar-para-falar
  vadSensitivity: 50,
  screenQuality: "720p30",
  userVolumes: {},        // user_id -> 0..200 (voz; só para mim; >100 amplifica)
  screenVolumes: {},      // user_id -> 0..200 (áudio da transmissão, separado da voz)
  duckingEnabled: true,   // abaixar tela/YouTube quando alguém fala (padrão ligado)
  duckingIntensity: 50,   // 0..90 (% que abaixa; 50 = metade do volume)
  ytVolume: 80,
  notifications: true,
  theme: "onix",          // tema visual (só neste navegador)
  soundsEnabled: true,    // sons sintetizados (entrar/sair/mutar/menção…)
  soundsVolume: 70,       // 0..100
  muteCode: "", muteLabel: "",       // atalho mutar ("" = nenhum)
  deafenCode: "", deafenLabel: "",   // atalho ensurdecer ("" = nenhum)
  soundboardEnabled: true,           // ouvir o soundboard da sala
  soundboardVolume: 80,              // 0..100
  voiceBitrateKbps: 64,              // 32/64/96/128 (microfone)
  voiceStereo: false,                // voz em estéreo (experimental)
  screenAudioStereo: false,          // modo música: áudio da tela estéreo
  screenAudioBitrateKbps: 192,       // 128/192/256
  screenPreview: true,               // miniatura de prévia da minha tela
  fontSize: 15,                      // fonte das mensagens (12–20px)
  density: "confortavel",            // "confortavel" | "compacta"
  reduceMotion: false,               // reduzir animações
  collapsedCats: {},                 // categoria dobrada (só para mim)
  noiseStrong: false,                // RNNoise local (desligado por padrão)
  gamePresence: false,               // mostrar jogo (só app de PC; desligado)
  gameExtra: "",                     // jogos extras "Nome=processo.exe"
};
let settings = { ...defaultSettings };
try {
  const saved = JSON.parse(fstStorage.getItem(SETTINGS_KEY) || "{}");
  // Etapa B (13): normalização completa (ver normalizeSettings)
  settings = normalizeSettings(saved, defaultSettings);
} catch { /* usa padrão */ }
// fotografia do último settings GRAVADO: é o que permite saber o
// que esta aba mexeu e ainda não gravou (slider adiado) quando a
// outra aba grava por cima (item 26, mergeExternalSettings)
let lastSavedSettings = JSON.parse(JSON.stringify(settings));
function saveSettings() {
  clearTimeout(saveSettingsTimer); saveSettingsTimer = null;
  try {
    fstStorage.setItem(SETTINGS_KEY, JSON.stringify(settings));
    lastSavedSettings = JSON.parse(JSON.stringify(settings));
  } catch {}
}
// Pós-2.26.0 (28): slider arrastando disparava JSON+localStorage a
// cada tick (volume da pessoa/transmissão/YouTube; os das
// configurações já adiavam). O efeito vale na hora; a gravação
// espera 250ms de pausa e o fechamento da página grava já
// (flushSettingsSave no beforeunload).
let saveSettingsTimer = null;
function saveSettingsDebounced() {
  clearTimeout(saveSettingsTimer);
  saveSettingsTimer = setTimeout(saveSettings, 250);
}
function flushSettingsSave() {
  if (saveSettingsTimer) saveSettings();
}
// Dentro do aplicativo de PC, os atalhos escolhidos aqui valem tambem
// FORA dele (jogo em foco): a pagina manda tecla/botao para o app, que
// registra globalmente. No navegador comum, nao faz nada.
// Avisa o aplicativo de PC se estou em voz: com a opcao de adiar a
// atualizacao, ele nao mostra o dialogo nem reinicia no meio da call;
// o aviso aparece ao sair da voz. No navegador comum, nao faz nada.
function notifyAppVoiceState(inVoice) {
  try {
    const invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
    if (!invoke) return;
    invoke("set_voice_state", { inVoice: !!inVoice }).catch(() => {});
  } catch {}
}
function syncGlobalShortcuts() {
  try {
    const invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
    if (!invoke) return;
    invoke("set_global_shortcuts", {
      ptt: settings.pttCode || "",
      mute: settings.muteCode || "",
      deafen: settings.deafenCode || "",
    }).catch((e) => {
      const msg = String(e && e.message ? e.message : e);
      if (msg && msg !== syncGlobalShortcuts._ultimoAviso) {
        syncGlobalShortcuts._ultimoAviso = msg;
        toast("⚠️ " + msg, 7000);
      }
    });
  } catch {}
}

/* === lógica pura (testável) — início ===
   Funções sem DOM/rede: o harness testes-logica.mjs extrai este bloco
   do app.js e testa direto. Não usar document/window/localStorage aqui. */
function escapeHtml(s) {
  const str = String(s ?? "");
  if (!/[&<>"']/.test(str)) return str; // caminho rápido (flood @/:)
  return str
    .replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;").replaceAll("'", "&#39;");
}

// 2.20.0 (61): tema salvo inválido normaliza p/ Ônix (padrão) já na
// leitura das configurações — picker/label nunca ficam sem seleção.
// Auditoria (1): a lista mora numa FUNÇÃO (hoisted), não numa const
// posterior: a carga das settings roda antes deste bloco e ler a
// const caía no TDZ — o try/catch engolia e TODA configuração salva
// voltava ao padrão (apelido, tema, volumes, atalhos). A const
// continua existindo p/ quem só lê depois da inicialização.
function validThemeIds() {
  return ["claro", "cinza", "escuro", "onix", "dispositivo",
    "menta", "por-do-sol", "lavanda", "algodao-doce", "limao", "ceu",
    "areia", "rosa-pastel", "crepusculo", "neon", "floresta", "vinho",
    "oceano", "ametista", "terra", "azul-royal"];
}
const VALID_THEME_IDS = validThemeIds();
function normalizeThemeId(value) {
  return validThemeIds().includes(value) ? value : "onix";
}
// Luminância relativa WCAG de uma cor HSL (h em graus, s/l 0..1).
function hslLuminance(h, s, l) {
  const c = (1 - Math.abs(2 * l - 1)) * s;
  const x = c * (1 - Math.abs(((h / 60) % 2) - 1));
  const m = l - c / 2;
  const rgb = h < 60 ? [c, x, 0] : h < 120 ? [x, c, 0] :
    h < 180 ? [0, c, x] : h < 240 ? [0, x, c] :
    h < 300 ? [x, 0, c] : [c, 0, x];
  const lin = (v) => {
    const u = v + m;
    return u <= 0.03928 ? u / 12.92 : Math.pow((u + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) +
    0.0722 * lin(rgb[2]);
}
function contrastWithLuminance(fgLum, bgLum) {
  return (Math.max(fgLum, bgLum) + 0.05) /
    (Math.min(fgLum, bgLum) + 0.05);
}
// 2.20.0 (58): inicial branca do avatar sem foto com >=4,5:1 em
// qualquer matiz — amarelo/verde/ciano a 45% lavavam a letra.
// Preserva o matiz do apelido e só escurece o fundo até passar.
function avatarInitialColor(name) {
  let h = 0;
  for (const c of String(name ?? ""))
    h = (h * 31 + c.charCodeAt(0)) % 360;
  let l = 0.45;
  while (l > 0.12 &&
      contrastWithLuminance(1, hslLuminance(h, 0.55, l)) < 4.5)
    l -= 0.01;
  return `hsl(${h} 55% ${Math.round(l * 100)}%)`;
}
// 2.20.0 (12/14): pilha visual única p/ Esc e trava de Tab — vence
// o maior z-index; empate, quem abriu por último (seq), depois DOM.
function pickTopLayer(candidates) {
  let best = null;
  for (const c of candidates || []) {
    if (!c) continue;
    const item = { id: c.id, kind: c.kind || c.id,
      z: Number(c.z) || 0, seq: Number(c.seq) || 0,
      dom: Number(c.dom) || 0 };
    if (!best || item.z > best.z ||
        (item.z === best.z && item.seq > best.seq) ||
        (item.z === best.z && item.seq === best.seq &&
         item.dom > best.dom))
      best = item;
  }
  return best;
}
// O que o Esc faz com a camada do topo: chamada/regras/login são
// obrigatórias — Esc é consumido nelas e nunca fecha o que está
// atrás (antes fechava painel/modal de baixo da chamada/regras).
function escapeLayerPlan(kind) {
  if (!kind) return "none";
  if (["call-modal", "rules-modal", "nick-modal"].includes(kind))
    return "consume";
  return "close";
}
// 2.20.0 (54): setas/Home/End de tablist (roving tabindex).
// Devolve o próximo índice ou -1 se a tecla não é de navegação.
function tablistNextIndex(current, key, count, orientation = "horizontal") {
  const n = Math.max(0, Math.floor(Number(count) || 0));
  if (!n) return -1;
  const cur = Math.min(n - 1, Math.max(0, Math.floor(Number(current) || 0)));
  const vertical = orientation === "vertical";
  if (key === "Home") return 0;
  if (key === "End") return n - 1;
  if (key === (vertical ? "ArrowDown" : "ArrowRight"))
    return (cur + 1) % n;
  if (key === (vertical ? "ArrowUp" : "ArrowLeft"))
    return (cur - 1 + n) % n;
  return -1;
}
// 2.20.0 (65): setas da grade de emoji com as colunas REAIS da
// grade renderizada (antes estimava pela largura e errava a
// coluna/categoria). Home/End são da linha; PageUp/Down, 4 linhas.
function emojiGridNextIndex(current, key, cols, count) {
  const n = Math.max(0, Math.floor(Number(count) || 0));
  const c = Math.max(1, Math.floor(Number(cols) || 1));
  if (!n) return -1;
  const cur = Math.min(n - 1, Math.max(0, Math.floor(Number(current) || 0)));
  const rowStart = Math.floor(cur / c) * c;
  let next = null;
  if (key === "ArrowRight") next = cur + 1;
  else if (key === "ArrowLeft") next = cur - 1;
  else if (key === "ArrowDown") next = cur + c;
  else if (key === "ArrowUp") next = cur - c;
  else if (key === "Home") next = rowStart;
  else if (key === "End") next = Math.min(n - 1, rowStart + c - 1);
  else if (key === "PageDown") next = cur + c * 4;
  else if (key === "PageUp") next = cur - c * 4;
  if (next === null) return -1;
  return Math.min(n - 1, Math.max(0, next));
}
// 2.20.0 (19): resposta de busca DM só vale p/ a tentativa pendente
// atual (mesma geração/conversa/consulta). Resposta velha, duplicada
// ou de painel fechado/trocado é ignorada sem tocar cache nem timer.
function dmSearchAcceptPlan(current, msg) {
  if (!current || !current.pending || !msg) return false;
  if (Number(msg.generation) !== Number(current.generation))
    return false;
  return String(current.nick || "").toLowerCase() ===
      String(msg.nick || "").toLowerCase() &&
    String(current.query || "") === String(msg.query || "");
}
// Auditoria pós-2.21.2 (2): espaço com ação local (botão, link,
// linha/mensagem/quadro focável, campo…) NÃO alterna o YouTube
// junto — antes só BUTTON/campo eram excluídos e o espaço fazia as
// duas coisas (ex.: abria ações da mensagem E pausava p/ todos).
const SPACE_LOCAL_ACTION_SELECTOR =
  "button, a[href], input, textarea, select, summary, label, " +
  "[role='button'], [role='tab'], [role='menuitem'], " +
  "[role='checkbox'], [role='radio'], [role='switch'], " +
  "[role='slider'], [tabindex], [contenteditable]";
function ytSpaceShouldToggle(opts = {}) {
  if (opts.code !== "Space" || opts.repeat || opts.ctrlKey ||
      opts.metaKey || opts.altKey) return false;
  // pós-2.30.1 (13): modal/diálogo/camada aberta — espaço é da
  // camada (ou de nada), nunca pausa p/ todos por trás dela,
  // mesmo com o foco no corpo da página
  if (opts.modalOpen || opts.layerOpen) return false;
  if (!opts.hasCurrent || !opts.watching) return false;
  // espaço já é atalho da pessoa (PTT/mutar/ensurdecer): é dele
  return !opts.localAction && !opts.shortcutSpace;
}
// Pós-2.30.1 (8): voltar p/ a aba/janela ou a rede voltar
// reconecta JÁ se estiver desconectado — o timer de reconexão é
// estrangulado em segundo plano e a volta esperava ele. Socket
// aberto/abindo não é trocado; banido/recusado não volta em loop;
// sem rede, quem chama é o evento online quando ela voltar.
function reconnectNowPlan(opts = {}) {
  if (opts.entryBlocked) return false;
  if (opts.online === false) return false;
  const rs = opts.readyState;
  if (rs === 0 || rs === 1) return false; // CONNECTING/OPEN
  return true;
}
// Pós-2.30.1 (12): anexo no app de PC. Mesma origem baixa via
// fetch (cookie de sessão vai junto); origem externa o fetch
// morre no CORS — abre direto no navegador/sistema em vez de
// falhar. Esquema fora de http(s) não abre nada.
function attachmentDownloadPlan(href, origin) {
  let url;
  try { url = new URL(String(href || ""), origin || undefined); }
  catch { return "invalid"; }
  if (url.protocol !== "http:" && url.protocol !== "https:")
    return "invalid";
  return origin && url.origin === origin ? "blob" : "direct";
}
function downloadProgressText(name, received, total) {
  const got = Math.max(0, Number(received) || 0);
  const all = Number(total) || 0;
  if (all > 0) {
    const pct = Math.min(100, Math.floor(got / all * 100));
    return `⬇️ Baixando ${name}… ${pct}%`;
  }
  return `⬇️ Baixando ${name}… ${formatBytes(got)}`;
}
// Auditoria pós-2.21.2 (16): Home/End do seletor de emoji são da
// linha da GRADE atual (categoria), não do índice global — as
// categorias não têm múltiplo das colunas e o Home/End caía no
// meio da linha/categoria anterior. Setas/Page seguem globais.
function emojiPanelNextIndex(current, key, cols, total,
    gridStart, gridCount) {
  const start = Math.max(0, Math.floor(Number(gridStart) || 0));
  const count = Math.max(0, Math.floor(Number(gridCount) || 0));
  if ((key === "Home" || key === "End") && count > 0) {
    const local = Math.min(count - 1,
      Math.max(0, Math.floor(Number(current) || 0) - start));
    return start + emojiGridNextIndex(local, key, cols, count);
  }
  return emojiGridNextIndex(current, key, cols, total);
}
// Auditoria pós-2.21.2 (18): inicial do avatar é o primeiro
// grafema inteiro — charAt(0) partia emoji (surrogate/ZWJ) no meio.
const avatarInitialCache = new Map();
// Auditoria (30): segmentador criado sob demanda e guardado NA
// função — cutText roda já na carga das configurações, antes de
// qualquer const/let daqui inicializar (TDZ de novo, não).
function graphemeSegmenterGet() {
  if (!graphemeSegmenterGet.tried) {
    graphemeSegmenterGet.tried = true;
    try {
      if (typeof Intl !== "undefined" && Intl.Segmenter)
        graphemeSegmenterGet.seg = new Intl.Segmenter(undefined,
          { granularity: "grapheme" });
    } catch { graphemeSegmenterGet.seg = null; }
  }
  return graphemeSegmenterGet.seg || null;
}
// Auditoria (30): corta texto do usuário sem partir emoji/grafema
// (slice por unidade UTF-16 deixava surrogate solto -> "�" na tela).
// Mantém o teto antigo: resultado nunca passa de `max` unidades;
// só recua até a fronteira do grafema. Sem Segmenter, code point.
function cutText(text, max) {
  const str = String(text ?? "");
  const cap = Math.max(0, Math.floor(Number(max) || 0));
  if (str.length <= cap) return str;
  const seg = graphemeSegmenterGet();
  let end = 0;
  if (seg) {
    for (const part of seg.segment(str)) {
      if (part.index + part.segment.length > cap) break;
      end = part.index + part.segment.length;
    }
  } else {
    for (const ch of str) {
      if (end + ch.length > cap) break;
      end += ch.length;
    }
  }
  return str.slice(0, end);
}
// Pós-2.28.0 (8) + pós-2.29.0 (4): helper ÚNICO de prévia segura —
// spoiler ||...|| nunca vaza fora da mensagem (prévia de DM, toast/
// notificação de DM e menção, painéis de menções/fixadas, folha de
// ações, barra "Respondendo a", busca, aria-label, citação); sem
// fechamento, o resto também fica oculto por segurança. Toda
// superfície que mostra trecho de mensagem passa por aqui.
function spoilerSafeText(text) {
  return String(text ?? "")
    .replace(/\|\|[\s\S]*?\|\|/g, "spoiler oculto")
    .replace(/\|\|[\s\S]*$/, "spoiler oculto");
}
// Pós-2.28.0 (8): rótulo da mensagem focável sem vazar spoiler e
// mencionando anexo/reação/edição/fixada/resposta (antes era só o
// conteúdo cru cortado em 120, spoiler incluído).
function messageAriaLabel(m, author, reactions, opts = {}) {
  const msg = m || {};
  const parts = ["Mensagem de " + (author || "?")];
  const content = spoilerSafeText(msg.content).replace(/\s+/g, " ").trim();
  if (content) parts.push(cutText(content, 120));
  if (msg.reply_to && msg.reply_to.author)
    parts.push("em resposta a " + msg.reply_to.author);
  if (msg.attachment) {
    const kind = msg.attachment.kind === "image" ? "imagem" : "arquivo";
    parts.push("com anexo (" + kind +
      (msg.attachment.name ? ": " + msg.attachment.name : "") + ")");
  }
  const reacts = (reactions || msg.reactions || [])
    .filter((r) => r && r.users && r.users.length);
  if (reacts.length) {
    const total = reacts.reduce((acc, r) => acc + r.users.length, 0);
    const detail = reacts.map((r) =>
      (r.emoji === "fst-logo" ? "logo do FST" : r.emoji) +
      " " + r.users.length).join(", ");
    parts.push(total + (total === 1 ? " reação" : " reações") +
      ": " + detail);
  }
  if (msg.edited) parts.push("editada");
  if (opts.pinned) parts.push("fixada");
  return parts.join(". ");
}
// Auditoria pós-2.32.0 (19): botão "ir até" de menções/fixadas/busca
// anunciava só o autor — canal, horário e prévia (que a tela mostra)
// ficavam fora do nome acessível. Prévia sempre mascarada
// (spoilerSafeText: spoiler nunca vaza) e cortada em 120.
function jumpMessageAriaLabel(opts = {}) {
  const parts = ["Ir até a mensagem de " + (opts.author || "?")];
  if (opts.context) parts.push(String(opts.context));
  if (opts.timeLabel) parts.push(String(opts.timeLabel));
  const preview = spoilerSafeText(opts.content)
    .replace(/\s+/g, " ").trim();
  if (preview) parts.push(cutText(preview, 120));
  else if (opts.attachmentName)
    parts.push("anexo: " + opts.attachmentName);
  else if (opts.hasAttachment) parts.push("anexo");
  return parts.join(". ");
}
// Fronteira de grafema em/antes de um índice (janela do
// destaque da busca não pode começar/terminar no meio do emoji).
function graphemeBoundaryBefore(text, index) {
  const str = String(text ?? "");
  const i = Math.max(0, Math.min(str.length, Math.floor(Number(index) || 0)));
  if (i === 0 || i === str.length) return i;
  const seg = graphemeSegmenterGet();
  let end = 0;
  if (seg) {
    for (const part of seg.segment(str)) {
      if (part.index === i) return i;
      if (part.index > i) break;
      end = part.index;
    }
    return end;
  }
  let pos = 0;
  for (const ch of str) {
    if (pos === i) return i;
    if (pos > i) break;
    end = pos; pos += ch.length;
  }
  return end;
}
function avatarInitial(name) {
  const text = String(name || "").trim();
  if (!text) return "?";
  const cached = avatarInitialCache.get(text);
  if (cached) return cached;
  let first = "";
  try {
    const seg = graphemeSegmenterGet();
    if (seg)
      first = seg.segment(text)[Symbol.iterator]().next().value.segment;
  } catch { first = ""; }
  if (!first) first = [...text][0] || "?";
  const initial = first.toUpperCase();
  if (avatarInitialCache.size > 500) avatarInitialCache.clear();
  avatarInitialCache.set(text, initial);
  return initial;
}
// Auditoria pós-2.21.2 (15): canais do admin na ordem da barra
// lateral (tipo, categoria pela POSIÇÃO dela, posição do canal) —
// antes ordenava pelo UUID da categoria, ordem sem sentido.
function adminChannelsOrdered(channels, categories) {
  const cats = [...(categories || [])].sort((a, b) =>
    (a.position || 0) - (b.position || 0) ||
    String(a.name || "").localeCompare(String(b.name || "")));
  const rank = new Map(cats.map((c, i) => [c.id, i]));
  const catRank = (c) => rank.has(c.category_id)
    ? rank.get(c.category_id) : -1; // sem categoria/desconhecida: antes
  return [...(channels || [])].sort((a, b) =>
    String(a.type || "").localeCompare(String(b.type || "")) ||
    catRank(a) - catRank(b) ||
    (a.position || 0) - (b.position || 0) ||
    String(a.name || "").localeCompare(String(b.name || "")));
}
// Auditoria pós-2.21.2 (22): aplicar-na-hora das configurações só
// p/ ajuste de verdade. Senha de dono, código pessoal e arquivo
// (foto/banner) têm fluxo/botão próprios — o change deles rodava o
// aplicar inteiro (mic, dispositivos, "Aplicado") à toa.
// Item 2: "Outros jogos" SAIU da lista — ele não tinha botão na
// própria aba (o Salvar mora em Meu perfil) e fechar revertia em
// silêncio. O change do textarea dispara ao sair do campo (não a
// cada tecla), então aplicar-na-hora não publica texto meio
// digitado; fechar com o campo ainda focado grava no closeSettings.
const SETTINGS_INSTANT_EXCLUDED = new Set([
  "set-nick", "set-activity", "set-bio",
  "set-dono-senha", "set-pin-current", "set-pin-new",
  "set-avatar-input", "set-banner-input",
]);
function settingsInstantApply(id) {
  return typeof id === "string" && id.startsWith("set-") &&
    !SETTINGS_INSTANT_EXCLUDED.has(id);
}
// Item 26: settings que a OUTRA aba gravou (evento storage) entram
// sem reverter o que esta aba mexeu e ainda não gravou (ex.: slider
// com gravação adiada de 250ms). Campo igual ao último gravado
// aceita o valor de fora; campo mexido aqui e ainda não gravado
// fica (dirtyKeys) e quem chama regrava o merge uma vez — a outra
// aba recebe o merge já sem sujeira e não devolve nada (sem loop).
function mergeExternalSettings(current, incoming, lastSaved) {
  const cur = current || {}, inc = incoming || {}, base = lastSaved || {};
  const out = { ...inc };
  const dirtyKeys = [];
  for (const key of Object.keys(cur)) {
    if (JSON.stringify(cur[key]) !== JSON.stringify(base[key])) {
      out[key] = cur[key];
      dirtyKeys.push(key);
    }
  }
  return { settings: out, dirtyKeys };
}
// Item 11/4: índice do vizinho que herda o foco quando o item
// focado some da lista (o próximo ocupa o lugar; se era o último,
// o anterior; lista vazia = -1, quem chama usa o destino reserva).
function focusNeighborIndex(oldIndex, newCount) {
  const count = Math.floor(Number(newCount) || 0);
  if (count <= 0) return -1;
  const idx = Math.floor(Number(oldIndex) || 0);
  return Math.min(Math.max(idx, 0), count - 1);
}
// Auditoria pós-2.21.2 (11): foto/banner/ícone decodificavam sem
// limite nenhum (arquivo gigante ou imagem-bomba travava a aba
// antes de reduzir p/ 256px). Teto do arquivo de origem, das
// dimensões lidas do CABEÇALHO (antes de decodificar) e conferência
// de novo já decodificada (cabeçalho ilegível não passa direto).
const PROFILE_IMAGE_SOURCE_MAX_BYTES = 32 * 1024 * 1024;
const PROFILE_IMAGE_MAX_SIDE = 12000;
const PROFILE_IMAGE_MAX_PIXELS = 40 * 1000 * 1000;
function profileImageSourceCheck(file) {
  const name = String((file && file.name) || "");
  const ext = name.includes(".")
    ? name.split(".").pop().toLowerCase() : "";
  if (!["png", "jpg", "jpeg", "webp"].includes(ext))
    return { ok: false,
      error: "A imagem precisa ser png, jpg ou webp." };
  const size = Number(file && file.size) || 0;
  if (!size) return { ok: false, error: `"${name}" está vazio.` };
  if (size > PROFILE_IMAGE_SOURCE_MAX_BYTES)
    return { ok: false, error: `"${name}" tem ${formatBytes(size)} — ` +
      "o limite para foto/banner/ícone é 32 MB." };
  return { ok: true };
}
function decodedImageSizeCheck(width, height) {
  const w = Math.floor(Number(width) || 0);
  const h = Math.floor(Number(height) || 0);
  if (w <= 0 || h <= 0)
    return { ok: false, error: "Não consegui ler essa imagem." };
  if (w > PROFILE_IMAGE_MAX_SIDE || h > PROFILE_IMAGE_MAX_SIDE ||
      w * h > PROFILE_IMAGE_MAX_PIXELS)
    return { ok: false, error: `Essa imagem é grande demais ` +
      `(${w}×${h}) — escolha uma de até ` +
      `${PROFILE_IMAGE_MAX_SIDE}px por lado e 40 megapixels.` };
  return { ok: true };
}
// Dimensões do cabeçalho PNG/JPEG/WebP sem decodificar a imagem.
// null = não deu p/ ler (quem chama confere após decodificar).
function imageHeaderSize(bytes) {
  const b = bytes instanceof Uint8Array ? bytes
    : new Uint8Array(bytes || []);
  const u16be = (o) => (b[o] << 8) | b[o + 1];
  const u32be = (o) => ((b[o] << 24) | (b[o + 1] << 16) |
    (b[o + 2] << 8) | b[o + 3]) >>> 0;
  const u16le = (o) => b[o] | (b[o + 1] << 8);
  const u24le = (o) => b[o] | (b[o + 1] << 8) | (b[o + 2] << 16);
  const u32le = (o) => (b[o] | (b[o + 1] << 8) | (b[o + 2] << 16) |
    (b[o + 3] << 24)) >>> 0;
  const ascii = (o, n) => String.fromCharCode(...b.slice(o, o + n));
  // PNG: assinatura + IHDR (largura/altura BE nos bytes 16..24)
  if (b.length >= 24 && b[0] === 0x89 && ascii(1, 3) === "PNG" &&
      ascii(12, 4) === "IHDR")
    return { width: u32be(16), height: u32be(20) };
  // WebP: RIFF....WEBP + VP8X/VP8L/VP8
  if (b.length >= 30 && ascii(0, 4) === "RIFF" &&
      ascii(8, 4) === "WEBP") {
    const kind = ascii(12, 4);
    if (kind === "VP8X")
      return { width: u24le(24) + 1, height: u24le(27) + 1 };
    if (kind === "VP8L" && b[20] === 0x2f) {
      const bits = u32le(21);
      return { width: (bits & 0x3fff) + 1,
               height: ((bits >> 14) & 0x3fff) + 1 };
    }
    if (kind === "VP8 " && b[23] === 0x9d && b[24] === 0x01 &&
        b[25] === 0x2a)
      return { width: u16le(26) & 0x3fff,
               height: u16le(28) & 0x3fff };
    return null;
  }
  // JPEG: anda pelos marcadores até um SOF (não é DHT/JPG/DAC)
  if (b.length >= 4 && b[0] === 0xff && b[1] === 0xd8) {
    let o = 2;
    while (o + 9 <= b.length) {
      if (b[o] !== 0xff) return null;
      let marker = b[o + 1];
      while (marker === 0xff && o + 2 < b.length) {
        o++; marker = b[o + 1];
      }
      if (marker === 0xd8 || marker === 0x01 ||
          (marker >= 0xd0 && marker <= 0xd7)) { o += 2; continue; }
      if (marker === 0xd9 || marker === 0xda) return null;
      const len = u16be(o + 2);
      if (len < 2) return null;
      if (marker >= 0xc0 && marker <= 0xcf &&
          marker !== 0xc4 && marker !== 0xc8 && marker !== 0xcc)
        return { width: u16be(o + 7), height: u16be(o + 5) };
      o += 2 + len;
    }
  }
  return null;
}
// 2.20.0 (60): geração de upload — só a tentativa mais recente do
// mesmo apelido aplica foto/banner; limpar/trocar invalida as velhas.
function createGenerationGate() {
  let generation = 0;
  return {
    begin() { return ++generation; },
    invalidate() { return ++generation; },
    isCurrent(gen) { return gen === generation; },
    get generation() { return generation; },
  };
}
// 2.20.0 (57): pílula "mais opções" só entra no Tab/leitor quando
// está visível de verdade (inclui display:none do celular); se ela
// tinha o foco e some, o foco precisa sair dela.
function scrollHintPlan(opts = {}) {
  const rest = typeof opts.rest === "number" ? opts.rest
    : (Number(opts.scrollHeight) || 0) -
      (Number(opts.clientHeight) || 0) - (Number(opts.scrollTop) || 0);
  const visible = rest > 24 && !opts.displayNone;
  return { visible, tabIndex: visible ? 0 : -1,
    ariaHidden: !visible, moveFocus: !visible && !!opts.focused };
}

// Qualidade da conexão com uma pessoa, pelo ping (RTT) e perda de pacotes.
function classifyQuality(rttMs, lossPct) {
  // Etapa B (79): NaN/Infinity/negativo não é medição — sem isso
  // classifyQuality(NaN) caía em "good" (comparações falsas).
  const rtt = Number.isFinite(rttMs) && rttMs >= 0 ? rttMs : null;
  const loss = Number.isFinite(lossPct) && lossPct >= 0 ? lossPct : null;
  if (rtt == null && loss == null) return null; // sem dados ainda
  if ((rtt != null && rtt >= 300) || (loss != null && loss >= 5)) return "bad";
  if ((rtt != null && rtt >= 150) || (loss != null && loss >= 2)) return "warn";
  return "good";
}
function qualityTitle(q) {
  if (!q || !q.level) return "Qualidade da conexão: medindo…";
  const label = { good: "boa", warn: "regular", bad: "ruim" }[q.level];
  const parts = [];
  if (Number.isFinite(q.rttMs)) parts.push(`ping ${Math.round(q.rttMs)} ms`);
  if (Number.isFinite(q.lossPct)) parts.push(`perda ${q.lossPct.toFixed(1).replace(".", ",")}%`);
  return `Conexão ${label}${parts.length ? " · " + parts.join(" · ") : ""}`;
}
// Resume um RTCStatsReport: RTT do par de candidatos (ou remote-inbound)
// e perda de pacotes de entrada desde a medição anterior (prev = totais).
function summarizeStats(reports, prev) {
  let rttMs = null, lost = 0, received = 0, hasLoss = false;
  for (const r of reports) {
    if (!r) continue;
    if (r.type === "candidate-pair" && (r.nominated || r.state === "succeeded") &&
        typeof r.currentRoundTripTime === "number") {
      rttMs = r.currentRoundTripTime * 1000;
    } else if (r.type === "remote-inbound-rtp" && typeof r.roundTripTime === "number" && rttMs === null) {
      rttMs = r.roundTripTime * 1000;
    } else if (r.type === "inbound-rtp" && typeof r.packetsReceived === "number") {
      hasLoss = true;
      received += r.packetsReceived;
      lost += r.packetsLost || 0;
    }
  }
  let lossPct = null;
  if (hasLoss) {
    let dLost = lost, dReceived = received;
    if (prev && lost >= prev.lost && received >= prev.received) {
      dLost = lost - prev.lost;
      dReceived = received - prev.received;
    }
    if (dLost + dReceived > 0) lossPct = (dLost / (dLost + dReceived)) * 100;
  }
  return { rttMs, lossPct, totals: hasLoss ? { lost, received } : null };
}

// Conflito de atalho: others = { "nome da ação": código }; devolve o nome
// da ação que já usa o código, ou null. Código vazio nunca conflita.
function shortcutConflict(code, others) {
  if (!code) return null;
  for (const [label, other] of Object.entries(others || {})) {
    if (other && other === code) return label;
  }
  return null;
}

// Sons sintetizados: dois tons curtos por evento (frequências em Hz).
const SOUND_PATTERNS = {
  join: [659.25, 987.77],     // sobe: alguém (ou você) entrou na voz
  leave: [987.77, 659.25],    // desce: saiu da voz
  mute: [523.25, 392.0],
  unmute: [392.0, 523.25],
  deafen: [440.0, 329.63],
  undeafen: [329.63, 440.0],
  mention: [880.0, 1318.5],   // mais brilhante: mencionaram você
  message: [739.99],          // um toque só, discreto
  ring: [880.0, 880.0],       // chamada DM tocando (repete enquanto toca)
  callEnd: [392.0, 329.63],   // chamada encerrada/recusada
};
// Só toca com sons ligados, volume > 0 e depois da primeira interação
// (regra de autoplay do navegador: sem gesto, sem AudioContext).
function soundGate(cfg, interacted) {
  return !!(cfg && cfg.soundsEnabled && cfg.soundsVolume > 0 && interacted);
}

// Busca no canal: sem diferenciar maiúsculas nem acentos.
// Auditoria (29): letras que o NFD não decompõe dobram na mão
// (ß->ss, æ->ae, œ->oe e irmãs), senão "strasse" não achava "straße".
function foldText(s) {
  return String(s ?? "").normalize("NFD").replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replaceAll("ß", "ss").replaceAll("æ", "ae").replaceAll("œ", "oe")
    .replaceAll("ø", "o").replaceAll("đ", "d").replaceAll("ð", "d")
    .replaceAll("þ", "th").replaceAll("ł", "l");
}
// Dobra guardando, p/ cada unidade do texto dobrado, o trecho
// original correspondente — o destaque acha no dobrado e marca no
// original mesmo quando o tamanho muda (é->e, ß->ss).
function foldTextWithMap(s) {
  const raw = String(s ?? "");
  let folded = "";
  const map = [];
  let i = 0;
  for (const ch of raw) {
    const f = foldText(ch);
    for (let k = 0; k < f.length; k++)
      map.push({ start: i, end: i + ch.length });
    folded += f;
    i += ch.length;
  }
  return { folded, map };
}
function searchMessages(messages, query, limit = 50) {
  const q = foldText(query).trim();
  if (q.length < 2) return [];
  return (messages || [])
    // pós-2.29.0 (4): termo dentro de spoiler não casa (não vaza)
    .filter((m) => foldText(spoilerSafeText(m.content)).includes(q) ||
      foldText(m.author).includes(q))
    .slice(-limit)
    .reverse(); // mais recentes primeiro
}
// Trecho ao redor do termo, já escapado, com <mark> no termo encontrado.
function highlightSnippet(text, query) {
  // pós-2.29.0 (4): trecho da busca mascarado (inclusive busca na
  // DM vinda do servidor, que pode casar dentro do spoiler)
  const raw = spoilerSafeText(text);
  const q = foldText(String(query ?? "").trim());
  // Auditoria (29): procura no texto DOBRADO (sem acento/caixa) e
  // destaca o trecho original — antes "acao" achava "ação" na busca
  // mas o trecho vinha sem <mark> nenhum.
  const { folded, map } = q ? foldTextWithMap(raw) : { folded: "", map: [] };
  const i = q ? folded.indexOf(q) : -1;
  if (i < 0) {
    // casou só pelo autor: mostra o começo, sem destaque
    return escapeHtml(cutText(raw, 140)) + (raw.length > 140 ? "…" : "");
  }
  const hitStart = map[i].start;
  const hitEnd = map[i + q.length - 1].end;
  const start = graphemeBoundaryBefore(raw, Math.max(0, hitStart - 40));
  const end = Math.max(hitEnd,
    graphemeBoundaryBefore(raw, Math.min(raw.length, hitEnd + 60)));
  return (start > 0 ? "…" : "") +
    escapeHtml(raw.slice(start, hitStart)) +
    "<mark>" + escapeHtml(raw.slice(hitStart, hitEnd)) + "</mark>" +
    escapeHtml(raw.slice(hitEnd, end)) +
    (end < raw.length ? "…" : "");
}

// Espectadores de uma transmissão: quem sinalizou estar assistindo.
function countWatchers(users, sharerId) {
  return (users || []).filter(
    (u) => u.id !== sharerId && (u.watching || []).includes(sharerId)).length;
}

// --- leva 2: uploads, DM, status, emoji, soundboard, estéreo ---
const UPLOAD_MAX_BYTES = 10 * 1024 * 1024;
const AVATAR_MAX_BYTES = 1024 * 1024;
const UPLOAD_TYPES = {
  png: ["image/png", "image"], jpg: ["image/jpeg", "image"],
  jpeg: ["image/jpeg", "image"], gif: ["image/gif", "image"],
  webp: ["image/webp", "image"], pdf: ["application/pdf", "file"],
  zip: ["application/zip", "file"], txt: ["text/plain", "file"],
  mp3: ["audio/mpeg", "file"], mp4: ["video/mp4", "file"],
};
// Validação no cliente (o servidor valida tudo de novo): devolve
// {ok:true, kind} ou {ok:false, error} com mensagem pronta p/ o toast.
// 57: o accept do seletor nasce da MESMA tabela da validacao —
// antes image/* deixava escolher bmp/svg/heic que a validacao
// recusava depois (e o avatar idem, sem gif).
const UPLOAD_ACCEPT = Object.keys(UPLOAD_TYPES).map((e) => "." + e).join(",");
const AVATAR_ACCEPT = ".png,.jpg,.jpeg,.webp";
function validateUploadFile(file, avatar = false) {
  const name = String((file && file.name) || "");
  const ext = name.includes(".") ? name.split(".").pop().toLowerCase() : "";
  const type = UPLOAD_TYPES[ext];
  if (!type) return { ok: false, error: `"${name}" não é um tipo aceito. Aceito: imagens (png, jpg, gif, webp), pdf, zip, txt, mp3 e mp4.` };
  if (avatar && (type[1] !== "image" || ext === "gif"))
    return { ok: false, error: "A foto de perfil precisa ser png, jpg ou webp." };
  const size = Number(file && file.size) || 0;
  if (!size) return { ok: false, error: `"${name}" está vazio.` };
  const max = avatar ? AVATAR_MAX_BYTES : UPLOAD_MAX_BYTES;
  if (size > max)
    return { ok: false, error: `"${name}" tem ${formatBytes(size)} — o limite é ${avatar ? "1 MB" : "10 MB"}.` };
  return { ok: true, kind: type[1], ext, mime: type[0] };
}
function formatBytes(n) {
  // Etapa B (79): GB/TB/PB em vez de "1048576,0 MB"; NaN/Infinity/
  // negativo viram 0 B em vez de texto quebrado.
  let v = Number(n);
  if (!Number.isFinite(v) || v < 0) v = 0;
  const units = ["B", "KB", "MB", "GB", "TB", "PB"];
  let u = 0;
  while (v >= 1024 && u < units.length - 1) { v /= 1024; u++; }
  if (u === 0) return Math.floor(v) + " B";
  const decimals = v < 10 ? 1 : 0;
  return v.toFixed(decimals).replace(".", ",") + " " + units[u];
}
function statusLabel(status) {
  return { online: "Online", away: "Ausente", busy: "Ocupado",
    invisible: "Invisível (aparece offline)", offline: "Offline" }[status] || "Online";
}
// Seletor de emoji embutido (sem CDN). A seção FST vem primeiro na tela.
const EMOJI_CATEGORIES = [
  { id: "fst", label: "FST — Fracos e sem talento", emojis: ["💀", "🔥", "👑", "🏆", "🎮", "🍺", "💩", "🤡"] },
  { id: "carinhas", label: "Carinhas", emojis: ["😀", "😂", "🤣", "😊", "😍", "😎", "🤔", "😴", "😭", "😡", "🥳", "😱", "🤯", "🥺", "😏", "🙄", "😬", "🤢", "🥴", "😇", "🤠", "👻", "💀", "🤖"] },
  { id: "gestos", label: "Gestos", emojis: ["👍", "👎", "👏", "🙏", "💪", "👌", "✌️", "🤙", "👊", "🖖", "🤝", "🫡", "👀", "🧠", "🫶", "✋"] },
  { id: "coracoes", label: "Corações", emojis: ["❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "🤍", "💔", "💖", "💯", "✨"] },
  { id: "objetos", label: "Objetos e jogo", emojis: ["🎮", "🕹️", "🎲", "🏆", "🥇", "⚽", "🍕", "🍔", "🍺", "☕", "🎧", "🎤", "📸", "💻", "📱", "🚗", "💣", "🔫", "🗡️", "🛡️"] },
  { id: "simbolos", label: "Símbolos", emojis: ["🔥", "⭐", "⚡", "💥", "🎉", "🎊", "✅", "❌", "⚠️", "❓", "❗", "💤", "🔴", "🟢", "👑", "💎"] },
];
// Sons do soundboard (ids iguais aos que o servidor aceita).
const SOUNDBOARD_SOUNDS = [
  { id: "buzina", label: "📯 Buzina" },
  { id: "palmas", label: "👏 Palmas" },
  { id: "vaia", label: "👎 Vaia" },
  { id: "sininho", label: "🔔 Sininho" },
  { id: "erro", label: "🚨 Erro" },
  { id: "tambor", label: "🥁 Tambor" },
  { id: "apito", label: "📣 Apito" },
  { id: "risada", label: "🤣 Risada" },
];
// Pede opus estéreo no SDP (fmtp do opus): stereo=1 + sprop-stereo=1.
// Cuidoso: só mexe na linha a=fmtp do payload opus de cada seção de áudio;
// se não achar opus, devolve o SDP intacto.
function mungeOpusStereo(sdp) {
  if (typeof sdp !== "string" || !sdp.includes("opus")) return sdp;
  const lines = sdp.split(/\r\n|\n/);
  const opusPayloads = new Set();
  for (const line of lines) {
    const m = line.match(/^a=rtpmap:(\d+) opus\/48000/);
    if (m) opusPayloads.add(m[1]);
  }
  if (!opusPayloads.size) return sdp;
  return lines.map((line) => {
    const m = line.match(/^a=fmtp:(\d+) (.*)$/);
    if (!m || !opusPayloads.has(m[1])) return line;
    let params = m[2].split(";").map((p) => p.trim())
      .filter((p) => p && !p.startsWith("stereo=") && !p.startsWith("sprop-stereo="));
    params.push("stereo=1", "sprop-stereo=1");
    return `a=fmtp:${m[1]} ${params.join(";")}`;
  }).join("\r\n");
}

// Atalhos GLOBAIS do aplicativo de PC (pasta desktop/, Tauri): o app injeta
// CustomEvents na página — 'fst-global-ptt' com detail {pressed:true|false},
// 'fst-global-mute' e 'fst-global-deafen' (sem detail) — e o cliente age
// igual ao atalho local. Esta função pura traduz (nome, detail) na ação;
// quem executa é o listener mais abaixo, com as funções reais de voz.
// Devolve "ptt-press" | "ptt-release" | "mute-toggle" | "deafen-toggle" | null.
function parseGlobalShortcut(name, detail) {
  const d = detail && typeof detail === "object" ? detail : {};
  if (name === "fst-global-ptt") {
    if (d.pressed === true || d.down === true) return "ptt-press";
    if (d.pressed === false || d.down === false) return "ptt-release";
    return null;
  }
  if (name === "fst-global-mute") return "mute-toggle";
  if (name === "fst-global-deafen") return "deafen-toggle";
  if (name === "fst-global-shortcut") {
    // forma genérica: detail {action:"ptt", pressed:true} | {action:"mute"} …
    if (d.action === "ptt") return parseGlobalShortcut("fst-global-ptt", d);
    if (d.action === "mute") return "mute-toggle";
    if (d.action === "deafen") return "deafen-toggle";
  }
  return null;
}
// Monta o tratador dos eventos globais com as ações reais injetadas
// (testável sem navegador). PTT global só age no modo apertar-para-falar,
// igual à tecla local; mutar/ensurdecer alternam em qualquer modo.
function createGlobalShortcutHandler(actions) {
  return function handleGlobalShortcut(name, detail) {
    const action = parseGlobalShortcut(name, detail);
    if (!action) return null;
    if (action === "ptt-press" || action === "ptt-release") {
      if (!actions.isPttMode()) return null;
      if (action === "ptt-press") actions.pttPress(); else actions.pttRelease();
    } else if (action === "mute-toggle") actions.toggleMute();
    else actions.toggleDeafen();
    return action;
  };
}
// --- leva 3: bitrate da live, ICE, dono (ban/log), zumbi, bandeja ---
// Teto TOTAL de upload da tela dividido pelos espectadores assistindo:
// na malha P2P cada espectador recebe uma cópia, então o preset cheio
// vezes N pessoas estoura o upload. Piso de 800 kbps (abaixo disso a
// tela vira borrão ilegível) e nunca acima do preset escolhido.
const SCREEN_UPLOAD_BUDGET_BPS = 12_000_000;
const SCREEN_BITRATE_FLOOR_BPS = 800_000;
const CAMERA_MAX_BITRATE_BPS = 2_500_000;
function screenBitrateForWatchers(presetBps, watchers) {
  const preset = Number(presetBps) || 0;
  if (!preset) return 0;
  const n = Math.max(1, Math.floor(Number(watchers) || 0));
  return Math.min(preset,
    Math.max(SCREEN_BITRATE_FLOOR_BPS, Math.floor(SCREEN_UPLOAD_BUDGET_BPS / n)));
}
// ICE restart: backoff exponencial com teto e limite de tentativas
// (só o lado "impolite" reinicia; o outro espera a oferta nova).
const ICE_RESTART_MAX_ATTEMPTS = 5;
function iceRestartDelayMs(attempt) {
  const a = Math.max(0, Math.floor(Number(attempt) || 0));
  return Math.min(1000 * 2 ** a, 16000);
}
// Lista de banidos / registro do dono vindos do servidor, de forma
// defensiva: aceita nomes de campo levemente diferentes e lixo vira [].
function normalizeBans(list) {
  if (!Array.isArray(list)) return [];
  return list.filter((b) => b && typeof b === "object").map((b) => ({
    nick: String(b.nick ?? b.name ?? b.apelido ?? "?"),
    user_id: String(b.user_id ?? b.userId ?? b.id ?? ""),
    at: b.at ?? b.banned_at ?? b.time ?? b.timestamp ?? b.quando ?? null,
  }));
}
function normalizeOwnerLog(list) {
  if (!Array.isArray(list)) return [];
  return list.filter((e) => e && typeof e === "object").map((e) => ({
    at: e.at ?? e.time ?? e.timestamp ?? e.quando ?? null,
    actor: String(e.actor ?? e.by ?? e.owner ?? e.quem ?? "?"),
    action: String(e.action ?? e.acao ?? e.type ?? "?"),
    target: String(e.target ?? e.target_name ?? e.target_nick ?? e.nick ?? e.alvo ?? ""),
  }));
}
// Conexão zumbi: ping enviado e nenhuma mensagem (nem pong) por
// 2 ciclos de ping => o socket morreu sem avisar.
function isZombieConnection(now, lastMsgAt, pingSentAt, pingIntervalMs) {
  if (!pingSentAt || pingSentAt <= lastMsgAt) return false; // ping já respondido
  return now - lastMsgAt > 2 * pingIntervalMs &&
         now - pingSentAt > pingIntervalMs;
}
// Aviso na bandeja do app de PC só quando a janela está oculta/sem foco.
function trayShouldNotify(hidden, hasFocus) {
  return !!hidden || !hasFocus;
}
// --- leva 4: código pessoal, mute do dono p/ ouvintes, volume até 200% ---
// Código pessoal válido no cliente (o servidor confere de novo):
// 4 a 64 caracteres, sem caracteres de controle.
function validPersonalCode(code) {
  const s = String(code ?? "");
  const n = [...s].length;
  return n >= 4 && n <= 64 && ![...s].some((c) => c.codePointAt(0) < 32);
}
// Mutado/ensurdecido pelo dono: os OUTROS clientes calam o áudio dessa
// pessoa (estado autoritativo do servidor, via presença). Assim, mesmo
// um cliente modificado da própria pessoa não se faz ouvir.
function isServerSilenced(user, now) {
  if (!user) return false;
  if (user.server_muted || user.server_deafened) return true;
  // sem permissão de falar nesta sala (2.8.0): ouvintes calam igual
  // ao mute do dono/castigo — o servidor já deriva speak_blocked
  if (user.speak_blocked) return true;
  // sala AFK: totalmente mutado (ninguém ouve voz nem áudio de tela)
  if (user.afk_muted) return true;
  // castigo temporário: ouvintes também calam essa pessoa
  const until = Number(user.timeout_until_ms) || 0;
  return until > (now ?? Date.now());
}
// --- permissões por cargo (pacote 2.2.0) ---
const PERMISSION_DEFS = [
  ["view_private", "🔒 Ver todos os canais privados"],
  ["delete_messages", "🗑️ Apagar mensagens dos outros"],
  ["pin_messages", "📌 Fixar mensagens"],
  ["move_voice", "🔊 Mover/desconectar da voz e mutar forçado"],
  ["kick", "🚪 Expulsar (30 min)"],
  ["timeout", "⏳ Castigo temporário e modo lento"],
  ["manage_channels", "💬 Gerenciar canais e categorias"],
];
function hasPerm(perms, isOwner, perm) {
  return !!isOwner || (Array.isArray(perms) && perms.includes(perm));
}
function isModeratorClient(perms, isOwner) {
  return !!isOwner || (Array.isArray(perms) && perms.length > 0);
}
function anyRoleHasPerm(roles, perm) {
  return (roles || []).some((r) => Array.isArray(r.permissions) &&
    r.permissions.includes(perm));
}
function timeoutRemainingLabel(untilMs, now) {
  const secs = Math.max(0, Math.ceil(((Number(untilMs) || 0) - (now ?? Date.now())) / 1000));
  if (secs >= 86400) return Math.ceil(secs / 86400) + " dia(s)";
  if (secs >= 3600) return Math.ceil(secs / 3600) + " hora(s)";
  if (secs >= 60) return Math.ceil(secs / 60) + " minuto(s)";
  return secs + " segundo(s)";
}
function quotaPercent(bytes, quota) {
  const q = Number(quota) || 0;
  if (q <= 0) return 0;
  return Math.min(100, Math.round(((Number(bytes) || 0) / q) * 100));
}
// Plano de volume de um peer: volume por pessoa de 0 a 200%.
// Até 100% efetivo, caminho de sempre (volume do elemento de áudio,
// sem distorção). Acima de 100% efetivo, o elemento fica mudo (só
// puxa o stream) e um GainNode amplifica — é o que permite passar de
// 100%, porque HTMLMediaElement.volume trava em 1.0.
function peerVolumePlan(outputVol, userVol, opts = {}) {
  const out = Math.min(100, Math.max(0, Number(outputVol) || 0)) / 100;
  const user = Math.min(200, Math.max(0, Number(userVol ?? 100))) / 100;
  let effective = out * user;
  // ducking (2.8.0): fator 0..1 sobre o volume manual da transmissão;
  // o volume guardado não muda, então mexer no slider durante o
  // ducking não briga com ele (vale base × fator)
  if (opts.duckFactor != null)
    effective *= Math.min(1, Math.max(0, Number(opts.duckFactor) || 0));
  if (opts.deafened || opts.serverSilenced || opts.screenHidden) effective = 0;
  if (effective > 1) return { effective, element: 0, gain: effective };
  return { effective, element: effective, gain: 0 };
}
function clampUserVolume(v) {
  const n = Number(v);
  return Number.isFinite(n) ? Math.min(200, Math.max(0, Math.round(n))) : 100;
}
// --- painel do admin: formatações e busca do registro ---
function formatUptime(ms) {
  const totalMin = Math.max(0, Math.floor((Number(ms) || 0) / 60000));
  const days = Math.floor(totalMin / 1440);
  const hours = Math.floor((totalMin % 1440) / 60);
  const mins = totalMin % 60;
  if (days) return `${days}d ${hours}h ${mins}min`;
  if (hours) return `${hours}h ${mins}min`;
  if (mins) return `${mins}min`;
  return "menos de 1min";
}
function adminLogMatches(entry, query) {
  const q = foldText(String(query || "").trim());
  if (!q) return true;
  const hay = foldText([
    entry && entry.actor, entry && entry.action,
    entry && (entry.target ?? entry.target_name),
    entry && entry.detail,
  ].filter(Boolean).join(" "));
  return q.split(/\s+/).every((word) => hay.includes(word));
}
function passwordSourceLabel(info, envName) {
  if (!info || !info.defined) return "Sem senha definida.";
  if (info.source === "env")
    return `Definida no .bat (${envName}) — a variável manda enquanto existir. Você pode salvar uma senha aqui: ela fica guardada (hash) e passa a valer quando tirar a variável do .bat e reiniciar.${info.panel_saved ? " Já existe uma senha salva neste painel." : ""}`;
  return "Definida neste painel (guardada só como hash). Dá para trocar por aqui.";
}
// --- cargos (nome/cor + permissões), boas-vindas e AFK ---
function validRoleColor(color) {
  return /^#[0-9a-fA-F]{6}$/.test(String(color || "").trim());
}
// Cargo de um apelido: userRoles = apelido(minúsc.) -> id; roles = lista.
function roleForNameFrom(roles, userRoles, name) {
  const id = (userRoles || {})[String(name || "").trim().toLowerCase()];
  if (!id) return null;
  return (roles || []).find((r) => r && r.id === id) || null;
}
function welcomePreview(template, name) {
  return String(template || "").replaceAll("{nome}", name).replaceAll("{name}", name);
}
// Sala AFK de verdade: a marcada afk na lista OU a configurada no
// servidor (mesma regra do joinVoice). channel pode vir null.
function isAfkRoom(channel, afkChannelId) {
  return !!(channel && (channel.afk ||
    (afkChannelId && channel.id === afkChannelId)));
}
function afkMinutesLabel(minutes) {
  const m = Math.max(0, Math.floor(Number(minutes) || 0));
  if (m === 60) return "1 hora";
  if (m > 0 && m % 60 === 0) return (m / 60) + " horas";
  return m + " minutos";
}

// Menção de verdade: "@Rafael" vale; "@Rafael2" (outra pessoa),
// "email@Rafael.com" (domínio de e-mail) e "oi@Rafael" (colado numa
// palavra) não. Ponto final de frase ("@Rafael.") continua valendo.
function mentionsName(content, name) {
  const nick = String(name || "").trim();
  if (!nick) return false;
  const esc = nick.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  // sem lookbehind (Safari antigo): o caractere anterior entra no match
  const re = new RegExp(
    "(^|[^\\p{L}\\p{N}_.])@" + esc + "(?![\\p{L}\\p{N}_]|\\.[\\p{L}\\p{N}])", "iu");
  return re.test(String(content ?? ""));
}

// --- formatação de texto estilo Discord (SEGURA) ---
// Escapa TODO HTML do usuário primeiro na prática: o parser só emite
// tags próprias (<b>, <i>, <u>, <s>, <code>, <pre>, <blockquote>,
// spoiler, menção, link http/https) e todo texto do usuário passa por
// escapeHtml. Código e spoiler NÃO formatam por dentro.
// Etapa B (79): pontuação final sai do link, mas parêntese/colchete
// BALANCEADO fica — https://pt.wikipedia.org/wiki/X_(desambiguação)
// não pode perder o ")" que faz parte do endereço.
function trimUrlTail(raw) {
  // pós-2.23.0 (3): contagem única — antes count() varria a URL a
  // cada ")" cortado (link com milhares de ")" era O(n²) e travava
  // o render de 200 mensagens por segundos).
  let url = String(raw ?? "");
  let tail = "";
  let openParen = 0, closeParen = 0, openBracket = 0, closeBracket = 0;
  for (const ch of url) {
    if (ch === "(") openParen++;
    else if (ch === ")") closeParen++;
    else if (ch === "[") openBracket++;
    else if (ch === "]") closeBracket++;
  }
  while (url.length) {
    const last = url[url.length - 1];
    const strip = ".,!?;:".includes(last) ||
      (last === ")" && closeParen > openParen) ||
      (last === "]" && closeBracket > openBracket);
    if (!strip) break;
    if (last === ")") closeParen--;
    else if (last === "]") closeBracket--;
    tail = last + tail;
    url = url.slice(0, -1);
  }
  return { url, tail };
}
// pós-2.23.0 (3): teto de elementos formatados por mensagem. Sem
// teto, "||"×1000 virava ~93 mil caracteres de HTML (400 spoilers)
// e "**a**" repetido idem — uma mensagem maliciosa travava a tela
// de todo mundo. Passou do teto, o resto sai como texto literal
// (nada some, só não formata). Spoiler tem sub-teto menor porque
// o invólucro dele é o maior (~190 caracteres por elemento).
const FORMAT_MAX_NODES = 160;
const FORMAT_MAX_SPOILERS = 40;
function formatBudget() { return { nodes: 0, spoilers: 0 }; }
function budgetTake(budget, spoiler = false) {
  if (!budget) return true;
  if (budget.nodes >= FORMAT_MAX_NODES) return false;
  if (spoiler && budget.spoilers >= FORMAT_MAX_SPOILERS) return false;
  budget.nodes++;
  if (spoiler) budget.spoilers++;
  return true;
}
// Regexes do formatador fora da função: antes a lista de padrões era
// remontada a cada chamada recursiva. Sticky + lastIndex recolocado
// antes de cada exec — a recursão pode mexer no lastIndex, mas o
// match já foi capturado e nada depende dele depois.
const MD_LINK_RE = /https?:\/\/[^\s<>"']+/y;
const MD_BOLD_RE = /\*\*([\s\S]+?)\*\*/y;
// Auditoria (31): ***a*** é negrito+itálico (antes virava <b>*a</b>*)
const MD_TRIPLE_STAR_RE = /\*\*\*([\s\S]+?)\*\*\*/y;
const MD_TRIPLE_UNDER_RE = /___([\s\S]+?)___/y;
// Auditoria (31): \* \_ \` \| \> etc. escapam o marcador (sai
// literal, sem a barra); barra antes de letra continua barra
// (caminho do Windows não perde nada).
const MD_ESCAPABLE_RE = /^[!"#$%&'()*+,\-.\/:;<=>?@[\\\]^_`{|}~]$/;
const MD_UNDERLINE_RE = /__([\s\S]+?)__/y;
const MD_STRIKE_RE = /~~([\s\S]+?)~~/y;
const MD_ITALIC_STAR_RE = /\*([^\*\n]+?)\*/y;
const MD_ITALIC_UNDER_RE = /_([^_\n]+?)_(?![\p{L}\p{N}_])/uy;
const MD_MENTION_RE = /@([\p{L}\p{N}_]+(?:[.+\\-][\p{L}\p{N}_]+)*)/uy;
const MD_FST_RE = /:fst:/y;
const MD_MENTION_START_RE = /[\p{L}\p{N}_]/u;
const MD_MENTION_PREV_RE = /[\p{L}\p{N}_.]/u;
// próximo caractere que pode abrir formatação (busca sem fatiar a
// string: o slice(pos+1) antigo copiava o resto a cada token e um
// flood de "@"/"::" virava O(n²) — ~15ms por mensagem de 20 mil)
const MD_NEXT_SPECIAL_RE = /[*_~@:\\]|https?:\/\//g;
// Item 14: apelido COM ESPAÇO ("João Silva") — a regex de menção
// parava no espaço e só "@João" destacava, embora mentionsName já
// reconhecesse o nome inteiro p/ notificar. Com a lista de apelidos
// conhecidos, o destaque casa o nome inteiro (o mais longo primeiro:
// "João Silva" vence "João"), sem diferenciar caixa, e exige a
// mesma fronteira do mentionsName depois do nome ("@João Silva2"
// não é o João Silva; "@João Silva." continua valendo). Devolve o
// texto casado como foi digitado, ou "".
function mentionNameAt(text, pos, names) {
  const src = String(text ?? "");
  const candidates = [...new Set((names || [])
    .map((n) => String(n || "").trim())
    .filter((n) => n.includes(" ")))]
    .sort((a, b) => b.length - a.length);
  const rest = src.slice(pos).toLowerCase();
  for (const name of candidates) {
    if (!rest.startsWith(name.toLowerCase())) continue;
    const after = src.slice(pos + name.length);
    if (/^[\p{L}\p{N}_]/u.test(after) ||
        /^\.[\p{L}\p{N}]/u.test(after)) continue;
    return src.slice(pos, pos + name.length);
  }
  return "";
}
function mdInline(text, depth = 0, budget = null, mentionNames = null) {
  // 2.20.0 (17): teto de aninhamento — além dele, texto literal
  const src = String(text ?? "");
  if (depth >= 6) return escapeHtml(src);
  if (!budget) budget = formatBudget();
  // caminho rápido: sem caractere especial nem link, é texto puro
  MD_NEXT_SPECIAL_RE.lastIndex = 0;
  if (!MD_NEXT_SPECIAL_RE.test(src)) return escapeHtml(src);
  // último fechamento de cada marcador: sem fechamento à frente o
  // padrão nem é tentado ("**" + 20 mil letras varria até o fim a
  // cada posição). Só pula tentativas que falhariam de qualquer jeito.
  const lastBold = src.lastIndexOf("**");
  const lastUnderline = src.lastIndexOf("__");
  const lastStrike = src.lastIndexOf("~~");
  const lastStar = src.lastIndexOf("*");
  const lastUnder = src.lastIndexOf("_");
  let html = "";
  let pos = 0; // índice, sem fatiar o resto a cada token (O(n²))
  let prevChar = ""; // p/ não marcar "@dominio" de e-mail como menção
  while (pos < src.length) {
    if (budget.nodes >= FORMAT_MAX_NODES) {
      html += escapeHtml(src.slice(pos)); // teto: resto literal
      break;
    }
    // despacho pelo 1º caractere: cada padrão só casa começando com
    // o seu (link com "h", menção com "@", :fst: com ":" etc.) —
    // tentar os 8 em toda posição era o custo do flood
    const ch = src[pos];
    let m = null;
    let build = null;
    if (ch === "h") {
      MD_LINK_RE.lastIndex = pos;
      m = MD_LINK_RE.exec(src);
      if (m) build = () => {
        const { url, tail } = trimUrlTail(m[0]);
        return `<a href="${escapeHtml(url)}" target="_blank" rel="noopener noreferrer">${escapeHtml(url)}</a>${escapeHtml(tail)}`;
      };
    } else if (ch === "\\") {
      const nextCh = src[pos + 1] || "";
      if (MD_ESCAPABLE_RE.test(nextCh)) {
        html += escapeHtml(nextCh);
        prevChar = nextCh;
        pos += 2;
        continue;
      }
      html += "\\";
      prevChar = "\\";
      pos += 1;
      continue;
    } else if (ch === "*") {
      if (src[pos + 1] === "*" && src[pos + 2] === "*") {
        MD_TRIPLE_STAR_RE.lastIndex = pos;
        m = MD_TRIPLE_STAR_RE.exec(src);
        if (m) build = () =>
          `<b><i>${mdInline(m[1], depth + 1, budget, mentionNames)}</i></b>`;
      }
      if (!m && src[pos + 1] === "*" && lastBold > pos + 1) {
        MD_BOLD_RE.lastIndex = pos;
        m = MD_BOLD_RE.exec(src);
        if (m) build = () => `<b>${mdInline(m[1], depth + 1, budget, mentionNames)}</b>`;
      }
      if (!m && lastStar > pos + 1) {
        MD_ITALIC_STAR_RE.lastIndex = pos;
        m = MD_ITALIC_STAR_RE.exec(src);
        if (m) build = () => `<i>${mdInline(m[1], depth + 1, budget, mentionNames)}</i>`;
      }
    } else if (ch === "_") {
      if (src[pos + 1] === "_" && src[pos + 2] === "_") {
        MD_TRIPLE_UNDER_RE.lastIndex = pos;
        m = MD_TRIPLE_UNDER_RE.exec(src);
        if (m) build = () =>
          `<u><i>${mdInline(m[1], depth + 1, budget, mentionNames)}</i></u>`;
      }
      if (!m && src[pos + 1] === "_" && lastUnderline > pos + 1) {
        MD_UNDERLINE_RE.lastIndex = pos;
        m = MD_UNDERLINE_RE.exec(src);
        if (m) build = () => `<u>${mdInline(m[1], depth + 1, budget, mentionNames)}</u>`;
      }
      if (!m && lastUnder > pos + 1) {
        MD_ITALIC_UNDER_RE.lastIndex = pos;
        m = MD_ITALIC_UNDER_RE.exec(src);
        if (m) build = () => `<i>${mdInline(m[1], depth + 1, budget, mentionNames)}</i>`;
      }
    } else if (ch === "~") {
      if (src[pos + 1] === "~" && lastStrike > pos + 1) {
        MD_STRIKE_RE.lastIndex = pos;
        m = MD_STRIKE_RE.exec(src);
        if (m) build = () => `<s>${mdInline(m[1], depth + 1, budget, mentionNames)}</s>`;
      }
    } else if (ch === "@") {
      // item 14: apelido conhecido com espaço destaca inteiro
      const spaced = mentionNames && !MD_MENTION_PREV_RE.test(prevChar)
        ? mentionNameAt(src, pos + 1, mentionNames) : "";
      if (spaced) {
        m = ["@" + spaced, spaced];
        build = () =>
          `<span class="mention">@${escapeHtml(spaced)}</span>`;
      } else {
        MD_MENTION_RE.lastIndex = pos;
        m = MD_MENTION_RE.exec(src);
        if (m) build = () => MD_MENTION_PREV_RE.test(prevChar)
          ? escapeHtml(m[0])
          : `<span class="mention">@${escapeHtml(m[1])}</span>`;
      }
    } else if (ch === ":") {
      MD_FST_RE.lastIndex = pos;
      m = MD_FST_RE.exec(src);
      if (m) build = () =>
        `<img class="inline-fst" src="logo.png" alt="FST" title="FST" decoding="async">`;
    }
    if (m) {
      if (budgetTake(budget)) html += build();
      else html += escapeHtml(m[0]);
      prevChar = m[0].slice(-1);
      pos += m[0].length;
      continue;
    }
    // sem casamento nesta posição: consome a sequência de uma vez
    if (ch === "@" || ch === ":") {
      // flood de "@"/"::"/"@:": consome de uma vez toda a sequência
      // que não abre token, parando antes do "@" de uma menção ou
      // do ":" de um :fst: ("@@Rafael", "::fst:", "@:@:...")
      let end = pos;
      while (end < src.length && (src[end] === "@" || src[end] === ":")) {
        const prox = src[end + 1] || "";
        const abre = src[end] === "@"
          ? prox !== "@" && prox !== ":" && MD_MENTION_START_RE.test(prox)
          : prox === "f" && src.startsWith("fst:", end + 1);
        if (abre && end > pos) break;
        if (abre) break; // não devia chegar: teria casado acima
        end++;
      }
      if (end === pos) end = pos + 1; // segurança: sempre avança
      html += escapeHtml(src.slice(pos, end));
      prevChar = src[end - 1];
      pos = end;
      continue;
    }
    if (ch === "*" || ch === "_" || ch === "~") {
      html += escapeHtml(ch);
      prevChar = ch;
      pos += 1;
      continue;
    }
    // texto comum até o próximo caractere que pode abrir formatação
    MD_NEXT_SPECIAL_RE.lastIndex = pos + 1;
    const next = MD_NEXT_SPECIAL_RE.exec(src);
    const take = next ? next.index - pos : src.length - pos;
    html += escapeHtml(src.slice(pos, pos + take));
    prevChar = src[pos + take - 1] || prevChar;
    pos += take;
  }
  return html;
}
const FORMAT_MAX_DEPTH = 4; // 2.20.0 (17): teto citação/spoiler
const FORMAT_CODE_BLOCK_RE = /```[^\n`]*\n?([\s\S]*?)(?:```|$)/y;
const FORMAT_QUOTE_RE = /(?:>[ ]?.*(?:\n|$))+/y;
const FORMAT_INLINE_CODE_RE = /`([^`\n]+)`/y;
const FORMAT_SPOILER_RE = /\|\|([\s\S]+?)\|\|/y;
const FORMAT_NEXT_SPECIAL_RE = /```|`|\|\||\\|\n(?=>)/g;
function formatContent(content, depth = 0, budget = null, mentionNames = null) {
  const src = String(content ?? "");
  if (!budget) budget = formatBudget();
  let html = "";
  let pos = 0;
  while (pos < src.length) {
    if (budget.nodes >= FORMAT_MAX_NODES) {
      html += escapeHtml(src.slice(pos)); // teto: resto literal
      break;
    }
    // bloco de código ``` ... ``` (linguagem opcional na 1ª linha)
    if (src.startsWith("```", pos)) {
      FORMAT_CODE_BLOCK_RE.lastIndex = pos;
      const m = FORMAT_CODE_BLOCK_RE.exec(src);
      if (m) {
        html += budgetTake(budget)
          ? `<pre class="md-code"><code>${escapeHtml(m[1].replace(/\n$/, ""))}</code></pre>`
          : escapeHtml(m[0]);
        pos += m[0].length;
        continue;
      }
    }
    // Auditoria (31): escape no nível do bloco (\`, \|, \> no
    // começo da linha não abrem código/spoiler/citação)
    if (src[pos] === "\\" && MD_ESCAPABLE_RE.test(src[pos + 1] || "")) {
      html += escapeHtml(src[pos + 1]);
      pos += 2;
      continue;
    }
    // Auditoria (31): citação depois de texto ("antes\n> oi") não
    // era reconhecida e colava como "> oi" literal na mensagem.
    // A quebra antes do bloco é consumida (a margem separa).
    if (src[pos] === "\n" && src[pos + 1] === ">") { pos += 1; continue; }
    // citação: linhas seguidas começando com "> "
    if (src[pos] === ">") {
      FORMAT_QUOTE_RE.lastIndex = pos;
      const m = FORMAT_QUOTE_RE.exec(src);
      if (m) {
        const inner = m[0].replace(/\n$/, "").split("\n")
          .map((l) => l.replace(/^>[ ]?/, "")).join("\n");
        html += !budgetTake(budget)
          ? escapeHtml(m[0])
          : depth >= FORMAT_MAX_DEPTH
          ? `<blockquote class="md-quote">${escapeHtml(inner)}</blockquote>`
          : `<blockquote class="md-quote">${formatContent(inner, depth + 1, budget, mentionNames)}</blockquote>`;
        pos += m[0].length;
        continue;
      }
    }
    // código inline e spoiler: conteúdo literal, sem formatar dentro.
    // Despacho pelo caractere: as regexes só casam com "`"/"|" aqui.
    if (src[pos] === "`") {
      FORMAT_INLINE_CODE_RE.lastIndex = pos;
      const m = FORMAT_INLINE_CODE_RE.exec(src);
      if (m) {
        html += budgetTake(budget)
          ? `<code class="md-inline-code">${escapeHtml(m[1])}</code>`
          : escapeHtml(m[0]);
        pos += m[0].length;
        continue;
      }
    } else if (src[pos] === "|") {
      FORMAT_SPOILER_RE.lastIndex = pos;
      const m = FORMAT_SPOILER_RE.exec(src);
      if (m) {
        // 2.20.0 (16): conteúdo aria-hidden até revelar — leitor de
        // tela não lê o spoiler escondido navegando pela mensagem
        html += budgetTake(budget, true)
          ? `<span class="md-spoiler" title="Spoiler — clique para revelar" data-spoiler tabindex="-1" role="button" aria-expanded="false" aria-label="Spoiler — ativar para revelar"><span class="md-spoiler-text" aria-hidden="true">${escapeHtml(m[1])}</span></span>`
          : escapeHtml(m[0]);
        pos += m[0].length;
        continue;
      }
    }
    // texto comum até o próximo bloco especial (sem fatiar o resto)
    FORMAT_NEXT_SPECIAL_RE.lastIndex = pos + 1;
    const next = FORMAT_NEXT_SPECIAL_RE.exec(src);
    const take = next ? next.index - pos : src.length - pos;
    html += mdInline(src.slice(pos, pos + take), depth, budget, mentionNames);
    pos += take;
  }
  return html;
}

// --- autocompletar (@pessoa, #canal, :emoji, /comando) ---
const HOUSE_COMMANDS = [
  { name: "dado", usage: "/dado ou /dado 20", desc: "Rola um dado (resultado do sistema, para todos)" },
  { name: "moeda", usage: "/moeda", desc: "Cara ou coroa" },
  { name: "flip", usage: "/flip", desc: "Cara ou coroa (igual ao /moeda)" },
  { name: "shrug", usage: "/shrug texto", desc: "Encolhe os ombros ¯\\_(ツ)_/¯" },
  { name: "me", usage: "/me ação", desc: "Mensagem de ação em itálico" },
  { name: "ajuda", usage: "/ajuda", desc: "Lista os comandos da casa (só para você)" },
];
const EMOJI_NAMES = {
  fst: ":fst:", sorriso: "😀", risada: "😂", gargalhada: "🤣", feliz: "😊",
  apaixonado: "😍", oculos: "😎", pensando: "🤔", sono: "😴", choro: "😭",
  raiva: "😡", festa: "🥳", susto: "😱", cabeca: "🤯", implorando: "🥺",
  piscada: "😏", revirando: "🙄", careta: "😬", enjoo: "🤢", tonto: "🥴",
  anjo: "😇", cauboi: "🤠", fantasma: "👻", caveira: "💀", robo: "🤖",
  joia: "👍", negativo: "👎", palmas: "👏", reza: "🙏", musculo: "💪",
  ok: "👌", paz: "✌️", ligacao: "🤙", soco: "👊", vulcano: "🖖",
  aperto: "🤝", continencia: "🫡", olhos: "👀", cerebro: "🧠",
  coracao: "❤️", fogo: "🔥", estrela: "⭐", raio: "⚡", explosao: "💥",
  confete: "🎉", trofeu: "🏆", jogo: "🎮", dado: "🎲", cerveja: "🍺",
  pizza: "🍕", cafe: "☕", fone: "🎧", microfone: "🎤", foto: "📸",
  computador: "💻", celular: "📱", carro: "🚗", bomba: "💣", coroa: "👑",
  diamante: "💎", check: "✅", erro: "❌", aviso: "⚠️", sono2: "💤",
};
// O que o cursor está digitando agora? Devolve {kind, query, start}
// (start = onde o token começa) ou null.
function autocompleteContext(value, cursor) {
  const text = String(value ?? "");
  const pos = cursor == null ? text.length : Math.max(0, Math.min(cursor, text.length));
  const before = text.slice(0, pos);
  let m = before.match(/^\/([\p{L}]*)$/u);
  if (m) return { kind: "command", query: m[1].toLowerCase(), start: 0 };
  m = before.match(/(^|\s)([@#:][\p{L}\p{N}_.+-]*)$/u);
  if (!m) return null;
  const token = m[2];
  const kind = token[0] === "@" ? "mention" : token[0] === "#" ? "channel" : "emoji";
  return { kind, query: token.slice(1).toLowerCase(), start: pos - token.length };
}
function foldStartsWith(hay, query) {
  return foldText(hay).startsWith(foldText(query));
}

// --- pacote 2.3.0: jogo, chamada DM e push ---
// "há 5 min" / "há 2h10" a partir de uma duração em ms.
function formatGameDuration(ms) {
  const min = Math.max(0, Math.floor((Number(ms) || 0) / 60000));
  if (min < 1) return "agora";
  if (min < 60) return `há ${min} min`;
  const h = Math.floor(min / 60), resto = min % 60;
  return resto ? `há ${h}h${String(resto).padStart(2, "0")}` : `há ${h}h`;
}
// Rótulo de presença: jogo detectado manda; senão atividade manual;
// senão sala de voz; senão status. nowMs já no relógio do servidor.
function presenceSubLabel(u, voiceChannelName, nowMs) {
  if (u && u.game) {
    const desde = u.game_since_ms != null ? formatGameDuration(nowMs - u.game_since_ms) : "";
    return `🎮 jogando ${u.game}${desde && desde !== "agora" ? " " + desde : ""}`;
  }
  if (u && u.activity) return u.activity;
  if (voiceChannelName) return "🔊 " + voiceChannelName;
  return statusLabel(u ? u.status : "offline");
}
// Auditoria (28): estado de voz em TEXTO p/ leitor de tela — antes
// mutado/ensurdecido/câmera/tela só existiam como ícone com title,
// que o leitor de tela não anuncia. Aceita o formato do usuário
// (muted/afk_muted/...) e o do quadro (muted/afkMuted/...).
function voiceStateLabel(u) {
  if (!u) return "";
  const parts = [];
  if (u.afk_muted || u.afkMuted) parts.push("mutado no AFK");
  else if (u.speak_blocked || u.speakBlocked)
    parts.push("sem permissão de falar nesta sala");
  else if (u.server_muted || u.serverMuted) parts.push("mutado pelo dono");
  else if (u.muted || u.deafened) parts.push("microfone mutado");
  if (u.server_deafened || u.serverDeafened)
    parts.push("ensurdecido pelo dono");
  else if (u.deafened && !(u.afk_muted || u.afkMuted))
    parts.push("ensurdecido");
  if (u.camera || u.kind === "cam") parts.push("câmera ligada");
  if (u.screen || u.kind === "screen") parts.push("transmitindo a tela");
  if (u.timeout_until_ms > Date.now()) parts.push("de castigo");
  return parts.join(", ");
}
// Jogos extras digitados pela pessoa: "Nome=processo.exe" por linha ou
// vírgula; sem "=", o nome sai do próprio executável. Teto de 20.
function parseExtraGames(text) {
  const out = [];
  for (const part of String(text || "").split(/[\n,;]+/)) {
    const item = part.trim();
    if (!item) continue;
    const eq = item.lastIndexOf("="); // Etapa B (79): nome pode ter "="
    let name = eq > 0 ? item.slice(0, eq).trim() : "";
    let process = (eq > 0 ? item.slice(eq + 1) : item).trim().toLowerCase();
    if (!process) continue;
    if (!process.endsWith(".exe")) process += ".exe";
    if (!/^[a-z0-9._ -]+\.exe$/.test(process)) continue;
    if (!name) name = process.replace(/\.exe$/, "").replace(/[-_]+/g, " ");
    out.push({ name: cutText(name, 40), process });
    if (out.length >= 20) break;
  }
  return out;
}
// Chave pública VAPID (base64url) -> Uint8Array p/ pushManager.subscribe.
function urlBase64ToUint8Array(base64String) {
  const padding = "=".repeat((4 - (base64String.length % 4)) % 4);
  const base64 = (base64String + padding).replace(/-/g, "+").replace(/_/g, "/");
  const raw = atob(base64);
  const out = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out;
}
// ArrayBuffer -> base64url (chaves da inscrição de push).
function arrayBufferToBase64Url(buffer) {
  const bytes = new Uint8Array(buffer || []);
  let bin = "";
  for (const b of bytes) bin += String.fromCharCode(b);
  return btoa(bin).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

// Histórico sob demanda (leveza L1): junta o histórico que chegou do
// servidor com mensagens ao vivo que já estavam na tela, sem duplicar
// (por id) e em ordem de tempo. Reconectar não perde nem repete.
function mergeHistory(existing, incoming) {
  const byId = new Map();
  for (const m of [...(incoming || []), ...(existing || [])]) {
    if (m && m.id) byId.set(m.id, m);
  }
  const sorted = [...byId.values()].sort((a, b) =>
    (a.timestamp || 0) - (b.timestamp || 0));
  // 31: teto de memoria por conversa (igual ao historico do
  // servidor); contadores de nao-lidas vivem fora da lista e o
  // divisor NOVO se ancora no topo da janela se o marco saiu
  return trimMessageList(sorted, MESSAGE_MEMORY_MAX);
}
// Tela adaptativa por espectador (leveza L6): fator sobre o bitrate
// base conforme a conexão DAQUELA pessoa. Desce rápido quando está
// ruim, sobe devagar (2 medições boas seguidas por degrau) para não
// oscilar. Degraus: 1 -> 0,7 -> 0,45 -> 0,28.
const SCREEN_FACTOR_STEPS = [1, 0.7, 0.45, 0.28];
function nextScreenFactor(current, level, goodStreak) {
  const idx = Math.max(0, SCREEN_FACTOR_STEPS.indexOf(
    SCREEN_FACTOR_STEPS.reduce((best, s) =>
      Math.abs(s - (Number(current) || 1)) < Math.abs(best - (Number(current) || 1)) ? s : best,
      SCREEN_FACTOR_STEPS[0])));
  if (level === "bad") {
    return { factor: SCREEN_FACTOR_STEPS[Math.min(idx + 1, SCREEN_FACTOR_STEPS.length - 1)], goodStreak: 0 };
  }
  if (level === "warn") {
    return { factor: SCREEN_FACTOR_STEPS[Math.min(Math.max(idx, 1), SCREEN_FACTOR_STEPS.length - 1)], goodStreak: 0 };
  }
  if (level === "good") {
    const streak = (Number(goodStreak) || 0) + 1;
    if (streak >= 2 && idx > 0) {
      return { factor: SCREEN_FACTOR_STEPS[idx - 1], goodStreak: 0 };
    }
    return { factor: SCREEN_FACTOR_STEPS[idx], goodStreak: streak };
  }
  return { factor: SCREEN_FACTOR_STEPS[idx], goodStreak: Number(goodStreak) || 0 };
}
// Bitrate da tela para um espectador: base (preset/teto por número de
// espectadores) vezes o fator dele, com piso para não virar borrão.
function screenBitrateForPeer(baseBps, factor) {
  const base = Number(baseBps) || 0;
  if (!base) return 0;
  const f = Math.min(1, Math.max(0.1, Number(factor) || 1));
  return Math.max(Math.min(base, 250_000), Math.floor(base * f));
}

// Quadro da transmissão de tela (correção 2.4.2): a presença diz que a
// pessoa ESTÁ transmitindo mesmo antes de a trilha WebRTC chegar (ex.:
// quem voltou para a sala). Nesse caso o quadro nasce como "not"
// (prévia + botão Assistir) ou "pending" (já clicou, conectando) —
// nunca some virando só avatar, que era o beco sem saída ao voltar.
function screenCardShape({ isMe, presenceScreen, hasStream, notWatching, pending }) {
  if (hasStream) return (!isMe && notWatching) ? "not" : "video";
  if (!isMe && presenceScreen) return pending ? "pending" : "not";
  return "avatar";
}
// Barra flutuante "localhost:3000 está compartilhando uma janela.
// Parar compartilhamento / Ocultar": é do Chromium (Chrome no
// navegador, WebView2 no app de PC), desenhada FORA da página — nem
// a página nem o app conseguem removê-la por API suportada (no
// Windows o getDisplayMedia nem passa pelo handler de permissão do
// Tauri/wry: o WebView2 não tem kind de captura de tela; mexer na
// janela dela na mão já derrubou app alheio). O caminho honesto:
// "Ocultar" recolhe a barra e o parar mora no FST — o botão de tela
// vira "Parar transmissão" e o próprio quadro tem botão Parar.
// Parar pela barra também sincroniza (vtrack.onended -> stopScreen).
function screenButtonLabel({ sharing, canScreen }) {
  if (sharing) return "Parar transmissão";
  return canScreen ? "Compartilhar tela"
    : "Sem permissão de compartilhar tela nesta sala";
}
function screenBarHint() {
  return "A barrinha \"está compartilhando\" é do Chrome/WebView2 e o FST não consegue tirar ela da tela: clique em Ocultar nela p/ recolher. P/ parar, use o botão Parar no seu quadro ou o botão de tela (agora \"Parar transmissão\"); parar pela barrinha também funciona e sincroniza.";
}
// YouTube fechado localmente NÃO pode manter player vivo: só carrega/
// cria o iframe quando a pessoa quer ver e há vídeo no servidor.
function ytShouldLoadPlayer(watching, hasCurrent) {
  return !!watching && !!hasCurrent;
}
// Evento do player logo apos aplicar o estado do servidor pode ser
// eco da sincronizacao OU a pessoa clicando rapido de novo. So e eco
// se o estado do evento for o mesmo que acabamos de aplicar; se for o
// contrario (pausou e ja soltou, ou soltou e ja pausou), e a pessoa:
// vale o ultimo clique, mesmo dentro da janela anti-eco.
// playerState: 1 = tocando, 2 = pausado (YT.PlayerState).
function ytStateEventIsEcho(playerState, appliedPlaying, applyingUntil, now) {
  if (now >= applyingUntil) return false;
  if (appliedPlaying == null) return true;
  return (playerState === 1) === !!appliedPlaying;
}
// yt_ended só vale uma vez por item e fora da janela anti-eco: o
// evento que chega logo após aplicar estado/destruir o player é
// resíduo da sincronização, não o fim de verdade.
function ytEndedShouldReport({ now, applyingUntil, key, lastKey, hasPlayer }) {
  if (!hasPlayer || !key) return false;
  if (now < applyingUntil) return false;
  return key !== lastKey;
}


// --- pacote 2.5.0: reação otimista, editor, não-lidas, menções, prévia ---
// Reação com clique duplo: o estado pretendido aparece na hora e a
// trava por mensagem+emoji segura o segundo clique até o servidor
// refletir (message_updated) ou o prazo vencer.
function reactionPendingKey(messageId, emoji) {
  return String(messageId) + "\n" + String(emoji);
}
function optimisticReactions(reactions, emoji, myId, wantMine, myName = "") {
  const list = (reactions || []).map((r) => ({
    emoji: r.emoji, users: [...(r.users || [])],
    // names é paralelo a users (2.7.0); legado sem nome vira ""
    names: (r.users || []).map((_, i) => String((r.names || [])[i] || "")),
  }));
  let entry = list.find((r) => r.emoji === emoji);
  if (wantMine) {
    if (!entry) { entry = { emoji, users: [], names: [] }; list.push(entry); }
    if (!entry.users.includes(myId)) {
      entry.users.push(myId);
      entry.names.push(String(myName || ""));
    }
  } else if (entry) {
    const i = entry.users.indexOf(myId);
    if (i >= 0) { entry.users.splice(i, 1); entry.names.splice(i, 1); }
  }
  return list.filter((r) => r.users.length > 0);
}
// Editor de mensagem: Enter salva, Shift+Enter quebra linha, Esc cancela.
function editKeyAction(key, shiftKey) {
  if (key === "Enter") return shiftKey ? "newline" : "save";
  if (key === "Escape") return "cancel";
  return null;
}
// Estado de leitura por aparelho (não-lidas offline + caixa de
// menções): última mensagem vista por canal/DM + relógio/ids das
// menções já lidas. Normaliza o que vier do fstStorage.
function normalizeReadState(raw) {
  const out = { channels: {}, dms: {}, mentions_ts: null, mentions_read_ids: [] };
  if (!raw || typeof raw !== "object") return out;
  for (const kind of ["channels", "dms"]) {
    const src = raw[kind];
    if (!src || typeof src !== "object") continue;
    for (const [key, val] of Object.entries(src).slice(0, 200)) {
      if (!val || typeof val !== "object") continue;
      const id = typeof val.id === "string" ? val.id.slice(0, 64) : "";
      const ts = Number(val.ts) || 0;
      if (id || ts > 0) out[kind][cutText(String(key), 80)] = { id, ts };
    }
  }
  if (Number.isFinite(raw.mentions_ts)) out.mentions_ts = raw.mentions_ts;
  if (Array.isArray(raw.mentions_read_ids)) {
    out.mentions_read_ids = raw.mentions_read_ids
      .filter((x) => typeof x === "string").slice(-200);
  }
  return out;
}
// Avança o marcador só para frente (mensagem velha não volta o relógio).
function advanceReadMarker(markers, key, message) {
  if (!key || !message || !message.id) return false;
  const ts = Number(message.timestamp) || 0;
  const prev = markers[key];
  if (prev && prev.ts > ts) return false;
  if (prev && prev.id === message.id) return false;
  markers[key] = { id: String(message.id), ts };
  return true;
}
function mentionIsUnread(item, readState) {
  if (!item) return false;
  if ((readState.mentions_read_ids || []).includes(item.message_id)) return false;
  if (readState.mentions_ts == null) return true;
  return (Number(item.timestamp) || 0) > readState.mentions_ts;
}
function countUnreadMentions(items, readState) {
  return (items || []).filter((i) => mentionIsUnread(i, readState)).length;
}
function unreadBadgeLabel(n) {
  const v = Math.max(0, Math.floor(Number(n) || 0));
  return v > 99 ? "99+" : String(v);
}
// Cartão de prévia de link: só texto escapado, link http(s) conferido
// de novo aqui (o servidor já validou), imagem direta com
// no-referrer + lazy (não passa pelo PC do Rafael nem vaza a página).
function linkPreviewCardHtml(preview) {
  if (!preview || typeof preview !== "object") return "";
  const url = String(preview.url || "");
  if (!/^https?:\/\/[^\s"'<>]+$/i.test(url)) return "";
  const title = String(preview.title || "").trim();
  if (!title) return "";
  const domain = String(preview.domain || "").trim();
  const description = String(preview.description || "").trim();
  const image = safeMediaUrl(String(preview.image || ""), "image");
  const imgHtml = /^https:\/\/[^\s"'<>]+$/i.test(image)
    ? `<img class="link-preview-img" src="${escapeHtml(image)}" alt="" width="96" height="72" loading="lazy" decoding="async" referrerpolicy="no-referrer" data-img-remove="1">`
    : "";
  return `<a class="link-preview" href="${escapeHtml(url)}" target="_blank" rel="noopener noreferrer">
    <span class="link-preview-body">
      ${domain ? `<span class="link-preview-domain" title="${escapeHtml(domain)}">${escapeHtml(domain)}</span>` : ""}
      <span class="link-preview-title" title="${escapeHtml(title)}">${escapeHtml(title)}</span>
      ${description ? `<span class="link-preview-desc" title="${escapeHtml(description)}">${escapeHtml(description)}</span>` : ""}
    </span>${imgHtml}</a>`;
}

// --- pacote 2.6.0 ---
// Perda na direção CERTA p/ adaptar minha tela (item 35): o que o
// ESPECTADOR recebe de mim. Quem relata é o receptor, via
// remote-inbound-rtp (RTCP receiver report) ligado ao meu
// outbound-rtp de vídeo da tela (localId/trackId). A perda de
// inbound-rtp é o que EU recebo dele — não serve p/ isto.
function summarizeOutboundVideoLoss(reports, prev, screenTrackId) {
  const list = [...(reports || [])].filter(Boolean);
  const isVideo = (r) => r.kind === "video" || r.mediaType === "video";
  let outbound = list.filter((r) => r.type === "outbound-rtp" && isVideo(r));
  if (screenTrackId) {
    const mine = outbound.filter((r) => r.trackId === screenTrackId);
    if (mine.length) outbound = mine; // separa tela de câmera
  }
  const outboundIds = new Set(outbound.map((r) => r.id).filter(Boolean));
  const sent = outbound.reduce((acc, r) => acc + (Number(r.packetsSent) || 0), 0);
  let lost = 0, hasLost = false, fraction = null;
  for (const r of list) {
    if (r.type !== "remote-inbound-rtp" || !isVideo(r)) continue;
    if (r.localId && outboundIds.size && !outboundIds.has(r.localId)) continue;
    if (typeof r.packetsLost === "number") { hasLost = true; lost += r.packetsLost; }
    if (typeof r.fractionLost === "number")
      fraction = fraction === null ? r.fractionLost : Math.max(fraction, r.fractionLost);
  }
  if (!hasLost && fraction === null) return { lossPct: null, totals: null };
  let lossPct = null;
  if (hasLost) {
    let dLost = lost, dSent = sent;
    if (prev && lost >= prev.lost && sent >= prev.sent) {
      dLost = lost - prev.lost;
      dSent = sent - prev.sent;
    }
    if (dSent > 0) lossPct = Math.min(100, (dLost / dSent) * 100);
  }
  if (lossPct === null && fraction !== null)
    lossPct = Math.min(100, Math.max(0, fraction * 100));
  return { lossPct, totals: hasLost ? { lost, sent } : null };
}
// Quem recebe minha tela/câmera (item 30): tela só quem clicou
// Assistir (watching); câmera só quem está vendo o quadro na sala
// (watching_cameras — grade automática, "Parar de assistir" sai).
function wantsMyScreen(user, myId) {
  return !!(user && user.id !== myId && (user.watching || []).includes(myId));
}
function wantsMyCamera(user, myId) {
  return !!(user && user.id !== myId && (user.watching_cameras || []).includes(myId));
}
function outgoingVideoPlan({ hasScreen, hasCamera, wantsScreen, wantsCamera }) {
  return {
    screen: !!(hasScreen && wantsScreen),
    camera: !!(hasCamera && wantsCamera),
  };
}
// Listas que sinalizo ao servidor: telas que cliquei Assistir e
// câmeras cujo quadro estou vendo na sala (sem Assistir p/ câmera:
// a grade é automática; só sai quem parou de assistir ou está AFK).
function watchListsFor(users, myId, roomId, notWatchingKeys, afkMuted) {
  const keys = [...(notWatchingKeys || [])];
  const stopped = (peerId, kind) =>
    keys.some((k) => k.startsWith(peerId + ":" + kind + ":"));
  const watching = [], watchingCameras = [];
  if (!roomId || afkMuted) return { watching, watchingCameras };
  for (const u of users || []) {
    if (!u || u.id === myId || u.voice_channel !== roomId) continue;
    if (u.screen && !stopped(u.id, "screen")) watching.push(u.id);
    if (u.camera && !stopped(u.id, "cam")) watchingCameras.push(u.id);
  }
  watching.sort(); watchingCameras.sort();
  return { watching, watchingCameras };
}
// Soundboard no AFK (item 39): quem está no AFK não ouve som da sala.
function canHearSoundboard({ enabled, volume, deafened, afkMuted }) {
  return !!(enabled && Number(volume) > 0 && !deafened && !afkMuted);
}
// Aviso de eco ao compartilhar tela com áudio do sistema (item 36).
function screenEchoWarning(hasSystemAudio) {
  if (!hasSystemAudio) return "";
  return "⚠️ Áudio do sistema ligado: se a tela/janela compartilhada tiver a voz da sala (ou o som sair na caixinha), a transmissão pode capturar a voz da galera e devolver eco. Use fone ou compartilhe só a janela do jogo/vídeo.";
}
// Card de castigos do painel (item 16): o servidor manda
// active_timeouts; o nome antigo (timeouts) é só reserva.
function activeTimeoutsCount(overview) {
  if (!overview) return 0;
  const v = overview.active_timeouts ?? overview.timeouts ?? 0;
  return Math.max(0, Math.floor(Number(v) || 0));
}
// Painel admin sem apagar edição (item 15): chave estável de um campo
// editável (por id, ou por cargo/pessoa/canal — nunca só pelo índice,
// que muda quando a lista reordena) e a decisão de restaurar.
function adminEditKey(desc) {
  if (!desc) return null;
  if (desc.id) return "id:" + desc.id;
  if (desc.roleId && desc.field) return `role:${desc.roleId}:${desc.field}`;
  if (desc.roleId && desc.perm) return `role-perm:${desc.roleId}:${desc.perm}`;
  if (desc.newRolePerm) return "new-role-perm:" + desc.newRolePerm;
  if (desc.personName && desc.field) return `person:${desc.personName}:${desc.field}`;
  if (desc.channelId && desc.field) return `channel:${desc.channelId}:${desc.field}`;
  return null;
}
function adminRestoreDecision(captured, current) {
  if (!captured) return { restore: false, keepDirty: false };
  const sameValue = String(captured.value ?? "") === String(current?.value ?? "");
  const sameChecked = !!captured.checked === !!current?.checked;
  if (sameValue && sameChecked) return { restore: false, keepDirty: false };
  return { restore: true, keepDirty: true };
}
// Sessão derrubada pelo servidor (item 7): o que limpar e onde focar.
function sessionRevokedPlan(code) {
  return {
    clearSenha: code === "password_changed",
    // 2.18.0 (item 45): convite revogado limpa o codigo salvo
    // (guardado como senha FST-...), senao cada abertura falhava
    // sozinha com o codigo morto
    clearInviteSenha: code === "invite_revoked",
    clearDonoSenha: code === "owner_password_changed",
    clearPin: code === "pin_changed",
    focusId: code === "owner_password_changed" ? "dono-input"
      : code === "pin_changed" ? "pin-input" : "senha-input",
  };
}
// Celular (item 40): o que a plataforma permite e o aviso honesto.
function mobileVoiceSupport(env = {}) {
  const ua = String(env.userAgent || "");
  const isIOS = /iPhone|iPad|iPod/i.test(ua) ||
    (/Macintosh/i.test(ua) && Number(env.maxTouchPoints) > 1);
  const canShareScreen = !!env.hasDisplayMedia;
  const warnings = [];
  if (!canShareScreen)
    warnings.push("neste aparelho/navegador não dá para compartilhar a tela" +
      (isIOS ? " (Safari/iPhone não oferece isso)" : ""));
  if (isIOS)
    warnings.push("no iPhone a voz pode suspender ao bloquear a tela ou trocar de app — mantenha o FST aberto");
  return {
    isIOS, canShareScreen,
    hasWakeLock: !!env.hasWakeLock,
    hasMediaSession: !!env.hasMediaSession,
    warnings,
  };
}
function mediaSessionPlan(inVoice, muted, roomName, serverName) {
  if (!inVoice) return { playbackState: "none", title: "", artist: "" };
  return {
    playbackState: "playing",
    title: (roomName || "Voz") + (muted ? " · mutado" : ""),
    artist: serverName || "FST",
  };
}

// --- pacote 2.7.0 (chat): caixa multilinha, rolagem, DM, restore,
// quem reagiu e rascunho persistido ---
// Caixa de mensagem: Enter envia, Shift+Enter quebra linha, Esc fecha
// resposta/autocomplete. Durante composição IME (acentos CJK etc.) o
// Enter confirma a composição — nunca envia.
function composerKeyAction(key, shiftKey, isComposing) {
  if (isComposing) return null;
  if (key === "Enter") return shiftKey ? "newline" : "send";
  if (key === "Escape") return "escape";
  return null;
}
const COMPOSER_MAX_HEIGHT = 160; // ~6 linhas; acima, rola por dentro
function composerHeight(scrollHeight, maxHeight = COMPOSER_MAX_HEIGHT) {
  const v = Number(scrollHeight) || 0;
  return Math.max(0, Math.min(maxHeight, v));
}
// Perto do fim da lista? Limiar de ~120px: mensagem nova só arrasta a
// rolagem de quem já está (quase) no fim — ou de quem mandou.
function isNearBottom(metrics, threshold = 120) {
  if (!metrics) return true;
  const dist = (Number(metrics.scrollHeight) || 0) -
    (Number(metrics.scrollTop) || 0) - (Number(metrics.clientHeight) || 0);
  return dist <= threshold;
}
function shouldAutoScroll({ nearBottom, mine } = {}) {
  return !!(nearBottom || mine);
}
function newMessagesLabel(n) {
  const v = Math.max(0, Math.floor(Number(n) || 0));
  return v === 1 ? "1 nova mensagem ↓" : `${v} novas mensagens ↓`;
}
// Âncora de rolagem: mantém a mensagem visível no mesmo lugar da tela
// depois de um re-render (delta = topo dela menos topo da área).
function anchoredScrollTop(scrollTop, deltaBefore, deltaAfter) {
  return (Number(scrollTop) || 0) +
    ((Number(deltaAfter) || 0) - (Number(deltaBefore) || 0));
}
// Quem reagiu: apelidos conhecidos + legado sem nome como contagem.
function reactionWhoLabel(reaction) {
  const users = (reaction && reaction.users) || [];
  const names = (reaction && reaction.names) || [];
  if (!users.length) return "ninguém";
  const known = [];
  let legacy = 0;
  users.forEach((_, i) => {
    const name = String(names[i] || "").trim();
    if (name) known.push(name); else legacy++;
  });
  const parts = [...known];
  if (legacy) parts.push(`${legacy} pessoa(s)`);
  return parts.join(", ");
}
// Spoiler revelado sobrevive ao re-render: chave por mensagem +
// posição + conteúdo (se o texto do spoiler mudar, volta a esconder).
function spoilerKey(messageId, index, content) {
  const s = String(content ?? "");
  let h = 5381;
  for (let i = 0; i < s.length; i++) h = ((h << 5) + h + s.charCodeAt(i)) >>> 0;
  return `${messageId}\n${index}\n${h.toString(36)}:${s.length}`;
}
// DM x canal: DM tem from/to e não tem channel_id.
function isDmMessage(m) {
  return !!(m && !m.channel_id && (m.from || m.to));
}
function dmOtherNick(m, myName) {
  if (!m) return "";
  const me = String(myName || "").toLowerCase();
  return String(m.from || "").toLowerCase() === me
    ? String(m.to || "") : String(m.from || "");
}
function messageAuthorId(m) { return m ? (m.author_id || m.from_id || "") : ""; }
function messageAuthorName(m) { return m ? (m.author || m.from || "?") : "?"; }
// Rascunhos persistidos: teto de entradas/caracteres e poda de destino
// que não existe mais. Formato guardado: {v:1, drafts:{chave:{text,at}}}
// (aceita também o mapa direto e texto puro, p/ robustez).
const DRAFTS_MAX_ENTRIES = 50;
const DRAFT_MAX_CHARS = 20000; // caixa é 2000; colar/restore juntado pode passar e não pode cortar em silêncio (69)
const DRAFTS_MAX_TOTAL_CHARS = 80000;
function normalizeDrafts(raw, validKeys) {
  const src = raw && typeof raw === "object"
    ? (raw.drafts && typeof raw.drafts === "object" ? raw.drafts : raw)
    : {};
  const valid = validKeys == null ? null
    : new Set([...validKeys].map((k) => String(k)));
  const entries = [];
  for (const [key, val] of Object.entries(src)) {
    const k = cutText(String(key), 120);
    if (!k || (valid && !valid.has(k))) continue;
    const text = typeof val === "string" ? val
      : (val && typeof val.text === "string" ? val.text : "");
    if (!text.trim()) continue; // rascunho vazio não guarda
    const at = val && Number.isFinite(val.at) ? val.at : 0;
    entries.push([k, { text: cutText(text, DRAFT_MAX_CHARS), at }]);
  }
  entries.sort((a, b) => b[1].at - a[1].at); // mais recentes ficam
  const out = {};
  let total = 0;
  for (const [k, v] of entries) {
    if (Object.keys(out).length >= DRAFTS_MAX_ENTRIES) break;
    if (total + v.text.length > DRAFTS_MAX_TOTAL_CHARS) continue;
    out[k] = v;
    total += v.text.length;
  }
  return out;
}
// Erro com restore (texto recusado pelo servidor): o que fazer sem
// perder nada — devolve à caixa, junta ao que já foi digitado, guarda
// como rascunho do destino ou ignora se já postou/está guardado.
function restoreDecision({ content, currentKey, restoreKey, currentValue,
                           existingDraft, alreadyPosted } = {}) {
  const text = String(content ?? "");
  if (!text.trim()) return { action: "ignore-empty", text: "" };
  if (alreadyPosted) return { action: "ignore-posted", text };
  const join = (base) => String(base).replace(/\n+$/, "") + "\n" + text;
  if (currentKey === restoreKey) {
    const cur = String(currentValue ?? "");
    if (!cur.trim() || cur === text) return { action: "fill-current", text };
    if (cur.includes(text)) return { action: "already-current", text: cur };
    return { action: "merge-current", text: join(cur) };
  }
  const draft = String(existingDraft ?? "");
  if (!draft.trim()) return { action: "save-draft", text };
  if (draft.includes(text)) return { action: "already-draft", text: draft };
  return { action: "merge-draft", text: join(draft) };
}

// 2.16.0 (item 15): restore p/ canal que sumiu (apagado/virou
// privado) não pode virar rascunho de um destino morto — volta
// p/ a caixa atual, visível. DM e canal conhecido: destino dele.
function restoreDestPlan({ kind, channelKnown, currentKey, restoreKey } = {}) {
  if (kind === "channel" && !channelKnown)
    return { key: currentKey, deadChannel: true };
  return { key: restoreKey, deadChannel: false };
}
// 2.16.0 (item 17): onde o tooltip ancora p/ não cortar — borda
// esquerda/direita da janela e, embaixo, janela OU lista rolável
// (botão no fim da lista de canais/membros: tooltip p/ cima).
function tooltipPlacement({ left, right, top, bottom, viewWidth,
                            viewHeight, clipTop, clipBottom } = {}) {
  const tipH = 44; // altura aproximada da pílula + respiro
  const belowLimit = Math.min(
    Number.isFinite(viewHeight) ? viewHeight : Infinity,
    Number.isFinite(clipBottom) ? clipBottom : Infinity);
  const aboveLimit = Math.max(0,
    Number.isFinite(clipTop) ? clipTop : 0);
  const roomBelow = belowLimit - bottom;
  const roomAbove = top - aboveLimit;
  return {
    left: left < 90,
    right: viewWidth - right < 90 && left >= 90,
    above: roomBelow < tipH && roomAbove >= roomBelow,
  };
}

// --- pacote 2.7.0 (social): resposta avisa, silêncio, offline/DMs ---
// Responder avisa o autor (item 26): citação com author_id igual ao
// meu user_id; citação antiga sem author_id vale pelo apelido.
// Citação de mensagem do sistema nunca avisa ninguém.
function replyTargetsMe(replyTo, myName, myUserId) {
  if (!replyTo || typeof replyTo !== "object") return false;
  const authorId = String(replyTo.author_id || "");
  const author = String(replyTo.author || "").trim().toLowerCase();
  if (authorId === "fst-system" || authorId === "fst-bot") return false;
  if (!authorId && (author === "sistema" || author === "fst bot"))
    return false;
  if (authorId) return !!myUserId && authorId === String(myUserId);
  const me = String(myName || "").trim().toLowerCase();
  return !!me && author === me;
}
// Como esta mensagem de canal me chama: "reply" (responderam uma
// mensagem minha), "mention" (@apelido), "everyone" (@todos) ou
// "role" (@meu-cargo) — ou null. Prioridade igual à do servidor
// (reply > mention > everyone > role), uma vez só: contador/caixa/
// toast não duplicam. @cargo só chama quem TEM o cargo (myRoleId).
// Mensagem minha (inclusive @todos meu) nunca me chama.
function messageCallKind(m, myName, myUserId, myRoleId) {
  if (!m) return null;
  const authorId = String(m.author_id || m.from_id || "");
  if (authorId && myUserId && authorId === String(myUserId)) return null;
  if (!authorId) {
    const author = String(m.author || m.from || "").trim().toLowerCase();
    const me = String(myName || "").trim().toLowerCase();
    if (me && author === me) return null; // legado sem id, apelido meu
  }
  if (replyTargetsMe(m.reply_to, myName, myUserId)) return "reply";
  if (mentionsName(m.content, myName)) return "mention";
  if (m.mention_everyone) return "everyone";
  if (myRoleId && Array.isArray(m.mention_role_ids) &&
      m.mention_role_ids.includes(myRoleId)) return "role";
  return null;
}
// Silêncio (item 28): preferências sincronizadas com o servidor
// (welcome/notify_prefs são a fonte; mudança local manda o estado
// completo em set_notify_prefs). Normaliza igual ao servidor:
// ids curtos sem espaço/controle, apelidos sem caixa duplicada,
// tetos 100/100/200, silenciado vence só-menções e ninguém silencia
// a si mesmo. Listas ordenadas p/ comparar estados sem loop.
const NOTIFY_MAX_CHANNELS = 100;
const NOTIFY_MAX_USERS = 200;
function normalizeNotifyPrefs(raw, myName) {
  const src = raw && typeof raw === "object" ? raw : {};
  const cleanChannels = (list) => {
    const out = [];
    for (const item of Array.isArray(list) ? list : []) {
      const id = String(item ?? "").trim();
      if (!id || id.length > 64 || /[\s\u0000-\u001f\u007f]/.test(id))
        continue;
      if (!out.includes(id)) out.push(id);
      if (out.length >= NOTIFY_MAX_CHANNELS) break;
    }
    return out.sort();
  };
  const me = String(myName || "").trim().toLowerCase();
  const users = [];
  for (const item of Array.isArray(src.muted_users) ? src.muted_users : []) {
    const name = [...String(item ?? "").replace(/[\u0000-\u001f\u007f]/g, "")]
      .slice(0, 32).join("").trim();
    if (!name || name.toLowerCase() === me) continue; // eu, nunca
    if (!users.some((u) => u.toLowerCase() === name.toLowerCase()))
      users.push(name);
    if (users.length >= NOTIFY_MAX_USERS) break;
  }
  users.sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
  const muted = cleanChannels(src.muted_channels);
  const mentionsOnly = cleanChannels(src.mentions_only_channels)
    .filter((id) => !muted.includes(id)); // silenciado vence
  return { muted_channels: muted, mentions_only_channels: mentionsOnly,
           muted_users: users };
}
function notifyPrefsEqual(a, b) {
  const canon = (prefs) => {
    const p = normalizeNotifyPrefs(prefs);
    p.muted_users = p.muted_users.map((u) => u.toLowerCase());
    return JSON.stringify(p);
  };
  return canon(a) === canon(b);
}
function channelNotifyMode(prefs, channelId) {
  const p = normalizeNotifyPrefs(prefs);
  if (p.muted_channels.includes(channelId)) return "muted";
  if (p.mentions_only_channels.includes(channelId)) return "mentions";
  return "all";
}
function isUserMuted(prefs, name) {
  const key = String(name || "").trim().toLowerCase();
  if (!key) return false;
  return normalizeNotifyPrefs(prefs).muted_users
    .some((u) => u.toLowerCase() === key);
}
// Novo estado com o modo do canal (imutável): "muted" | "mentions" |
// "all" — sair de uma lista tira da outra.
function withChannelNotifyMode(prefs, channelId, mode) {
  const original = normalizeNotifyPrefs(prefs);
  const p = normalizeNotifyPrefs(prefs);
  const id = String(channelId || "").trim();
  if (!id) return p;
  p.muted_channels = p.muted_channels.filter((c) => c !== id);
  p.mentions_only_channels =
    p.mentions_only_channels.filter((c) => c !== id);
  // no teto, recusa em vez de expulsar outro canal da lista
  if (mode === "muted" && p.muted_channels.length >= NOTIFY_MAX_CHANNELS)
    return original;
  if (mode === "mentions" &&
      p.mentions_only_channels.length >= NOTIFY_MAX_CHANNELS)
    return original;
  if (mode === "muted") p.muted_channels.push(id);
  else if (mode === "mentions") p.mentions_only_channels.push(id);
  return normalizeNotifyPrefs(p);
}
// Silenciar/dessilenciar pessoa (imutável). A si mesmo, nada muda.
function withToggledMutedUser(prefs, name, myName) {
  const p = normalizeNotifyPrefs(prefs, myName);
  const nick = String(name || "").trim();
  if (!nick || nick.toLowerCase() ===
      String(myName || "").trim().toLowerCase()) return p;
  if (isUserMuted(p, nick))
    p.muted_users = p.muted_users
      .filter((u) => u.toLowerCase() !== nick.toLowerCase());
  else if (p.muted_users.length >= NOTIFY_MAX_USERS)
    return p; // no teto, recusa em vez de expulsar outra pessoa
  else
    p.muted_users.push(nick);
  return normalizeNotifyPrefs(p, myName);
}
// Pode avisar (som/toast/notificação)? Pessoa silenciada nunca
// (canal, DM, menção dela idem); canal silenciado nunca, nem
// menção/resposta; só-menções só avisa o direto (menção/resposta).
// channelId null = DM. Contadores não passam por aqui: continuam.
function notifyDecision({ prefs, channelId, author, direct } = {}) {
  const p = normalizeNotifyPrefs(prefs);
  if (isUserMuted(p, author)) return { alert: false, reason: "user-muted" };
  if (channelId) {
    const mode = channelNotifyMode(p, channelId);
    if (mode === "muted") return { alert: false, reason: "channel-muted" };
    if (mode === "mentions" && !direct)
      return { alert: false, reason: "mentions-only" };
  }
  return { alert: true, reason: "ok" };
}
// Membros conhecidos/offline (item 29): sem duplicar por apelido
// (vale o last_seen_at maior), recentes primeiro.
function normalizeKnownMembers(raw) {
  const byKey = new Map();
  for (const item of Array.isArray(raw) ? raw : []) {
    if (!item || typeof item !== "object") continue;
    const name = cutText(String(item.name || "").trim(), 64);
    if (!name) continue;
    const ts = Math.max(0, Math.floor(Number(item.last_seen_at) || 0));
    const key = name.toLowerCase();
    const prev = byKey.get(key);
    if (!prev || ts >= prev.last_seen_at)
      byKey.set(key, { name, last_seen_at: ts });
  }
  return [...byKey.values()]
    .sort((a, b) => b.last_seen_at - a.last_seen_at ||
      a.name.toLowerCase().localeCompare(b.name.toLowerCase()))
    .slice(0, 500);
}
// Seção Offline: conhecidos que não estão online, sem eu mesmo.
function offlineMembers(known, onlineNames, myName) {
  const online = new Set((onlineNames || [])
    .map((n) => String(n || "").trim().toLowerCase()));
  const me = String(myName || "").trim().toLowerCase();
  return normalizeKnownMembers(known)
    .filter((m) => !online.has(m.name.toLowerCase()) &&
      m.name.toLowerCase() !== me);
}
// Horário relativo curto p/ lista de DMs e "visto por último".
function relativeTimeLabel(ts, nowMs) {
  const t = Number(ts) || 0;
  if (!t || !Number.isFinite(t)) return "";
  const diff = Math.max(0, (Number(nowMs) || 0) - t);
  const min = Math.floor(diff / 60000);
  if (min < 1) return "agora";
  if (min < 60) return `há ${min} min`;
  const hours = Math.floor(min / 60);
  if (hours < 24) return `há ${hours}h`;
  const days = Math.floor(hours / 24);
  if (days === 1) return "ontem";
  if (days < 7) return `há ${days} dias`;
  const d = new Date(t);
  const dd = String(d.getDate()).padStart(2, "0");
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const now = new Date(Number(nowMs) || Date.now());
  return d.getFullYear() === now.getFullYear()
    ? `${dd}/${mm}` : `${dd}/${mm}/${d.getFullYear()}`;
}
function lastSeenLabel(ts, nowMs) {
  const rel = relativeTimeLabel(ts, nowMs);
  if (!rel) return "";
  if (rel === "agora") return "visto por último agora";
  if (rel.startsWith("há") || rel === "ontem")
    return "visto por último " + rel;
  return "visto por último em " + rel;
}
// Lista de DMs (item 29): resumo do servidor (dm_summaries) fundido
// com as conversas já carregadas neste aparelho — vale a última
// mensagem mais recente de cada conversa, recentes primeiro.
function normalizeDmSummaries(raw) {
  const byKey = new Map();
  for (const item of Array.isArray(raw) ? raw : []) {
    if (!item || typeof item !== "object") continue;
    const nick = cutText(String(item.nick || "").trim(), 64);
    if (!nick) continue;
    const entry = {
      nick,
      last_content: cutText(String(item.last_content || ""), 300),
      last_timestamp: Math.max(0, Math.floor(Number(item.last_timestamp) || 0)),
      last_from: cutText(String(item.last_from || "").trim(), 64),
    };
    const key = nick.toLowerCase();
    const prev = byKey.get(key);
    if (!prev || entry.last_timestamp >= prev.last_timestamp)
      byKey.set(key, entry);
  }
  return [...byKey.values()]
    .sort((a, b) => b.last_timestamp - a.last_timestamp ||
      a.nick.toLowerCase().localeCompare(b.nick.toLowerCase()))
    .slice(0, 500);
}
function dmSummaryFromMessages(nick, messages) {
  const list = Array.isArray(messages) ? messages : [];
  const last = list[list.length - 1];
  if (!last) return { nick, last_content: "", last_timestamp: 0, last_from: "" };
  const content = String(last.content || "") ||
    (last.attachment ? `[anexo: ${last.attachment.name || "arquivo"}]` : "");
  return {
    nick,
    last_content: cutText(content, 300),
    last_timestamp: Math.max(0, Math.floor(Number(last.timestamp) || 0)),
    last_from: String(last.from || "").trim(),
  };
}
function mergeDmSummaries(summaries, loadedDms, myName) {
  const me = String(myName || "").trim().toLowerCase();
  const byKey = new Map();
  for (const s of normalizeDmSummaries(summaries))
    byKey.set(s.nick.toLowerCase(), s);
  for (const [nick, messages] of Object.entries(loadedDms || {})) {
    const name = String(nick || "").trim();
    if (!name) continue;
    const candidate = dmSummaryFromMessages(name, messages);
    const key = name.toLowerCase();
    const prev = byKey.get(key);
    // carregada vence no empate (edição/apagada já refletida aqui)
    if (!prev || candidate.last_timestamp >= prev.last_timestamp)
      byKey.set(key, candidate);
  }
  return [...byKey.values()]
    .filter((s) => s.nick.toLowerCase() !== me)
    .sort((a, b) => b.last_timestamp - a.last_timestamp ||
      a.nick.toLowerCase().localeCompare(b.nick.toLowerCase()));
}
function dmPreviewLabel(summary, myName) {
  const text = spoilerSafeText((summary && summary.last_content) || "")
    .replace(/\s+/g, " ").trim();
  if (!text) return "Sem mensagens ainda";
  const short = text.length > 90 ? cutText(text, 89).trimEnd() + "…" : text;
  const from = String((summary && summary.last_from) || "").trim().toLowerCase();
  const me = String(myName || "").trim().toLowerCase();
  return from && me && from === me ? "Você: " + short : short;
}
// Conversas fechadas neste aparelho (item 29): por apelido meu (trocar
// de apelido não esconde as conversas do outro), lista de apelidos
// em minúsculas, teto por dono e de donos guardados.
const CLOSED_DMS_MAX_PER_OWNER = 200;
const CLOSED_DMS_MAX_OWNERS = 10;
function normalizeClosedDms(raw) {
  const out = {};
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return out;
  for (const [owner, list] of Object.entries(raw)) {
    const ownerKey = cutText(String(owner || "").trim().toLowerCase(), 64);
    if (!ownerKey || !Array.isArray(list)) continue;
    const nicks = [];
    for (const item of list) {
      const nick = cutText(String(item ?? "").trim().toLowerCase(), 64);
      if (nick && nick !== ownerKey && !nicks.includes(nick))
        nicks.push(nick);
    }
    if (nicks.length)
      out[ownerKey] = nicks.slice(-CLOSED_DMS_MAX_PER_OWNER);
  }
  const owners = Object.keys(out);
  for (const owner of owners.slice(0,
      Math.max(0, owners.length - CLOSED_DMS_MAX_OWNERS)))
    delete out[owner]; // donos mais antigos saem primeiro
  return out;
}
function closedDmsFor(closedMap, myName) {
  const map = normalizeClosedDms(closedMap);
  return map[String(myName || "").trim().toLowerCase()] || [];
}
function withClosedDm(closedMap, myName, nick, closed) {
  const map = normalizeClosedDms(closedMap);
  const owner = String(myName || "").trim().toLowerCase();
  const key = String(nick || "").trim().toLowerCase();
  if (!owner || !key || key === owner) return map;
  const list = (map[owner] || []).filter((n) => n !== key);
  if (closed) list.push(key);
  if (list.length) map[owner] = list; else delete map[owner];
  return normalizeClosedDms(map);
}
// Aviso de troca de apelido (item 29): identidade é o apelido, então
// trocar começa como pessoa nova. "" = sem troca (vazio ou só caixa).
function nickChangeWarning(oldNick, newNick) {
  const oldName = String(oldNick || "").trim();
  const newName = String(newNick || "").trim();
  if (!oldName || !newName ||
      oldName.toLowerCase() === newName.toLowerCase()) return "";
  return `Trocar de apelido de "${oldName}" para "${newName}"?\n\n` +
    `No FST a identidade é o apelido: "${newName}" começa como pessoa nova. ` +
    `Fica tudo no apelido antigo "${oldName}":\n` +
    `• perfil (foto, banner, bio e status)\n` +
    `• cargo e permissões\n` +
    `• conversas diretas (DMs) e mensagens fixadas nelas\n` +
    `• código pessoal\n` +
    `• silêncios de canais e pessoas\n\n` +
    `Nada disso é apagado: voltar para "${oldName}" depois recupera ` +
    `o que ficou nele (se ninguém mais usar esse apelido).`;
}

// --- pacote 2.8.0 (servidor/funções): YouTube, @todos/@cargo,
// volume de transmissão + ducking, limite/bitrate/permissões de
// canal, convites e diagnóstico de voz ---
// Parar o YouTube (⏹) só pede confirmação quando há fila ou o vídeo
// foi colocado por outra pessoa (item 37): parar o próprio vídeo sem
// fila é gesto comum e confirmar sempre só irrita; com fila ou vídeo
// alheio, parar apaga o que os outros iam ver — aí confirma.
function ytStopNeedsConfirm(current, queue, myName) {
  if (Array.isArray(queue) && queue.length) return true;
  if (!current) return false;
  const mine = String(myName || "").trim().toLowerCase();
  return String(current.added_by || "").trim().toLowerCase() !== mine;
}
// Rótulo de um item do YouTube: título do servidor quando houver,
// senão o video_id (item 37).
function ytItemLabel(item) {
  if (!item) return "";
  return String(item.title || "").trim() || String(item.video_id || "");
}
// Erro do player que pula sozinho (item 37): 101/150 = dono bloqueou
// a incorporação; 100 = vídeo removido/privado. Outros erros (ex.: 2
// parâmetro inválido, 5 HTML5) não pulam: podem ser passageiros.
function ytErrorShouldSkip(code) {
  return code === 100 || code === 101 || code === 150;
}
// Menção em massa no texto (item 48), espelho do servidor: token
// único após o @, fronteira que não cola palavra nem e-mail, sem
// caixa/acento. Cargo com espaço casa sem espaços ("Mod Chefe" =
// @ModChefe). Etapa B (24): hífen/ponto/+ fazem parte do token
// ("Mod-Chefe", "Mod.Chefe", "Mod+Chefe") — o autocomplete já
// oferecia esses cargos e a detecção truncava no símbolo, então
// nunca chamavam. Pontuação final de frase ("@Mod-Chefe.") é
// aparada progressivamente até casar (ou não). Devolve ids E nomes.
function roleMentionToken(name) {
  return String(name || "").replace(/\s+/g, "");
}
function detectMassMentionsClient(content, roles) {
  const text = String(content ?? "");
  const byToken = new Map();
  for (const role of roles || []) {
    if (!role || !role.id) continue;
    const key = foldText(roleMentionToken(role.name));
    if (key && !byToken.has(key)) byToken.set(key, role);
  }
  let everyone = false;
  const roleIds = [], roleNames = [];
  const re = /@([\p{L}\p{N}_.+\-]+)/gu;
  let m;
  while ((m = re.exec(text)) !== null) {
    const prev = m.index > 0 ? text[m.index - 1] : "";
    if (/[\p{L}\p{N}_.]/u.test(prev)) continue; // e-mail/palavra colada
    // tenta o token inteiro e apara pontuação final ("@cargo." da
    // frase) até casar um cargo/@todos ou acabar o token
    let raw = m[1];
    while (raw) {
      const token = foldText(raw);
      const role = byToken.get(token);
      if (token === "todos" || token === "everyone" || token === "here" || role) {
        if (token === "todos" || token === "everyone" || token === "here")
          everyone = true;
        if (role && !roleIds.includes(role.id)) {
          roleIds.push(role.id);
          roleNames.push(role.name);
        }
        break;
      }
      if (!/[.+\-]$/.test(raw)) break;
      raw = raw.slice(0, -1);
    }
  }
  return { everyone, roleIds, roleNames };
}
function massMentionConfirmText(det) {
  const parts = [];
  if (det && det.everyone) parts.push("todo mundo (@todos)");
  for (const name of (det && det.roleNames) || [])
    parts.push(`o cargo ${name}`);
  if (!parts.length) return "";
  return `📣 Isso vai avisar ${parts.join(" e ")}. Enviar assim mesmo?`;
}
// Edição: só pede confirmação se a massa é NOVA (igual ao servidor).
function massMentionIsNewClient(oldEveryone, oldRoleIds, det) {
  if (!det) return false;
  if (det.everyone && !oldEveryone) return true;
  const old = Array.isArray(oldRoleIds) ? oldRoleIds : [];
  return (det.roleIds || []).some((id) => !old.includes(id));
}
// Ducking (item 49): abaixa tela/YouTube enquanto alguém fala.
// Padrão LIGADO suave (intensidade 50% = metade do volume): quem
// está na sala de voz quer ouvir a conversa por cima do vídeo; dá
// para desligar/ajustar nas configurações. Volta ao normal só
// ~0,5s depois do silêncio (não bombeia entre palavras). A voz de
// ninguém é abaixada — só transmissão e YouTube.
const DUCKING_HOLD_MS = 500;
function duckingTargetFactor({ enabled, intensityPct, someoneSpeaking,
                               lastSpokeAt, now } = {}) {
  if (!enabled) return 1;
  const intensity = Math.min(90, Math.max(0, Number(intensityPct) || 0));
  if (!intensity) return 1;
  const speaking = !!someoneSpeaking ||
    (lastSpokeAt && (Number(now) || 0) - lastSpokeAt < DUCKING_HOLD_MS);
  return speaking ? 1 - intensity / 100 : 1;
}
// Passo da transição suave do ducking: aproxima o fator atual do
// alvo sem salto (chamado a cada ~50ms por quem anima).
function duckingStepFactor(current, target) {
  // Etapa B (79): NaN não pode grudar o fator p/ sempre — alvo
  // inválido vira 1 (sem ducking) e atual inválido salta p/ o alvo.
  const tgtRaw = Number(target ?? 1);
  const tgt = Number.isFinite(tgtRaw)
    ? Math.min(1, Math.max(0, tgtRaw)) : 1;
  const curRaw = Number(current ?? 1);
  if (!Number.isFinite(curRaw)) return tgt;
  const cur = Math.min(1, Math.max(0, curRaw));
  if (Math.abs(cur - tgt) < 0.02) return tgt;
  return cur + (tgt - cur) * 0.35;
}
// Permissão por canal (item 56): lista vazia/ausente = todo mundo;
// com cargos, só quem tem um deles; dono sempre pode (moderador não
// é isento — o cargo dele precisa estar na lista, igual ao servidor).
function roleListAllowsClient(roleIds, myRoleId, isOwner) {
  if (isOwner) return true;
  if (!Array.isArray(roleIds) || !roleIds.length) return true;
  return !!myRoleId && roleIds.includes(myRoleId);
}
function channelPermAllows(channel, kind, myRoleId, isOwner) {
  if (!channel) return true;
  const key = kind === "attach" ? "attach_role_ids"
    : kind === "screen" ? "screen_role_ids" : "speak_role_ids";
  return roleListAllowsClient(channel[key], myRoleId, isOwner);
}
// Ocupação da sala de voz (item 54): "3/5" com limite; sem limite,
// só a contagem quando há gente ("" = nada a mostrar).
function voiceOccupancyLabel(count, limit) {
  const n = Math.max(0, Math.floor(Number(count) || 0));
  const lim = Math.floor(Number(limit) || 0);
  if (lim > 0) return `${n}/${lim}`;
  return n ? String(n) : "";
}
function voiceRoomIsFull(count, limit) {
  const lim = Math.floor(Number(limit) || 0);
  return lim > 0 && Math.max(0, Math.floor(Number(count) || 0)) >= lim;
}
// Bitrate do canal (item 54): teto por envio em bps; 0/ausente = sem
// teto do canal. Vale o MENOR entre o teto existente (preset/por
// espectador/configuração) e o do canal.
function channelBitrateCapBps(channel) {
  const kbps = Math.floor(Number(channel && channel.bitrate_kbps) || 0);
  return kbps > 0 ? kbps * 1000 : 0;
}
function cappedBitrateBps(baseBps, capBps) {
  const base = Math.max(0, Math.floor(Number(baseBps) || 0));
  const cap = Math.max(0, Math.floor(Number(capBps) || 0));
  if (!cap) return base;
  return base ? Math.min(base, cap) : cap;
}
// Convites (item 55): estado p/ a lista do painel. A ordem importa:
// revogado/expirado/esgotado vencem o "active" que veio do servidor
// (ele pode estar velho se a lista ficou aberta).
function inviteStatus(invite, nowMs) {
  const inv = invite || {};
  const now = Number(nowMs) || 0;
  if (inv.revoked) return { key: "revoked", label: "revogado" };
  if (inv.expires_at && inv.expires_at <= now)
    return { key: "expired", label: "expirado" };
  if (inv.max_uses && (inv.uses || 0) >= inv.max_uses)
    return { key: "exhausted", label: "esgotado" };
  return { key: "active", label: "ativo" };
}
function inviteUsesLabel(invite) {
  const inv = invite || {};
  const uses = Math.max(0, Math.floor(Number(inv.uses) || 0));
  const max = Math.floor(Number(inv.max_uses) || 0);
  return max > 0 ? `${uses}/${max} uso(s)` : `${uses} uso(s) · ilimitado`;
}
// Diagnóstico (item 86): resume o RTCStatsReport de um peer — par de
// candidatos escolhido (direto x relay), codecs, perda/jitter/RTT de
// entrada. Defensivo: relatório parcial vira nulls, nunca quebra.
function summarizePeerDiag(reports) {
  const byId = new Map();
  for (const r of reports || []) if (r && r.id) byId.set(r.id, r);
  const out = {
    candidatePair: null, localCandidateType: null,
    remoteCandidateType: null, protocol: null, relay: false,
    rttMs: null, jitterMs: null, lossPct: null,
    audioCodec: null, videoCodec: null,
    audioPackets: null, videoPackets: null,
  };
  let lost = 0, received = 0, hasLoss = false;
  for (const r of reports || []) {
    if (!r) continue;
    if (r.type === "candidate-pair" &&
        (r.nominated || r.state === "succeeded")) {
      const local = byId.get(r.localCandidateId);
      const remote = byId.get(r.remoteCandidateId);
      out.candidatePair = r.state || "succeeded";
      out.localCandidateType = (local && local.candidateType) || null;
      out.remoteCandidateType = (remote && remote.candidateType) || null;
      out.protocol = (local && local.protocol) ||
        (remote && remote.protocol) || null;
      out.relay = out.localCandidateType === "relay" ||
        out.remoteCandidateType === "relay";
      if (typeof r.currentRoundTripTime === "number")
        out.rttMs = r.currentRoundTripTime * 1000;
    } else if (r.type === "inbound-rtp") {
      const codec = byId.get(r.codecId);
      const mime = codec && codec.mimeType ? String(codec.mimeType) : null;
      if (typeof r.jitter === "number")
        out.jitterMs = Math.max(out.jitterMs || 0, r.jitter * 1000);
      if (typeof r.packetsReceived === "number") {
        hasLoss = true;
        received += r.packetsReceived;
        lost += r.packetsLost || 0;
      }
      if (r.kind === "audio" || r.mediaType === "audio") {
        if (mime) out.audioCodec = mime;
        if (typeof r.packetsReceived === "number")
          out.audioPackets = r.packetsReceived;
      } else if (r.kind === "video" || r.mediaType === "video") {
        if (mime) out.videoCodec = mime;
        if (typeof r.packetsReceived === "number")
          out.videoPackets = r.packetsReceived;
      }
    } else if (r.type === "remote-inbound-rtp" &&
        typeof r.roundTripTime === "number" && out.rttMs === null) {
      out.rttMs = r.roundTripTime * 1000;
    }
  }
  if (hasLoss && lost + received > 0)
    out.lossPct = (lost / (lost + received)) * 100;
  return out;
}
// Motivo provável de não ouvir a pessoa, em português simples
// (item 86). A ordem é do mais certo/óbvio para o mais vago.
function diagReason(d = {}) {
  if (d.speakBlocked)
    return "Ele(a) está sem permissão de falar nesta sala — ninguém ouve a voz dele(a) aqui.";
  if (d.serverMuted)
    return "Ele(a) foi mutado(a) pelo dono — ninguém ouve até o dono liberar.";
  if (d.timeout)
    return "Ele(a) está de castigo — ninguém ouve até o prazo acabar.";
  if (d.afkMuted)
    return "Ele(a) está na sala AFK, totalmente mutado(a).";
  if (d.muted)
    return "Ele(a) está com o microfone mutado.";
  if (d.myDeafened)
    return "Você está ensurdecido(a) — não ouve ninguém da sala.";
  if (d.myAfkMuted)
    return "Você está no AFK, totalmente mutado(a) — volte para outra sala para ouvir.";
  if (Number(d.myVolumePct) === 0)
    return "Seu volume dele(a) está em 0% neste aparelho — suba o slider no quadro dele(a).";
  if (!d.hasPeer)
    return "Ainda não há conexão de voz com ele(a) neste aparelho (vocês precisam estar na mesma sala).";
  if (d.iceState === "failed" || d.iceState === "disconnected" ||
      d.connectionState === "failed" || d.connectionState === "disconnected")
    return "A conexão direta com ele(a) caiu ou não fechou (internet fechada/CGNAT de um dos lados). O FST tenta reconectar e recriar a conexão sozinho algumas vezes; se continuar, sair e entrar de novo na voz costuma resolver.";
  if (d.relay && d.lossPct != null && d.lossPct >= 5)
    return "A conexão com ele(a) está via relay (servidor intermediário) com perda alta — a voz corta ou some.";
  if (d.lossPct != null && d.lossPct >= 5)
    return "Perda de pacotes alta na conexão com ele(a) — a voz corta ou some.";
  if (d.rttMs != null && d.rttMs >= 300)
    return "Ping muito alto com ele(a) — a voz chega atrasada e picotada.";
  if (d.micTrackState === "missing")
    return "A trilha de microfone dele(a) ainda não chegou aqui — espere alguns segundos ou peça para ele(a) sair e entrar na voz.";
  if (d.micTrackState === "muted")
    return "A trilha de microfone dele(a) está muda no momento (ele(a) pode estar sem falar, ou o microfone dele(a) parou de enviar).";
  return "Parece tudo certo por aqui — se ele(a) falar e você não ouvir, confira o volume dele(a) e a saída de áudio nas configurações.";
}


// --- visual 2.9.0: cor de nome legível, agrupamento, emoji jumbo ---
// Ajusta a luminosidade da cor do cargo até legível no tema: tema
// escuro clareia (alvo L>=62%), tema claro escurece (alvo L<=38%),
// preservando o matiz. Aceita #rgb/#rrggbb; inválida vira cor
// neutra segura (pós-2.23.0 item 36: antes voltava como veio e
// uma cor fora do padrão injetava CSS no style do admin).
function readableNameColor(color, lightTheme, bgLumOverride) {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(String(color || "").trim());
  if (!m) return lightTheme ? "hsl(0 0% 32%)" : "hsl(0 0% 78%)";
  let hex = m[1];
  if (hex.length === 3) hex = hex.split("").map((c) => c + c).join("");
  const r = parseInt(hex.slice(0, 2), 16) / 255;
  const g = parseInt(hex.slice(2, 4), 16) / 255;
  const b = parseInt(hex.slice(4, 6), 16) / 255;
  const max = Math.max(r, g, b), min = Math.min(r, g, b);
  let h = 0, s = 0;
  const l0 = (max + min) / 2;
  if (max !== min) {
    const d = max - min;
    s = l0 > 0.5 ? d / (2 - max - min) : d / (max + min);
    if (max === r) h = ((g - b) / d + (g < b ? 6 : 0)) * 60;
    else if (max === g) h = ((b - r) / d + 2) * 60;
    else h = ((r - g) / d + 4) * 60;
  }
  const target = lightTheme ? 0.38 : 0.68;
  let l = lightTheme ? Math.min(l0, target) : Math.max(l0, target);
  const sat = Math.max(s, 0.45);
  // Etapa A (14): luminosidade fixa nao basta — amarelo a 38% no
  // tema claro e azul/roxo a 68% no escuro ficavam abaixo de 4,5:1.
  // Ajusta a luminosidade (preservando o matiz) ate o contraste
  // contra o fundo tipico do tema passar de 4,5:1.
  const lum = (hh, ss, ll) => {
    const c = (1 - Math.abs(2 * ll - 1)) * ss;
    const x = c * (1 - Math.abs(((hh / 60) % 2) - 1));
    const m = ll - c / 2;
    const rgb = hh < 60 ? [c, x, 0] : hh < 120 ? [x, c, 0] :
      hh < 180 ? [0, c, x] : hh < 240 ? [0, x, c] :
      hh < 300 ? [x, 0, c] : [c, 0, x];
    const lin = (v) => { const u = v + m;
      return u <= 0.03928 ? u / 12.92 : Math.pow((u + 0.055) / 1.055, 2.4); };
    return 0.2126 * lin(rgb[0]) + 0.7152 * lin(rgb[1]) +
      0.0722 * lin(rgb[2]);
  };
  // 2.20.0 (1): fundo informado é o PIOR da família do tema
  // (degradê/linha ativa); sem ele, o típico de antes.
  const bgLum = Number.isFinite(bgLumOverride)
    ? Math.min(1, Math.max(0, bgLumOverride))
    : lightTheme ? 0.88 : 0.012;
  const contrast = (ll) => contrastWithLuminance(lum(h, sat, ll), bgLum);
  for (let i = 0; i < 60 && contrast(l) < 4.5; i++)
    l = lightTheme ? Math.max(0.05, l - 0.01) : Math.min(0.95, l + 0.01);
  return `hsl(${Math.round(h)} ${Math.round(sat * 100)}% ${Math.round(l * 100)}%)`;
}
// Agrupar com a anterior: mesmo autor, sem sistema/resposta, mesmo
// dia e até 7 minutos depois (padrão Discord).
function shouldGroupMessage(prev, cur) {
  if (!prev || !cur || prev.system || cur.system) return false;
  if (cur.reply_to) return false;
  const pa = prev.author_id || prev.from || prev.author;
  const ca = cur.author_id || cur.from || cur.author;
  if (!pa || pa !== ca) return false;
  const dt = (cur.timestamp || 0) - (prev.timestamp || 0);
  if (dt < 0 || dt > 7 * 60 * 1000) return false;
  return new Date(prev.timestamp).toDateString() ===
    new Date(cur.timestamp).toDateString();
}
function sameMessageDay(a, b) {
  return new Date(a || 0).toDateString() === new Date(b || 0).toDateString();
}
// Mensagem só de emojis (até 27, sem texto) vira jumbo.
function isJumboEmoji(content) {
  const s = String(content || "").trim();
  if (!s || s.length > 200) return false;
  if (/[\p{L}\p{N}]/u.test(s)) return false;
  const parts = s.split(/\s+/).filter(Boolean);
  if (!parts.length || parts.length > 27) return false;
  return parts.every((part) =>
    /^(\p{Extended_Pictographic}|\p{Emoji_Presentation}|️|‍|🏻|🏼|🏽|🏾|🏿)+$/u.test(part) &&
    /\p{Extended_Pictographic}/u.test(part));
}

// Etapa A (35): muitos nomes digitando nao vazam sobre o
// compositor — resume a partir de 3 ("A, B e mais N").
function typingLabel(names) {
  const list = (names || []).map((n) => String(n || "").trim())
    .filter(Boolean);
  if (!list.length) return "";
  if (list.length === 1) return `${list[0]} está digitando…`;
  if (list.length === 2) return `${list[0]} e ${list[1]} estão digitando…`;
  const rest = list.length - 2;
  return `${list[0]}, ${list[1]} e mais ${rest} ` +
    `${rest === 1 ? "pessoa estão" : "pessoas estão"} digitando…`;
}

// --- celular 2.10.0 (pacote 2): decisões puras de layout/toque ---
// Palco e chat: no desktop largo (>900px) convivem lado a lado; até
// 900px são telas alternadas Palco | Chat (2.15.0, item 7 — na
// faixa 761–900px a barra de servidores + canais + chat esmagavam
// o palco p/ ~150px). chatOpen escolhe qual ocupa a tela, sem
// desmontar palco/voz/YouTube (só esconde). Sem palco, chat sempre.
const STAGE_CHAT_ALTERNATE_MAX = 900;
function mobileStageChatView(width, stageActive, chatOpen) {
  if (!stageActive) return "chat";
  if (width > STAGE_CHAT_ALTERNATE_MAX) return "both";
  return chatOpen ? "chat" : "stage";
}
// Configurações: desktop = menu+conteúdo; celular = lista OU página.
function settingsMobileView(width, pageOpen) {
  if (width > 760) return "desktop";
  return pageOpen ? "page" : "list";
}
// Qualquer modal/menu/painel que abre por cima fecha a gaveta antes
// (2.10.0 item 1): nada nasce atrás dela, inclicável.
function drawerClosesForOverlay(kind) {
  return ["modal", "menu", "emoji", "lightbox", "head-panel", "sheet",
    "call", "rules"].includes(kind);
}
// Ações da folha do toque, na ordem da prévia aprovada: responder,
// fixar/desafixar, copiar texto, editar (só a minha), apagar.
function messageSheetActions(opts = {}) {
  const out = ["reply"];
  if (opts.canPin) out.push(opts.isPinned ? "unpin" : "pin");
  if (opts.hasContent) out.push("copy");
  if (opts.mine) out.push("edit");
  if (opts.canDelete) out.push("delete");
  return out;
}
// Texto do YouTube vazio: em tela estreita o campo fica ABAIXO do
// player (não "ao lado"); em tela larga, ao lado como sempre.
function ytEmptyHint(width) {
  return width <= 900
    ? "Cole um link do YouTube abaixo e aperte Tocar agora"
    : "Cole um link do YouTube ao lado e aperte Tocar agora";
}
// --- travamentos pacote 3 frente A (36/38/39/40/59/60/74) ---
// Item 36: aviso do dono que me derruba da voz (banir/expulsar/
// desconectar) NÃO pode guardar "quero voltar": sai da voz local na
// hora (captura/prévia param junto no leaveVoice) e o próximo login
// não reentra sozinho. Castigo não tira da sala (continuo ouvindo),
// mas fecha a captura: câmera/tela/prévia param — transmitir seria
// furar o castigo, e a prévia capturando era o vazamento do item.
function voiceEvictionPlan(action) {
  const a = String(action || "");
  if (["ban", "kick", "disconnect", "disconnect_voice"].includes(a))
    return { leaveVoice: true, clearWant: true, stopCapture: true };
  if (a === "timeout")
    return { leaveVoice: false, clearWant: false, stopCapture: true };
  return { leaveVoice: false, clearWant: false, stopCapture: false };
}
// Item 36: entrada recusada (banido/expulso ou qualquer erro antes de
// autenticar, inclusive sessão revogada tratada à parte) limpa o
// desejo de voz e sai localmente — senão o fechamento do socket
// gravava wantVoiceChannel e o login seguinte reentrava sozinho.
function entryRefusalPlan(opts = {}) {
  const text = String(opts.message || "");
  const refused = !opts.authed ||
    /você foi (banido|expulso)|foi banido|foi expulso|banido do servidor|expulso do servidor|entrada recusada/i
      .test(text);
  return { refused, leaveVoice: refused, clearWant: refused };
}
// Item 36 (palco coerente): a presença é a verdade do servidor sobre
// a minha sala. Se ela diz que não estou em voz (desconectado por
// moderação/acesso sem o aviso chegar) e localmente acho que estou,
// saio local; se diz outra sala (movido), adoto a dela. Entrada em
// andamento (pending/join pendente) não reconcilia: a presença pode
// ser anterior ao meu voice_join.
function presenceVoiceReconcile(opts = {}) {
  if (!opts.authed || !opts.localChannel) return "none";
  if (opts.pendingChannel || opts.joining) return "none";
  if (!opts.serverChannel) return "leave";
  if (opts.serverChannel !== opts.localChannel) return "adopt";
  return "none";
}
// Item 38: arrastar arquivo para fora do chat não pode navegar a
// página (derrubava a call). Só arquivo é bloqueado no documento:
// arrastar texto p/ dentro de um campo continua funcionando e o
// arrastar de canais do dono (text/plain) não é afetado.
function fileDropPlan(types, insideChat, modalOpen) {
  const list = Array.isArray(types) ? types : [];
  if (!list.includes("Files")) return "ignore";
  // 59: com modal aberto o arquivo nao entra por tras dele
  if (modalOpen) return "block";
  return insideChat ? "allow-chat" : "block";
}
// Item 39: opções dos seletores de dispositivo SEM pedir permissão.
// Sem permissão os rótulos vêm vazios (nome genérico numerado) e o
// aparelho escolhido antes pode nem aparecer na enumeração: ele
// entra como opção preservada, senão abrir as configurações e mexer
// em qualquer coisa apagava a escolha salva (valor vazio).
function deviceOptionsPlan(devices, kind, current, fallbackLabel) {
  const list = (Array.isArray(devices) ? devices : [])
    .filter((d) => d && d.kind === kind && d.deviceId);
  const options = [{ value: "", label: fallbackLabel }];
  list.forEach((d, i) => options.push({
    value: String(d.deviceId),
    label: d.label || `${fallbackLabel} ${i + 1}`,
  }));
  const cur = String(current || "");
  if (cur && !options.some((o) => o.value === cur))
    options.push({ value: cur,
      label: `${fallbackLabel} escolhido (nome aparece ao permitir)`,
      preserved: true });
  return options;
}
// Item 39: permissão de câmera/microfone só ao entrar na aba Voz e
// vídeo (ou testar). Abrir Configurações/trocar tema nunca pede.
// Com rótulos já visíveis não pede de novo (não acende LED à toa);
// negada uma vez, não insiste a cada entrada na aba.
function settingsTabNeedsDevices(tabLabel) {
  return String(tabLabel || "").includes("Voz e vídeo");
}
function deviceLabelsPlan(opts = {}) {
  if (opts.labelsKnown) return "enumerate";
  if (opts.denied) return "skip";
  return "request";
}
// Itens 40/60 (irmãos): captura assíncrona (troca de mic/câmera,
// prévia de tela) só vale se geração, sala e stream capturados no
// início continuam sendo os atuais ao terminar. Campo ausente no
// capturado não é conferido; presente, tem de bater.
function asyncCaptureStillValid(captured, current) {
  if (!captured || !current) return false;
  if (captured.gen !== undefined && captured.gen !== current.gen) return false;
  if (captured.channelId !== undefined &&
      captured.channelId !== current.channelId) return false;
  if (captured.streamId !== undefined &&
      captured.streamId !== current.streamId) return false;
  if (current.authed === false) return false;
  if (current.enabled === false) return false;
  if (current.trackLive === false) return false;
  return true;
}
// Item 59: peer morto não fica morto até sair/reentrar. O lado
// impolite tenta ICE restart com backoff (como antes); esgotado — ou
// o lado polite, que nunca reinicia e só esperava — fecha e recria o
// peer, com teto de recriações e espera crescente p/ não loopar.
const PEER_RECREATE_MAX = 3;
function peerRecreateDelayMs(recreations) {
  const n = Math.max(0, Math.floor(Number(recreations) || 0));
  return Math.min(5000 * 3 ** n, 45000); // 5s, 15s, 45s
}
function peerRecoveryPlan(opts = {}) {
  const state = String(opts.state || "");
  if (state === "connected" || state === "completed" || state === "closed")
    return { action: "none", delayMs: 0 };
  const attempts = Math.max(0, Math.floor(Number(opts.attempts) || 0));
  const maxAttempts = Math.max(0, Math.floor(
    Number(opts.maxAttempts ?? ICE_RESTART_MAX_ATTEMPTS) || 0));
  if (!opts.polite && attempts < maxAttempts)
    return { action: "restart", delayMs: iceRestartDelayMs(attempts) };
  const recreations = Math.max(0, Math.floor(Number(opts.recreations) || 0));
  if (recreations >= PEER_RECREATE_MAX)
    return { action: "giveup", delayMs: 0 };
  // polite espera o restart do outro lado antes de recriar (20s);
  // impolite esgotado recria com o backoff das recriações.
  return { action: "recreate",
    delayMs: opts.polite && attempts === 0
      ? 20000 : peerRecreateDelayMs(recreations) };
}
// Item 74: dispositivo em uso que some DESLIGA (não abre o padrão
// sozinho — captura nova só quando a pessoa pede). O escolhido que
// volta enquanto outro está em uso troca para ele (foi escolha dela
// nas configurações, ex.: headset plugado no meio da chamada).
// Enumeração sem ids (sem permissão) não prova sumiço: não mexe.
function deviceGonePlan(opts = {}) {
  const ids = (Array.isArray(opts.deviceIds) ? opts.deviceIds : [])
    .filter(Boolean).map(String);
  const currentId = String(opts.currentId || "");
  const chosenId = String(opts.chosenId || "");
  if (!currentId || !ids.length) return "none";
  if (!ids.includes(currentId)) return "turn-off";
  if (chosenId && chosenId !== currentId && ids.includes(chosenId))
    return "switch-chosen";
  return "none";
}


// --- travamentos pacote 3 frente B (37/41/57/58/63/64/65/66/67/68/69/70) ---
// Item 37: prazo de cada fetch. Upload grande pelo túnel pode demorar,
// mas nunca para sempre: estourou, libera a fila e avisa. Config/health
// são leves e curtos (a tela inicial não pode ficar esperando o túnel).
const FETCH_TIMEOUTS_MS = {
  config: 10000, health: 10000, upload: 120000, avatar: 60000,
  banner: 60000, serverIcon: 60000, backup: 120000, wasm: 30000,
  anexo: 120000, // legado: download no app de PC usa inatividade (12)
};
function fetchTimeoutFor(kind) {
  return FETCH_TIMEOUTS_MS[kind] || 30000;
}
// Erro de fetch em português simples: cancelado pela pessoa, prazo
// estourado (túnel/servidor não respondeu) ou rede caída.
function fetchErrorText(kind, errName, userCancelled, timedOut) {
  const what = {
    upload: "o envio do arquivo", avatar: "o envio da foto",
    banner: "o envio do banner", serverIcon: "o envio do ícone",
    backup: "o download do backup", config: "a configuração inicial",
    health: "a leitura da versão", wasm: "o carregamento da supressão de ruído",
  }[kind] || "a requisição";
  if (userCancelled) return `Envio cancelado por você (${what} parou).`;
  if (timedOut)
    return `O servidor demorou demais e ${what} foi interrompido. ` +
      "Confira a conexão e tente de novo — nada ficou travado.";
  if (errName === "AbortError")
    return `O servidor demorou demais e ${what} foi interrompido. Tente de novo.`;
  return `Sem conexão com o servidor durante ${what}. Tente de novo daqui a pouco.`;
}
// Item 41: push só é "ativado" com confirmação do servidor para ESTE
// apelido+endpoint. Inscrição no navegador sem confirmação (ativou sem
// conexão, rotação, troca de apelido) é estado próprio, nunca ✅.
function normalizePushConfirmed(raw) {
  if (!raw || typeof raw !== "object") return null;
  const nick = cutText(String(raw.nick || "").trim(), 64);
  const endpoint = String(raw.endpoint || "").trim().slice(0, 1024);
  if (!nick || !endpoint) return null;
  return { nick, endpoint };
}
function pushConfirmedMatches(marker, nick, endpoint) {
  const m = normalizePushConfirmed(marker);
  return !!m && !!endpoint &&
    m.nick.toLowerCase() === String(nick || "").trim().toLowerCase() &&
    m.endpoint === String(endpoint);
}
function pushStatusPlan(opts = {}) {
  if (!opts.supported) return "unsupported";
  if (!opts.hasSubscription) return "off";
  if (opts.pending) return "pending";
  return opts.confirmed ? "on" : "unconfirmed";
}
// 2.17.0 (item 26): a inscrição de push fica amarrada à chave VAPID
// com que foi criada. Backup restaurado não traz a chave privada
// (sanitized_backup a remove), o servidor gera outra — e reusar a
// inscrição velha fazia o push falhar em silêncio com a tela
// dizendo "ativado". Compara a chave da inscrição com a atual:
// "match" reusa, "mismatch" refaz, "unknown" (navegador não expõe
// a chave) mantém o comportamento antigo.
function pushKeyState(subKeyBytes, vapidPublicKey) {
  if (!subKeyBytes || !vapidPublicKey) return "unknown";
  let have;
  try { have = new Uint8Array(subKeyBytes); } catch { return "unknown"; }
  if (!have.length) return "unknown";
  let want;
  try { want = urlBase64ToUint8Array(String(vapidPublicKey)); }
  catch { return "unknown"; }
  if (have.length !== want.length) return "mismatch";
  for (let i = 0; i < have.length; i++)
    if (have[i] !== want[i]) return "mismatch";
  return "match";
}
// 2.17.0 (item 27): quantos erros já houve na janela de 1 min decide
// avisar/ressincronizar sem loop (ver reportClientError).
function clientErrorPlan(errorsInWindow, resyncWanted) {
  const n = Math.max(0, Math.floor(Number(errorsInWindow) || 0));
  return { warn: n < 3, resync: !!resyncWanted && n < 2 };
}
// Item 58: espera crescente entre pedidos de histórico, com teto —
// canal/DM que não responde é pedido de novo enquanto estiver aberto,
// sem martelar o servidor nem duplicar pedido.
function historyRetryDelayMs(attempt) {
  const n = Math.max(0, Math.floor(Number(attempt) || 0));
  return Math.min(2000 * 2 ** n, 30000); // 2s, 4s, 8s, 16s, 30s (teto)
}
const HISTORY_RESPONSE_TIMEOUT_MS = 8000;
const HISTORY_WARN_AFTER_ATTEMPTS = 4;
// Item 63: credencial digitada só grava depois do welcome. O plano diz
// o que persistir dado o resultado: recusado = nada (o salvo continua);
// aceito = apelido/senha/código digitados; dono só se entrou como dono
// (senha de dono errada entra como pessoa comum e não pode gravar).
function loginPersistPlan(pending, welcome) {
  if (!pending || !welcome) return null;
  return {
    nick: String(welcome.name || pending.nick || ""),
    senha: pending.senha !== undefined ? pending.senha : undefined,
    pin: pending.pin !== undefined ? pending.pin : undefined,
    donoSenha: pending.donoSenha && welcome.isOwner
      ? pending.donoSenha : undefined,
  };
}
// Pós-2.26.0 (3): código pessoal lembrado é POR APELIDO. Antes era
// um "fst-pin" global: trocar de apelido neste aparelho mandava (e
// gravava) o código da pessoa anterior para o apelido novo. Formato
// novo {v:2, pins:{apelido:código}}; o antigo migra só para o
// apelido salvo neste aparelho — sem apelido salvo, descarta (não
// atribui a quem logar primeiro, igual rascunho/leitura do item 64).
const SAVED_PINS_MAX = 10;
function normalizeSavedPins(raw, legacyPin, legacyOwner) {
  const out = {};
  const src = raw && typeof raw === "object" && raw.pins &&
    typeof raw.pins === "object" ? raw.pins : {};
  for (const [owner, pin] of Object.entries(src)) {
    const key = ownerKeyOf(owner);
    const code = String(pin || "");
    if (key && code) out[key] = code.slice(0, 64);
  }
  const legacyKey = ownerKeyOf(legacyOwner);
  if (legacyPin && legacyKey && !out[legacyKey])
    out[legacyKey] = String(legacyPin).slice(0, 64);
  const keys = Object.keys(out);
  for (const key of keys.slice(0, Math.max(0, keys.length - SAVED_PINS_MAX)))
    delete out[key];
  return out;
}
function savedPinFor(pins, nick) {
  return (pins || {})[ownerKeyOf(nick)] || "";
}
function withSavedPin(pins, nick, pin) {
  const out = normalizeSavedPins({ pins: pins || {} });
  const key = ownerKeyOf(nick);
  if (!key) return out;
  delete out[key]; // regrava no fim (mais recente p/ o teto)
  if (pin) out[key] = String(pin).slice(0, 64);
  const keys = Object.keys(out);
  for (const k of keys.slice(0, Math.max(0, keys.length - SAVED_PINS_MAX)))
    delete out[k];
  return out;
}
// Item 64: rascunhos e leitura separados por apelido (como as
// conversas fechadas já eram). Formato novo: {v:2, owners:{apelido:
// {drafts:{...}, at}}}. O formato antigo (sem dono) migra para o
// apelido salvo neste aparelho; sem apelido salvo, o antigo é
// descartado de propósito — atribuir a quem logar primeiro vazaria o
// rascunho de outra pessoa, que é exatamente o defeito.
const OWNER_STATE_MAX_OWNERS = 10;
function ownerKeyOf(nick) {
  return cutText(String(nick || "").trim().toLowerCase(), 64);
}
function pruneOwnerMap(map) {
  const entries = Object.entries(map)
    .sort((a, b) => (b[1].at || 0) - (a[1].at || 0));
  const out = {};
  for (const [owner, val] of entries.slice(0, OWNER_STATE_MAX_OWNERS))
    out[owner] = val;
  return out;
}
function normalizeDraftsByOwner(raw, legacyRaw, legacyOwner) {
  const out = {};
  const src = raw && typeof raw === "object" && raw.owners &&
    typeof raw.owners === "object" ? raw.owners : {};
  for (const [owner, val] of Object.entries(src)) {
    const key = ownerKeyOf(owner);
    if (!key || !val || typeof val !== "object") continue;
    const drafts = normalizeDrafts(val);
    if (Object.keys(drafts).length)
      out[key] = { drafts, at: Number(val.at) || 0 };
  }
  const legacyKey = ownerKeyOf(legacyOwner);
  if (legacyRaw && legacyKey && !out[legacyKey]) {
    const drafts = normalizeDrafts(legacyRaw);
    if (Object.keys(drafts).length)
      out[legacyKey] = { drafts, at: 0 }; // migrado: o mais antigo
  }
  return pruneOwnerMap(out);
}
function draftsForOwner(byOwner, nick) {
  const entry = (byOwner || {})[ownerKeyOf(nick)];
  return entry ? normalizeDrafts(entry) : {};
}
function withOwnerDrafts(byOwner, nick, drafts, at) {
  const out = normalizeDraftsByOwner({ owners: byOwner || {} });
  const key = ownerKeyOf(nick);
  if (!key) return out;
  const clean = normalizeDrafts({ drafts: drafts || {} });
  if (Object.keys(clean).length)
    out[key] = { drafts: clean, at: Number(at) || 0 };
  else delete out[key];
  return pruneOwnerMap(out);
}
// Leitura (não-lidas/menções) por apelido: mesmo desenho/migração.
function normalizeReadStateByOwner(raw, legacyRaw, legacyOwner) {
  const out = {};
  const src = raw && typeof raw === "object" && raw.owners &&
    typeof raw.owners === "object" ? raw.owners : {};
  for (const [owner, val] of Object.entries(src)) {
    const key = ownerKeyOf(owner);
    if (!key || !val || typeof val !== "object") continue;
    out[key] = { state: normalizeReadState(val.state || val),
                 at: Number(val.at) || 0 };
  }
  const legacyKey = ownerKeyOf(legacyOwner);
  if (legacyRaw && legacyKey && !out[legacyKey])
    out[legacyKey] = { state: normalizeReadState(legacyRaw), at: 0 };
  return pruneOwnerMap(out);
}
function readStateForOwner(byOwner, nick) {
  const entry = (byOwner || {})[ownerKeyOf(nick)];
  return entry ? normalizeReadState(entry.state) : normalizeReadState(null);
}
function withOwnerReadState(byOwner, nick, readState, at) {
  const out = normalizeReadStateByOwner({ owners: byOwner || {} });
  const key = ownerKeyOf(nick);
  if (!key) return out;
  out[key] = { state: normalizeReadState(readState), at: Number(at) || 0 };
  return pruneOwnerMap(out);
}
// Item 65: apagar mensagem não-lida desconta do contador e sai da
// caixa de menções. Contou como não-lida quem: não é minha, não é do
// sistema sem me chamar, e chegou depois do meu marcador de leitura
// daquele destino. Sem marcador, mensagem conhecida conta (o welcome
// inicializa marcador de quem nunca teve; apagar antes disso é raro
// e o contador é limitado a >= 0 por quem aplica).
function deleteUnreadPlan(opts = {}) {
  const m = opts.message;
  if (!m) return { unread: false, mention: false };
  const authorId = String(m.author_id || m.from_id || "");
  const mine = (authorId && opts.myUserId &&
      authorId === String(opts.myUserId)) ||
    (!authorId && String(m.author || m.from || "").trim().toLowerCase() ===
      String(opts.myName || "").trim().toLowerCase() &&
      String(opts.myName || "").trim() !== "");
  if (mine) return { unread: false, mention: false };
  const marker = opts.marker || null;
  const afterMarker = !marker ||
    (Number(m.timestamp) || 0) > (Number(marker.ts) || 0) ||
    ((Number(m.timestamp) || 0) === (Number(marker.ts) || 0) &&
      marker.id && m.id !== marker.id);
  if (!afterMarker) return { unread: false, mention: false };
  const callKind = opts.isDm ? null
    : messageCallKind(m, opts.myName, opts.myUserId, opts.myRoleId);
  if (m.system && !callKind) return { unread: false, mention: false };
  return { unread: true, mention: !!callKind };
}
// Item 67: busca na DM com prazo e novas tentativas limitadas; depois
// disso, aviso claro com botão — nunca "Buscando…" para sempre.
const DM_SEARCH_TIMEOUT_MS = 8000;
const DM_SEARCH_MAX_ATTEMPTS = 3;
function dmSearchRetryPlan(attempt) {
  const n = Math.max(1, Math.floor(Number(attempt) || 1));
  return n < DM_SEARCH_MAX_ATTEMPTS
    ? { retry: true, nextAttempt: n + 1 }
    : { retry: false, nextAttempt: n };
}
// Item 68: correlação envio<->recusa/eco por client_msg_id. Recusa com
// id que ainda está pendente NUNCA é "já postou" (o "ok" repetido
// legítimo volta à caixa); id já confirmado (ack) não volta de novo.
// Sem id (servidor antigo), vale a heurística de texto só quando não
// há outro envio igual recente que explique a cópia na tela.
function restorePostedPlan(opts = {}) {
  const id = String(opts.clientMsgId || "");
  if (id) {
    if ((opts.pendingIds || []).includes(id)) return false;
    if ((opts.ackedIds || []).includes(id)) return true;
    return !!opts.foundById;
  }
  if ((opts.identicalRecentSends || 0) >= 2) return false;
  return !!opts.foundByText;
}
// Item 69: contador perto do limite e bloqueio claro acima dele —
// colar texto longo não corta mais em silêncio. Conta como o servidor:
// caracteres (code points) do texto sem espaços das pontas.
const MESSAGE_MAX_CHARS = 2000;
const MESSAGE_COUNTER_FROM = 1800;
function messageCharCount(text) {
  return [...String(text ?? "").trim()].length;
}
function composerCharState(text) {
  const count = messageCharCount(text);
  const over = count > MESSAGE_MAX_CHARS;
  return {
    count, over, show: count >= MESSAGE_COUNTER_FROM,
    label: over
      ? `${count}/${MESSAGE_MAX_CHARS} — passou do limite: envie em partes`
      : `${count}/${MESSAGE_MAX_CHARS}`,
  };
}
// Item 70: destino da notificação push ("/?canal=id" / "/?dm=apelido").
// Qualquer outra coisa (URL externa, lixo) não navega para lugar nenhum.
function parsePushDest(url) {
  const raw = String(url || "");
  const q = raw.indexOf("?");
  if (q < 0) return null;
  if (!raw.startsWith("/") || raw.startsWith("//")) return null;
  const params = new URLSearchParams(raw.slice(q + 1));
  const canal = (params.get("canal") || "").trim();
  if (canal && canal.length <= 64 && !/[\s\u0000-\u001f\u007f]/.test(canal))
    return { kind: "channel", channelId: canal };
  const dm = (params.get("dm") || "").trim();
  if (dm && dm.length <= 64 && !/[\u0000-\u001f\u007f]/.test(dm))
    return { kind: "dm", nick: dm };
  return null;
}
// Item 66: fixadas para mostrar — conteúdo carregado + conteúdo que o
// servidor mandou junto (pin_messages) + id sem conteúdo (servidor
// antigo/mensagem fora do histórico) ainda aparece, com desafixar.
function pinnedPanelItems(pinIds, loadedMessages, pinMessages) {
  const byId = new Map();
  for (const m of pinMessages || []) if (m && m.id) byId.set(m.id, m);
  for (const m of loadedMessages || []) if (m && m.id) byId.set(m.id, m);
  return (pinIds || []).map((id) => ({
    id: String(id), message: byId.get(id) || null,
  }));
}


// --- travamentos pacote 3 frente C (61/62/71/72/73) ---
// Item 61: servidor tocando mas player local pausado/cued/sem começar
// = autoplay bloqueado (recarregar/reconectar sem gesto), não pausa da
// pessoa. Dentro da graça tenta tocar de novo; depois mostra o aviso
// clicável "clique para tocar" (o clique é o gesto que o navegador
// exige) e retoma na posição do servidor. Tocando/buffering esconde.
const YT_AUTOPLAY_GRACE_MS = 2500;
function ytAutoplayPlan(opts = {}) {
  if (!opts.hasCurrent || !opts.watching || !opts.serverPlaying)
    return { action: "none", showNotice: false };
  const ps = Number(opts.playerState);
  if (ps === 1 || ps === 3) return { action: "none", showNotice: false };
  if (ps === 0) return { action: "none", showNotice: false }; // ended: outro caminho
  // -1 não iniciado, 2 pausado, 5 cued, ou estado desconhecido
  const elapsed = Math.max(0, Number(opts.msSinceApply) || 0);
  if (elapsed < YT_AUTOPLAY_GRACE_MS)
    return { action: "retry-play", showNotice: false };
  return { action: "retry-play", showNotice: true };
}
// Item 61 (irmão): evento PAUSED logo após aplicar "tocando", sem o
// vídeo ter tocado ainda neste item, é o autoplay bloqueado — NÃO é a
// pessoa pausando e não pode pausar para todo mundo. Depois que tocou
// (ou muito depois de aplicar), PAUSED é da pessoa e sincroniza.
function ytPausedEventPlan(opts = {}) {
  if (!opts.serverPlaying) return "none";
  if (!opts.playedCurrent &&
      (Number(opts.msSinceApply) || 0) < 15000) return "autoplay-blocked";
  return "user-pause";
}
// 2.19.3: botão/clique/espaço alternam para TODOS. Servidor tocando
// = pausar (mesmo com autoplay bloqueado aqui: a intenção é pausar,
// não "retomar"); servidor pausado = tocar. Overlay só quando o
// servidor toca e o player local NÃO está tocando/buffering.
function ytTogglePlan(opts = {}) {
  if (!opts.hasCurrent) return "none";
  return opts.serverPlaying ? "pause" : "play";
}
function ytOverlayShouldShow(opts = {}) {
  if (!opts.hasCurrent || !opts.watching || !opts.serverPlaying) return false;
  const ps = Number(opts.playerState);
  return ps !== 1 && ps !== 3; // tocando/buffering: sem overlay
}
// Item 62: carregamento da API do player com prazo e tentativas
// limitadas com espera crescente; esgotou, aviso com "tentar de novo"
// manual (nunca trava em silêncio nem martela a rede).
const YT_API_TIMEOUT_MS = 12000;
const YT_API_MAX_ATTEMPTS = 3;
function ytApiRetryDelayMs(attempt) {
  const n = Math.max(1, Math.floor(Number(attempt) || 1));
  return Math.min(2000 * 2 ** (n - 1), 10000); // 2s, 4s, 8s (teto 10s)
}
function ytApiLoadPlan(opts = {}) {
  if (opts.loaded) return "create";
  if (opts.loading) return "wait";
  if (opts.manual) return "load";
  return (Number(opts.attempts) || 0) < YT_API_MAX_ATTEMPTS
    ? "load" : "giveup";
}
// Item 62: enviar link — só limpa o campo se enviou de verdade (socket
// aberto); sem conexão/sem entrar o link FICA no campo. Clique duplo
// (mesmo link em <3s, qualquer botão) é o mesmo pedido: não duplica
// na fila nem reinicia o "tocar agora".
const YT_SUBMIT_DEDUP_MS = 3000;
function ytSubmitPlan(opts = {}) {
  const url = String(opts.url || "").trim();
  if (!url) return { ok: false, reason: "empty", clearField: false };
  if (!opts.authed) return { ok: false, reason: "not-authed", clearField: false };
  if (!opts.connected)
    return { ok: false, reason: "offline", clearField: false };
  const now = Number(opts.now) || 0;
  if (opts.lastUrl && String(opts.lastUrl).trim() === url &&
      now - (Number(opts.lastAt) || 0) < YT_SUBMIT_DEDUP_MS)
    return { ok: false, reason: "duplicate", clearField: false };
  return { ok: true, reason: "", clearField: true };
}
// Item 71: o que avisar ao app de PC sobre voz. Ao carregar a página e
// no welcome fora de voz (e sem volta automática pendente) avisa
// "fora de voz" — estado velho de uma página recarregada durante a
// call não adia a atualização para sempre. Com volta pendente, quem
// avisa é o join (true) ou o fim dele (estado real).
function appVoiceNotifyPlan(opts = {}) {
  if (opts.inVoice) return true;
  if (opts.wantVoice) return null; // join em andamento decide
  return false;
}
// Item 73: atalho que funciona FORA do app (global) é uma tecla só da
// lista que o app sabe registrar, ou botão do mouse só no PTT (o hook
// global de mouse é do apertar-para-falar). Modificador sozinho
// (Ctrl), combo (Ctrl+V, Shift+V…) e tecla exótica funcionavam na
// página e morriam no global sem aviso: a captura recusa explicando e
// continua esperando outra tecla (Esc cancela).
const SHORTCUT_MODIFIER_CODES = [
  "ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight",
  "AltLeft", "AltRight", "MetaLeft", "MetaRight",
];
function globalShortcutSupportedCode(code) {
  const c = String(code || "");
  if (/^Key[A-Z]$/.test(c) || /^Digit[0-9]$/.test(c) ||
      /^Numpad[0-9]$/.test(c)) return true;
  if (/^F([1-9]|1[0-9]|2[0-4])$/.test(c)) return true;
  return [
    "Space", "Enter", "Tab", "CapsLock", "Home", "End", "PageUp",
    "PageDown", "Insert", "Pause", "ScrollLock", "ArrowUp",
    "ArrowDown", "ArrowLeft", "ArrowRight", "Minus", "Equal",
    "BracketLeft", "BracketRight", "Semicolon", "Quote", "Comma",
    "Period", "Slash", "Backslash", "Backquote",
  ].includes(c);
}
function shortcutCapturePlan(opts = {}) {
  const code = String(opts.code || "");
  const kind = String(opts.kind || "ptt");
  if (SHORTCUT_MODIFIER_CODES.includes(code))
    return { ok: false, keepCapturing: true, reason: "modifier",
      message: "Modificador sozinho (Ctrl/Alt/Shift/Win) não funciona " +
        "fora do aplicativo. Aperte uma tecla só, sem segurar " +
        "modificador junto — ou Esc para cancelar." };
  if (opts.ctrlKey || opts.altKey || opts.shiftKey || opts.metaKey)
    return { ok: false, keepCapturing: true, reason: "combo",
      message: "Combinação com Ctrl/Alt/Shift/Win não vale: o atalho " +
        (kind === "ptt"
          ? "é uma tecla só (ou botão do mouse), "
          : "é uma tecla só do teclado, ") +
        "para funcionar igual dentro e fora do aplicativo. Solte o " +
        "modificador e aperte só a tecla — ou Esc para cancelar." };
  if ((code === "Delete" || code === "Backspace") && kind === "ptt")
    return { ok: false, keepCapturing: true, reason: "delete-ptt",
      message: "O apertar-para-falar precisa de uma tecla: Delete/" +
        "Backspace só apaga o atalho de mutar/ensurdecer. Aperte " +
        "outra tecla — ou Esc para cancelar." };
  if (!globalShortcutSupportedCode(code))
    return { ok: false, keepCapturing: true, reason: "unsupported",
      message: "Essa tecla não funciona como atalho fora do " +
        "aplicativo. Escolha uma letra, número ou F1–F24" +
        (kind === "ptt" ? " (ou botão do mouse)" : "") +
        " — ou Esc para cancelar." };
  const key = String(opts.key || "");
  return { ok: true, keepCapturing: false, reason: "", code,
    label: key.length === 1 ? key.toUpperCase() : (key || code) };
}
// Item 73 (mouse): botão do mouse global só existe p/ o PTT; mutar/
// ensurdecer no mouse funcionaria só na página. Recusa explicando.
function shortcutMouseCapturePlan(kind) {
  if (kind === "ptt") return { ok: true, message: "" };
  return { ok: false,
    message: "Botão do mouse fora do aplicativo só funciona no " +
      "apertar-para-falar. Para mutar/ensurdecer, aperte uma tecla " +
      "— ou Esc para cancelar." };
}
// Item 73 (legado): atalho salvo por versão antiga que não vale fora
// do app (modificador/combo virou código solto, tecla exótica, mouse
// em mutar/ensurdecer) é avisado, não morre em silêncio.
function savedShortcutProblem(kind, code) {
  const c = String(code || "");
  if (!c) return "";
  if (/^Mouse[2-5]$/.test(c))
    return kind === "ptt" ? ""
      : "botão do mouse só vale fora do app no apertar-para-falar";
  if (!globalShortcutSupportedCode(c))
    return "essa tecla não funciona fora do aplicativo";
  return "";
}

// --- Pacote 5 (2.13.0): helpers puros ---
// Item 6: posição de menu/emoji pela medida REAL, sempre dentro da
// tela (margem de 8px). Se não cabe abaixo do ponto, abre acima;
// se não cabe em nenhum lado, encosta na margem (a altura máxima
// com rolagem é aplicada antes de medir, no DOM).
function floatingPosition(opts = {}) {
  const vw = Math.max(0, Number(opts.viewportW) || 0);
  const vh = Math.max(0, Number(opts.viewportH) || 0);
  const w = Math.max(0, Number(opts.width) || 0);
  const h = Math.max(0, Number(opts.height) || 0);
  const x = Number(opts.x) || 0, y = Number(opts.y) || 0;
  const margin = 8;
  // 2.15.0 (item 9): safe-area (notch/home indicator) entra na
  // conta — menu/emoji não nascem embaixo do recorte do aparelho
  const ins = opts.insets || {};
  const inset = (v) => Math.max(0, Number(v) || 0);
  const mL = margin + inset(ins.left), mR = margin + inset(ins.right);
  const mT = margin + inset(ins.top), mB = margin + inset(ins.bottom);
  const clampTo = (v, lo, max) => Math.min(Math.max(v, lo),
    Math.max(lo, max));
  let left = opts.alignRight ? x - w : x;
  left = clampTo(left, mL, vw - w - mR);
  let top;
  if (opts.preferAbove) {
    top = y - h - margin;
    if (top < mT && y + margin + h <= vh - mB) top = y + margin;
  } else {
    top = y;
    if (top + h > vh - mB && y - h >= mT) top = y - h;
  }
  top = clampTo(top, mT, vh - h - mB);
  return { left, top,
    maxWidth: Math.max(0, vw - mL - mR),
    maxHeight: Math.max(0, vh - mT - mB) };
}
// Correção 2.14.0 (1): membros — coluna normal no desktop largo;
// sobreposto (com véu) só na faixa estreita (<=1400px desde a
// Etapa A, item 4) e só com o estado aberto.
// Nunca overlay permanente nem coluna sumida no desktop largo.
function membersLayoutPlan(opts = {}) {
  const overlayWidth = !!opts.overlayWidth;
  const overlayOpen = overlayWidth && !!opts.membersMobileOpen;
  return {
    overlay: overlayOpen,
    veil: overlayOpen,
    visible: overlayWidth ? overlayOpen : !!opts.membersOpen,
    buttonOn: overlayWidth ? overlayOpen : !!opts.membersOpen,
  };
}
// Correção 2.14.0 (Novo A): YouTube sem vídeo tocando, com a voz/
// transmissão no palco, recolhe compacto (cabeçalho + campo + fila
// curta) em vez de dividir a tela com uma área vazia gigante.
// Tocando (ou pausado com vídeo), divisão normal. Fora da voz, o
// painel continua cheio (é a tela principal de quem só abriu o YT).
function ytPanelCompact(opts = {}) {
  return !!opts.panelOpen && !!opts.inVoice && !opts.hasCurrent;
}
// Item 77: não-lidas somadas de uma categoria (canais dela).
function categoryUnreadTotals(channels, categoryId, unread, mentions) {
  let total = 0, mentionTotal = 0;
  for (const c of channels || []) {
    if (!c || c.category_id !== categoryId) continue;
    total += Math.max(0, Number((unread || {})[c.id]) || 0);
    mentionTotal += Math.max(0, Number((mentions || {})[c.id]) || 0);
  }
  return { unread: total, mentions: mentionTotal };
}
// Regras mudaram ao vivo p/ quem já está dentro (item 80). O
// servidor manda (rules_pending explícito vence); sem ele, só
// versão acima da que aceitei pede aceite de novo — EDITAR o texto
// sozinho não pede (2.15.0, item 3: a versão só sobe quando o dono
// marca "pedir de novo" ou religa as regras). Dono nunca trava.
function rulesLiveDecision(opts = {}) {
  const prev = opts.prev || {}, next = opts.next || {};
  const enabled = !!next.rules_enabled &&
    !!String(next.rules_text || "").trim();
  if (!enabled || opts.isOwner) return { pending: false, changed: false };
  if (typeof opts.explicitPending === "boolean")
    return { pending: opts.explicitPending, changed: true };
  const versionUp = (Number(next.rules_version) || 1) >
    (Number(prev.rules_version) || 1);
  const turnedOn = enabled && !(prev.rules_enabled &&
    String(prev.rules_text || "").trim());
  const textChanged = String(next.rules_text || "") !==
    String(prev.rules_text || "");
  const accepted = Number(opts.acceptedVersion) || 0;
  const pending = accepted < (Number(next.rules_version) || 1);
  return { pending: !!pending, changed: versionUp || turnedOn || textChanged };
}
// 2.15.0 (item 4): esta recusa do servidor é da minha entrada
// otimista na voz? Código estruturado manda; o texto é reserva p/
// servidor antigo (antes só "sala cheia/privada" casavam e regras/
// rate-limit/permissão viravam voz fantasma).
function voiceJoinRefusal(msg = {}) {
  if (msg.code === "voice_join_refused") return true;
  if (msg.code) return false; // outro código: não é da entrada
  return /sala cheia|essa sala é privada|aceite as regras.*voz|não existe mais|muitos pedidos seguidos/i
    .test(String(msg.message || ""));
}
// 2.15.0 (item 5): recusa da chamada DM (ligar/atender) — código
// manda, texto é reserva. Sem isso a fase ficava presa em
// "Ligando…"/"Conectando…" porque o erro caía no toast genérico.
function dmCallRefusal(msg = {}) {
  if (msg.code === "dm_call_refused") return true;
  if (msg.code) return false;
  return /linha ocupada|aceite as regras.*ligar|castigo temporário e não pode ligar|foi banida do servidor|chamada já acabou|muitos pedidos seguidos/i
    .test(String(msg.message || ""));
}
// Item 75: poda um Map/Set guardando os `max` mais recentes (ordem
// de inserção). Devolve quantos saíram.
function pruneMapToSize(map, max) {
  if (!map || typeof map.delete !== "function") return 0;
  let removed = 0;
  while (map.size > max) {
    const first = map.keys().next();
    if (first.done) break;
    map.delete(first.value);
    removed++;
  }
  return removed;
}

// 2.18.0 (item 34): modal do topo e o de maior z-index (empate: o
// ultimo no DOM), nao simplesmente o ultimo no DOM — a chamada
// (z 170) fica sobre as regras (z 140, mas depois no DOM) e a trava
// de Tab prendia o foco nas regras, deixando a chamada inalcancavel
// pelo teclado. Candidatos: [{id, z, dom}].
function pickTopModal(candidates) {
  return pickTopLayer(candidates); // 2.20.0 (12/14)
}
// 2.18.0 (item 40): ids que sumiram da lista de canais (apagado ou
// acesso perdido) p/ a limpeza rodar no channels_updated — o evento
// channel_deleted nunca era enviado pelo servidor.
function removedChannelIds(oldList, newList) {
  const alive = new Set((newList || []).map((c) => c && c.id).filter(Boolean));
  return (oldList || []).map((c) => c && c.id)
    .filter((id) => id && !alive.has(id));
}
// 2.18.0 (item 41): qualidade de tela salva invalida (versao antiga/
// armazenamento mexido) cai p/ o preset padrao em vez de select em
// branco + toast de "alterada" sem alterar nada.
function normalizeScreenQuality(value) {
  const valid = ["480p30", "720p30", "720p60", "1080p30", "1080p60"];
  return valid.includes(value) ? value : "720p30";
}


// Etapa B (13): settings salvas corrompidas/mexidas normalizam por
// inteiro, não só a qualidade da tela. Antes: userVolumes string
// lançava TypeError ao gravar volume, outputVol inválido virava
// silêncio (NaN), mode inválido nunca abria o mic (nem VAD nem PTT),
// pttDelayMs gigante prendia o mic aberto, categorias string
// quebravam ao dobrar. Regra: campo inválido volta ao padrão,
// número fora da faixa é limitado, mapa só aceita objeto simples
// com valores válidos e teto de entradas, chave desconhecida sai.
function normalizeSettings(saved, defaults) {
  const d = defaults || {};
  const src = saved && typeof saved === "object" && !Array.isArray(saved)
    ? saved : {};
  const out = { ...d };
  const str = (k, max) => {
    if (typeof src[k] === "string") out[k] = cutText(src[k], max);
  };
  const bool = (k) => {
    if (typeof src[k] === "boolean") out[k] = src[k];
  };
  const num = (k, min, max) => {
    if (src[k] == null || src[k] === "" || typeof src[k] === "boolean")
      return;
    const v = Number(src[k]);
    if (Number.isFinite(v)) out[k] = Math.min(max, Math.max(min, v));
  };
  const pick = (k, valid) => {
    if (valid.includes(src[k])) out[k] = src[k];
  };
  const volumeMap = (k) => {
    const raw = src[k];
    const map = {};
    if (raw && typeof raw === "object" && !Array.isArray(raw)) {
      for (const [key, value] of Object.entries(raw)) {
        if (Object.keys(map).length >= 200) break;
        const v = Number(value);
        if (!key || key.length > 80 || !Number.isFinite(v)) continue;
        map[key] = Math.min(200, Math.max(0, v));
      }
    }
    out[k] = map;
  };
  str("nick", 40); str("micId", 200); str("speakerId", 200);
  str("cameraId", 200); str("theme", 40); str("gameExtra", 600);
  out.theme = normalizeThemeId(out.theme); // 2.20.0 (61)
  str("pttCode", 40); str("pttLabel", 40);
  str("muteCode", 40); str("muteLabel", 40);
  str("deafenCode", 40); str("deafenLabel", 40);
  // código de atalho inválido: PTT volta ao padrão (senão o mic
  // nunca abre no modo PTT); mutar/ensurdecer inválidos limpam
  if (!globalShortcutSupportedCode(out.pttCode) &&
      !/^Mouse[0-9]$/.test(out.pttCode || "")) {
    out.pttCode = d.pttCode; out.pttLabel = d.pttLabel;
  }
  for (const k of ["mute", "deafen"]) {
    if (out[k + "Code"] && !globalShortcutSupportedCode(out[k + "Code"])) {
      out[k + "Code"] = ""; out[k + "Label"] = "";
    }
  }
  num("inputVol", 0, 150); num("outputVol", 0, 100);
  num("pttDelayMs", 0, 2000); num("vadSensitivity", 0, 100);
  num("duckingIntensity", 0, 90); num("ytVolume", 0, 100);
  num("soundsVolume", 0, 100); num("soundboardVolume", 0, 100);
  num("fontSize", 12, 20);
  out.fontSize = Math.round(Number(out.fontSize) || 15);
  for (const k of ["echo", "noise", "agc", "duckingEnabled",
      "notifications", "soundsEnabled", "soundboardEnabled",
      "voiceStereo", "screenAudioStereo", "screenPreview",
      "reduceMotion", "noiseStrong", "gamePresence"]) bool(k);
  pick("mode", ["vad", "ptt"]);
  pick("density", ["confortavel", "compacta"]);
  pick("voiceBitrateKbps", [32, 64, 96, 128]);
  pick("screenAudioBitrateKbps", [128, 192, 256]);
  out.screenQuality = normalizeScreenQuality(src.screenQuality);
  volumeMap("userVolumes");
  volumeMap("screenVolumes");
  const cats = {};
  const rawCats = src.collapsedCats;
  if (rawCats && typeof rawCats === "object" && !Array.isArray(rawCats)) {
    for (const [key, value] of Object.entries(rawCats)) {
      if (Object.keys(cats).length >= 200) break;
      if (key && key.length <= 80 && value) cats[key] = true;
    }
  }
  out.collapsedCats = cats;
  return out;
}
// Etapa B (9): a recusa é da MINHA entrada pendente? Servidor novo
// ecoa channel_id + join_id (nonce do clique); recusa antiga de
// outra sala/tentativa (A->B rápido, ou A->B->A) não desfaz a
// entrada nova. Servidor antigo sem ids: comportamento de antes.
function voiceJoinRefusalMatches(msg = {}, pending = null) {
  if (!pending || !voiceJoinRefusal(msg)) return false;
  if (msg.join_id && pending.joinId && msg.join_id !== pending.joinId)
    return false;
  if (msg.channel_id && pending.channelId &&
      msg.channel_id !== pending.channelId) return false;
  return true;
}
// Etapa B (10): o dm_call_ringing que chegou é de qual tentativa?
// client_call_id (nonce de quem ligou) correlaciona ponta a ponta:
// tentativa cancelada antes de saber o call_id cancela SÓ ela, e
// religar em seguida não adota o ringing da anterior.
function dmCallRingingPlan(msg = {}, call = {}, cancelledClientIds = []) {
  const cid = msg.client_call_id || "";
  if (cid && cancelledClientIds.includes(cid)) return "cancel";
  if (call.phase !== "ringing-out") return "ignore";
  if (cid && call.clientId && cid !== call.clientId) return "ignore";
  if (call.id && msg.call_id && call.id !== msg.call_id) return "ignore";
  return "accept";
}
// Etapa B (27): classifica os streams de vídeo remotos pelo anúncio.
// Trocar de câmera com replaceTrack mantém o stream remoto ANTIGO
// (sem renegociar) e o anúncio traz o id novo: sem esta guarda o
// quadro de quem assiste tela+câmera sumia (stream velho virava
// "desconhecido"). Se o anúncio diz que há câmera/tela mas nenhum
// stream vivo tem aquele id, o anterior vivo continua sendo ele.
function classifyRemoteVideoStreams(videos, streamKinds, prev = {}) {
  const kinds = streamKinds || {};
  const alive = (videos || []).filter((v) => v && v.id && v.alive);
  let camId = null, screenId = null;
  const unknownIds = [];
  for (const v of alive) {
    if (kinds[v.id] === "screen" && !screenId) screenId = v.id;
    else if (kinds[v.id] === "camera" && !camId) camId = v.id;
    else unknownIds.push(v.id);
  }
  const announced = (kind) =>
    Object.values(kinds).includes(kind);
  const keepPrev = (prevId, kind) => {
    if (!prevId || !announced(kind)) return null;
    if (!alive.some((v) => v.id === prevId)) return null;
    const i = unknownIds.indexOf(prevId);
    if (i >= 0) unknownIds.splice(i, 1);
    return prevId;
  };
  if (!camId) camId = keepPrev(prev.camId, "camera");
  if (!screenId && screenId !== prev.screenId)
    screenId = keepPrev(prev.screenId, "screen");
  return { camId, screenId, unknownIds };
}
// Etapa B (28): qualidade de tela pedida x a que a captura entrega
// de verdade (applyConstraints acima da captura original não sobe
// a resolução em silêncio — o toast precisa ser honesto).
function screenQualityEffective(preset, trackSettings) {
  const p = preset || {};
  const t = trackSettings || {};
  const width = Number(t.width) || 0;
  const height = Number(t.height) || 0;
  const fps = Number(t.frameRate) || 0;
  if (!width || !height) return { known: false, ok: false, label: "" };
  const ok = width >= (Number(p.width) || 0) * 0.95 &&
    height >= (Number(p.height) || 0) * 0.95 &&
    (!fps || !p.fps || fps >= p.fps * 0.9);
  return { known: true, ok, width, height, fps,
    label: `${width}×${height}` + (fps ? ` · ${Math.round(fps)} fps` : "") };
}
// Etapa B (78): teto da fila de sinalização por peer. Candidato ICE
// velho é descartável; descrição/anúncio quase nunca (só em rajada
// absurda, p/ a fila não crescer p/ sempre com peer travado).
// pós-2.23.0 (37): prévia de tela é descartável — com o buffer do
// WebSocket cheio (túnel travado), enfileirar quadro de 4s em 4s só
// atrasa mensagem/voz atrás dele. Acima do teto, pula o quadro.
const PREVIEW_MAX_BUFFERED_BYTES = 256 * 1024;
function shouldDropPreview(bufferedAmount) {
  return (Number(bufferedAmount) || 0) > PREVIEW_MAX_BUFFERED_BYTES;
}
function signalQueuePlan(pendingCount, type) {
  const n = Math.max(0, Math.floor(Number(pendingCount) || 0));
  if (type === "candidate") return n >= 60 ? "drop" : "queue";
  return n >= 300 ? "drop" : "queue";
}
// Etapa B (78): Enter duplo na entrada não mistura tentativas — a
// primeira vale até o welcome/erro limpar o pendingLogin (ou 10s
// passarem sem resposta, p/ não travar quem digitou errado).
function enterAttemptAllowed(pending, nowMs) {
  if (!pending) return true;
  const at = Number(pending.at) || 0;
  return !at || (Number(nowMs) || 0) - at >= 10000;
}

// --- auditoria pos-2.19.2: cliente web (16, 29-35, 55-68) ---
// 16: Safari antigo: requestPermission() devolve undefined (forma
// com callback) — .catch lancava e o login nunca saia. Esta versao
// aceita Promise, callback e retorno seco, e NUNCA rejeita/lanca:
// permissao e conforto, nao pode travar a entrada.
function requestNotificationPermissionSafe(ctor) {
  return new Promise((resolve) => {
    let done = false;
    const finish = (v) => {
      if (!done) { done = true; resolve(typeof v === "string" ? v : null); }
    };
    try {
      if (!ctor || typeof ctor.requestPermission !== "function") {
        finish(null); return;
      }
      if (ctor.permission && ctor.permission !== "default") {
        finish(ctor.permission); return;
      }
      const r = ctor.requestPermission(finish);
      if (r && typeof r.then === "function") r.then(finish, () => finish(null));
      else if (r !== undefined) finish(r);
      // undefined sem callback ainda: Safari antigo chama o callback
    } catch { finish(null); }
  });
}
// Host local/LAN: http dele NÃO sobe p/ https (servidor caseiro na
// rede interna costuma não ter certificado; quebrar o avatar de
// quem hospeda na LAN seria pior que o http).
// Auditoria (32): IPv4 nas formas que o navegador aceita — decimal
// de um número só (2130706433), hex (0x7f000001), octal (0177.0.0.1),
// curta (127.1). Devolve o inteiro de 32 bits ou null se não é IP.
function parseIpv4Loose(host) {
  const parts = String(host || "").split(".");
  if (parts.length > 4 || parts.some((x) => x === "")) return null;
  const nums = [];
  for (const part of parts) {
    let v;
    if (/^0[xX][0-9a-fA-F]+$/.test(part)) v = parseInt(part, 16);
    else if (/^0[0-7]+$/.test(part)) v = parseInt(part, 8);
    else if (/^(0|[1-9]\d*)$/.test(part)) v = Number(part);
    else return null;
    if (!Number.isSafeInteger(v) || v < 0) return null;
    nums.push(v);
  }
  for (let i = 0; i < nums.length - 1; i++)
    if (nums[i] > 255) return null;
  const lastMax = Math.pow(256, 5 - nums.length);
  if (nums[nums.length - 1] >= lastMax) return null;
  let ip = nums[nums.length - 1];
  for (let i = 0; i < nums.length - 1; i++)
    ip += nums[i] * Math.pow(256, 3 - i);
  return ip;
}
function isPrivateIpv4Int(ip) {
  const a = Math.floor(ip / 16777216), b = Math.floor(ip / 65536) % 256;
  const c = Math.floor(ip / 256) % 256;
  return a === 0 || a === 10 || a === 127 || // "esta rede"/privado/loopback
    (a === 169 && b === 254) || // link-local
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 192 && b === 168) ||
    (a === 100 && b >= 64 && b <= 127) || // CGNAT
    (a === 198 && (b === 18 || b === 19)) || // benchmark
    (a === 192 && b === 0 && (c === 0 || c === 2)) || // IETF/TEST-NET-1
    (a === 198 && b === 51 && c === 100) || // TEST-NET-2
    (a === 203 && b === 0 && c === 113) || // TEST-NET-3
    a >= 224; // multicast/reservado/broadcast
}
// Auditoria (32): IPv6 literal classifica de verdade — público sobe
// p/ https, loopback/link-local/ULA/mapped-privado fica http.
function isLocalIpv6Host(host) {
  let h = String(host || "").toLowerCase()
    .replace(/^\[/, "").replace(/\]$/, "").split("%")[0]; // zona fe80::1%eth0
  const mapped = h.match(/^::ffff:(.+)$/);
  if (mapped) {
    const v4 = parseIpv4Loose(mapped[1]);
    if (v4 != null) return isPrivateIpv4Int(v4);
  }
  if (h.includes(".")) { // cauda IPv4 embutida: troca pelos 2 grupos hex
    const idx = h.lastIndexOf(":");
    const v4 = idx >= 0 ? parseIpv4Loose(h.slice(idx + 1)) : null;
    if (v4 == null) return true; // forma estranha: não sobe p/ https
    h = h.slice(0, idx + 1) +
      Math.floor(v4 / 65536).toString(16) + ":" + (v4 % 65536).toString(16);
  }
  const halves = h.split("::");
  if (halves.length > 2) return true;
  const parseSide = (side) => side === "" ? []
    : side.split(":").map((g) => /^[0-9a-f]{1,4}$/.test(g)
        ? parseInt(g, 16) : NaN);
  const left = parseSide(halves[0]);
  const right = halves.length === 2 ? parseSide(halves[1]) : [];
  if ([...left, ...right].some((g) => Number.isNaN(g))) return true;
  const groups = halves.length === 2
    ? [...left, ...Array(Math.max(0, 8 - left.length - right.length)).fill(0),
       ...right]
    : left;
  if (groups.length !== 8) return true; // inválido: conservador
  const [g0, g1] = groups;
  if (groups.every((g) => g === 0)) return true; // :: não especificado
  if (groups.slice(0, 7).every((g) => g === 0) && groups[7] === 1)
    return true; // ::1 loopback
  if ((g0 & 0xffc0) === 0xfe80) return true; // fe80::/10 link-local
  if ((g0 & 0xfe00) === 0xfc00) return true; // fc00::/7 ULA
  if ((g0 & 0xff00) === 0xff00) return true; // multicast
  if (g0 === 0x2001 && g1 === 0x0db8) return true; // documentação
  if (g0 === 0x0064 && g1 === 0xff9b) // NAT64: vale o IPv4 embutido
    return isPrivateIpv4Int(groups[6] * 65536 + groups[7]);
  if (groups.slice(0, 5).every((g) => g === 0) && groups[5] === 0xffff)
    return isPrivateIpv4Int(groups[6] * 65536 + groups[7]); // mapped hex
  return false; // público de verdade
}
function isLocalOrLanHost(host) {
  const h = String(host || "").toLowerCase().replace(/\.$/, "");
  if (!h || h === "localhost" || h.endsWith(".local")) return true;
  if (h.startsWith("[") || h.includes(":")) return isLocalIpv6Host(h);
  const ip = parseIpv4Loose(h);
  if (ip != null) return isPrivateIpv4Int(ip);
  if (!h.includes(".")) return true; // nome simples da rede interna
  return false;
}
// Pós-2.26.0 (21): imagem que pode ser animada (GIF/WebP) pelo nome
// ou URL, ignorando query/fragmento. WebP estático também entra: o
// congelamento é só sob "reduzir animações" e desfaz ao desligar.
function isAnimatedImageName(nameOrUrl) {
  const clean = String(nameOrUrl || "").split(/[?#]/)[0].trim().toLowerCase();
  return clean.endsWith(".gif") || clean.endsWith(".webp");
}
// 34: URL de anexo/avatar/banner/icone so vira href/src com esquema
// seguro. Relativa (uploads/logo) e http/https sempre; blob: idem;
// data: so imagem raster (nunca data:text/html nem svg com script).
// javascript:/vbscript:/file:/protocol-relative/controle = "".
// Imagem externa http:// sobe p/ https:// (a CSP img-src só aceita
// https:/self/data/blob — http era bloqueado e virava ícone quebrado
// na página https do túnel); localhost/LAN fica como está.
function safeMediaUrl(url, kind) {
  let u = String(url ?? "").replace(/^[\u0000-\u0020]+/, "").trim();
  if (!u || /[\u0000-\u001f\u007f\\]/.test(u)) return "";
  if (/^\/\//.test(u)) return ""; // protocol-relative p/ fora
  const scheme = u.match(/^([a-z][a-z0-9+.-]*):/i);
  if (!scheme) return u; // relativa: /uploads/..., logo.png
  const s = scheme[1].toLowerCase();
  if (s === "http" && kind === "image") {
    const host = (u.slice(scheme[0].length).replace(/^\/\//, "")
      .split(/[/?#]/)[0].split("@").pop() || "")
      .replace(/:\d+$/, "");
    if (!isLocalOrLanHost(host))
      return "https://" + u.slice(scheme[0].length).replace(/^\/\//, "")
        .replace(/^([^/?#]+):80(?=[/?#]|$)/, "$1"); // :80 não existe em https
    return u;
  }
  if (s === "http" || s === "https" || s === "blob") return u;
  if (s === "data" &&
      /^data:image\/(png|jpeg|gif|webp);base64,[a-z0-9+/=]+$/i.test(u))
    return u;
  if (s === "data" && kind === "file" &&
      /^data:application\/pdf;base64,[a-z0-9+/=]+$/i.test(u))
    return u;
  return "";
}
// 30: tela cheia — plano puro conforme o que o aparelho oferece.
// iPhone Safari nao tem requestFullscreen em elemento (so video);
// sem nada, quem chama avisa em vez de falhar em silencio.
function fullscreenPlan(opts = {}) {
  if (opts.isFullscreen) return opts.hasExit ? "exit" : "unsupported";
  if (opts.hasRequest) return "request";
  if (opts.hasWebkitRequest) return "webkit";
  if (opts.hasVideoEnter) return "video";
  return "unsupported";
}
// 31: tetos de mensagens por conversa. Memoria = o que o servidor
// guarda por canal (500); DOM bem menor, com janela que revela o
// historico ao rolar p/ cima (sem apagar da memoria).
const MESSAGE_MEMORY_MAX = 500;
const MESSAGE_DOM_MAX = 300;
const MESSAGE_DOM_INITIAL = 200;
const MESSAGE_DOM_CHUNK = 100;
function trimMessageList(list, max, keepIds) {
  const arr = Array.isArray(list) ? list : [];
  const cap = Math.max(1, Math.floor(Number(max) || MESSAGE_MEMORY_MAX));
  if (arr.length <= cap) return arr;
  const keep = new Set(keepIds || []);
  const cut = arr.length - cap;
  return arr.filter((m, i) => i >= cut || (m && keep.has(m.id)));
}
// Janela do DOM (deslizante, teto MESSAGE_DOM_MAX): move =
// "initial" | "older" | "newer" | "end" | {around: indice} | null
// (null = so limita a janela atual ao total/teto).
function messageWindowPlan(total, start, shown, move) {
  const t = Math.max(0, Math.floor(Number(total) || 0));
  let st = Math.max(0, Math.floor(Number(start) || 0));
  let sh = Math.floor(Number(shown) || 0);
  if (move === "initial" || move === "end" ||
      (sh <= 0 && move !== "older" && move !== "newer" &&
       !(move && typeof move === "object"))) {
    sh = Math.min(t, MESSAGE_DOM_INITIAL);
    st = t - sh;
  } else if (move === "older") {
    const novo = Math.max(0, st - MESSAGE_DOM_CHUNK);
    sh += st - novo;
    st = novo;
  } else if (move === "newer") {
    const fim = Math.min(t, st + sh + MESSAGE_DOM_CHUNK);
    st = Math.max(0, fim - Math.max(sh, MESSAGE_DOM_INITIAL));
    sh = fim - st;
  } else if (move && typeof move === "object" &&
      Number.isFinite(move.around)) {
    const idx = Math.min(t - 1, Math.max(0, Math.floor(move.around)));
    st = Math.max(0, idx - 50);
    sh = Math.min(MESSAGE_DOM_MAX, t - st);
    if (st + sh <= idx) { st = Math.max(0, idx - MESSAGE_DOM_MAX + 1); sh = t - st; }
  }
  sh = Math.min(sh, MESSAGE_DOM_MAX, t);
  st = Math.min(st, Math.max(0, t - sh));
  // janela que encosta no fim mostra o fim (mensagem nova entra)
  if (st + sh > t) sh = t - st;
  return { start: st, shown: sh, end: st + sh,
    hiddenOlder: st, hiddenNewer: t - (st + sh) };
}
// 29: fim de upload so devolve o foco ao compositor se nenhum modal
// esta aberto e o compositor esta visivel (Enter atras de modal
// enviava sem ver).
function uploadFocusPlan(opts = {}) {
  return !opts.modalOpen && !!opts.composerVisible;
}
// 33: trava de execucao unica do ciclo de estatisticas WebRTC —
// ciclo lento (getStats demorando) nao roda em paralelo consigo
// mesmo; geracao invalida resultado de ciclo cancelado/fechado.
function createStatsGate() {
  let running = false, generation = 0;
  return {
    tryBegin() {
      if (running) return 0;
      running = true;
      return ++generation;
    },
    isCurrent(gen) { return running && gen === generation; },
    end(gen) { if (gen === generation) running = false; },
    cancel() { generation++; running = false; },
    get running() { return running; },
  };
}
// 66: RMS do "falando" sem alocar (quem chama reusa o buffer).
function speakingRms(data, stride = 1) {
  if (!data || !data.length) return 0;
  // 2.20.0 (64): stride amostra 1 a cada N — detecção de voz não
  // precisa dos 512 pontos a cada 90ms por pessoa.
  const step = Math.max(1, Math.floor(Number(stride) || 1));
  let sum = 0, n = 0;
  for (let i = 0; i < data.length; i += step) {
    const x = (data[i] - 128) / 128;
    sum += x * x;
    n++;
  }
  return n ? Math.sqrt(sum / n) : 0;
}
// 35: anexo ja subiu, falta entregar a mensagem. "queued" = nunca
// saiu pelo WebSocket (seguro reenviar sozinho ao reconectar);
// "uncertain" = saiu sem ack e a conexao caiu (pode ter postado:
// nao reenvia sozinho, oferece reenvio manual sem re-upload).
function attachmentFlushPlan(entries, authed) {
  const list = Array.isArray(entries) ? entries : [];
  if (!authed) return { send: [], prompt: [] };
  return {
    send: list.filter((e) => e && e.state === "queued").map((e) => e.id),
    prompt: list.filter((e) => e && e.state === "uncertain").map((e) => e.id),
  };
}
// 58: editar apagando tudo nao cancela em silencio.
function editSavePlan(content, original) {
  const c = String(content ?? "").trim();
  if (!c) return "empty";
  return c === String(original ?? "") ? "unchanged" : "save";
}
// 56: texto honesto do atalho — mouse so no apertar-para-falar.
function shortcutButtonLabel(kind, label) {
  const cur = label || "nenhum";
  return kind === "ptt"
    ? `${cur} — clique e aperte uma tecla ou botão do mouse`
    : `${cur} — clique e aperte uma tecla (mouse só no apertar para falar)`;
}
function shortcutCaptureLabel(kind) {
  return kind === "ptt"
    ? "Aperte uma tecla ou botão do mouse (Mouse 2/3/4/5)… (Esc cancela)"
    : "Aperte uma tecla do teclado… (Esc cancela · Delete apaga o atalho)";
}
// 61: toast nao expira em aba oculta sem ninguem ver.
function toastExpiryPlan(hidden, remainingMs) {
  const ms = Math.max(0, Number(remainingMs) || 0);
  return hidden ? { action: "pause", remainingMs: ms }
    : { action: "run", remainingMs: ms };
}

// Pós-2.27.0 (cliente): fila de toast — aviso importante não é
// apagado pelo próximo aviso comum, e repetido não enfileira 2x.
function toastIsImportant(msg, ms) {
  return Number(ms) >= 7000 || /^[⚠🔐📞]/.test(String(msg || ""));
}
// Auditoria pós-2.32.0 (30): fila de anúncios liberava o próximo
// após 900ms fixos — anúncio longo era cortado no meio pelo próximo.
// Prazo proporcional ao tamanho (~45ms/caractere, piso p/ anúncio
// curto e teto p/ a fila não travar atrás de um texto enorme).
function announceHoldMs(message) {
  const len = String(message ?? "").length;
  return Math.min(10000, Math.max(1400, 700 + len * 45));
}
// Auditoria pós-2.32.0 (8): marco de download p/ leitor de tela —
// só 25/50/75% (início/fim/erro são toasts próprios); sem total,
// nenhum marco (bytes a cada pedaço era o defeito).
function downloadMilestone(received, total, announced) {
  const all = Number(total) || 0;
  if (all <= 0) return 0;
  const pct = Math.min(100,
    Math.floor(Math.max(0, Number(received) || 0) / all * 100));
  const milestone = pct >= 75 ? 75 : pct >= 50 ? 50 : pct >= 25 ? 25 : 0;
  return milestone > (Number(announced) || 0) ? milestone : 0;
}
function toastEnqueue(queue, item, maxQueue = 4) {
  const q = Array.isArray(queue) ? queue.slice() : [];
  if (!item || !String(item.msg || "").trim()) return q;
  if (q.some((x) => x.msg === item.msg)) return q; // repetido: já está na fila
  if (item.important) {
    const at = q.findIndex((x) => !x.important);
    if (at < 0) q.push(item); else q.splice(at, 0, item);
  } else q.push(item);
  while (q.length > Math.max(1, maxQueue)) {
    const drop = q.findIndex((x) => !x.important);
    q.splice(drop < 0 ? 0 : drop, 1); // comum mais velho sai primeiro
  }
  return q;
}
// Datas: diferença de calendário local (não 24h fixas — DST e
// virada de meia-noite) e timestamp inválido nunca vira "Invalid Date".
function calendarDayDiff(ts, nowMs) {
  const t = Number(ts), n = Number(nowMs);
  if (!Number.isFinite(t) || t <= 0 || !Number.isFinite(n)) return null;
  const day = (ms) => { const d = new Date(ms);
    return Date.UTC(d.getFullYear(), d.getMonth(), d.getDate()); };
  return Math.round((day(n) - day(t)) / 86400000);
}
function dateDividerKind(ts, nowMs) {
  const diff = calendarDayDiff(ts, nowMs);
  if (diff === null) return "invalida";
  if (diff === 0) return "hoje";
  if (diff === 1) return "ontem";
  return "data";
}
// Teclado do celular: quanto da janela o teclado cobre (visualViewport).
// Diferença pequena é barra do navegador, não teclado.
function keyboardInsetPx(innerHeight, vvHeight, vvOffsetTop, vvScale) {
  // pós-2.29.0 (8): pinch zoom encolhe o visualViewport igual ao
  // teclado — sem a escala, dar zoom encolhia o app (--kb-inset).
  // A altura visual × escala volta às coordenadas do layout: zoom
  // puro dá inset ~0; teclado de verdade continua contando.
  const rawScale = Number(vvScale);
  const scale = Number.isFinite(rawScale) && rawScale > 1 ? rawScale : 1;
  const inset = (Number(innerHeight) || 0) -
    (Number(vvHeight) || 0) * scale - (Number(vvOffsetTop) || 0);
  return inset >= 80 ? Math.round(inset) : 0;
}
// Imagem reserva: o que fazer quando um <img> falha, por marcação.
function imageFallbackPlan(marks, src) {
  const m = marks || {};
  if (m.avatarInitial !== undefined) return "inicial";
  if (m.imgFallbackSrc && !String(src || "").endsWith(m.imgFallbackSrc))
    return "reserva";
  if (m.imgRemove) return "remover";
  if (String(src || "").startsWith("/uploads/") && !m.fstUploadRetry)
    return "tentar-upload";
  return "ocultar"; // nunca ícone quebrado (link preview, thumb, anexo)
}
// Confirmação própria: ação destrutiva ganha botão vermelho e foco
// inicial no Cancelar (Enter distraído não apaga nada).
function confirmDialogPlan(text) {
  const t = String(text || "");
  const danger = /^(apagar|banir|expulsar|revogar|remover|limpar|desconectar|derrubar|parar o vídeo|resetar)/i
    .test(t.trim());
  return { danger, okLabel: danger ? "Sim, confirmar" : "Confirmar",
    focusCancel: danger };
}
// Reconstrução: assinatura barata do HTML — desenho igual ao
// anterior não toca no DOM (foco/rolagem/imagens ficam).
function renderSignature(html) {
  const str = String(html ?? "");
  let h = 2166136261;
  for (let i = 0; i < str.length; i++) {
    h ^= str.charCodeAt(i);
    h = Math.imul(h, 16777619);
  }
  return str.length + ":" + (h >>> 0).toString(36);
}

/* === lógica pura (testável) — fim === */

// ---------------------------------------------------------------------------
// Temas (estilo Discord; padrão Ônix, escolha salva neste navegador)
// ---------------------------------------------------------------------------
const THEMES = [
  { id: "claro", name: "Claro", group: "padrao", light: true, swatch: "#ffffff" },
  { id: "cinza", name: "Cinza", group: "padrao", swatch: "#4a4c54" },
  { id: "escuro", name: "Escuro", group: "padrao", swatch: "#313338" },
  { id: "onix", name: "Ônix", group: "padrao", swatch: "#000000" },
  { id: "dispositivo", name: "Mesmo do dispositivo", group: "padrao",
    swatch: "linear-gradient(135deg,#ffffff 50%,#000000 50%)", symbol: "⟳" },
  { id: "menta", name: "Menta", group: "colorido", light: true, swatch: "linear-gradient(135deg,#a7f3d0,#d9f99d)" },
  { id: "por-do-sol", name: "Pôr do sol", group: "colorido", light: true, swatch: "linear-gradient(135deg,#ffd6a5,#ffadad)" },
  { id: "lavanda", name: "Lavanda", group: "colorido", light: true, swatch: "linear-gradient(135deg,#d0bfff,#a5d8ff)" },
  { id: "algodao-doce", name: "Algodão-doce", group: "colorido", light: true, swatch: "linear-gradient(135deg,#ffc8dd,#bde0fe)" },
  { id: "limao", name: "Limão", group: "colorido", light: true, swatch: "linear-gradient(135deg,#fdffb6,#caffbf)" },
  { id: "ceu", name: "Céu", group: "colorido", light: true, swatch: "linear-gradient(135deg,#a2d2ff,#e0fbfc)" },
  { id: "areia", name: "Areia", group: "colorido", light: true, swatch: "linear-gradient(135deg,#ffe5d9,#d8e2dc)" },
  { id: "rosa-pastel", name: "Rosa pastel", group: "colorido", light: true, swatch: "linear-gradient(135deg,#ffb3c6,#ffc8dd)" },
  { id: "crepusculo", name: "Crepúsculo", group: "colorido", swatch: "linear-gradient(135deg,#3a1c71,#b83a5e 55%,#c65d3b)" },
  { id: "neon", name: "Neon", group: "colorido", swatch: "linear-gradient(135deg,#1a0533,#7b2ff7,#f107a3)" },
  { id: "floresta", name: "Floresta", group: "colorido", swatch: "linear-gradient(135deg,#052e16,#14532d,#3f6212)" },
  { id: "vinho", name: "Vinho", group: "colorido", swatch: "linear-gradient(135deg,#200122,#6f0000)" },
  { id: "oceano", name: "Oceano profundo", group: "colorido", swatch: "linear-gradient(135deg,#000428,#004e92)" },
  { id: "ametista", name: "Ametista", group: "colorido", swatch: "linear-gradient(135deg,#1e1b4b,#6d28d9)" },
  { id: "terra", name: "Terra", group: "colorido", swatch: "linear-gradient(135deg,#2b1d16,#6f4e37)" },
  { id: "azul-royal", name: "Azul royal", group: "colorido", swatch: "linear-gradient(135deg,#000046,#1e3a8a,#2563eb)" },
];
const deviceThemeQuery = typeof matchMedia === "function"
  ? matchMedia("(prefers-color-scheme: light)") : null;
function resolveTheme(choice) {
  if (choice === "dispositivo") return deviceThemeQuery && deviceThemeQuery.matches ? "claro" : "escuro";
  return THEMES.some((t) => t.id === choice) ? choice : "onix";
}
// Etapa A (69): a barra do navegador/PWA acompanha o tema — tema
// claro com theme-color preto ficava com faixa preta no topo.
// pós-2.23.0 (38): a cor mora só no CSS (--theme-color por tema);
// o mapa duplicado daqui saiu. O script inline do index.html
// mantém a cópia pré-pintura (hash CSP — não mexer sem o servidor).
function applyTheme() {
  settings.theme = normalizeThemeId(settings.theme); // 2.20.0 (61)
  const resolved = resolveTheme(settings.theme);
  document.documentElement.dataset.theme = resolved;
  const meta = THEMES.find((t) => t.id === resolved);
  document.documentElement.style.colorScheme = meta && meta.light ? "light" : "dark";
  const themeMeta = document.querySelector('meta[name="theme-color"]');
  if (themeMeta) {
    const cor = getComputedStyle(document.documentElement)
      .getPropertyValue("--theme-color").trim();
    themeMeta.setAttribute("content", cor || "#000000");
  }
  refreshRoleColors(); // (5) cargo inline acompanha a família nova
}
function selectTheme(id) {
  settings.theme = normalizeThemeId(id);
  saveSettings();
  applyTheme();
  renderThemePicker();
}
// Acessibilidade local: fonte das mensagens, densidade e animações.
// prefers-reduced-motion do sistema também é respeitado.
// Pós-2.28.0 (37): trocar a preferência no sistema reaplica ao
// vivo (antes só valia ao recarregar/reabrir configurações).
const reducedMotionQuery = typeof matchMedia === "function"
  ? matchMedia("(prefers-reduced-motion: reduce)") : null;
function applyA11y() {
  const size = clamp(Number(settings.fontSize) || 15, 12, 20);
  document.documentElement.style.setProperty("--msg-font-size", size + "px");
  document.body.classList.toggle("density-compact", settings.density === "compacta");
  const systemReduce = !!(reducedMotionQuery && reducedMotionQuery.matches);
  document.body.classList.toggle("reduce-motion", !!settings.reduceMotion || systemReduce);
  syncAnimatedImages(); // (21) GIF/WebP animado não obedece CSS
}
if (reducedMotionQuery) {
  if (reducedMotionQuery.addEventListener)
    reducedMotionQuery.addEventListener("change", applyA11y);
  else if (reducedMotionQuery.addListener)
    reducedMotionQuery.addListener(applyA11y); // Safari antigo
}
// Pós-2.26.0 (21): "reduzir animações" (ajuste ou sistema) congela
// GIF/WebP animado num quadro parado (canvas -> PNG); desligar
// restaura o original. Anexo é same-origin (canvas limpo); prévia
// de link externa pode contaminar o canvas — aí fica como está,
// sem quebrar a imagem. Teto de 1280px no quadro p/ não virar um
// dataURL gigante de um GIF enorme.
function freezeAnimatedImage(img) {
  if (!document.body.classList.contains("reduce-motion")) return;
  if (!img || img.dataset.frozenSrc) return;
  const src = img.dataset.animatedSrc || img.getAttribute("src") || "";
  if (!isAnimatedImageName(src)) return;
  if (!img.complete || !img.naturalWidth) return; // load chama de novo
  try {
    const scale = Math.min(1, 1280 / Math.max(img.naturalWidth, img.naturalHeight));
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(img.naturalWidth * scale));
    canvas.height = Math.max(1, Math.round(img.naturalHeight * scale));
    canvas.getContext("2d").drawImage(img, 0, 0, canvas.width, canvas.height);
    img.dataset.animatedSrc = src;
    img.dataset.frozenSrc = "1";
    img.src = canvas.toDataURL("image/png");
  } catch { img.dataset.frozenSrc = "failed"; }
}
function syncAnimatedImages() {
  const reduce = document.body.classList.contains("reduce-motion");
  document.querySelectorAll("img.att-img, #lightbox-img, img.link-preview-img")
    .forEach((img) => {
      if (reduce) freezeAnimatedImage(img);
      else if (img.dataset.frozenSrc === "1" && img.dataset.animatedSrc) {
        const original = img.dataset.animatedSrc;
        delete img.dataset.frozenSrc;
        delete img.dataset.animatedSrc; // (6) não restaura de novo
        img.src = original;
      } else if (img.dataset.frozenSrc === "failed") {
        delete img.dataset.frozenSrc; // tentar de novo ao religar
      }
    });
}
document.addEventListener("load", (e) => {
  const el = e.target;
  if (el && el.tagName === "IMG" &&
      (el.classList.contains("att-img") ||
       el.classList.contains("link-preview-img") ||
       el.id === "lightbox-img"))
    freezeAnimatedImage(el);
}, true);
function renderThemePicker() {
  // pós-2.29.0 (10): reconstruir a grade destruía o botão focado
  // (foco caía no body ao trocar de tema pelo teclado/clique)
  const focusedThemeId = document.activeElement &&
    document.activeElement.dataset
    ? document.activeElement.dataset.themeId : null;
  settings.theme = normalizeThemeId(settings.theme); // 2.20.0 (61)
  const current = THEMES.find((t) => t.id === settings.theme);
  for (const [gridId, group] of [["theme-default-grid", "padrao"], ["theme-color-grid", "colorido"]]) {
    const grid = $(gridId);
    if (!grid) continue;
    grid.innerHTML = THEMES.filter((t) => t.group === group).map((t) => `
      <div class="theme-option${t.id === settings.theme ? " selected" : ""}">
        <button type="button" class="theme-swatch${t.id === settings.theme ? " selected" : ""}"
          data-theme-id="${t.id}" title="${escapeHtml(t.name)}" aria-label="Tema ${escapeHtml(t.name)}"
          aria-pressed="${t.id === settings.theme}">
          <span class="theme-mini" data-theme="${t.id === "dispositivo" ? resolveTheme("dispositivo") : t.id}" style="background:${t.swatch}" aria-hidden="true">
            <span class="tm-side"><i style="width:80%"></i><i style="width:100%"></i><i style="width:65%"></i><i style="width:75%"></i></span>
            <span class="tm-chat">
              <span class="tm-msg"><i class="tm-av"></i><i class="tm-name" style="width:34%"></i></span>
              <i class="tm-text" style="width:82%"></i>
              <span class="tm-msg"><i class="tm-av alt"></i><i class="tm-name alt" style="width:28%"></i></span>
              <i class="tm-text" style="width:64%"></i>
              <i class="tm-input"></i>
            </span>
          </span>
          <span class="theme-card-foot">
            <span class="theme-name">${escapeHtml(t.name)}</span>
            ${t.id === "onix" ? '<span class="theme-default-badge">padrão</span>' : ""}
            <span class="theme-check" aria-hidden="true">${icon("check")}</span>
          </span>
        </button>
      </div>`).join("");
    grid.querySelectorAll("[data-theme-id]").forEach((btn) => {
      btn.addEventListener("click", () => selectTheme(btn.dataset.themeId));
    });
    wireRovingGrid(grid, "[data-theme-id]");
  }
  if (focusedThemeId) {
    const equivalent = document.querySelector(
      `[data-theme-id="${CSS.escape(focusedThemeId)}"]`);
    if (equivalent && document.activeElement !== equivalent)
      equivalent.focus({ preventScroll: true });
  }
  const label = $("theme-current");
  if (label && current) {
    label.textContent = settings.theme === "dispositivo"
      ? `Tema atual: Mesmo do dispositivo (agora ${resolveTheme("dispositivo") === "claro" ? "Claro" : "Escuro"}, seguindo o sistema).`
      : `Tema atual: ${current.name}.`;
  }
}
if (deviceThemeQuery && deviceThemeQuery.addEventListener) {
  deviceThemeQuery.addEventListener("change", () => {
    if (settings.theme === "dispositivo") { applyTheme(); renderThemePicker(); }
  });
}
applyTheme();
applyA11y();

// Item 26: duas abas do mesmo navegador não sincronizavam o estado
// local — mudar tema/volume/etc. numa aba só valia na outra ao
// recarregar, e a outra ainda REVERTIA a mudança na próxima
// gravação dela (settings inteiro velho por cima). O evento
// storage (só dispara nas OUTRAS abas) traz o settings novo: o
// merge preserva o que esta aba mexeu e ainda não gravou, aplica
// ao vivo o que é seguro aplicar e NÃO regrava quando não há
// sujeira local (sem loop de ida e volta entre as abas).
// Dispositivo/processamento de mic/câmera NÃO trocam no meio da
// chamada por causa da outra aba: valem na próxima entrada/aplicar
// (a escolha fica salva e o formulário aberto acompanha).
function refreshSettingsFormFromSettings(prev) {
  const modal = $("settings-modal");
  if (!modal || modal.classList.contains("hidden")) return;
  const set = (id, value) => {
    const el = $(id);
    if (!el || document.activeElement === el) return;
    if (el.type === "checkbox" || el.type === "radio")
      el.checked = !!value;
    else if (el.tagName === "SELECT") {
      if ([...el.options].some((o) => o.value === String(value)))
        el.value = String(value);
    } else el.value = value;
  };
  set("set-input-vol", settings.inputVol);
  set("set-output-vol", settings.outputVol);
  set("set-echo", settings.echo);
  set("set-noise", settings.noise);
  set("set-noise-strong", settings.noiseStrong);
  set("set-agc", settings.agc);
  set("set-game-presence", settings.gamePresence);
  // texto digitado e ainda não aplicado nesta aba não é apagado
  const extra = $("set-game-extra");
  if (extra && document.activeElement !== extra &&
      extra.value === (prev.gameExtra || ""))
    extra.value = settings.gameExtra || "";
  set("set-mode-vad", settings.mode === "vad");
  set("set-mode-ptt", settings.mode === "ptt");
  set("set-vad", settings.vadSensitivity);
  set("set-ptt-delay", settings.pttDelayMs);
  set("set-screen-quality", settings.screenQuality);
  set("set-notif", settings.notifications);
  set("set-sounds", settings.soundsEnabled);
  set("set-ducking", settings.duckingEnabled);
  set("set-ducking-intensity", settings.duckingIntensity);
  set("set-sounds-vol", settings.soundsVolume);
  set("set-voice-bitrate", settings.voiceBitrateKbps);
  set("set-voice-stereo", settings.voiceStereo);
  set("set-screen-stereo", settings.screenAudioStereo);
  set("set-screen-audio-bitrate", settings.screenAudioBitrateKbps);
  set("set-soundboard", settings.soundboardEnabled);
  set("set-soundboard-vol", settings.soundboardVolume);
  set("set-screen-preview", settings.screenPreview !== false);
  set("set-font-size", settings.fontSize);
  set("set-density", settings.density);
  set("set-reduce-motion", settings.reduceMotion);
  set("set-mic-id", settings.micId);
  set("set-speaker-id", settings.speakerId);
  set("set-camera-id", settings.cameraId);
  const labels = [
    ["set-input-vol-label", settings.inputVol + "%"],
    ["set-output-vol-label", settings.outputVol + "%"],
    ["set-vad-label", settings.vadSensitivity + "%"],
    ["set-ptt-delay-label", settings.pttDelayMs + " ms"],
    ["set-ducking-intensity-label", settings.duckingIntensity + "%"],
    ["set-sounds-vol-label", settings.soundsVolume + "%"],
    ["set-soundboard-vol-label", settings.soundboardVolume + "%"],
    ["set-font-size-label", settings.fontSize + "px"],
  ];
  for (const [id, text] of labels) {
    const el = $(id);
    if (el) el.textContent = text;
  }
  updateSettingsModeRows();
  refreshShortcutButtons();
  renderThemePicker();
  syncRangeValueTexts();
}
function applyExternalSettings(prev) {
  const changed = (k) =>
    JSON.stringify(prev[k]) !== JSON.stringify(settings[k]);
  if (changed("theme")) {
    applyTheme();
    if ($("theme-default-grid")) renderThemePicker();
  }
  applyA11y(); // fonte/densidade/animações (barato e idempotente)
  if (voice.inputGain)
    voice.inputGain.gain.value = settings.inputVol / 100;
  applyAllVolumes(); // voz/transmissão de cada pessoa + saída
  updateDucking();
  const ytVol = $("yt-volume");
  if (ytVol && document.activeElement !== ytVol)
    ytVol.value = settings.ytVolume;
  if (yt.ready && yt.player && yt.player.setVolume) {
    try { yt.player.setVolume(effectiveYtVolume()); } catch {}
  }
  if (changed("screenQuality")) {
    const sel = $("screen-quality");
    if (sel) sel.value = settings.screenQuality;
    if (voice.screenStream) onScreenQualityChange().catch(() => {});
  }
  if (changed("collapsedCats")) renderChannels();
  if (changed("speakerId")) {
    state.effectiveSpeakerId = settings.speakerId || "";
    applySpeakerEverywhere();
  }
  if (changed("mode") || changed("pttCode") ||
      changed("muteCode") || changed("deafenCode")) {
    if (settings.mode === "vad") {
      voice.pttOpen = false; voice.pttDown = false;
    }
    updateMicGate();
    syncGlobalShortcuts();
  }
  if (changed("voiceBitrateKbps") || changed("screenAudioBitrateKbps") ||
      changed("screenAudioStereo"))
    applyAllAudioBitrates();
  if (changed("screenPreview")) {
    sendVoiceState();
    if (settings.screenPreview && voice.screenStream)
      startPreviewLoop();
    else stopPreviewLoop();
  }
  if (changed("gamePresence") || changed("gameExtra"))
    syncGamePresenceToApp();
  refreshSettingsFormFromSettings(prev);
}
window.addEventListener("storage", (e) => {
  if (!e || !e.key) return;
  // cache em memória acompanha qualquer chave (senão esta aba
  // reverte a outra na próxima gravação daquela chave)
  fstStorage.noteExternal(e.key, e.newValue);
  if (e.key !== SETTINGS_KEY || e.newValue == null) return;
  let incoming;
  try {
    incoming = normalizeSettings(
      JSON.parse(e.newValue || "{}"), defaultSettings);
  } catch { return; }
  const prev = settings;
  const merged = mergeExternalSettings(
    settings, incoming, lastSavedSettings);
  if (JSON.stringify(merged.settings) === JSON.stringify(prev) &&
      !merged.dirtyKeys.length)
    return; // igual ao daqui: nada a fazer (e nada a regravar)
  settings = merged.settings;
  // o que veio de fora já está gravado; a sujeira local continua
  // sendo sujeira até a regravação do merge abaixo
  lastSavedSettings = JSON.parse(JSON.stringify(incoming));
  try {
    applyExternalSettings(prev);
  } catch (err) {
    reportClientError("sincronizar configurações de outra aba", err);
  }
  // só regrava se esta aba tinha mudança ainda não gravada: o
  // merge vai p/ a outra aba, que o recebe sem sujeira e não
  // devolve — uma ida só, sem loop nem reversão
  if (merged.dirtyKeys.length) saveSettingsDebounced();
});

// Pós-2.26.0 (3): PIN lembrado amarrado ao apelido (ver
// normalizeSavedPins). A chave global antiga sai na migração.
let savedPins = {};
try {
  savedPins = normalizeSavedPins(
    JSON.parse(fstStorage.getItem("fst-pin-v2") || "null"),
    fstStorage.getItem("fst-pin") || "", settings.nick);
  fstStorage.setItem("fst-pin-v2",
    JSON.stringify({ v: 2, pins: savedPins }));
  fstStorage.removeItem("fst-pin");
} catch { savedPins = {}; }
function storeSavedPin(nick, pin) {
  savedPins = withSavedPin(savedPins, nick, pin);
  try {
    fstStorage.setItem("fst-pin-v2",
      JSON.stringify({ v: 2, pins: savedPins }));
  } catch {}
}
let myUserId = fstStorage.getItem("fst-user-id") || "";
if (!myUserId) {
  myUserId = (crypto.randomUUID ? crypto.randomUUID() : "u" + Date.now() + Math.random().toString(16).slice(2));
  try { fstStorage.setItem("fst-user-id", myUserId); } catch {}
}
// Segredo deste aparelho (2.6.0): emitido pelo servidor uma vez e
// guardado só aqui. O user_id é público (presença/mensagens); é o
// segredo que prova que este aparelho é o dono daquele user_id.
let myDeviceSecret = "";
try { myDeviceSecret = fstStorage.getItem("fst-device-secret") || ""; } catch {}
function storeDeviceIdentity(userId, secret) {
  if (userId) {
    myUserId = userId;
    try { fstStorage.setItem("fst-user-id", myUserId); } catch {}
  }
  if (secret) {
    myDeviceSecret = secret;
    try { fstStorage.setItem("fst-device-secret", myDeviceSecret); } catch {}
  }
}

// ---------------------------------------------------------------------------
// Estado geral
// ---------------------------------------------------------------------------
const state = {
  ws: null, connected: false, authed: false,
  clientId: null, name: settings.nick || "",
  senha: fstStorage.getItem("fst-senha") || fstSessionStorage.getItem("fst-senha") || "",
  pinCode: savedPinFor(savedPins, settings.nick), // código lembrado DESTE apelido (3)
  hasPin: false, // meu apelido tem código pessoal (welcome/pin_updated)
  senhaRequired: false,
  iceServers: [{ urls: "stun:stun.l.google.com:19302" }],
  serverOffsetMs: 0, // server_time - Date.now()
  channels: [], categories: [], messages: {}, users: [], pins: {}, // pins: channelId -> [messageId]
  memberSince: {}, // apelido(minúsc.) -> primeira entrada (epoch ms)
  rulesPending: false, // preciso aceitar as regras antes de conversar
  rulesAcceptedVersion: 0, // versão das regras que já aceitei (item 80)
  voiceChatChannel: null, // chat de texto da sala de voz aberto (id)
  profiles: {}, profile: null, // apelido(minúsc.) -> perfil; meu perfil
  isOwner: false, donoEnabled: false,
  myPermissions: [], myTimeout: null, // permissões do meu cargo / castigo
  donoSenha: fstSessionStorage.getItem("fst-dono-senha") || "",
  dmCurrent: null, dms: {}, dmUnread: {}, dmTyping: {}, // DM 1x1 por apelido
  dmPins: {}, // apelido do outro -> [messageId] fixados na DM (2.7.0)
  pinMessages: {}, // channelId -> [mensagem] conteúdo das fixadas (66)
  dmPinMessages: {}, // apelido do outro -> [mensagem] idem na DM (66)
  // social 2.7.0: silêncio sincronizado, membros conhecidos (offline),
  // resumo das DMs e conversas fechadas neste aparelho
  notifyPrefs: normalizeNotifyPrefs(null),
  pendingNotifyPrefs: null, // {nick, prefs} mudança feita sem conexão
  knownMembers: [], dmSummaries: [], closedDms: {},
  knownOwnerNames: new Set(), // donos já vistos nesta sessão (offline 👑)
  dmSearch: null, // {nick, query, messages, pending} busca na DM (2.7.0)
  currentChannel: "geral",
  // histórico sob demanda (L1): o que já foi carregado nesta sessão e
  // os metadados do resto (contagens) vindos no welcome
  loadedChannels: new Set(), loadedDms: new Set(), historyMeta: null,
  historyRequests: new Map(), // chave -> {attempt, timer} pedido em voo/retry (58)
  historyWarned: new Set(), // chaves já avisadas na tela (demorando)
  helloSent: false, // hello já mandado neste socket (sem duplicar)
  unread: {}, typing: {}, // channelId -> {clientId: {name, until}}
  unreadMentions: {}, // channelId -> menções não-lidas (destaque)
  mentionsUnread: 0, mentionsItems: null, // caixa de menções (2.5.0)
  reconnectDelay: 1000, reconnectTimer: null, pingTimer: null,
  lastWsMsgAt: 0, pingSentAt: 0, watchdogTimer: null, // conexão zumbi
  entryBlocked: false, // banido/expulso: não reconectar em loop
  bans: null, ownerLog: null, // null = ainda não pedido/sem resposta
  ownerPins: null, // apelidos com código pessoal (só dono recebe)
  admin: null, adminAt: 0, // snapshot do painel + hora dele (19)
  invites: [], // convites (só dono; snapshot/invites_updated, sem código)
  adminTab: "overview",
  roles: [], userRoles: {}, // cargos (um por apelido, com permissões)
  server: { name: "FST", subtitle: "Fracos e sem talento", icon: null,
            afk_enabled: true, afk_minutes: 60, afk_channel_id: null,
            rules_enabled: false, rules_text: "", rules_version: 1,
            link_preview_enabled: true },
  vapidPublicKey: "", // chave pública de push (welcome/config)
  effectiveSpeakerId: null, // saída escolhida se existir; "" = padrão
  wantVoiceChannel: null, // canal de voz para (re)entrar após conectar
};
const voice = {
  channelId: null,
  peers: new Map(), // clientId -> peer
  micRawStream: null, processedTrack: null, processedStream: null,
  audioCtx: null, micSource: null, inputGain: null, micAnalyser: null,
  outputCtx: null, // saída amplificada (volume por pessoa acima de 100%)
  camStream: null, screenStream: null,
  muted: false, deafened: false,
  serverMuted: false, serverDeafened: false, // forçado pelo dono
  speakBlocked: false, // sem permissão de falar nesta sala (2.8.0)
  afkMuted: false, // na sala AFK: totalmente mutado (derivado do servidor)
  vadOpen: false, vadHangoverUntil: 0,
  pttDown: false, pttOpen: false, pttReleaseTimer: null,
  speaking: false, meterTimer: null,
  connPaused: false, pausedTrackStates: null, // trilhas pausadas sem conexão
  joinGen: 0, joinPendingGen: null, // geração do joinVoice: último clique vence
  camOpening: false, screenOpening: false, camReplacing: false,
  micLost: false, // mic sumiu/ended: desligado, só volta se a pessoa pedir (74)
  micSwitchGen: 0, // troca de mic: só a última vale (40)
  previewGen: 0, // prévia de tela: parar/sair invalida captura em voo (60)
  camGen: 0, screenGen: 0, // parar câmera/tela invalida abertura/troca em voo
  denoiseNode: null, pipelineGen: 0,
  screenBitrateApplied: null, screenReducedNoticedAt: 0,
};

// Estado de exibição do palco (só local: não afeta os outros)
const layout = {
  focusedKey: null,      // null = grade | "yt" | chave do quadro focado
  notWatching: new Set(),// chaves de transmissão/câmera que não estou assistindo
  seenScreens: new Set(),// transmissões de tela já vistas (live nova não abre sozinha)
  pendingWatch: new Set(),// peerIds: cliquei Assistir, trilha ainda não chegou
  pendingCameraWatch: new Set(),// peerIds: voltei a assistir a câmera, trilha a caminho
  ytWatching: true,      // false = ocultei o vídeo do YouTube só para mim
  ytPanelOpen: false,    // painel do YouTube aberto no palco
  chatOpen: true,
  chatUnread: 0,
  membersOpen: true,
  membersMobileOpen: false, // membros como painel sobreposto (celular e janela estreita, item 9)
  previews: {}, // clientId -> {image, at} miniatura da live (prévia)
};
// Sair da sala/desconectar apaga a memória da live: ao voltar, a
// transmissão em andamento é tratada como nova (prévia + Assistir),
// em vez de herdar estado velho de uma sessão de peer que já morreu.
function resetLiveWatchState() {
  layout.seenScreens.clear();
  layout.notWatching.clear();
  layout.pendingWatch.clear();
  layout.pendingCameraWatch.clear();
  layout.previews = {};
}

// --- celular 2.10.0: gaveta, telas alternadas, busca do cabeçalho ---
const MOBILE_MQ = "(max-width: 760px)";
function isMobileWidth() {
  return typeof window !== "undefined" && window.matchMedia &&
    window.matchMedia(MOBILE_MQ).matches;
}
// 2.15.0 (item 7): Palco | Chat alternados até 900px (celular E
// janela estreita de desktop); acima, lado a lado como sempre.
const STAGE_CHAT_MQ = "(max-width: 900px)";
function isStageChatAlternateWidth() {
  return typeof window !== "undefined" && window.matchMedia &&
    window.matchMedia(STAGE_CHAT_MQ).matches;
}
// 2.15.0 (item 9): fecha os painéis transitórios (menu/emoji/⋯ do
// palco/soundboard/cabeçalho/autocompletar). Quem abre uma camada
// maior (modal, admin, chamada, regras, gaveta, membros) fecha os
// transitórios antes: nada fica flutuando sobre o modal nem preso
// atrás da chamada, inclicável. Pilha completa no style.css.
// Item 11: fechar o soundboard com o foco dentro (✕ pelo teclado
// OU pelo clique — clique foca o ✕ e o painel some) devolve o foco
// p/ o botão que abre, em vez de cair no body. Foco já fora do
// painel (clique em outro controle) não é roubado.
function restoreSoundboardFocus() {
  const panel = $("soundboard-panel");
  const ae = document.activeElement;
  if (!panel || !ae || !panel.contains(ae)) return;
  const target = [$("vc-soundboard"), $("vc-mic")]
    .find((el) => el && elementVisibleForFocus(el));
  if (target) target.focus({ preventScroll: true });
}
function closeSoundboardPanel() {
  const panel = $("soundboard-panel");
  if (!panel || panel.classList.contains("hidden")) return;
  panel.classList.add("hidden");
  const btn = $("vc-soundboard");
  if (btn) btn.setAttribute("aria-expanded", "false");
  syncStageControlsReserve();
  restoreSoundboardFocus(); // item 11
}
function closeTransientPanels() {
  closeContextMenu({ restoreFocus: false });
  closeEmojiPanel({ restoreFocus: false });
  closeStageMoreMenu();
  closeSoundboardPanel();
  closeHeadPanels();
  closeAutocomplete(); // 2.20.0 (55): sincroniza aria-expanded
}
// Item 1: modal/menu/painel sempre por cima — e a gaveta fecha ao
// abrir qualquer um deles (nada nasce atrás dela, inclicável). O
// z-index no CSS é a segunda trava (gaveta 120 < modais/menus).
// 2.18.0 (item 35): gaveta fechada no celular sai da ordem do Tab e
// do leitor de tela (inert + aria-hidden; o CSS tambem esconde com
// visibility). No desktop a sidebar e coluna normal, sempre ativa.
function syncDrawerA11y() {
  const sidebar = $("sidebar");
  const btn = $("btn-drawer");
  const open = document.body.classList.contains("drawer-open");
  const hiddenMobile = isMobileWidth() && !open;
  if (sidebar) {
    sidebar.inert = hiddenMobile;
    if (hiddenMobile) sidebar.setAttribute("aria-hidden", "true");
    else sidebar.removeAttribute("aria-hidden");
  }
  if (btn) btn.setAttribute("aria-expanded", open ? "true" : "false");
}
function closeDrawer() {
  const sidebar = $("sidebar");
  const focusInside = sidebar && document.activeElement &&
    sidebar.contains(document.activeElement);
  document.body.classList.remove("drawer-open");
  syncDrawerA11y();
  // foco nao fica preso num canal invisivel (2.18.0, item 35)
  if (focusInside && isMobileWidth()) {
    const btn = $("btn-drawer");
    if (btn) btn.focus();
  }
  updateDrawerBadge(); // item 29: selo volta a aparecer na gaveta fechada
}
function closeDrawerForOverlay(kind) {
  if (drawerClosesForOverlay(kind)) closeDrawer();
}
function openDrawer() {
  // 2.15.0 (item 9): a gaveta fecha membros E soundboard (antes o
  // estado de membros zerava sem redesenhar — o painel continuava
  // na tela — e o soundboard ficava aberto atrás da gaveta)
  if (layout.membersMobileOpen) {
    layout.membersMobileOpen = false;
    updateLayout();
  }
  closeTransientPanels();
  closeMsgSheet();
  document.body.classList.add("drawer-open");
  syncDrawerA11y();
  updateDrawerBadge();
}
// Item 9: até 1100px a lista de membros não cabe ao lado do chat —
// vira painel sobreposto (antes o botão não fazia nada nessa faixa).
// Acima disso continua a coluna de sempre.
// Etapa A (4): o limiar sobe p/ 1400px — em 1101px, servidores +
// canais + chat + membros deixavam ~189px de palco. Ate 1400px os
// membros abrem sobrepostos pelo botao; acima, coluna de sempre.
const MEMBERS_OVERLAY_MQ = "(max-width: 1400px)";
function isMembersOverlayWidth() {
  return typeof window !== "undefined" && window.matchMedia &&
    window.matchMedia(MEMBERS_OVERLAY_MQ).matches;
}
// Item 29: selo de não-lidas no botão da gaveta (canais + DMs), p/
// saber que tem mensagem nova sem abrir a lista. Menção destaca.
// Pós-2.26.0 (29): renderChannels/updateLayout chamam dezenas de
// vezes numa rajada (presença/mensagem) e cada chamada somava os
// mapas de não-lidas e mexia no DOM; o selo coalesce p/ 1x/frame.
// Abrir/fechar a gaveta continua imediato (visibilidade do selo).
let drawerBadgeQueued = false;
function scheduleDrawerBadge() {
  if (drawerBadgeQueued) return;
  drawerBadgeQueued = true;
  const run = () => { drawerBadgeQueued = false; updateDrawerBadge(); };
  if (typeof requestAnimationFrame === "function")
    requestAnimationFrame(run);
  else run();
}
function updateDrawerBadge() {
  const btn = $("btn-drawer");
  if (!btn) return;
  let badge = $("drawer-badge");
  if (!badge) {
    badge = document.createElement("span");
    badge.id = "drawer-badge";
    badge.className = "chat-badge drawer-badge hidden";
    btn.appendChild(badge);
  }
  let total = 0, mentions = 0;
  for (const n of Object.values(state.unread || {})) total += Number(n) || 0;
  for (const n of Object.values(state.dmUnread || {})) total += Number(n) || 0;
  for (const n of Object.values(state.unreadMentions || {}))
    mentions += Number(n) || 0;
  const drawerOpen = document.body.classList.contains("drawer-open");
  badge.textContent = unreadBadgeLabel(total);
  badge.classList.toggle("hidden", !total || drawerOpen);
  badge.classList.toggle("mention-badge", mentions > 0);
  btn.classList.toggle("has-unread", total > 0);
  btn.setAttribute("aria-label", total
    ? `Abrir lista de canais — ${total} não-lida(s)${mentions ? `, ${mentions} menção(ões)` : ""}`
    : "Abrir lista de canais");
}
// Busca do cabeçalho no celular (item 4): lupa abre o campo ocupando
// o cabeçalho inteiro, com voltar; no desktop o campo é o de sempre.
let mobileSearchOpen = false;
function setMobileSearchOpen(open, opts = {}) {
  // item 9: a lupa expande em qualquer largura em que ela aparece
  // (celular e janela estreita), não só até 760px
  mobileSearchOpen = !!open;
  document.body.classList.toggle("mobile-search-open", mobileSearchOpen);
  document.body.classList.toggle("search-open", mobileSearchOpen);
  const btn = $("btn-search-mobile");
  if (btn) btn.setAttribute("aria-expanded", mobileSearchOpen ? "true" : "false");
  if (mobileSearchOpen) {
    closeDrawer();
    $("search-input").focus();
    renderSearchPanel(true);
  } else {
    closeHeadPanels();
    if (opts.focusBack !== false && btn &&
        document.activeElement === $("search-input")) btn.focus();
  }
}


// ---------------------------------------------------------------------------
// Pacote 5 (2.13.0) — infraestrutura de interface
// ---------------------------------------------------------------------------
// Item 6: posiciona menu/emoji pela medida real, dentro da tela.
// A altura/largura máximas (com rolagem) entram ANTES de medir,
// senão um menu mais alto que a tela nasce com itens inalcançáveis.
let safeInsetsCache = null;
function safeAreaInsets() {
  if (safeInsetsCache) return safeInsetsCache;
  // sonda: env() em variável CSS não resolve no getComputedStyle;
  // padding de um elemento descartável resolve de verdade
  const probe = document.createElement("div");
  probe.style.cssText = "position:fixed;visibility:hidden;pointer-events:none;" +
    "padding:env(safe-area-inset-top,0px) env(safe-area-inset-right,0px) " +
    "env(safe-area-inset-bottom,0px) env(safe-area-inset-left,0px)";
  document.body.appendChild(probe);
  const cs = getComputedStyle(probe);
  safeInsetsCache = {
    top: parseFloat(cs.paddingTop) || 0,
    right: parseFloat(cs.paddingRight) || 0,
    bottom: parseFloat(cs.paddingBottom) || 0,
    left: parseFloat(cs.paddingLeft) || 0,
  };
  probe.remove();
  return safeInsetsCache;
}
// Pós-2.28.0 (6): abrir pelo teclado (Enter/Espaço/Menu) chega
// com clientX/clientY = 0,0 e o menu/painel nascia no canto.
// Sem coordenada útil, ancora no elemento focado (o gatilho) e
// sinaliza abertura por teclado p/ o foco entrar no menu.
function anchoredPoint(x, y, preferAbove = false) {
  const nx = Number(x), ny = Number(y);
  if (Number.isFinite(nx) && Number.isFinite(ny) && (nx > 0 || ny > 0))
    return { x: nx, y: ny, keyboard: false };
  const ae = document.activeElement;
  if (ae && ae !== document.body && ae.getBoundingClientRect) {
    const r = ae.getBoundingClientRect();
    if (r.width > 0 || r.height > 0)
      return preferAbove
        ? { x: r.right, y: r.top, keyboard: true }
        : { x: r.left, y: r.bottom, keyboard: true };
  }
  return { x: Math.max(8, nx || 8), y: Math.max(8, ny || 8),
    keyboard: true };
}
function positionFloating(el, x, y, opts = {}) {
  if (!el) return;
  el.classList.remove("hidden");
  const insets = safeAreaInsets();
  el.style.maxWidth = Math.max(0,
    innerWidth - 16 - insets.left - insets.right) + "px";
  el.style.maxHeight = Math.max(0,
    innerHeight - 16 - insets.top - insets.bottom) + "px";
  el.style.overflowY = "auto";
  const pos = floatingPosition({
    x, y, width: el.offsetWidth, height: el.offsetHeight,
    viewportW: innerWidth, viewportH: innerHeight,
    alignRight: !!opts.alignRight, preferAbove: !!opts.preferAbove,
    insets,
  });
  el.style.left = pos.left + "px";
  el.style.top = pos.top + "px";
  // 2.14.0: bottom/right/height herdados do CSS (.tile-menu tinha
  // bottom:54px, .stage-more-menu bottom/right) somados ao top daqui
  // esticavam o menu vazio até o teto — altura é pelo conteúdo
  el.style.bottom = "auto";
  el.style.right = "auto";
  el.style.height = "auto";
  el.dataset.anchorX = String(x);
  el.dataset.anchorY = String(y);
}
// Item 12: tooltip único. Onde há data-tip (tooltip do CSS), o title
// nativo sai — senão os dois aparecem um sobre o outro. Vale p/ o
// HTML inicial e p/ tudo que o JS desenha depois (observador).
function dedupeTooltips(root) {
  const scope = root && root.querySelectorAll ? root : document;
  const els = [];
  if (scope !== document && scope.matches &&
      scope.matches("[data-tip][title]")) els.push(scope);
  els.push(...scope.querySelectorAll("[data-tip][title]"));
  for (const el of els) {
    if (!el.getAttribute("aria-label") && el.dataset.tip)
      el.setAttribute("aria-label", el.dataset.tip);
    el.removeAttribute("title");
  }
}
// Item 12: tooltip dinâmico vai p/ data-tip (+ aria-label), nunca
// title junto — senão os dois tooltips aparecem sobrepostos.
// Auditoria (33): slider anuncia o valor COM unidade ("70%",
// "200 ms", "15px") em vez do número cru. data-unit no input diz
// a unidade; o delegado cobre qualquer slider, inclusive os que
// nascem depois (menu da pessoa), e syncRangeValueTexts acerta os
// que foram preenchidos por código (abrir configurações/init).
function syncRangeValueText(el) {
  if (!el || el.type !== "range") return;
  el.setAttribute("aria-valuetext",
    el.value + (el.dataset.unit || ""));
}
function syncRangeValueTexts() {
  document.querySelectorAll('input[type="range"]')
    .forEach(syncRangeValueText);
}
document.addEventListener("input", (e) => {
  if (e.target && e.target.type === "range") syncRangeValueText(e.target);
});
function setTip(el, text) {
  if (!el) return;
  el.dataset.tip = text;
  el.removeAttribute("title");
  el.setAttribute("aria-label", text);
}
function watchTooltips() {
  // pos-2.22.0 (13): sem observador global — ele acordava a cada
  // mensagem/presenca p/ procurar [data-tip][title], combinacao que
  // os templates dinamicos nao geram (data-tip sem title; setTip
  // remove o title). O HTML inicial e dedupado uma vez aqui.
  dedupeTooltips(document);
  // borda da tela: tooltip ancora p/ dentro (cabeçalho à direita,
  // painel do usuário à esquerda) em vez de vazar/cortar
  const placeTip = (e) => {
    const el = e.target.closest && e.target.closest("[data-tip]");
    if (!el || !el.getBoundingClientRect) return;
    const r = el.getBoundingClientRect();
    // 2.16.0 (item 17): além das bordas da janela, o fundo da
    // lista rolável que contém o botão (canais/membros/DMs) —
    // tooltip no fim da lista abre p/ cima em vez de cortar
    let clipTop, clipBottom;
    let node = el.parentElement;
    while (node && node !== document.body) {
      const st = getComputedStyle(node);
      if (/(auto|scroll)/.test(st.overflowY) &&
          node.scrollHeight > node.clientHeight) {
        const cr = node.getBoundingClientRect();
        clipTop = cr.top; clipBottom = cr.bottom;
        break;
      }
      node = node.parentElement;
    }
    const place = tooltipPlacement({
      left: r.left, right: r.right, top: r.top, bottom: r.bottom,
      viewWidth: window.innerWidth, viewHeight: window.innerHeight,
      clipTop, clipBottom,
    });
    el.classList.toggle("tip-left", place.left);
    el.classList.toggle("tip-right", place.right);
    el.classList.toggle("tip-above", place.above);
  };
  document.addEventListener("pointerover", placeTip, { passive: true });
  document.addEventListener("focusin", placeTip);
  // rolando a lista, o tooltip não fica grudado/cortado no botão:
  // suprime durante a rolagem e um instante depois (item 17)
  let tipScrollQueued = false;
  document.addEventListener("scroll", () => {
    if (tipScrollQueued) return; // coalesce: 1x por frame, não por evento
    tipScrollQueued = true;
    requestAnimationFrame(() => {
      tipScrollQueued = false;
      const el = document.querySelector("[data-tip]:hover");
      if (!el) return;
      el.classList.add("tooltip-suppressed");
      clearTimeout(el._tipTimer);
      el._tipTimer = setTimeout(() =>
        el.classList.remove("tooltip-suppressed"), 250);
    });
  }, { passive: true, capture: true });
  // toque não deixa tooltip grudado: suprime durante o toque e um
  // instante depois (o :hover do toque dura até tocar em outro lugar)
  document.addEventListener("pointerdown", (e) => {
    if (e.pointerType === "mouse") return;
    const el = e.target.closest && e.target.closest("[data-tip]");
    if (!el) return;
    el.classList.add("tooltip-suppressed");
    clearTimeout(el._tipTimer);
    el._tipTimer = setTimeout(() =>
      el.classList.remove("tooltip-suppressed"), 900);
  }, { passive: true });
}
// Item 14: modais com trava de Tab, foco inicial e retorno do foco.
// Um observador cobre todos os .modal-backdrop (inclusive os que
// abrem por evento do servidor: regras, chamada, sessão revogada).
const modalFocusReturn = new Map(); // modalId -> elemento p/ voltar
// 2.20.0 (56): anúncio p/ leitor de tela sem mover o foco.
// Pós-2.28.0 (36): fila curta serializada — polite e assertive
// no mesmo frame se cancelavam (só o último era ouvido). Um por
// vez, com pausa p/ o leitor falar; assertive passa na frente
// dos polite pendentes; repetido na fila não duplica; teto 4.
const announceQueue = [];
let announceBusy = false;
function pumpAnnounceQueue() {
  if (announceBusy) return;
  const item = announceQueue.shift();
  if (!item) return;
  const el = $(item.assertive ? "live-assertive" : "live-polite");
  if (!el) { pumpAnnounceQueue(); return; }
  announceBusy = true;
  el.textContent = "";
  setTimeout(() => {
    el.textContent = item.message;
    // Auditoria pós-2.32.0 (30): espera proporcional ao tamanho —
    // 900ms fixos cortavam anúncio longo pelo próximo da fila
    setTimeout(() => {
      announceBusy = false;
      pumpAnnounceQueue();
    }, announceHoldMs(item.message));
  }, 60);
}
function announce(message, assertive = false) {
  if (!message) return;
  const item = { message: String(message), assertive: !!assertive };
  if (announceQueue.some((q) => q.message === item.message &&
      q.assertive === item.assertive)) return;
  if (item.assertive) {
    const idx = announceQueue.findIndex((q) => !q.assertive);
    if (idx < 0) announceQueue.push(item);
    else announceQueue.splice(idx, 0, item);
  } else announceQueue.push(item);
  while (announceQueue.length > 4) {
    const idx = announceQueue.findIndex((q) => !q.assertive);
    announceQueue.splice(idx < 0 ? 0 : idx, 1);
  }
  pumpAnnounceQueue();
}
// Pós-2.28.0 (7): mensagem nova na conversa aberta vira UM
// anúncio resumido agrupado (o #messages não é mais live region:
// o histórico de 200 nós enfileirava inteiro no leitor de tela).
// Sem conteúdo no anúncio — spoiler não vaza por aqui também.
let newMessageAnnounce = { count: 0, lastAuthor: "", timer: null };
function announceNewMessage(author) {
  if (document.hidden) return;
  newMessageAnnounce.count++;
  newMessageAnnounce.lastAuthor = String(author || "");
  if (newMessageAnnounce.timer) return;
  newMessageAnnounce.timer = setTimeout(() => {
    const { count, lastAuthor } = newMessageAnnounce;
    newMessageAnnounce = { count: 0, lastAuthor: "", timer: null };
    announce(count === 1
      ? "Nova mensagem de " + lastAuthor + "."
      : count + " novas mensagens. Última de " + lastAuthor + ".");
  }, 1200);
}
function isVisibleFocusable(el) {
  if (!el || el.disabled) return false;
  if (el.getAttribute && el.getAttribute("aria-hidden") === "true")
    return false;
  const style = getComputedStyle(el);
  if (style.display === "none" || style.visibility === "hidden")
    return false;
  return el.offsetParent !== null || style.position === "fixed" ||
    el === document.activeElement;
}
// Auditoria pós-2.32.0 (10): mudança de layout (updateLayout) e a
// movimentação de nós do menu ⋯ escondiam/moviam o elemento focado
// e o foco caía p/ o body. Captura antes, restaura depois: mesmo
// elemento se ele continua visível (mover nó derruba o foco), ou o
// primeiro substituto visível da lista se ele sumiu.
function elementVisibleForFocus(el) {
  if (!el || el.disabled || !document.contains(el)) return false;
  if (el.closest && el.closest(".hidden")) return false;
  if (el.getAttribute && el.getAttribute("aria-hidden") === "true")
    return false;
  let node = el;
  while (node && node !== document.body) {
    const style = getComputedStyle(node);
    if (style.display === "none") return false;
    if (node === el && style.visibility === "hidden") return false;
    node = node.parentElement;
  }
  return el.offsetParent !== null ||
    getComputedStyle(el).position === "fixed";
}
function captureLayoutFocus() {
  const ae = document.activeElement;
  return ae && ae !== document.body ? ae : null;
}
function restoreLayoutFocus(captured, fallbacks = []) {
  if (!captured) return;
  const ae = document.activeElement;
  if (elementVisibleForFocus(captured)) {
    // continua visível: só repõe se o foco caiu (nó movido)
    if (!ae || ae === document.body)
      captured.focus({ preventScroll: true });
    return;
  }
  // sumiu: se o foco já foi p/ outro elemento visível, não mexe
  if (ae && ae !== document.body && ae !== captured &&
      elementVisibleForFocus(ae))
    return;
  for (const el of fallbacks) {
    if (el && el !== captured && elementVisibleForFocus(el)) {
      el.focus({ preventScroll: true });
      return;
    }
  }
}
function focusablesIn(root, includeRoving = false) {
  if (!root) return [];
  const sel = "button:not([disabled]), [href], " +
    "input:not([disabled]):not([type=hidden]), " +
    "select:not([disabled]), textarea:not([disabled]), " +
    (includeRoving ? "[tabindex]" : "[tabindex]:not([tabindex='-1'])");
  return [...root.querySelectorAll(sel)].filter(isVisibleFocusable);
}
function modalFocusables(modal) {
  return focusablesIn(modal);
}
// 2.20.0 (12/14): pilha visual única (modal, folha, lightbox, menu,
// emoji, painéis, soundboard, ⋯ do palco, membros, gaveta). Esc e
// Tab sempre respeitam a camada do topo de verdade (z + abertura).
const layerSeq = new Map();
let layerSeqCounter = 0;
const layerObserved = new WeakSet();
let layerObserver = null;
function noteLayerState(el) {
  if (!el || !el.id) return;
  const open = !el.classList.contains("hidden");
  if (open && !layerSeq.has(el.id))
    layerSeq.set(el.id, ++layerSeqCounter);
  if (!open) layerSeq.delete(el.id);
}
function observeLayer(el) {
  if (!el || layerObserved.has(el) ||
      typeof MutationObserver !== "function") return;
  layerObserved.add(el);
  if (!layerObserver) {
    layerObserver = new MutationObserver((mutations) => {
      for (const m of mutations) noteLayerState(m.target);
    });
  }
  layerObserver.observe(el,
    { attributes: true, attributeFilter: ["class"] });
  noteLayerState(el);
}
function layerCandidates() {
  const out = [];
  let dom = 0;
  const add = (el, kind, z, extra = {}) => {
    if (!el) return;
    observeLayer(el);
    out.push({ id: el.id || kind, kind, el, dom: dom++,
      z, seq: layerSeq.get(el.id) || 0, ...extra });
  };
  for (const el of document.querySelectorAll(".modal-backdrop")) {
    if (el.classList.contains("hidden")) { observeLayer(el); continue; }
    add(el, el.id, parseInt(getComputedStyle(el).zIndex, 10) || 140,
      { trap: true, modal: true });
  }
  const simple = [
    ["msg-sheet-wrap", 145], ["lightbox", 155], ["context-menu", 160],
    ["emoji-panel", 165], ["mentions-panel", 125], ["pins-panel", 125],
    ["search-panel", 125], ["soundboard-panel", 35],
    ["autocomplete-box", 60],
  ];
  for (const [id, z] of simple) {
    const el = $(id);
    if (!el) continue;
    observeLayer(el);
    if (!el.classList.contains("hidden"))
      add(el, id, z, { trap: id !== "autocomplete-box" });
  }
  const stageMenu = document.querySelector(".stage-more-menu");
  if (stageMenu) {
    observeLayer(stageMenu);
    if (!stageMenu.classList.contains("hidden"))
      add(stageMenu, "stage-more-menu", 40, { trap: true });
  }
  const members = $("member-list");
  if (members && isMembersOverlayWidth() &&
      (document.body.classList.contains("members-overlay-open") ||
       members.classList.contains("members-overlay")) &&
      !members.classList.contains("hidden"))
    add(members, "members-overlay", 118, { trap: true });
  const sidebar = $("sidebar");
  if (sidebar && isMobileWidth() &&
      document.body.classList.contains("drawer-open"))
    add(sidebar, "drawer", 120, { trap: true });
  return out;
}
function topOpenLayer() {
  const candidates = layerCandidates();
  const pick = pickTopLayer(candidates);
  return candidates.find((c) => c.id === (pick && pick.id) &&
    c.kind === pick.kind) || null;
}
function topOpenModal() {
  const open = [...document.querySelectorAll(".modal-backdrop")]
    .filter((el) => !el.classList.contains("hidden"));
  if (!open.length) return null;
  for (const el of open) observeLayer(el);
  const pick = pickTopModal(open.map((el, dom) => ({
    id: el.id, dom, seq: layerSeq.get(el.id) || 0,
    z: parseInt(getComputedStyle(el).zIndex, 10) || 0,
  })));
  return open.find((el) => el.id === (pick && pick.id)) ||
    open[open.length - 1];
}
function layerFocusables(layer) {
  if (!layer) return [];
  const el = layer.el;
  if (layer.kind === "context-menu")
    return [...el.querySelectorAll(
      ".ctx-item, [data-ctx-slider], [data-ctx-check]")]
      .filter(isVisibleFocusable);
  if (layer.kind === "emoji-panel")
    return [...el.querySelectorAll("[data-emoji]")]
      .filter(isVisibleFocusable);
  if (layer.kind === "search-panel") {
    const input = $("search-input");
    return [input, ...focusablesIn(el)].filter(isVisibleFocusable);
  }
  if (layer.kind === "members-overlay")
    return focusablesIn(el);
  if (layer.kind === "drawer")
    return focusablesIn(el);
  return focusablesIn(el);
}
function focusModalContainer(modal) {
  const box = modal.querySelector(".modal") || modal;
  box.setAttribute("tabindex", "-1");
  box.focus();
}
function focusModalInitial(modal) {
  // 2.20.0 (13): chamada/regras nunca focam o botão primário
  // (Enter acidental atendia/aceitava) — foco vai p/ o diálogo.
  if (modal.id === "call-modal" || modal.id === "rules-modal") {
    focusModalContainer(modal);
    return;
  }
  // pós-2.31.1 (5): só candidato VISÍVEL de verdade — o primeiro
  // input das Configurações é o arquivo oculto do avatar e o do
  // admin pode ser a busca de painel escondido; focar elemento
  // display:none não faz nada e o foco ficava atrás do modal
  // (teclado/leitor de tela fora) até o primeiro Tab.
  const candidates = [
    ...modal.querySelectorAll("[data-autofocus]"),
    ...modal.querySelectorAll(
      "input:not([type=hidden]):not([disabled])"),
    ...modal.querySelectorAll(".btn-primary:not([disabled])"),
    ...modalFocusables(modal),
  ].filter(isVisibleFocusable);
  for (const el of candidates) {
    el.focus();
    if (document.activeElement === el) return;
  }
  focusModalContainer(modal);
}
let modalObserver = null;
// pós-2.23.0 (15): modal instanciado tarde entra no mesmo
// observador (foco inicial/retorno) dos que nascem na página
function observeModalEl(modal) {
  if (!modal) return;
  observeLayer(modal);
  if (modalObserver)
    modalObserver.observe(modal,
      { attributes: true, attributeFilter: ["class"],
        attributeOldValue: true });
}
function watchModals() {
  if (modalObserver || typeof MutationObserver !== "function") return;
  modalObserver = new MutationObserver((mutations) => {
    for (const m of mutations) {
      const modal = m.target;
      if (!modal.classList || !modal.classList.contains("modal-backdrop"))
        continue;
      const wasHidden = (m.oldValue || "").split(/\s+/).includes("hidden");
      const isHidden = modal.classList.contains("hidden");
      noteLayerState(modal);
      if (wasHidden && !isHidden) {
        // modal/admin/chamada/regras abrindo fecha menu/emoji/⋯/
        // soundboard — nada flutua sobre o modal nem fica preso atrás
        closeTransientPanels();
        const ae = document.activeElement;
        if (ae && ae !== document.body && !modal.contains(ae))
          modalFocusReturn.set(modal.id, ae);
        if (topOpenModal() !== modal ||
            modal.contains(document.activeElement)) continue;
        if (modal.id === "call-modal" || modal.id === "rules-modal") {
          // 2.20.0 (13): evento do servidor não rouba o foco de
          // quem está digitando/usando a tela; anuncia no lugar.
          // Sem foco vivo, foca o diálogo (não o botão perigoso).
          const title = modal.id === "call-modal"
            ? [$("call-title")?.textContent,
               $("call-subtitle")?.textContent].filter(Boolean).join(". ")
            : ($("rules-title")?.textContent || "Regras do servidor") +
              ". Aceite as regras para continuar.";
          announce(title, true);
          const live = document.activeElement;
          if (!live || live === document.body ||
              live.offsetParent === null)
            focusModalContainer(modal);
        } else {
          focusModalInitial(modal);
        }
      } else if (!wasHidden && isHidden) {
        // (1) escondido por qualquer caminho (não só pelos
        // botões/Esc): a pergunta/confirmação resolve como
        // cancelada e a fila anda — nunca fica pendurada
        if (modal.id === "confirm-modal" && activeConfirmCancel)
          activeConfirmCancel();
        if (modal.id === "ask-modal" && activeAskCancel)
          activeAskCancel();
        const back = modalFocusReturn.get(modal.id);
        modalFocusReturn.delete(modal.id);
        const top = topOpenModal();
        const focusFree = !document.activeElement ||
          document.activeElement === document.body ||
          modal.contains(document.activeElement);
        if (!focusFree) {
          // foco vivo fora do modal que fechou: não mexe
        } else if (back && document.contains(back) &&
            back.offsetParent !== null &&
            (!top || top.contains(back))) {
          back.focus();
        } else if (top) {
          focusModalInitial(top);
        }
      }
    }
  });
  for (const modal of document.querySelectorAll(".modal-backdrop"))
    observeModalEl(modal);
  // 2.20.0 (14): trava de Tab da camada do topo (não só modal)
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Tab") return;
    const layer = topOpenLayer();
    if (!layer || !layer.trap) return;
    const items = layerFocusables(layer);
    if (!items.length) { e.preventDefault(); return; }
    const first = items[0], last = items[items.length - 1];
    const ae = document.activeElement;
    const inside = layer.el.contains(ae) || items.includes(ae);
    if (!inside) {
      e.preventDefault();
      (e.shiftKey ? last : first).focus();
    } else if (e.shiftKey && ae === first) {
      e.preventDefault(); last.focus();
    } else if (!e.shiftKey && ae === last) {
      e.preventDefault(); first.focus();
    } else if (!items.includes(ae)) {
      // foco no contêiner/rótulo da camada: Tab entra na lista
      e.preventDefault();
      (e.shiftKey ? last : first).focus();
    }
  }, true);
}

// 2.20.0 (54): tablist completa — roving tabindex, setas conforme
// a orientação real, Home/End, ativação automática (exceto lista
// de configurações do celular, onde seta só move o foco).
function syncTablist(nav, tabSelector) {
  if (!nav) return [];
  const tabs = [...nav.querySelectorAll(tabSelector)]
    .filter((el) => !el.classList.contains("hidden") &&
      el.offsetParent !== null);
  const selected = tabs.find((el) =>
    el.getAttribute("aria-selected") === "true") || tabs[0];
  for (const tab of nav.querySelectorAll(tabSelector))
    tab.tabIndex = tab === selected ? 0 : -1;
  const horizontal = nav.scrollWidth > nav.clientWidth + 8 ||
    getComputedStyle(nav).flexDirection === "row";
  nav.setAttribute("aria-orientation",
    horizontal ? "horizontal" : "vertical");
  return tabs;
}
function wireTablist(nav, tabSelector, activate) {
  if (!nav || nav.dataset.tablistWired) return;
  nav.dataset.tablistWired = "1";
  nav.addEventListener("keydown", (e) => {
    const tabs = syncTablist(nav, tabSelector);
    const current = tabs.indexOf(document.activeElement);
    if (current < 0) return;
    const orientation = nav.getAttribute("aria-orientation") ||
      "horizontal";
    let next = tablistNextIndex(current, e.key, tabs.length, orientation);
    if (next < 0)
      next = tablistNextIndex(current, e.key, tabs.length,
        orientation === "vertical" ? "horizontal" : "vertical");
    if (next < 0) return;
    e.preventDefault();
    const tab = tabs[next];
    if (activate) activate(tab);
    syncTablist(nav, tabSelector);
    tab.focus();
    tab.scrollIntoView({ block: "nearest", inline: "nearest" });
  });
  nav.addEventListener("focusin", () => syncTablist(nav, tabSelector));
  syncTablist(nav, tabSelector);
}
// 2.20.0 (15): lista com UMA parada de Tab. Setas cima/baixo andam
// pelas linhas; esquerda/direita entram nas ações da linha (⋯,
// chat, fechar, desafixar) sem virar dezenas de paradas de Tab.
function rovingItems(container, itemSelector) {
  return [...container.querySelectorAll(itemSelector)]
    .filter((el) => !el.classList.contains("hidden") &&
      el.offsetParent !== null &&
      (el.querySelector("button, .row-primary") ||
       el.getAttribute("role") === "button" || el.tabIndex >= -1 &&
       el.classList.contains("tile")));
}
function rovingPrimary(row) {
  return row.querySelector(":scope > .tile-focus-btn") ||
    row.querySelector(":scope > .row-primary") ||
    row.querySelector(".row-primary") ||
    row.querySelector(":scope > button[data-create], " +
      ":scope > button.chan-new-cat") || row;
}
function rovingNested(row, visibleOnly = true) {
  const primary = rovingPrimary(row);
  return [...row.querySelectorAll(
    "button, [href], input, select, textarea, [tabindex]")]
    .filter((el) => el !== primary && !primary.contains(el) &&
      (!visibleOnly || isVisibleFocusable(el)));
}
function syncRovingList(container, itemSelector, currentRow) {
  if (!container) return [];
  const rows = rovingItems(container, itemSelector);
  const focusedRow = rows.find((row) =>
    row === document.activeElement ||
    row.contains(document.activeElement));
  const current = (currentRow && rows.includes(currentRow) && currentRow) ||
    focusedRow ||
    rows.find((row) => rovingPrimary(row).tabIndex === 0) || rows[0];
  for (const row of rows) {
    const primary = rovingPrimary(row);
    if (primary !== row) row.tabIndex = -1;
    primary.tabIndex = row === current ? 0 : -1;
    for (const el of rovingNested(row, false)) el.tabIndex = -1;
  }
  // botões soltos da lista (criar canal/categoria) também fora do
  // Tab em massa: alcançáveis por seta a partir da linha vizinha
  return rows;
}
function wireRovingList(container, itemSelector) {
  if (!container) return () => [];
  const sync = (row) => syncRovingList(container, itemSelector, row);
  if (!container.dataset.rovingWired) {
    container.dataset.rovingWired = "1";
    container.addEventListener("focusin", (e) => {
      const row = e.target.closest && e.target.closest(itemSelector);
      if (row && container.contains(row)) sync(row);
    });
    container.addEventListener("keydown", (e) => {
      const row = e.target.closest && e.target.closest(itemSelector);
      if (!row || !container.contains(row)) return;
      if (e.target.matches("input, textarea, select")) return;
      const rows = sync(row);
      const idx = rows.indexOf(row);
      const primary = rovingPrimary(row);
      const nested = rovingNested(row);
      const focusRow = (target) => {
        if (!target) return;
        sync(target);
        rovingPrimary(target).focus();
      };
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        focusRow(rows[clamp(idx + (e.key === "ArrowDown" ? 1 : -1),
          0, rows.length - 1)]);
      } else if (e.key === "Home" || e.key === "End") {
        e.preventDefault();
        focusRow(e.key === "Home" ? rows[0] : rows[rows.length - 1]);
      } else if (e.key === "PageDown" || e.key === "PageUp") {
        e.preventDefault();
        focusRow(rows[clamp(idx + (e.key === "PageDown" ? 10 : -10),
          0, rows.length - 1)]);
      } else if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
        const chain = [primary, ...nested];
        const at = chain.indexOf(document.activeElement);
        if (at < 0) return;
        e.preventDefault();
        const next = chain[at + (e.key === "ArrowRight" ? 1 : -1)];
        if (next) next.focus();
        else if (e.key === "ArrowRight")
          focusRow(rows[Math.min(rows.length - 1, idx + 1)]);
        else focusRow(rows[Math.max(0, idx - 1)]);
      }
    });
  }
  sync();
  return sync;
}
// Grade (tema/soundboard): uma parada, setas pelas colunas reais.
function wireRovingGrid(container, itemSelector) {
  if (!container) return;
  const items = () => [...container.querySelectorAll(itemSelector)]
    .filter(isVisibleFocusable);
  const sync = (current) => {
    const list = items();
    const cur = current && list.includes(current) ? current
      : list.find((el) => el === document.activeElement) ||
        list.find((el) => el.getAttribute("aria-pressed") === "true") ||
        list.find((el) => el.tabIndex === 0) || list[0];
    for (const el of list) el.tabIndex = el === cur ? 0 : -1;
    return list;
  };
  if (!container.dataset.rovingGridWired) {
    container.dataset.rovingGridWired = "1";
    container.addEventListener("focusin", (e) => {
      if (e.target.matches(itemSelector)) sync(e.target);
    });
    container.addEventListener("keydown", (e) => {
      if (!e.target.matches(itemSelector)) return;
      const list = sync(e.target);
      const idx = list.indexOf(e.target);
      const firstTop = list[0] ? list[0].offsetTop : 0;
      const cols = Math.max(1,
        list.filter((el) => el.offsetTop === firstTop).length);
      const next = emojiGridNextIndex(idx, e.key, cols, list.length);
      if (next < 0) return;
      e.preventDefault();
      sync(list[next]);
      list[next].focus();
    });
  }
  sync();
}

// Item 76: reconcilia filhos por chave reaproveitando os elementos —
// presença nova não derruba foco, rolagem nem arrasto em andamento.
// Nó igual não é tocado; nó mudado atualiza no lugar e devolve o
// foco p/ o equivalente (mesmo data-* / botão) se ele estava dentro.
function setInnerHtmlIfChanged(el, html) {
  if (!el) return false;
  const sig = renderSignature(html);
  if (el._fstRenderSig === sig) return false;
  el._fstRenderSig = sig;
  el.innerHTML = html;
  return true;
}
function reconcileKeyedChildren(wrap, html, keyOf) {
  if (!wrap) return;
  // pós-2.27.0: presença/estado que não muda o desenho não reconstrói
  // a lista (template + outerHTML de cada linha a cada evento)
  const sig = renderSignature(html);
  if (wrap._fstRenderSig === sig && wrap.children.length) return;
  wrap._fstRenderSig = sig;
  const tpl = document.createElement("template");
  tpl.innerHTML = html;
  const fresh = [...tpl.content.children];
  const existing = new Map();
  for (const el of [...wrap.children]) {
    const key = el.dataset && el.dataset.reconcileKey;
    if (key && !existing.has(key)) existing.set(key, el);
  }
  const scrollTop = wrap.scrollTop;
  const ordered = [];
  const usedKeys = new Set();
  let prevVoiceKey = "";
  fresh.forEach((node, i) => {
    let key = keyOf(node, i, prevVoiceKey);
    const vp = node.querySelector &&
      node.querySelector(":scope > .row-primary[data-voice-channel]");
    if (vp) prevVoiceKey = vp.dataset.voiceChannel;
    // chave repetida no mesmo desenho nao reaproveita o no errado:
    // a 2a ocorrencia ganha sufixo e nasce como no proprio
    if (key && usedKeys.has(key)) {
      let n = 2;
      while (usedKeys.has(key + "#" + n)) n++;
      key = key + "#" + n;
    }
    if (key) usedKeys.add(key);
    if (!key) key = "pos:" + i + ":" + node.className;
    node.dataset.reconcileKey = key;
    let el = existing.get(key);
    if (el) {
      existing.delete(key);
      if (el.outerHTML !== node.outerHTML) {
        const ae = document.activeElement;
        const focusInside = ae && el.contains(ae);
        const focusDesc = focusInside ? describeFocusable(ae, el) : null;
        for (const attr of [...el.attributes])
          if (!node.hasAttribute(attr.name)) el.removeAttribute(attr.name);
        for (const attr of [...node.attributes])
          el.setAttribute(attr.name, attr.value);
        el.innerHTML = node.innerHTML;
        if (focusInside) restoreFocusable(el, focusDesc);
      }
    } else {
      el = node;
    }
    ordered.push(el);
  });
  for (const el of existing.values()) el.remove();
  // nós sem chave conhecida (desenho antigo) saem na primeira passada
  const orderedSet = new Set(ordered);
  for (const el of [...wrap.children])
    if (!orderedSet.has(el)) el.remove();
  ordered.forEach((el, i) => {
    if (wrap.children[i] === el) return;
    const ae = document.activeElement;
    const hadFocus = ae && el.contains(ae);
    const desc = hadFocus ? describeFocusable(ae, el) : null;
    wrap.insertBefore(el, wrap.children[i] || null);
    if (hadFocus) restoreFocusable(el, desc);
  });
  wrap.scrollTop = scrollTop;
}
function describeFocusable(el, root) {
  if (el === root) return { self: true };
  const data = {};
  for (const [k, v] of Object.entries(el.dataset || {})) data[k] = v;
  return { tag: el.tagName, data, cls: el.className || "" };
}
function restoreFocusable(root, desc) {
  if (!desc) return;
  if (desc.self) { root.focus(); return; }
  const candidates = [...root.querySelectorAll(
    "button, [href], input, select, textarea, [tabindex]")];
  const match = candidates.find((el) => {
    if (el.tagName !== desc.tag) return false;
    return Object.entries(desc.data || {})
      .every(([k, v]) => el.dataset[k] === v);
  }) || candidates[0] || root;
  if (match.focus) match.focus();
}
// Item 78: focar a caixa só fora do celular — tocar num canal não
// abre o teclado. Quem chamou de propósito (responder) usa force.
function focusComposer(force = false) {
  const input = $("msg-input");
  if (!input) return;
  if (!force && isMobileWidth()) {
    if (document.activeElement === input) input.blur();
    return;
  }
  input.focus();
}
// ---------------------------------------------------------------------------
// Não-lidas offline + caixa de menções (2.5.0): última leitura por
// canal/DM guardada NESTE aparelho (localStorage), mandada no hello;
// o servidor conta o que chegou com o app fechado/aba escondida.
// ---------------------------------------------------------------------------
// Item 64: leitura separada por apelido neste aparelho (trocar de
// apelido não herda não-lidas/menções do outro). O formato antigo sem
// dono migra para o apelido salvo; sem apelido salvo, é descartado
// (documentado em normalizeReadStateByOwner) e a chave antiga some.
const READ_STATE_STORAGE_KEY = "fst-read-state-v2";
let readStateOwner = ownerKeyOf(settings.nick);
let readStatesByOwner = {};
try {
  readStatesByOwner = normalizeReadStateByOwner(
    JSON.parse(fstStorage.getItem(READ_STATE_STORAGE_KEY) || "null"),
    JSON.parse(fstStorage.getItem("fst-read-state-v1") || "null"),
    settings.nick);
  fstStorage.removeItem("fst-read-state-v1");
} catch { readStatesByOwner = {}; }
let readState = readStateForOwner(readStatesByOwner, readStateOwner);
function saveReadState() {
  if (!readStateOwner) return;
  readStatesByOwner = withOwnerReadState(
    readStatesByOwner, readStateOwner, readState, Date.now());
  try {
    fstStorage.setItem(READ_STATE_STORAGE_KEY,
      JSON.stringify({ v: 2, owners: readStatesByOwner }));
  } catch {}
}
// Conversas de DM fechadas NESTE aparelho (item 29): somem da lista
// aqui, voltam com mensagem nova ou ao abrir a DM de novo.
const CLOSED_DMS_STORAGE_KEY = "fst-closed-dms-v1";
try {
  state.closedDms = normalizeClosedDms(
    JSON.parse(fstStorage.getItem(CLOSED_DMS_STORAGE_KEY) || "null"));
} catch { state.closedDms = {}; }
function persistClosedDms() {
  try {
    fstStorage.setItem(CLOSED_DMS_STORAGE_KEY,
      JSON.stringify(state.closedDms));
  } catch { /* sem espaço: vale só nesta sessão */ }
}
function isDmClosed(nick) {
  return closedDmsFor(state.closedDms, state.name)
    .includes(String(nick || "").trim().toLowerCase());
}
function setDmClosed(nick, closed) {
  const next = withClosedDm(state.closedDms, state.name, nick, closed);
  if (JSON.stringify(next) === JSON.stringify(state.closedDms)) return;
  state.closedDms = next;
  persistClosedDms();
}
// Silêncio (item 28): aplicar estado vindo do servidor NUNCA manda
// de volta (sem loop); mudança local aplica na hora e manda o
// estado completo — a confirmação notify_prefs só sincroniza.
function applyNotifyPrefsFromServer(raw) {
  state.notifyPrefs = normalizeNotifyPrefs(raw, state.name);
  if (state.pendingNotifyPrefs &&
      state.pendingNotifyPrefs.nick.toLowerCase() ===
        String(state.name || "").toLowerCase() &&
      notifyPrefsEqual(state.pendingNotifyPrefs.prefs, state.notifyPrefs))
    state.pendingNotifyPrefs = null;
  renderChannels();
  renderMembers();
}
function changeNotifyPrefs(next, feedback) {
  const prefs = normalizeNotifyPrefs(next, state.name);
  if (notifyPrefsEqual(prefs, state.notifyPrefs)) return false;
  state.notifyPrefs = prefs;
  renderChannels();
  renderMembers();
  const sent = send({ event: "set_notify_prefs",
    muted_channels: prefs.muted_channels,
    mentions_only_channels: prefs.mentions_only_channels,
    muted_users: prefs.muted_users });
  if (sent) {
    state.pendingNotifyPrefs = null;
    if (feedback) toast(feedback);
  } else {
    // sem conexão: guarda a intenção e sincroniza no próximo welcome
    // (se o apelido for o mesmo; welcome continua sendo a fonte)
    state.pendingNotifyPrefs = { nick: state.name, prefs };
    if (feedback)
      toast(feedback + " (sem conexão agora — sincroniza ao reconectar)");
  }
  return true;
}
function setChannelNotifyMode(channelId, mode) {
  const chan = channelById(channelId);
  const name = chan ? chan.name : channelId;
  const next = withChannelNotifyMode(state.notifyPrefs, channelId, mode);
  if (channelNotifyMode(next, channelId) !== mode) {
    toast(`Limite de canais com silêncio/só-menções atingido (${NOTIFY_MAX_CHANNELS}). Tire algum antes.`, 6000);
    return;
  }
  const feedback = mode === "muted"
    ? `🔕 Canal ${chan && chan.type === "voice" ? "🔊" : "#"}${name} silenciado: sem som/toast/notificação, nem de menção. As não-lidas continuam contando (esmaecidas).`
    : mode === "mentions"
      ? `🔔 #${name} em só-menções: mensagem comum não avisa; menção e resposta direta avisam normal.`
      : `🔔 #${name} avisando tudo de novo.`;
  changeNotifyPrefs(next, feedback);
}
function togglePersonMuted(nick) {
  const name = String(nick || "").trim();
  if (!name) return;
  if (name.toLowerCase() === String(state.name || "").toLowerCase()) {
    toast("Você não pode silenciar a si mesmo. 🙂");
    return;
  }
  const wasMuted = isUserMuted(state.notifyPrefs, name);
  const next = withToggledMutedUser(state.notifyPrefs, name, state.name);
  if (isUserMuted(next, name) === wasMuted) {
    toast(`Limite de pessoas silenciadas atingido (${NOTIFY_MAX_USERS}). Dessilencie alguém antes.`, 6000);
    return;
  }
  changeNotifyPrefs(next, wasMuted
    ? `🔔 ${name} dessilenciado(a): volta a avisar normalmente.`
    : `🔕 ${name} silenciado(a) para você: sem som/toast/notificação dele(a) em canal e DM (mensagens e contadores continuam).`);
}
// Resumo da lista de DMs atualizado ao vivo (item 29).
function upsertDmSummary(entry) {
  if (!entry || !entry.nick) return;
  const key = entry.nick.toLowerCase();
  state.dmSummaries = normalizeDmSummaries([
    ...state.dmSummaries.filter((s) => s.nick.toLowerCase() !== key),
    entry,
  ]);
}
function refreshDmSummaryFromList(nick) {
  const list = state.dms[dmListKey(nick)] || [];
  upsertDmSummary(dmSummaryFromMessages(nick, list));
}
const pendingReactions = new Map(); // chave -> {wantMine, timer}
let pendingJump = null; // {channel_id, message_id} aguardando histórico
let pendingJumpDm = null; // {nick, message_id} aguardando histórico da DM
const revealedSpoilers = new Set(); // spoilerKey() já revelados (2.7.0)
const pendingReplyByDest = new Map(); // draftKey -> message_id (restore)
function chatVisibleNow() {
  return !document.hidden && !(stageIsActive() && !layout.chatOpen);
}
function isViewingChannel(id) {
  return !state.dmCurrent && state.currentChannel === id && chatVisibleNow();
}
function isViewingDm(nick) {
  return !!state.dmCurrent &&
    state.dmCurrent.toLowerCase() === String(nick).toLowerCase() &&
    chatVisibleNow();
}
function latestKnownChannelMsg(id) {
  const list = state.messages[id] || [];
  if (list.length) return list[list.length - 1];
  const meta = ((state.historyMeta || {}).channels || {})[id];
  return meta && meta.last_id ? { id: meta.last_id, timestamp: meta.last_ts || 0 } : null;
}
function latestKnownDmMsg(nick) {
  const list = state.dms[dmListKey(nick)] || [];
  if (list.length) return list[list.length - 1];
  const meta = ((state.historyMeta || {}).dms || {})[nick];
  return meta && meta.last_id ? { id: meta.last_id, timestamp: meta.last_ts || 0 } : null;
}
function updateMentionsBadge() {
  const badge = $("mentions-count");
  if (!badge) return;
  const n = state.mentionsItems
    ? countUnreadMentions(state.mentionsItems, readState)
    : state.mentionsUnread;
  state.mentionsUnread = n;
  badge.textContent = unreadBadgeLabel(n);
  badge.classList.toggle("hidden", !n);
  const btn = $("btn-mentions");
  if (btn) btn.classList.toggle("has-unread", !!n);
}
function markMentionItemsRead(pred) {
  if (!state.mentionsItems) return;
  let changed = false;
  for (const item of state.mentionsItems) {
    if (pred(item) && mentionIsUnread(item, readState)) {
      readState.mentions_read_ids.push(item.message_id);
      changed = true;
    }
  }
  if (changed) {
    readState.mentions_read_ids = readState.mentions_read_ids.slice(-200);
    saveReadState();
  }
  updateMentionsBadge();
}
// Abrir/ver o canal zera as não-lidas dele e avança o marcador deste
// aparelho (menções daquele canal contam como vistas).
let unreadDividerMark = null; // {key, afterId, ts} p/ divisor NOVO
function noteUnreadDivider(key, unreadCount, marker) {
  if (unreadCount > 0 && marker && (marker.id || marker.ts))
    unreadDividerMark = { key, afterId: marker.id || null, ts: marker.ts || 0 };
}
function markChannelRead(id, message) {
  if (!id) return;
  noteUnreadDivider("chan:" + id, state.unread[id] || 0, readState.channels[id]);
  state.unread[id] = 0;
  delete state.unreadMentions[id];
  const latest = message || latestKnownChannelMsg(id);
  if (latest) advanceReadMarker(readState.channels, id, latest);
  saveReadState();
  markMentionItemsRead((item) => item.channel_id === id);
}
// Não-lidas de DM sem depender da caixa do apelido (resumo, welcome
// e mensagem ao vivo podem trazer "Bia"/"bia" para a mesma pessoa).
function dmUnreadFor(nick) {
  const key = Object.keys(state.dmUnread)
    .find((k) => k.toLowerCase() === String(nick || "").toLowerCase());
  return key ? state.dmUnread[key] || 0 : 0;
}
function addDmUnread(nick) {
  const key = Object.keys(state.dmUnread)
    .find((k) => k.toLowerCase() === String(nick || "").toLowerCase());
  state.dmUnread[key || nick] = (state.dmUnread[key || nick] || 0) + 1;
}
function markDmRead(nick, message) {
  if (!nick) return;
  noteUnreadDivider("dm:" + nick.toLowerCase(), dmUnreadFor(nick),
    readState.dms[nick.toLowerCase()]);
  for (const k of Object.keys(state.dmUnread))
    if (k.toLowerCase() === String(nick).toLowerCase())
      state.dmUnread[k] = 0;
  state.dmUnread[nick] = 0;
  const latest = message || latestKnownDmMsg(nick);
  if (latest) advanceReadMarker(readState.dms, nick.toLowerCase(), latest);
  saveReadState();
}
function noteMentionArrival(m, kind = "mention") {
  state.unreadMentions[m.channel_id] = (state.unreadMentions[m.channel_id] || 0) + 1;
  if (state.mentionsItems &&
      !state.mentionsItems.some((i) => i.message_id === m.id)) {
    const chan = channelById(m.channel_id);
    state.mentionsItems.unshift({
      message_id: m.id, channel_id: m.channel_id,
      channel_name: chan ? chan.name : m.channel_id,
      channel_kind: chan ? chan.type : "text",
      author: m.author, content: cutText(String(m.content || ""), 300),
      timestamp: m.timestamp, system: !!m.system,
      // resposta direta entra na caixa igual menção (item 26)
      is_reply: kind === "reply", kind,
      mention_everyone: !!m.mention_everyone,
      mention_role_ids: m.mention_role_ids || [],
      reply_to: m.reply_to || null,
    });
    state.mentionsItems = state.mentionsItems.slice(0, 100);
  }
  state.mentionsUnread++;
  updateMentionsBadge();
  if (!$("mentions-panel").classList.contains("hidden")) renderMentionsPanel();
}
// Welcome: aplica os contadores do servidor e inicializa marcador de
// quem nunca teve (aparelho novo não inunda com o histórico inteiro).
function applyWelcomeUnread(msg) {
  const unread = msg.unread || {};
  state.unread = {};
  state.unreadMentions = {};
  for (const [id, counts] of Object.entries(unread.channels || {})) {
    if (counts && counts.unread) state.unread[id] = counts.unread;
    if (counts && counts.mentions) state.unreadMentions[id] = counts.mentions;
  }
  state.dmUnread = {};
  for (const [nick, n] of Object.entries(unread.dms || {})) {
    if (n) state.dmUnread[nick] = n;
  }
  state.mentionsUnread = Number(unread.mentions_unread) || 0;
  const meta = state.historyMeta || {};
  for (const [id, m] of Object.entries(meta.channels || {})) {
    if (!readState.channels[id] && m && m.last_id)
      readState.channels[id] = { id: m.last_id, ts: m.last_ts || 0 };
  }
  for (const [nick, m] of Object.entries(meta.dms || {})) {
    const key = nick.toLowerCase();
    if (!readState.dms[key] && m && m.last_id)
      readState.dms[key] = { id: m.last_id, ts: m.last_ts || 0 };
  }
  saveReadState();
  // o que já está aberto e visível conta como lido; aba escondida, não
  if (state.dmCurrent) {
    if (isViewingDm(state.dmCurrent)) markDmRead(state.dmCurrent);
  } else if (isViewingChannel(state.voiceChatChannel || state.currentChannel)) {
    markChannelRead(state.voiceChatChannel || state.currentChannel);
  }
  updateMentionsBadge();
}
document.addEventListener("visibilitychange", () => {
  if (document.hidden || !state.authed) return;
  // voltou para a aba: o que está aberto foi visto agora
  if (state.dmCurrent) { if (chatVisibleNow()) markDmRead(state.dmCurrent); }
  else if (chatVisibleNow()) markChannelRead(state.currentChannel);
  // pós-2.28.0 (37): horários relativos ("há 5 min", visto por
  // último, jogando há…) congelavam em aba parada — redesenha
  // canais (DMs) e membros ao voltar, sem esperar evento novo
  renderChannels();
  renderMembers();
});

function stageIsActive() {
  return !!voice.channelId || layout.ytPanelOpen || !!(yt.server && yt.server.current);
}
function setChatOpen(open) {
  layout.chatOpen = open;
  if (open) {
    layout.chatUnread = 0; // selo da aba Chat limpa ao abrir (prévia item 2)
    if (!document.hidden) {
      if (state.dmCurrent) markDmRead(state.dmCurrent);
      else markChannelRead(state.currentChannel);
      renderChannels();
    }
  }
  updateLayout();
  // item 78: marcar como lido não arrasta quem lia o histórico —
  // só rola ao fim se já estava perto do fim
  if (open && isNearBottom($("messages"))) scrollMessages();
}
// Alternância Palco | Chat do celular: só troca qual tela aparece;
// voz, live assistida e YouTube continuam (nada é desmontado).
function setMobileStageChat(view) {
  setChatOpen(view === "chat");
}
function updateLayout() {
  const layoutFocus = captureLayoutFocus(); // (10) foco sobrevive
  const active = stageIsActive();
  const alternate = isStageChatAlternateWidth();
  const view = mobileStageChatView(
    window.innerWidth || 1024, active, layout.chatOpen);
  // até 900px: palco OU chat ocupando a área (itens 2 e 7);
  // acima: lado a lado como sempre
  document.body.classList.toggle("mobile-stage-view", view === "stage");
  document.body.classList.toggle("mobile-chat-view",
    alternate && view === "chat" && active);
  // palco fora da tela no celular NÃO usa display:none: o iframe do
  // YouTube e os vídeos da voz continuam vivos atrás do chat
  // (visibility:hidden no CSS), sem vazar controle sobre as mensagens
  $("stage-wrap").classList.toggle("hidden", !active);
  $("voice-stage").classList.toggle("hidden", !voice.channelId);
  $("stage-controls").classList.toggle("hidden", !voice.channelId);
  // 2.9.3: fora da voz o soundboard não fica flutuando sobre o chat
  if (!voice.channelId) {
    $("soundboard-panel").classList.add("hidden");
    $("vc-soundboard").setAttribute("aria-expanded", "false");
  }
  const ytCurrent = !!(yt.server && yt.server.current);
  $("yt-panel").classList.toggle("hidden", !(layout.ytPanelOpen && (layout.ytWatching || !ytCurrent)));
  // Novo A (2.14.0): sem vídeo tocando na voz, YT recolhido compacto
  $("yt-panel").classList.toggle("yt-compact", ytPanelCompact({
    panelOpen: layout.ytPanelOpen && (layout.ytWatching || !ytCurrent),
    inVoice: !!voice.channelId, hasCurrent: ytCurrent }));
  $("yt-placeholder").classList.toggle("hidden", !(ytCurrent && !layout.ytWatching));
  if (ytCurrent && !layout.ytWatching) {
    const ytPh = $("yt-placeholder-title");
    ytPh.textContent =
      "▶ YouTube juntos tocando (fechado só para você, sem consumir rede/CPU aqui) — " +
      (ytItemLabel(yt.server.current) ? ytItemLabel(yt.server.current) + " · " : "") +
      "colocado por " + yt.server.current.added_by;
    ytPh.title = ytPh.textContent;
  }
  // foco: YouTube focado só faz sentido com painel visível
  if (layout.focusedKey === "yt" && $("yt-panel").classList.contains("hidden"))
    layout.focusedKey = null;
  const body = $("stage-body");
  body.classList.toggle("focus-yt", layout.focusedKey === "yt");
  body.classList.toggle("focus-tile", !!layout.focusedKey && layout.focusedKey !== "yt");
  $("btn-unfocus").classList.toggle("hidden", !layout.focusedKey);
  // botão de focar o YouTube mostra o estado: com transmissão ativa
  // (ou quadro focado) ele amplia o YouTube direto; já focado, o
  // mesmo botão volta à grade — sem depender de clicar na transmissão
  const ytFocusBtn = $("yt-focus");
  if (ytFocusBtn) {
    const ytFocused = layout.focusedKey === "yt";
    const ytFocusLabel = ytFocused
      ? "Voltar à grade" : "Focar o YouTube no centro";
    ytFocusBtn.classList.toggle("on", ytFocused);
    ytFocusBtn.setAttribute("aria-pressed", ytFocused ? "true" : "false");
    ytFocusBtn.setAttribute("aria-label", ytFocusLabel);
    // pós-2.28.0 (10): um tooltip só (data-tip) — o title junto
    // fazia o tooltip nativo aparecer sobre o do CSS
    ytFocusBtn.removeAttribute("title");
    ytFocusBtn.dataset.tip = ytFocused ? "Voltar à grade (Esc)"
      : "Focar YouTube";
  }
  // chat: sem palco, sempre visível; com palco, painel recolhível
  // (no celular, a tela alternada escolhida na aba Palco | Chat)
  $("chat-panel").classList.toggle("hidden", active && !layout.chatOpen);
  $("btn-chat").classList.toggle("on", !active || layout.chatOpen);
  $("btn-chat").setAttribute("aria-pressed",
    !active || layout.chatOpen ? "true" : "false");
  const badge = $("chat-badge");
  badge.textContent = unreadBadgeLabel(layout.chatUnread); // (18) teto 99+
  badge.classList.toggle("hidden", !layout.chatUnread);
  // aba Palco | Chat (até 900px, só com palco): selo = não-lidas
  const seg = $("mobile-stage-chat-seg");
  if (seg) {
    seg.classList.toggle("hidden", !(alternate && active));
    const segChat = $("seg-chat"), segPalco = $("seg-palco");
    segPalco.classList.toggle("on", view === "stage");
    segChat.classList.toggle("on", view === "chat");
    segPalco.setAttribute("aria-selected", view === "stage" ? "true" : "false");
    segChat.setAttribute("aria-selected", view === "chat" ? "true" : "false");
    // 2.20.0 (54): roving + tabpanel só quando a tablist existe
    segPalco.tabIndex = view === "stage" ? 0 : -1;
    segChat.tabIndex = view === "chat" ? 0 : -1;
    const segVisible = alternate && active;
    for (const [pane, tabId] of [[$("stage-wrap"), "seg-palco"],
        [$("chat-panel"), "seg-chat"]]) {
      if (segVisible) {
        pane.setAttribute("role", "tabpanel");
        pane.setAttribute("aria-labelledby", tabId);
      } else {
        pane.removeAttribute("role");
        pane.removeAttribute("aria-labelledby");
      }
    }
    const segBadge = $("seg-chat-badge");
    segBadge.textContent = unreadBadgeLabel(layout.chatUnread);
    segBadge.classList.toggle("hidden", !layout.chatUnread || view === "chat");
  }
  // 2.14.0 (1): coluna normal no desktop largo; overlay só na
  // faixa estreita (<=1400px, Etapa A item 4) e só aberto,
  // com véu. A classe members-overlay só existe nesse estado (antes
  // vinha fixa no HTML e o CSS dela vencia o .hidden: painel
  // permanente de 300px sobre tudo, inclusive o botão Membros).
  const membersOverlay = isMembersOverlayWidth();
  if (!membersOverlay && layout.membersMobileOpen)
    layout.membersMobileOpen = false;
  const membersPlan = membersLayoutPlan({
    overlayWidth: membersOverlay, membersOpen: layout.membersOpen,
    membersMobileOpen: layout.membersMobileOpen });
  const memberList = $("member-list");
  memberList.classList.toggle("hidden", !membersPlan.visible);
  memberList.classList.toggle("members-overlay", membersPlan.overlay);
  const membersVeil = $("members-veil");
  if (membersVeil) membersVeil.classList.toggle("hidden", !membersPlan.veil);
  document.body.classList.toggle("members-mobile-open", membersPlan.overlay);
  document.body.classList.toggle("members-overlay-open", membersPlan.overlay);
  const membersBtn = $("btn-members");
  membersBtn.classList.toggle("on", membersPlan.buttonOn);
  membersBtn.setAttribute("aria-expanded",
    membersPlan.buttonOn ? "true" : "false");
  membersBtn.setAttribute("aria-controls", "member-list");
  // item 9: bolinha de conexão sempre visível (nunca some no estreito)
  const conn = $("conn-status");
  if (conn) conn.classList.remove("hidden");
  scheduleDrawerBadge();
  syncStageControlsReserve();
  // texto do YouTube vazio acompanha a posição real do campo (item 3)
  const ytHint = $("yt-empty-hint");
  if (ytHint) ytHint.textContent = ytEmptyHint(window.innerWidth || 1024) +
    " — toca para todo mundo, sincronizado.";
  // (10) elemento focado escondido/movido pelo layout: repõe nele
  // ou no substituto visível mais próximo do contexto dele
  if (layoutFocus) {
    const inMembers = layoutFocus.closest &&
      layoutFocus.closest("#member-list");
    const inStageMenu = layoutFocus.closest &&
      (layoutFocus.closest(".stage-more-menu") ||
       ["screen-quality", "screen-audio", "vc-settings"]
         .includes(layoutFocus.id));
    const inSoundboard = layoutFocus.closest &&
      layoutFocus.closest("#soundboard-panel");
    restoreLayoutFocus(layoutFocus, [
      inMembers ? $("btn-members") : null,
      inStageMenu ? $("vc-more") : null,
      inSoundboard ? $("vc-soundboard") : null,
      view === "stage" ? $("seg-palco") : $("seg-chat"),
      $("vc-mic"), $("btn-chat"), $("msg-input"), $("btn-members"),
      $("seg-palco"), $("seg-chat"),
    ]);
  }
}

// Item 10: qualidade/áudio da tela no menu ⋯ do celular; no desktop
// voltam p/ a faixa. Os mesmos elementos (ids e listeners intactos)
// mudam de lugar conforme a largura — nada é duplicado.
let stageControlsVisible = false;
let stageMoreWired = false;
function stageMoreMenuEl() {
  let menu = document.querySelector(".stage-more-menu");
  if (!menu) {
    menu = document.createElement("div");
    menu.className = "stage-more-menu hidden";
    // (18) select/checkbox dentro: diálogo, não menu
    menu.setAttribute("role", "dialog");
    menu.setAttribute("aria-label", "Mais opções do palco");
    const wrap = $("stage-wrap");
    if (wrap) wrap.appendChild(menu);
  }
  return menu;
}
function stageMoreBtnEl() {
  let btn = $("vc-more");
  if (!btn) {
    btn = document.createElement("button");
    btn.id = "vc-more";
    btn.className = "vc-btn big stage-more-btn";
    btn.type = "button";
    btn.textContent = "⋯";
    btn.dataset.tip = "Mais opções";
    btn.setAttribute("aria-label", "Mais opções do palco");
    btn.setAttribute("aria-haspopup", "dialog");
    btn.setAttribute("aria-expanded", "false");
    const leave = $("vc-leave");
    if (leave && leave.parentNode) leave.parentNode.insertBefore(btn, leave);
    else if ($("stage-controls")) $("stage-controls").appendChild(btn);
  }
  return btn;
}
function closeStageMoreMenu() {
  const menu = document.querySelector(".stage-more-menu");
  const hadFocus = !!(menu && menu.contains(document.activeElement));
  if (menu) menu.classList.add("hidden");
  const btn = $("vc-more");
  if (btn) btn.setAttribute("aria-expanded", "false");
  // (10) fechar com o foco dentro devolve p/ o ⋯ (se visível)
  if (hadFocus && btn && elementVisibleForFocus(btn))
    btn.focus({ preventScroll: true });
}
function syncStageMoreMenu() {
  const layoutFocus = captureLayoutFocus(); // (10) mover nó ≠ perder foco
  const controls = $("stage-controls");
  if (!controls) return;
  const btn = stageMoreBtnEl();
  const menu = stageMoreMenuEl();
  if (!btn || !menu) return;
  const quality = $("screen-quality");
  const audio = $("screen-audio");
  const qualityLabel = quality && quality.closest("label");
  const audioLabel = audio && audio.closest("label");
  // 2.14.0 (2): qualidade/áudio E o botão Configurações (#vc-settings,
  // o mesmo elemento, listener intacto) mudam de lugar juntos.
  // Celular: os três moram no menu ⋯ (que fica fora da barra, senão a
  // regra mobile que esconde .quality-label na barra alcançava os
  // rótulos dentro do menu). Desktop: os três voltam p/ a fileira —
  // Configurações não fica mais preso no menu oculto.
  const settingsBtn = $("vc-settings");
  // 2.15.0 (item 7): na faixa alternada (761–900px) o palco é
  // estreito demais p/ a fileira inteira — qualidade/áudio/
  // configurações moram no menu ⋯ igual ao celular.
  // Etapa A (4): o mesmo vale p/ palco estreito no desktop
  // (901-1600px com chat aberto): decide a largura DO PALCO,
  // nao a da janela — senao a fileira transborda e corta.
  const stageWrap = $("stage-wrap");
  const stageNarrow = !!(stageWrap && stageWrap.clientWidth > 0 &&
    stageWrap.clientWidth < 760);
  if (isStageChatAlternateWidth() || stageNarrow) {
    btn.classList.remove("hidden");
    for (const label of [qualityLabel, audioLabel]) {
      if (label) {
        label.classList.add("stage-more-row", "stage-more-item");
        if (label.parentNode !== menu) menu.appendChild(label);
      }
    }
    if (settingsBtn && settingsBtn.parentNode !== menu)
      menu.appendChild(settingsBtn);
  } else {
    closeStageMoreMenu();
    btn.classList.add("hidden");
    const mic = $("vc-mic");
    for (const label of [qualityLabel, audioLabel]) {
      if (label) {
        // na faixa do desktop o rótulo é item inline da fileira:
        // sem as classes do menu (stage-more-item tem width:100% e
        // quebrava a barra em linhas empilhadas à esquerda)
        label.classList.remove("stage-more-row", "stage-more-item");
        if (label.parentNode !== controls) {
          if (mic) controls.insertBefore(label, mic);
          else controls.appendChild(label);
        }
      }
    }
    if (settingsBtn && settingsBtn.parentNode !== controls) {
      const leave = $("vc-leave");
      if (leave) controls.insertBefore(settingsBtn, leave);
      else controls.appendChild(settingsBtn);
    }
  }
  if (!stageMoreWired) {
    stageMoreWired = true;
    btn.addEventListener("click", (e) => {
      e.stopPropagation();
      const open = menu.classList.contains("hidden");
      if (!open) { closeStageMoreMenu(); return; }
      closeContextMenu();
      closeEmojiPanel();
      closeSoundboardPanel();
      menu.style.position = "fixed";
      // 2.15.0 (item 9): sem z-index inline — o menu obedece à
      // pilha do CSS (40) e nunca flutua sobre modal/admin/chamada
      menu.style.zIndex = "";
      const rect = btn.getBoundingClientRect();
      positionFloating(menu, rect.right, rect.top,
        { alignRight: true, preferAbove: true });
      btn.setAttribute("aria-expanded", "true");
      stageControlsVisible = true;
      syncStageControlsReserve();
    });
    document.addEventListener("click", (e) => {
      if (!menu.classList.contains("hidden") &&
          !e.target.closest(".stage-more-menu, #vc-more"))
        closeStageMoreMenu();
    });
  }
  // (10) qualidade/áudio/configurações mudaram de pai: repõe o foco
  // neles se continuam visíveis, ou no ⋯ se foram p/ o menu fechado
  restoreLayoutFocus(layoutFocus,
    [btn, $("vc-mic"), $("msg-input")]);
}
// Item 10 (desktop): a faixa reservada embaixo do palco só existe
// com os controles visíveis (hover/foco/toque); escondidos, o palco
// usa a altura toda. No celular os controles são permanentes.
function syncStageControlsReserve() {
  const wrap = $("stage-wrap"), controls = $("stage-controls");
  if (!wrap || !controls) return;
  syncStageMoreMenu();
  const menu = document.querySelector(".stage-more-menu");
  const soundboard = $("soundboard-panel");
  const visible = !controls.classList.contains("hidden") &&
    (isMobileWidth() || stageControlsVisible ||
     controls.contains(document.activeElement) ||
     (menu && !menu.classList.contains("hidden")) ||
     (soundboard && !soundboard.classList.contains("hidden")));
  const h = controls.classList.contains("hidden") ? 0 : controls.offsetHeight;
  wrap.style.setProperty("--stage-controls-full-h", h + "px");
  wrap.style.setProperty("--stage-controls-h", (visible ? h : 0) + "px");
  if (!voice.channelId) closeStageMoreMenu();
}
function setFocused(key) {
  layout.focusedKey = key;
  updateLayout();
  renderVoiceTiles();
}

// Tela cheia como alternância (pedido do Rafael, 2.12.0): clicar no ⛶
// expande, clicar de novo no mesmo botão (ou no quadro expandido) volta
// ao normal. Esc continua saindo (navegador). Vale p/ tela, câmera e YT.
function toggleFullscreen(el) {
  if (!el) return;
  const video = el.querySelector ? el.querySelector("video") : null;
  const plan = fullscreenPlan({
    isFullscreen: document.fullscreenElement === el ||
      document.webkitFullscreenElement === el,
    hasExit: !!(document.exitFullscreen || document.webkitExitFullscreen),
    hasRequest: !!el.requestFullscreen,
    hasWebkitRequest: !!el.webkitRequestFullscreen,
    hasVideoEnter: !!(video && video.webkitEnterFullscreen),
  });
  const fail = () => {
    syncFullscreenButtons(); // estado nao fica preso no botao
    toast("⛶ Tela cheia não disponível neste aparelho/navegador " +
      "(no iPhone, o Safari só amplia vídeo). Gire o aparelho ou " +
      "use o foco no quadro para ver maior.", 7000);
  };
  try {
    if (plan === "exit") {
      const r = document.exitFullscreen
        ? document.exitFullscreen() : document.webkitExitFullscreen();
      if (r && r.catch) r.catch(fail);
    } else if (plan === "request") {
      const r = el.requestFullscreen();
      if (r && r.catch) r.catch(fail);
    } else if (plan === "webkit") {
      el.webkitRequestFullscreen();
    } else if (plan === "video") {
      video.webkitEnterFullscreen(); // iPhone: so o video amplia
    } else {
      fail();
    }
  } catch { fail(); }
}
function syncFullscreenButtons() {
  const fsEl = document.fullscreenElement ||
    document.webkitFullscreenElement || null;
  document.querySelectorAll("[data-fs]").forEach((btn) => {
    const on = !!fsEl && btn.closest(".tile") === fsEl;
    btn.textContent = on ? "🗗" : "⛶";
    btn.dataset.tip = on ? "Sair da tela cheia" : "Tela cheia";
    btn.removeAttribute("title");
    btn.setAttribute("aria-label",
      on ? "Sair da tela cheia (ou clique no quadro / Esc)"
         : "Tela cheia (clique de novo para voltar)");
    btn.setAttribute("aria-pressed", on ? "true" : "false");
  });
  const ytBtn = document.getElementById("yt-fs");
  if (ytBtn) {
    const on = !!fsEl && fsEl.id === "yt-player-wrap";
    ytBtn.removeAttribute("title");
    ytBtn.setAttribute("aria-label",
      on ? "Sair da tela cheia (ou Esc)" : "Tela cheia (clique de novo para voltar)");
    ytBtn.dataset.tip = on ? "Sair da tela cheia" : "Tela cheia";
    ytBtn.setAttribute("aria-pressed", on ? "true" : "false");
  }
}
document.addEventListener("fullscreenchange", syncFullscreenButtons);
document.addEventListener("webkitfullscreenchange", syncFullscreenButtons);

// ---------------------------------------------------------------------------
// Sons sintetizados (WebAudio, sem arquivos). O AudioContext só nasce após
// a primeira interação do usuário — antes disso, silêncio e nenhum erro.
// Sons das SUAS ações (force) tocam mesmo ensurdecido, como no Discord;
// sons dos outros (entrar/sair/mensagem/menção) calam quando ensurdecido.
// ---------------------------------------------------------------------------
let soundCtx = null;
let userInteracted = false;
function ensureSoundCtx() {
  if (!soundCtx) {
    try { soundCtx = new (window.AudioContext || window.webkitAudioContext)(); }
    catch { return null; }
  }
  if (soundCtx.state === "suspended") soundCtx.resume().catch(() => {});
  applySinkToContext(soundCtx); // sons do FST/soundboard na saída escolhida
  return soundCtx;
}
for (const ev of ["pointerdown", "keydown"]) {
  window.addEventListener(ev, () => {
    userInteracted = true;
    if (settings.soundsEnabled) ensureSoundCtx();
  }, { passive: true });
}
function playSound(name, opts = {}) {
  if (voice.afkMuted && (name === "join" || name === "leave")) return;
  const volume = opts.volume !== undefined ? opts.volume : settings.soundsVolume;
  const enabled = opts.test ? true : settings.soundsEnabled;
  if (!soundGate({ soundsEnabled: enabled, soundsVolume: volume }, userInteracted)) return;
  if (voice.deafened && !opts.force) return;
  const notes = SOUND_PATTERNS[name];
  if (!notes) return;
  const ctx = ensureSoundCtx();
  if (!ctx) return;
  const master = ctx.createGain();
  master.gain.value = (volume / 100) * 0.35;
  master.connect(ctx.destination);
  const t0 = ctx.currentTime + 0.01;
  notes.forEach((freq, i) => {
    const osc = ctx.createOscillator();
    const g = ctx.createGain();
    osc.type = "sine";
    osc.frequency.value = freq;
    const start = t0 + i * 0.11;
    const dur = 0.16;
    g.gain.setValueAtTime(0, start);
    g.gain.linearRampToValueAtTime(name === "message" ? 0.45 : 1, start + 0.015);
    g.gain.exponentialRampToValueAtTime(0.001, start + dur);
    osc.connect(g);
    g.connect(master);
    osc.onended = () => { try { osc.disconnect(); } catch {} try { g.disconnect(); } catch {} };
    osc.start(start);
    osc.stop(start + dur + 0.02);
  });
  // item 75: ganho master desliga ao fim (não acumula nó por som)
  const totalMs = (notes.length * 0.11 + 0.25) * 1000;
  setTimeout(() => { try { master.disconnect(); } catch {} }, totalMs);
}

// Dentro do aplicativo de PC (Tauri), menção/DM com a janela oculta ou
// sem foco pisca/avisa na bandeja. No navegador comum não faz nada.
function notifyTray(titulo, texto) {
  try {
    if (!trayShouldNotify(document.hidden, document.hasFocus())) return;
    const invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
    if (typeof invoke !== "function") return;
    const r = invoke("avisar_bandeja", { titulo, texto });
    if (r && r.catch) r.catch(() => {});
  } catch { /* sem Tauri/sem comando: segue o jogo */ }
}

function send(obj) {
  if (state.ws && state.ws.readyState === WebSocket.OPEN) {
    // pós-2.23.0 (37): prévia não enfileira atrás de túnel travado
    if (obj && obj.event === "screen_preview" &&
        shouldDropPreview(state.ws.bufferedAmount))
      return false;
    state.ws.send(JSON.stringify(obj));
    return true;
  }
  return false;
}
function userById(clientId) { return state.users.find((u) => u.id === clientId); }
function channelById(id) { return state.channels.find((c) => c.id === id); }

// ---------------------------------------------------------------------------
// Conexão WebSocket (com reconexão automática)
// ---------------------------------------------------------------------------
// Item 37: TODO fetch passa por aqui, com prazo (AbortController) que
// cobre também a leitura do corpo (ler(r)) — túnel que congela no meio
// não trava upload/avatar/banner/backup/config para sempre. Sinal
// externo = botão Cancelar do upload. Erro sai em português simples
// com .code "timeout" | "cancelled" | "network".
async function fetchComPrazo(url, opts, kind, ler, sinalExterno) {
  const controller = new AbortController();
  let timedOut = false;
  let userCancelled = false;
  // pós-2.23.0 (6): prazo ABSOLUTO do início ao fim da leitura do
  // corpo. Resposta que goteja não renova o prazo a cada pedaço, e
  // mesmo se a leitura ignorar o abort (WebView), a corrida abaixo
  // destrava quem espera no prazo — nunca pendura para sempre.
  let rejectDeadline;
  const deadline = new Promise((_, reject) => { rejectDeadline = reject; });
  const timer = setTimeout(() => {
    timedOut = true;
    try { controller.abort(); } catch {}
    const err = new Error("fst-deadline");
    err.name = "AbortError";
    rejectDeadline(err);
  }, fetchTimeoutFor(kind));
  const onExternalAbort = () => {
    userCancelled = true;
    try { controller.abort(); } catch {}
  };
  if (sinalExterno) {
    if (sinalExterno.aborted) onExternalAbort();
    else sinalExterno.addEventListener("abort", onExternalAbort, { once: true });
  }
  try {
    const work = (async () => {
      const r = await fetch(url, { ...(opts || {}), signal: controller.signal });
      return ler ? await ler(r) : r;
    })();
    return await Promise.race([work, deadline]);
  } catch (e) {
    if (timedOut || userCancelled || (e && e.name === "AbortError")) {
      const err = new Error(fetchErrorText(kind, e && e.name, userCancelled, timedOut));
      err.code = userCancelled ? "cancelled" : "timeout";
      throw err;
    }
    if (e && e.code) throw e; // erro já tratado por quem leu a resposta
    const err = new Error(fetchErrorText(kind, e && e.name, false, false));
    err.code = "network";
    err.cause = e;
    throw err;
  } finally {
    clearTimeout(timer);
    if (sinalExterno)
      sinalExterno.removeEventListener("abort", onExternalAbort);
  }
}
async function fetchJsonComPrazo(url, opts, kind, sinalExterno) {
  return fetchComPrazo(url, opts, kind, async (r) => {
    let data = {};
    try { data = await r.json(); }
    catch (e) {
      // corpo cortado pelo prazo/cancelamento não é resposta válida
      if (e && e.name === "AbortError") throw e;
    }
    return { ok: r.ok, status: r.status, data };
  }, sinalExterno);
}

// Sessão de anexo (item 24): o link /uploads/<id> sozinho não
// entrega mais nada. O welcome/owner_ok traz token de uso único;
// aqui ele vira cookie HttpOnly que <img>/<video>/download mandam
// sozinhos. Imagem do welcome que pediu antes do cookie existir
// tenta de novo uma vez depois da troca.
let uploadSessionReady = null;
function refreshUploadSession(token) {
  if (!token) return uploadSessionReady;
  uploadSessionReady = fetchComPrazo("/api/upload-session", {
    method: "POST",
    headers: { "X-FST-Upload-Token": String(token) },
    credentials: "same-origin",
  }, "config").then((r) => r.ok).catch(() => false);
  return uploadSessionReady;
}
document.addEventListener("error", (ev) => {
  const el = ev.target;
  if (!el || el.tagName !== "IMG") return;
  // avatar/banner/ícone externo que falhou: inicial no lugar da foto,
  // logo no lugar do ícone, ou some (banner) — nunca ícone quebrado.
  // Pós-2.27.0: decisão pura (imageFallbackPlan) e img sem marcação
  // nenhuma também some em vez de mostrar o ícone quebrado.
  const plan = imageFallbackPlan(el.dataset, el.getAttribute("src") || "");
  if (plan === "ocultar") {
    el.classList.add("img-broken");
    el.removeAttribute("src");
    return;
  }
  if (el.dataset.avatarInitial !== undefined && el.parentElement) {
    const pai = el.parentElement;
    if (el.dataset.avatarColor) pai.style.background = el.dataset.avatarColor;
    pai.textContent = el.dataset.avatarInitial;
    return;
  }
  if (el.dataset.imgFallbackSrc &&
      !(el.getAttribute("src") || "").endsWith(el.dataset.imgFallbackSrc)) {
    el.src = el.dataset.imgFallbackSrc;
    return;
  }
  if (el.dataset.imgRemove) { el.remove(); return; }
  if (!uploadSessionReady) return;
  const src = el.getAttribute("src") || "";
  if (!src.startsWith("/uploads/") || el.dataset.fstUploadRetry) return;
  el.dataset.fstUploadRetry = "1";
  uploadSessionReady.then((ok) => {
    if (ok && el.isConnected)
      el.src = src + (src.includes("?") ? "&" : "?") + "fst_retry=1";
  });
}, true);

async function loadConfig() {
  try {
    const { data: cfg } = await fetchJsonComPrazo("/api/config", {}, "config");
    if (cfg.vapid_public_key) state.vapidPublicKey = cfg.vapid_public_key;
    state.senhaRequired = !!cfg.senha_required;
    state.donoEnabled = !!cfg.dono_enabled;
    if (Array.isArray(cfg.ice_servers) && cfg.ice_servers.length) state.iceServers = cfg.ice_servers;
    if (cfg.server_time_ms) state.serverOffsetMs = cfg.server_time_ms - Date.now();
    if (cfg.server && typeof cfg.server === "object") {
      state.server = { ...state.server, ...cfg.server };
      applyServerIdentity();
    }
  } catch { /* servidor local: segue com STUN padrão */ }
  $("senha-input").classList.toggle("hidden", !state.senhaRequired);
    $("senha-label")?.classList.toggle("hidden", !state.senhaRequired);
  const senhaHint = $("senha-hint");
  if (senhaHint) senhaHint.classList.toggle("hidden", !state.senhaRequired);
}

const PING_INTERVAL_MS = 5000;
function pauseLocalTracks() {
  if (voice.connPaused) return;
  voice.connPaused = true;
  voice.pausedTrackStates = new Map();
  const tracks = [
    voice.processedTrack,
    ...(voice.camStream ? voice.camStream.getTracks() : []),
    ...(voice.screenStream ? voice.screenStream.getTracks() : []),
  ].filter(Boolean);
  for (const t of tracks) {
    voice.pausedTrackStates.set(t, t.enabled);
    t.enabled = false; // nada sai enquanto desconectado
  }
}
function resumeLocalTracks() {
  if (!voice.connPaused) return;
  voice.connPaused = false;
  const saved = voice.pausedTrackStates;
  voice.pausedTrackStates = null;
  if (saved) {
    for (const [t, wasEnabled] of saved) {
      if (t === voice.processedTrack) continue; // mic: quem manda é o gate
      if (t.readyState === "live") t.enabled = wasEnabled;
    }
  }
  updateMicGate(); // retoma respeitando mudo/PTT/server-mute atuais
}
function startWatchdog(ws) {
  clearInterval(state.watchdogTimer);
  state.watchdogTimer = setInterval(() => {
    if (state.ws !== ws || ws.readyState !== WebSocket.OPEN) return;
    if (isZombieConnection(Date.now(), state.lastWsMsgAt, state.pingSentAt, PING_INTERVAL_MS)) {
      setConnStatus(false, "● conexão travou — reconectando…");
      try { ws.close(); } catch {} // onclose agenda a reconexão com backoff
    }
  }, 5000);
}

function sendHello(force = false) {
  if (state.helloSent && !force) return false; // um hello por socket
  ensureOwnerState(state.name); // read_state do hello é deste apelido (64)
  const ok = send({ event: "hello", name: state.name, user_id: myUserId,
    device_secret: myDeviceSecret,
    senha: state.senha, dono_senha: state.donoSenha, pin_code: state.pinCode,
    open_channel: state.dmCurrent ? "" : state.currentChannel,
    open_dm: state.dmCurrent || "",
    read_state: readState });
  if (ok) state.helloSent = true;
  return ok;
}
let reconnectCountdownTimer = null;
function stopReconnectCountdown() {
  clearInterval(reconnectCountdownTimer);
  reconnectCountdownTimer = null;
}
function startReconnectCountdown(delayMs) {
  stopReconnectCountdown();
  const deadline = Date.now() + Math.max(0, delayMs);
  const tick = () => {
    const left = Math.max(0, Math.ceil((deadline - Date.now()) / 1000));
    setConnStatus(false, left > 0
      ? `● desconectado — reconectando em ${left}s…`
      : "● desconectado — reconectando…");
    if (left <= 0) stopReconnectCountdown();
  };
  tick();
  reconnectCountdownTimer = setInterval(tick, 250);
}
function connect() {
  // socket saudável (aberto ou abrindo) não é substituído: trocar
  // derrubava a sessão boa e duplicava hello/reconexão
  if (state.ws && (state.ws.readyState === WebSocket.OPEN ||
      state.ws.readyState === WebSocket.CONNECTING)) return;
  clearTimeout(state.reconnectTimer);
  stopReconnectCountdown();
  state.helloSent = false;
  const proto = location.protocol === "https:" ? "wss:" : "ws:";
  const ws = new WebSocket(`${proto}//${location.host}/ws`);
  state.ws = ws;
  setConnStatus(false, "● conectando…");

  ws.onopen = () => {
    if (state.ws !== ws) return; // socket velho substituído
    state.connected = true;
    state.lastWsMsgAt = Date.now();
    state.pingSentAt = 0;
    if (state.name && !state.entryBlocked) {
      sendHello();
    }
    clearInterval(state.pingTimer);
    state.pingTimer = setInterval(() => {
      if (send({ event: "ping" })) state.pingSentAt = Date.now();
    }, PING_INTERVAL_MS);
    startWatchdog(ws);
  };
  ws.onmessage = (ev) => {
    if (state.ws !== ws) return; // socket velho substituído
    state.lastWsMsgAt = Date.now(); // qualquer mensagem prova vida
    let msg;
    try { msg = JSON.parse(ev.data); } catch { return; }
    // 2.17.0 (item 27): evento que lança não deixa a tela meio
    // aplicada em silêncio — avisa e ressincroniza pelo welcome
    try { handleServerEvent(msg); }
    catch (e) {
      reportClientError("evento do servidor (" + (msg && msg.event) + ")",
        e, { resync: true });
    }
  };
  ws.onclose = () => {
    if (state.ws !== ws) return; // socket velho substituído
    state.connected = false;
    state.helloSent = false;
    unlockOpenEditor(null,
      "A conexão caiu — sua edição ficou aberta com o texto, tente salvar ao reconectar.");
    // 35: anexo enviado sem ack pode ou nao ter postado
    for (const e of pendingAttachmentSends.values())
      if (e.state === "sent") e.state = "uncertain";
    // Auditoria pós-2.32.0 (7): inscrição de push enviada sem
    // confirmação morre com o socket — limpa pendência e marcador
    // p/ o próximo welcome reenviar (cura automática), em vez de
    // ficar não confirmada até recarregar a página.
    if (pendingPush) {
      clearTimeout(pendingPush.timer);
      pendingPush = null;
      pushSyncAttemptedFor = "";
    }
    lastWatchSent = ""; // sessão nova precisa receber o watch_state de novo
    clearHistoryRequests(); // pedidos em voo morreram com o socket (58)
    if (pendingPinUpdate !== null) finishPinUpdate(false); // sem confirmação, não grava
    // chamada tocando não sobrevive à queda (o servidor encerra);
    // em chamada ativa, sair sem avisar e não voltar para a sala dela
    if (dmCall.phase === "active") leaveVoice(false);
    else if (dmCall.phase) resetDmCall();
    const wasAuthed = state.authed;
    state.authed = false;
    clearInterval(state.pingTimer);
    clearInterval(state.watchdogTimer);
    pauseLocalTracks(); // mic/câmera/tela pausados até reconectar
    stopPreviewLoop(); // sem conexão não captura prévia (36/60); volta no welcome
    if (voice.channelId && !state.entryBlocked) {
      // guarda para voltar à voz sozinho quando reconectar — mas
      // banido/revogado/recusado (entryBlocked) NÃO volta (36)
      state.wantVoiceChannel = voice.channelId;
      teardownAllPeers();
      resetLiveWatchState(); // voltar = live nova (prévia + Assistir)
    }
    if ((wasAuthed || state.name) && !state.entryBlocked) {
      // pós-2.23.0 (38): contagem de verdade (antes o "em Xs"
      // ficava estático até reconectar)
      if (typeof navigator !== "undefined" && navigator.onLine === false)
        setConnStatus(false, "● sem internet — aguardando a rede voltar…");
      else startReconnectCountdown(state.reconnectDelay);
      state.reconnectTimer = setTimeout(connect, state.reconnectDelay);
      state.reconnectDelay = Math.min(state.reconnectDelay * 1.6, 10000);
    } else {
      setConnStatus(false, "● desconectado");
    }
  };
  ws.onerror = () => { try { ws.close(); } catch {} };
}

// Pós-2.30.1 (8): reconecta agora (voltar p/ aba/janela, rede
// voltou) sem esperar o timer estrangulado de segundo plano.
function reconnectNow() {
  if (!reconnectNowPlan({
    entryBlocked: state.entryBlocked,
    online: typeof navigator === "undefined" ||
      navigator.onLine !== false,
    readyState: state.ws ? state.ws.readyState : null,
  })) return false;
  clearTimeout(state.reconnectTimer);
  stopReconnectCountdown();
  state.reconnectDelay = 1000;
  connect();
  return true;
}

let lastConnAnnounced = null;
function setConnStatus(on, text) {
  if (on) stopReconnectCountdown();
  const el = $("conn-status");
  const label = String(text || "").replace(/^●\s*/, "");
  if (el.textContent !== label) el.textContent = label;
  el.className = on ? "conn-on" : "conn-off";
  el.title = "Conexão: " + label; // no celular vira só a bolinha (item 4)
  el.setAttribute("aria-label", "Conexão: " + label);
  // 2.20.0 (56): anuncia só virar conectado/desconectado, sem o
  // contador de reconexão falando a cada segundo
  if (lastConnAnnounced !== null && lastConnAnnounced !== !!on)
    announce(on ? "Conectado." : "Desconectado. Reconectando…");
  lastConnAnnounced = !!on;
}

function handleServerEvent(msg) {
  switch (msg.event) {
    case "welcome": {
      state.authed = true;
      refreshUploadSession(msg.upload_session_token);
      lastWatchSent = ""; // watch_state vai de novo para a sessão nova
      ensureOwnerState(msg.name); // rascunho/leitura deste apelido (64)
      if (pendingLogin) {
        // item 63: entrada confirmada — agora sim grava apelido,
        // senha e código digitados; dono só se entrou como dono
        const plan = loginPersistPlan(pendingLogin,
          { name: msg.name, isOwner: !!msg.is_owner });
        if (plan) {
          if (plan.nick) { settings.nick = plan.nick; saveSettings(); }
          if (plan.senha !== undefined) {
            try {
              if (plan.senha) fstStorage.setItem("fst-senha", plan.senha);
              else fstStorage.removeItem("fst-senha");
            } catch {}
          }
          if (plan.pin !== undefined) storeSavedPin(plan.nick, plan.pin);
          if (plan.donoSenha !== undefined) {
            try { fstSessionStorage.setItem("fst-dono-senha", plan.donoSenha); } catch {}
          }
        }
        pendingLogin = null;
        pendingLoginPin = null;
      } else if (pendingLoginPin !== null) {
        storeSavedPin(msg.name, pendingLoginPin);
        pendingLoginPin = null;
      }
      state.entryBlocked = false;
      state.reconnectDelay = 1000; // backoff zera só com entrada aceita
      resumeLocalTracks();
      state.clientId = msg.client_id;
      // identidade do aparelho: grava user_id (inclusive se o
      // servidor trocou) e o segredo recém-emitido, se veio
      storeDeviceIdentity(msg.user_id, msg.device_secret);
      if (msg.device_secret && msg.identity_reassigned) {
        toast("🔐 Este aparelho entrou com uma identidade nova (o user_id guardado já tinha segredo de outro aparelho). Mensagens antigas daquele user_id não dá para editar daqui; o dono pode resetar o segredo no painel se foi engano.", 9000);
      }
      // TURN só chega aqui, depois do login (o /api/config é público
      // e só entrega STUN)
      if (Array.isArray(msg.ice_servers) && msg.ice_servers.length)
        state.iceServers = msg.ice_servers;
      state.name = msg.name;
      state.channels = msg.channels || [];
      state.categories = msg.categories || [];
      state.memberSince = msg.member_since || {};
      state.rulesPending = !!msg.rules_pending;
      if (!state.rulesPending)
        state.rulesAcceptedVersion =
          Number((state.server || {}).rules_version) || 1;
      state.messages = msg.messages || {};
      for (const id of Object.keys(state.messages))
        state.messages[id] = trimMessageList(
          state.messages[id], MESSAGE_MEMORY_MAX);
      state.historyMeta = msg.history_meta || null;
      state.loadedChannels = new Set(Object.keys(state.messages));
      state.users = msg.users || [];
      state.pins = msg.pins || {};
      state.pinMessages = (msg.pin_messages && typeof msg.pin_messages === "object")
        ? msg.pin_messages : {};
      state.profiles = msg.profiles || {};
      if (Array.isArray(msg.bans)) state.bans = normalizeBans(msg.bans);
      if (Array.isArray(msg.owner_log)) state.ownerLog = normalizeOwnerLog(msg.owner_log);
      if (Array.isArray(msg.owner_pins)) state.ownerPins = msg.owner_pins.map(String);
      state.hasPin = !!msg.has_pin;
      state.profile = msg.profile || null;
      state.dms = msg.dms || {};
      for (const nick of Object.keys(state.dms))
        state.dms[nick] = trimMessageList(
          state.dms[nick], MESSAGE_MEMORY_MAX);
      state.dmPinMessages =
        (msg.dm_pin_messages && typeof msg.dm_pin_messages === "object")
          ? msg.dm_pin_messages : {};
      state.dmPins = (msg.dm_pins && typeof msg.dm_pins === "object")
        ? Object.fromEntries(Object.entries(msg.dm_pins)
            .map(([nick, ids]) => [nick, Array.isArray(ids) ? ids.map(String) : []]))
        : {};
      state.dmSearch = null;
      // social 2.7.0: silêncio (fonte = servidor), offline e DMs.
      // Mudança de silêncio feita sem conexão neste aparelho vale
      // por cima do welcome só se for do mesmo apelido.
      state.notifyPrefs = normalizeNotifyPrefs(msg.notify_prefs, state.name);
      if (state.pendingNotifyPrefs) {
        const pending = state.pendingNotifyPrefs;
        state.pendingNotifyPrefs = null;
        if (pending.nick.toLowerCase() === state.name.toLowerCase() &&
            !notifyPrefsEqual(pending.prefs, state.notifyPrefs)) {
          state.notifyPrefs = pending.prefs;
          if (!send({ event: "set_notify_prefs",
              muted_channels: pending.prefs.muted_channels,
              mentions_only_channels: pending.prefs.mentions_only_channels,
              muted_users: pending.prefs.muted_users }))
            state.pendingNotifyPrefs = pending; // tenta no próximo welcome
        }
      }
      state.knownMembers = normalizeKnownMembers(msg.known_members);
      state.dmSummaries = normalizeDmSummaries(msg.dm_summaries);
      for (const u of state.users)
        if (u.is_owner && u.name)
          state.knownOwnerNames.add(u.name.toLowerCase());
      // reconectar: reação pendente antiga não vale mais (o welcome
      // já traz o estado do servidor)
      for (const pending of pendingReactions.values()) clearTimeout(pending.timer);
      pendingReactions.clear();
      state.loadedDms = new Set(Object.keys(state.dms));
      // conversas que existem mas não vieram no welcome (L1): entram
      // vazias na lista e carregam ao abrir
      for (const nick of Object.keys((state.historyMeta || {}).dms || {})) {
        if (!state.dms[nick]) state.dms[nick] = [];
      }
      state.isOwner = !!msg.is_owner;
      state.myPermissions = Array.isArray(msg.my_permissions) ? msg.my_permissions : [];
      state.myTimeout = msg.my_timeout || null;
      // castigo vigente ao (re)entrar: câmera/tela/prévia não voltam (36)
      if (state.myTimeout && state.myTimeout.until_ms > Date.now()) {
        if (voice.camStream) stopCamera(false);
        if (voice.screenStream) stopScreen(false);
        stopPreviewLoop();
      }
      state.donoEnabled = !!msg.dono_enabled;
      if (msg.vapid_public_key) state.vapidPublicKey = msg.vapid_public_key;
      syncGamePresenceToApp();
      if (Array.isArray(msg.roles)) state.roles = msg.roles;
      if (msg.user_roles && typeof msg.user_roles === "object") state.userRoles = msg.user_roles;
      if (msg.server && typeof msg.server === "object") state.server = { ...state.server, ...msg.server };
      if (!state.rulesPending)
        state.rulesAcceptedVersion =
          Number((state.server || {}).rules_version) || 1;
      applyServerIdentity();
      if (state.profile) state.profiles[state.name.toLowerCase()] = state.profile;
      if (msg.server_time_ms) state.serverOffsetMs = msg.server_time_ms - Date.now();
      $("nick-modal").classList.add("hidden");
      updateMyPanel();
      setConnStatus(true, "● conectado");
      if (!channelById(state.currentChannel) || channelById(state.currentChannel).type !== "text") {
        const firstText = state.channels.find((c) => c.type === "text");
        if (firstText) state.currentChannel = firstText.id;
      }
      applyWelcomeUnread(msg);
      pruneDraftsToKnown(); // rascunho de canal/DM que sumiu não fica p/ sempre
      state.mentionsItems = null; // caixa é deste apelido/sessão (64)
      mentionsLoadAttempts = 0;
      requestMentionsWithRetry();
      updateAdminVisibility();
      // DM fechada neste aparelho não reabre sozinha no reconectar;
      // conversa que só existe no resumo (dm_summaries) continua válida
      if (state.dmCurrent && (isDmClosed(state.dmCurrent) ||
          state.dmCurrent.toLowerCase() === state.name.toLowerCase()))
        state.dmCurrent = null;
      if (state.dmCurrent && !state.dms[dmListKey(state.dmCurrent)] &&
          !state.dmSummaries.some((s) =>
            s.nick.toLowerCase() === state.dmCurrent.toLowerCase()))
        state.dmCurrent = null;
      if (state.voiceChatChannel &&
          (!channelById(state.voiceChatChannel) ||
           channelById(state.voiceChatChannel).type !== "voice"))
        state.voiceChatChannel = null; // sala sumiu enquanto estava fora
      restoreDraft(); // rascunho persistido do destino atual volta à caixa
      updateAttachPermission();
      renderChannels(); renderMessages(); renderMembers(); updatePinsUi();
      maybeShowRules();
      const restoreVoiceChat = state.dmCurrent ? null : state.voiceChatChannel;
      // reconectar no mesmo destino: resposta em andamento não some
      if (state.dmCurrent) selectDm(state.dmCurrent, { keepReply: true });
      else if (!restoreVoiceChat) requestChannelHistory(state.currentChannel);
      if (msg.yt) applyYtState(msg.yt, true, true);
      flushQueuedAttachmentSends(); // 35: anexo subido nao fica orfao
      syncPushSubscription(); // item 41: confirma inscrição pendente
      if (pendingPushDest) applyPushDest(pendingPushDest); // item 70
      if (state.wantVoiceChannel) {
        const ch = state.wantVoiceChannel;
        state.wantVoiceChannel = null;
        joinVoice(ch).then(() => {
          // item 71: join terminou (entrou ou recusou) — app recebe
          // o estado real, nunca fica com "em voz" velho
          notifyAppVoiceState(!!voice.channelId);
          // transmissão que sobreviveu à queda: prévia volta junto
          if (voice.screenStream) startPreviewLoop();
          // chat de texto da sala volta aberto depois de reentrar nela
          if (restoreVoiceChat && state.voiceChatChannel === restoreVoiceChat)
            selectVoiceChat(restoreVoiceChat, { keepReply: true });
        }).catch(() => notifyAppVoiceState(!!voice.channelId));
      } else {
        // item 71: welcome fora de voz avisa o app (página recarregada
        // durante a call não adia a atualização para sempre)
        const plan = appVoiceNotifyPlan({ inVoice: !!voice.channelId,
          wantVoice: !!state.wantVoiceChannel });
        if (plan !== null) notifyAppVoiceState(plan);
        if (restoreVoiceChat)
          selectVoiceChat(restoreVoiceChat, { keepReply: true }); // restaura o chat da sala (e o histórico)
      }
      break;
    }
    case "session_revoked": {
      // senha/código trocado ou segredo resetado: esta sessão caiu.
      // Limpa a credencial guardada que venceu e mostra a entrada
      // com o motivo — sem reconectar em loop com a senha velha.
      const plan = sessionRevokedPlan(msg.code);
      if (plan.clearInviteSenha) {
        // 2.18.0 (item 45): so o codigo de convite (FST-...) sai;
        // senha do servidor salva de verdade nao e apagada
        try {
          if (/^FST-/i.test(fstStorage.getItem("fst-senha") || ""))
            fstStorage.removeItem("fst-senha");
          if (/^FST-/i.test(fstSessionStorage.getItem("fst-senha") || ""))
            fstSessionStorage.removeItem("fst-senha");
        } catch {}
        if (/^FST-/i.test(state.senha || "")) state.senha = "";
        if (/^FST-/i.test($("senha-input").value || ""))
          $("senha-input").value = "";
        $("senha-input").classList.remove("hidden");
        $("senha-label")?.classList.remove("hidden");
        if ($("senha-hint")) $("senha-hint").classList.remove("hidden");
        state.senhaRequired = true;
      }
      if (plan.clearSenha) {
        state.senha = "";
        try {
          fstStorage.removeItem("fst-senha");
          fstSessionStorage.removeItem("fst-senha");
        } catch {}
        $("senha-input").value = "";
        $("senha-input").classList.remove("hidden");
        $("senha-label")?.classList.remove("hidden");
        if ($("senha-hint")) $("senha-hint").classList.remove("hidden");
        state.senhaRequired = true;
      }
      if (plan.clearDonoSenha) {
        state.donoSenha = "";
        state.isOwner = false;
        try { fstSessionStorage.removeItem("fst-dono-senha"); } catch {}
        $("dono-input").value = "";
      }
      if (plan.clearPin) {
        state.pinCode = "";
        storeSavedPin(state.name || settings.nick, "");
        $("pin-input").value = "";
        $("pin-input").classList.remove("hidden");
        $("pin-label")?.classList.remove("hidden");
        $("pin-hint").classList.remove("hidden");
      }
      state.entryBlocked = true;
      state.authed = false;
      pendingLogin = null;
      // revogado em voz (36): sai local já — captura/prévia param, o
      // palco fecha e nenhum "quero voltar" sobra p/ o próximo login
      state.wantVoiceChannel = null;
      if (voice.channelId || voice.joinPendingGen !== null) leaveVoice(false);
      const el = $("login-error");
      el.textContent = msg.message || "Sua sessão foi encerrada. Entre de novo.";
      el.classList.remove("hidden");
      $("nick-input").value = state.name || settings.nick || "";
      closeDrawerForOverlay("modal"); $("nick-modal").classList.remove("hidden");
      closeAdmin();
      if (state.ws) try { state.ws.close(); } catch {}
      setTimeout(() => { const f = $(plan.focusId); if (f) f.focus(); }, 50);
      toast("🔐 " + (msg.message || "Sessão encerrada. Entre de novo."), 8000);
      break;
    }
    case "error": {
      // menção em massa sem confirmação (item 48): o servidor recusou
      // (ex.: cargo criado agora / perdi a moderação no meio). Pergunta
      // aqui e reenvia confirmado uma vez; recusar mantém o texto.
      if (msg.code === "mass_mention_confirm" && state.authed) {
        handleMassMentionRefusal(msg);
        break;
      }
      // convite inválido/revogado/expirado/esgotado: não guardar o
      // código lembrado p/ não falhar sozinho a cada abertura (55)
      if (typeof msg.code === "string" && msg.code.startsWith("invite_")) {
        try {
          if (/^FST-/i.test(fstStorage.getItem("fst-senha") || ""))
            fstStorage.removeItem("fst-senha");
          if (/^FST-/i.test(fstSessionStorage.getItem("fst-senha") || ""))
            fstSessionStorage.removeItem("fst-senha");
        } catch {}
        if (/^FST-/i.test(state.senha || "")) state.senha = "";
      }
      // 2.15.0 (item 4): QUALQUER recusa do voice_join (regras,
      // rate-limit, lotação, permissão, sala sumida) desfaz a
      // entrada otimista e volta p/ onde eu estava — antes só
      // "sala cheia/privada" casavam no texto e o resto virava
      // voz fantasma (palco aberto, servidor sem me ver na sala)
      // Etapa B (9): só desfaz se a recusa é DESTA tentativa
      // (channel_id/join_id ecoados); recusa velha de A não desfaz
      // a entrada nova em B nem vira toast confuso
      if (state.authed && msg.code === "voice_join_refused" &&
          !voiceJoinRefusalMatches(msg, pendingVoiceJoin)) break;
      if (state.authed && pendingVoiceJoin &&
          voiceJoinRefusalMatches(msg, pendingVoiceJoin)) {
        rollbackPendingVoiceJoin(
          msg.message || "Não deu para entrar nessa sala.");
        break;
      }
      // 2.15.0 (item 5): chamada recusada (ocupada, regras,
      // castigo, banida, expirada, rate-limit) encerra a fase já —
      // nada de "Ligando…"/"Conectando…" preso esperando um
      // dm_call_ended que nunca vem (a chamada nem nasceu)
      // Etapa B (10): recusa de tentativa cancelada/velha (nonce
      // diferente do atual) não encerra a religada nem avisa de novo
      if (state.authed && dmCallRefusal(msg) && msg.client_call_id &&
          msg.client_call_id !== dmCall.clientId) {
        const i = dmCallCancelledClientIds.indexOf(msg.client_call_id);
        if (i >= 0) dmCallCancelledClientIds.splice(i, 1);
        break;
      }
      if (state.authed && dmCallRefusal(msg) &&
          dmCallCancelPending && !dmCall.phase) {
        dmCallCancelPending = false; // já desliguei: sem aviso repetido
        break;
      }
      if (state.authed && dmCallRefusal(msg) &&
          (dmCall.phase === "ringing-out" ||
           dmCall.phase === "accepting" ||
           (dmCall.phase === "ringing-in" && msg.call_id &&
            msg.call_id === dmCall.id))) {
        const peer = dmCall.peer;
        resetDmCall();
        toast("📞 " + (msg.message ||
          `Não deu para completar a chamada${peer ? " com " + peer : ""}.`), 7000);
        break;
      }
      // item 57: recusa destrava o editor (texto continua lá)
      if (state.authed) unlockOpenEditor(msg.message_id || null);
      // item 63 (irmão): dono recusado não grava nem troca a salva
      if (pendingOwnerLogin !== null &&
          (msg.code === "wrong_password" || msg.code === "rate_limited")) {
        pendingOwnerLogin = null;
        try {
          state.donoSenha = fstSessionStorage.getItem("fst-dono-senha") || "";
        } catch { state.donoSenha = ""; }
      }
      // item 62: link do YouTube recusado (não reconhecido/fila
      // cheia) volta p/ o campo em vez de se perder
      if (yt.pendingSubmit &&
          /youtube|fila do youtube/i.test(msg.message || "")) {
        if (!$("yt-url").value) $("yt-url").value = yt.pendingSubmit.url;
        yt.pendingSubmit = null;
        yt.lastSubmitUrl = ""; yt.lastSubmitAt = 0; // pode corrigir e reenviar já
      }
      // item 41: recusa da inscrição de push encerra a espera já
      if (pendingPush && pendingPush.action === "subscribe" &&
          /notifica/i.test(msg.message || "")) {
        clearTimeout(pendingPush.timer);
        pendingPush = null;
        refreshPushStatus();
      }
      // texto recusado volta p/ a caixa/rascunho (2.7.0) antes do aviso
      const restoreNote = msg.restore ? applyRestore(msg.restore) : "";
      const text = (msg.message || "Erro ao entrar.") + restoreNote;
      // entrada recusada por banimento/expulsão (ou qualquer erro antes
      // de autenticar): mostra o texto recebido e não reconecta em loop
      const refusal = entryRefusalPlan(
        { authed: state.authed, code: msg.code, message: text });
      const refused = refusal.refused;
      if (refused) {
        state.entryBlocked = true;
        // banido/expulso/recusado em voz (36): limpa o desejo de
        // voltar e para captura/prévia antes de fechar o socket
        if (refusal.clearWant) state.wantVoiceChannel = null;
        if (refusal.leaveVoice &&
            (voice.channelId || voice.joinPendingGen !== null))
          leaveVoice(false);
        if (msg.code === "pin_required" || msg.code === "pin_wrong" ||
            msg.code === "pin_rate_limited") {
          // apelido protegido: mostra o campo do código e foca nele
          $("pin-input").classList.remove("hidden");
        $("pin-label")?.classList.remove("hidden");
          $("pin-hint").classList.remove("hidden");
          setTimeout(() => $("pin-input").focus(), 50);
        }
        const el = $("login-error");
        el.textContent = text;
        el.classList.remove("hidden");
        closeDrawerForOverlay("modal"); $("nick-modal").classList.remove("hidden");
        if (!state.authed) {
          state.name = ""; // senha errada também não entra em loop
          // item 63/64: tentativa recusada não gravou nada; o estado
          // local (rascunho/leitura) volta ao apelido salvo
          pendingLogin = null;
          pendingLoginPin = null;
          if (settings.nick) {
            ensureOwnerState(settings.nick);
            restoreDraft();
          }
        }
        if (state.ws) try { state.ws.close(); } catch {}
      } else {
        if (pendingPinUpdate !== null) finishPinUpdate(false);
        toast(text);
      }
      break;
    }
    case "owner_bans": // 2.18.0 (40): bans_list era morto, servidor nunca mandou
      state.bans = normalizeBans(msg.bans ?? msg.list ?? msg.items);
      renderOwnerAdmin();
      break;
    case "owner_log":
      state.ownerLog = normalizeOwnerLog(msg.entries ?? msg.log ?? msg.items);
      renderOwnerAdmin();
      break;
    case "owner_pins":
      state.ownerPins = Array.isArray(msg.nicks) ? msg.nicks.map(String) : [];
      renderOwnerAdmin();
      break;
    case "pin_updated":
      refreshUploadSession(msg.upload_session_token);
      state.hasPin = !!msg.has_pin;
      if (pendingPinUpdate !== null) {
        finishPinUpdate(true); // confirmação chegou: agora sim grava
      } else if (!state.hasPin) {
        state.pinCode = "";
        storeSavedPin(state.name, "");
      }
      updatePinSettingsUi();
      if (msg.message) toast(msg.message, 6000);
      break;
    case "pong":
      if (msg.server_time_ms) state.serverOffsetMs = msg.server_time_ms - Date.now();
      if (state.pingSentAt) {
        state.pingMs = Math.max(0, Date.now() - state.pingSentAt);
        updatePingIndicator();
      }
      break;
    case "presence": {
      const prevUsers = state.users;
      state.users = msg.users || [];
      // quem saiu vira offline conhecido na hora (item 29), sem
      // esperar o próximo welcome; quem entrou some da seção Offline
      // pelo filtro de online no renderMembers (sem duplicar)
      {
        const nowNames = new Set(state.users
          .map((u) => String(u.name || "").toLowerCase()));
        const departed = prevUsers.filter((u) => u.name &&
          u.id !== state.clientId &&
          !nowNames.has(u.name.toLowerCase()));
        if (departed.length) {
          const seenAt = Date.now() + state.serverOffsetMs;
          state.knownMembers = normalizeKnownMembers([
            ...state.knownMembers,
            ...departed.map((u) => ({ name: u.name, last_seen_at: seenAt })),
          ]);
        }
        for (const u of state.users)
          if (u.is_owner && u.name)
            state.knownOwnerNames.add(u.name.toLowerCase());
      }
      if (voice.channelId) {
        const prevChan = new Map(prevUsers.map((u) => [u.id, u.voice_channel]));
        const nowChan = new Map(state.users.map((u) => [u.id, u.voice_channel]));
        let someoneJoined = false, someoneLeft = false;
        for (const u of state.users) {
          if (u.id !== state.clientId && u.voice_channel === voice.channelId &&
              prevChan.get(u.id) !== voice.channelId) someoneJoined = true;
        }
        for (const u of prevUsers) {
          if (u.id !== state.clientId && u.voice_channel === voice.channelId &&
              nowChan.get(u.id) !== voice.channelId) someoneLeft = true;
        }
        const meInMsg = state.users.find((u) => u.id === state.clientId);
        const iAmAfk = voice.afkMuted || !!(meInMsg && meInMsg.afk_muted) ||
          voice.channelId === state.server.afk_channel_id;
        if (someoneJoined && !iAmAfk) {
          playSound("join");
        }
        if (someoneJoined && voice.screenStream) sendScreenPreview();
        if (someoneLeft && !iAmAfk) playSound("leave");
      }
      for (const u of state.users) {
        const key = u.name.toLowerCase();
        state.profiles[key] = {
          ...(state.profiles[key] || {}),
          avatar: u.avatar || null, status: u.status || "online", activity: u.activity || "",
        };
        if (u.member_since) state.memberSince[key] = u.member_since;
      }
      const meNow = state.users.find((u) => u.id === state.clientId);
      if (meNow && pendingVoiceJoin &&
          meNow.voice_channel === pendingVoiceJoin.channelId)
        confirmPendingVoiceJoin(); // servidor confirmou a entrada
      if (meNow) {
        state.isOwner = !!meNow.is_owner;
        if (Array.isArray(meNow.permissions)) state.myPermissions = meNow.permissions;
        const prevTimeoutUntil = state.myTimeout ? state.myTimeout.until_ms : 0;
        state.myTimeout = meNow.timeout_until_ms > Date.now()
          ? { until_ms: meNow.timeout_until_ms } : null;
        if ((state.myTimeout ? state.myTimeout.until_ms : 0) !== prevTimeoutUntil) {
          updateMicGate(); // castigo começou/acabou: gate do meu mic acompanha
          if (state.myTimeout && state.myTimeout.until_ms > Date.now()) {
            // castigo começou (36): câmera/tela/prévia param na hora
            // (continuo na sala ouvindo; transmitir furaria o castigo)
            if (voice.camStream) stopCamera(true);
            if (voice.screenStream) stopScreen(true);
            stopPreviewLoop();
            voice.speaking = false;
            updateVoiceButtons(); updateSpeakingUi();
          }
        }
        if (!!meNow.server_muted !== voice.serverMuted || !!meNow.server_deafened !== voice.serverDeafened) {
          voice.serverMuted = !!meNow.server_muted;
          voice.serverDeafened = !!meNow.server_deafened;
          if (voice.serverMuted) voice.muted = true;
          if (voice.serverDeafened) { voice.deafened = true; voice.muted = true; }
          updateMicGate(); updateVoiceButtons();
          for (const peer of voice.peers.values()) applyPeerVolume(peer);
        }
        if (!!meNow.speak_blocked !== voice.speakBlocked) {
          voice.speakBlocked = !!meNow.speak_blocked;
          if (voice.speakBlocked) voice.speaking = false;
          updateMicGate(); updateVoiceButtons();
        }
        if (!!meNow.afk_muted !== voice.afkMuted) {
          voice.afkMuted = !!meNow.afk_muted;
          if (voice.afkMuted) {
            // caiu/entrou no AFK: câmera e tela desligam junto
            if (voice.camStream) stopCamera(true);
            if (voice.screenStream) stopScreen(true);
            voice.speaking = false;
          }
          updateMicGate(); updateVoiceButtons(); updateSpeakingUi();
          for (const peer of voice.peers.values()) applyPeerVolume(peer);
        }
      }
      // palco coerente (36): presença diz que saí/fui movido sem o
      // aviso chegar (moderação/acesso) — local acompanha o servidor,
      // captura/prévia param no leaveVoice e nada de voltar sozinho
      {
        const reconcile = presenceVoiceReconcile({
          authed: state.authed,
          localChannel: voice.channelId,
          serverChannel: meNow ? (meNow.voice_channel || null) : null,
          pendingChannel: pendingVoiceJoin && pendingVoiceJoin.channelId,
          joining: voice.joinPendingGen !== null,
        });
        if (reconcile === "leave") {
          leaveVoice(false);
          toast("🔊 Você saiu da sala de voz.", 5000);
        } else if (reconcile === "adopt" && meNow) {
          joinVoice(meNow.voice_channel).catch(() => {});
        }
      }
      updateAdminVisibility();
      applyAllVolumes(); // mute forçado do dono cala p/ todos os ouvintes
      syncVoicePeers(); // antes de desenhar: bolinha de qualidade já aparece
      schedulePresenceRender(); // rajada de presença = 1 redesenho/frame
      syncWatchState();
      applyScreenBitrateBudget(); // espectadores mudaram: teto de upload idem
      break;
    }
    case "history": {
      finishHistoryRequest("chan:" + msg.channel_id);
      state.messages[msg.channel_id] = mergeHistory(
        state.messages[msg.channel_id], msg.messages || []);
      if (Array.isArray(msg.pins)) state.pins[msg.channel_id] = msg.pins;
      if (Array.isArray(msg.pin_messages))
        state.pinMessages[msg.channel_id] = msg.pin_messages;
      state.loadedChannels.add(msg.channel_id);
      if (!state.dmCurrent && msg.channel_id === state.currentChannel) {
        renderMessages(); updatePinsUi();
        if (chatVisibleNow()) { markChannelRead(msg.channel_id); renderChannels(); }
      }
      if (pendingJump && pendingJump.channel_id === msg.channel_id) {
        const jump = pendingJump; pendingJump = null;
        if (!state.dmCurrent && state.currentChannel === jump.channel_id)
          jumpToMessage(jump.channel_id, jump.message_id);
      }
      tryRestorePendingReply();
      break;
    }
    case "dm_history": {
      const nick = msg.nick;
      finishHistoryRequest("dm:" + String(nick).toLowerCase());
      const key = dmListKey(nick);
      state.dms[key] = mergeHistory(state.dms[key], msg.messages || []);
      if (Array.isArray(msg.pins)) setDmPins(nick, msg.pins);
      if (Array.isArray(msg.pin_messages))
        setDmPinMessages(nick, msg.pin_messages);
      state.loadedDms.add(nick.toLowerCase());
      // prévia da lista acompanha o histórico, sem voltar no tempo
      // se o resumo do servidor já tiver mensagem mais nova
      {
        const fromList = dmSummaryFromMessages(nick, state.dms[key]);
        const current = state.dmSummaries.find((s) =>
          s.nick.toLowerCase() === String(nick).toLowerCase());
        if (!current || fromList.last_timestamp >= current.last_timestamp) {
          upsertDmSummary(fromList);
          renderChannels();
        }
      }
      if (state.dmCurrent && state.dmCurrent.toLowerCase() === nick.toLowerCase()) {
        renderMessages();
        updatePinsUi();
        if (chatVisibleNow()) { markDmRead(nick); renderChannels(); }
      }
      if (pendingJumpDm &&
          pendingJumpDm.nick.toLowerCase() === String(nick).toLowerCase()) {
        const jump = pendingJumpDm; pendingJumpDm = null;
        if (state.dmCurrent &&
            state.dmCurrent.toLowerCase() === jump.nick.toLowerCase())
          jumpToDmMessage(jump.nick, jump.message_id);
      }
      tryRestorePendingReply();
      break;
    }
    case "login_alert": {
      toast(`⚠️ ${msg.name} entrou de um aparelho novo (${msg.device || "?"}, IP ${msg.ip_masked || "?"}). Se não foi ele, confira no painel → Sessões.`, 9000);
      playSound("mention");
      if (adminIsOpen()) setTimeout(requestAdminSnapshot, 350);
      break;
    }
    case "channel_created":
      if (!state.channels.some((c) => c.id === msg.channel.id)) state.channels.push(msg.channel);
      if (pendingChannelCreateName &&
          msg.channel.name.toLowerCase() === pendingChannelCreateName.toLowerCase()) {
        pendingChannelCreateName = null;
        $("channel-modal").classList.add("hidden");
        $("new-channel-name").value = "";
      }
      renderChannels();
      if (adminIsOpen()) setTimeout(requestAdminSnapshot, 350);
      toast(`Canal ${msg.channel.type === "voice" ? "de voz" : "#" + msg.channel.name} criado.`);
      break;
    case "message_ack":
      // item 68: servidor confirmou que ESTE envio postou
      ackPendingSend(msg.client_msg_id);
      break;
    case "message": {
      const m = msg.message;
      const chanList = (state.messages[m.channel_id] ||= []);
      if (m.id && chanList.some((x) => x.id === m.id)) break; // duplicada
      chanList.push(m);
      state.messages[m.channel_id] = trimMessageList(chanList,
        MESSAGE_MEMORY_MAX,
        [replyingTo && replyingTo.id, openEditor && openEditor.messageId]);
      if (m.author_id === myUserId && m.attachment) {
        for (const [id, e] of [...pendingAttachmentSends])
          if (e.payload.attachment_id === m.attachment.id)
            pendingAttachmentSends.delete(id);
      }
      if (m.author_id === myUserId) {
        const chan = channelById(m.channel_id);
        ackPendingSendByEcho(
          (chan && chan.type === "voice" ? "voice:" : "chan:") + m.channel_id,
          m.content);
      }
      const viewing = !state.dmCurrent && m.channel_id === state.currentChannel;
      // @apelido OU resposta a mensagem minha (item 26), uma vez só
      const callKind = messageCallKind(m, state.name, myUserId, myRoleId());
      const mentionedMe = !!callKind;
      if (viewing) {
        // appendMessageEl decide a rolagem: perto do fim ou minha
        // rola; lendo histórico, mostra o botão de novas mensagens
        appendMessageEl(m);
        if (m.author_id !== myUserId && (mentionedMe ||
            notifyDecision({ prefs: state.notifyPrefs,
              channelId: m.channel_id, author: m.author,
              direct: false }).alert))
          announceNewMessage(m.author); // pós-2.28.0 (7) resumo
        if (stageIsActive() && !layout.chatOpen && m.author_id !== myUserId) {
          layout.chatUnread++;
          updateLayout();
        }
      }
      if (m.author_id !== myUserId && !(m.system && !mentionedMe)) {
        if (isViewingChannel(m.channel_id)) {
          markChannelRead(m.channel_id, m);
        } else {
          state.unread[m.channel_id] = (state.unread[m.channel_id] || 0) + 1;
          if (mentionedMe) noteMentionArrival(m, callKind);
          renderChannels();
        }
      } else if (m.author_id === myUserId && isViewingChannel(m.channel_id)) {
        markChannelRead(m.channel_id, m);
      }
      maybeNotifyMention(m, callKind);
      if (!mentionedMe && m.author_id !== myUserId) {
        const visible = m.channel_id === state.currentChannel &&
          !(stageIsActive() && !layout.chatOpen) && !document.hidden;
        // mensagem comum: canal silenciado/só-menções ou pessoa
        // silenciada não faz som (item 28); contador já contou acima
        if (!visible && notifyDecision({ prefs: state.notifyPrefs,
            channelId: m.channel_id, author: m.author,
            direct: false }).alert)
          playSound("message");
      }
      break;
    }
    case "message_updated": {
      const m = msg.message;
      const list = state.messages[m.channel_id] || [];
      const i = list.findIndex((x) => x.id === m.id);
      if (i >= 0) list[i] = m;
      const pinnedList = state.pinMessages[m.channel_id] || [];
      const pi = pinnedList.findIndex((x) => x.id === m.id);
      if (pi >= 0) pinnedList[pi] = m;
      clearPendingReactions(m.id); // servidor refletiu: trava solta
      if (!state.dmCurrent && m.channel_id === state.currentChannel)
        refreshMessageEl(m);
      break;
    }
    case "notify_prefs":
      // confirmação/sincronização do silêncio (item 28): aplica o
      // estado guardado sem mandar de volta — sem loop entre sessões
      applyNotifyPrefsFromServer(msg.notify_prefs);
      break;
    case "mentions": {
      clearTimeout(mentionsLoadTimer);
      mentionsLoadAttempts = 0;
      state.mentionsItems = Array.isArray(msg.items) ? msg.items : [];
      updateMentionsBadge();
      if (!$("mentions-panel").classList.contains("hidden")) renderMentionsPanel();
      break;
    }
    case "message_deleted": {
      if (replyingTo && replyingTo.id === msg.message_id) clearReply();
      const list = state.messages[msg.channel_id] || [];
      // item 65: badge fantasma — desconta não-lida/menção e sai da
      // caixa. A mensagem pode não estar carregada aqui; o servidor
      // manda autor/hora/menção no evento p/ decidir igual.
      const gone = list.find((x) => x.id === msg.message_id) ||
        (msg.timestamp ? {
          id: msg.message_id, channel_id: msg.channel_id,
          author: msg.author || "", author_id: msg.author_id || "",
          content: "", timestamp: msg.timestamp, system: !!msg.system,
          mention_everyone: !!msg.mention_everyone,
          mention_role_ids: msg.mention_role_ids || [],
          reply_to: msg.reply_to || null,
        } : null);
      if (gone) {
        const plan = deleteUnreadPlan({
          message: gone, myUserId, myName: state.name,
          myRoleId: myRoleId(),
          marker: readState.channels[msg.channel_id], isDm: false,
        });
        if (plan.unread) {
          state.unread[msg.channel_id] =
            Math.max(0, (state.unread[msg.channel_id] || 0) - 1);
          if (layout.chatUnread > 0) layout.chatUnread--;
        }
        if (plan.mention) {
          state.unreadMentions[msg.channel_id] =
            Math.max(0, (state.unreadMentions[msg.channel_id] || 0) - 1);
          if (!state.unreadMentions[msg.channel_id])
            delete state.unreadMentions[msg.channel_id];
        }
        if (state.mentionsItems) {
          const before = state.mentionsItems.length;
          state.mentionsItems = state.mentionsItems
            .filter((i) => i.message_id !== msg.message_id);
          if (state.mentionsItems.length !== before &&
              !$("mentions-panel").classList.contains("hidden"))
            renderMentionsPanel();
        } else if (plan.mention) {
          state.mentionsUnread = Math.max(0, state.mentionsUnread - 1);
        }
        updateMentionsBadge();
        renderChannels();
        updateLayout();
      }
      state.messages[msg.channel_id] = list.filter((x) => x.id !== msg.message_id);
      if (state.pins[msg.channel_id])
        state.pins[msg.channel_id] = state.pins[msg.channel_id].filter((id) => id !== msg.message_id);
      if (state.pinMessages[msg.channel_id])
        state.pinMessages[msg.channel_id] = state.pinMessages[msg.channel_id]
          .filter((x) => x.id !== msg.message_id);
      if (!state.dmCurrent && msg.channel_id === state.currentChannel) { renderMessages(false); updatePinsUi(); }
      if (!$("search-panel").classList.contains("hidden") &&
          !state.dmCurrent && msg.channel_id === state.currentChannel)
        renderSearchPanel();
      break;
    }
    case "pins_updated":
      state.pins[msg.channel_id] = msg.pins || [];
      if (Array.isArray(msg.pin_messages))
        state.pinMessages[msg.channel_id] = msg.pin_messages;
      if (!state.dmCurrent && msg.channel_id === state.currentChannel) { renderMessages(false); updatePinsUi(); }
      break;
    case "typing": {
      if (msg.client_id === state.clientId) break;
      (state.typing[msg.channel_id] ||= {})[msg.client_id] = { name: msg.name, until: Date.now() + 3500 };
      renderTyping();
      break;
    }
    case "channel_updated": {
      const i = state.channels.findIndex((c) => c.id === msg.channel.id);
      if (i >= 0) state.channels[i] = msg.channel;
      if (voice.channelId === msg.channel.id) {
        $("voice-channel-name").textContent = msg.channel.name;
        $("voice-channel-name").title = msg.channel.name;
        $("vs-channel").textContent = msg.channel.name;
        $("vs-channel").title = msg.channel.name;
      }
      // (19) destino aberto: nome/tópico/modo lento/placeholder e o
      // estado vazio ("Bem-vindo ao #nome") acompanham a edição
      if (!state.dmCurrent &&
          (state.currentChannel === msg.channel.id ||
           state.voiceChatChannel === msg.channel.id)) {
        syncDestHeader();
        if (!(state.messages[msg.channel.id] || []).length)
          renderMessages(false);
      }
      renderChannels();
      applyChannelLimitsUi(); // limite/bitrate/permissões novos valem já
      break;
    }
    case "profile_updated": {
      state.profiles[msg.name.toLowerCase()] = msg.profile;
      if (msg.name.toLowerCase() === state.name.toLowerCase()) {
        state.profile = msg.profile;
        updateMyPanel();
      }
      renderChannels(); renderMembers(); renderVoiceTiles();
      renderMessages(false); // preserva rolagem/edição/spoiler (2.7.0)
      refreshOpenPanels(); // item 79
      break;
    }
    case "dm_message": {
      const m = msg.message;
      const other = dmOtherNick(m, state.name);
      const dmList = (state.dms[dmListKey(other)] ||= []);
      if (m.id && dmList.some((x) => x.id === m.id)) break; // duplicada
      dmList.push(m);
      state.dms[dmListKey(other)] = trimMessageList(dmList,
        MESSAGE_MEMORY_MAX,
        [replyingTo && replyingTo.id, openEditor && openEditor.messageId]);
      const mine = m.from_id === myUserId;
      if (mine && m.attachment) {
        for (const [id, e] of [...pendingAttachmentSends])
          if (e.payload.attachment_id === m.attachment.id)
            pendingAttachmentSends.delete(id);
      }
      if (mine) ackPendingSendByEcho("dm:" + other.toLowerCase(), m.content);
      // mensagem nova reabre conversa fechada neste aparelho e
      // atualiza prévia/ordem da lista de DMs (item 29)
      if (isDmClosed(other)) setDmClosed(other, false);
      refreshDmSummaryFromList(other);
      // pessoa silenciada: sem som/toast/bandeja/notificação (item
      // 28); mensagem e contador de não-lidas continuam normais
      const alert = !mine && notifyDecision({ prefs: state.notifyPrefs,
        channelId: null, author: m.from, direct: true }).alert;
      if (alert && settings.notifications)
        notifyTray("FST — mensagem direta", `${m.from}: ${cutText(spoilerSafeText(m.content) || "[anexo]", 120)}`);
      if (state.dmCurrent && state.dmCurrent.toLowerCase() === other.toLowerCase()) {
        appendMessageEl(m); // rolagem decidida lá (perto do fim/minha)
        if (alert) announceNewMessage(m.from); // pós-2.28.0 (7)
        if (alert) playSound("message");
        if (chatVisibleNow()) markDmRead(other, m);
        else if (!mine) {
          addDmUnread(other);
          // palco na frente (celular/desktop): selo na aba Chat
          if (stageIsActive() && !layout.chatOpen) {
            layout.chatUnread++;
            updateLayout();
          }
        }
      } else if (!mine) {
        addDmUnread(other);
        if (alert && settings.notifications) playSound("mention");
        if (alert)
          toast(`💬 ${m.from}: ${cutText(spoilerSafeText(m.content) || "[anexo]", 90)}`);
        if (alert && settings.notifications && "Notification" in window &&
            Notification.permission === "granted" && document.hidden) {
          showPageNotification("FST — mensagem direta",
            `${m.from}: ${cutText(spoilerSafeText(m.content) || "[anexo]", 120)}`,
            { kind: "dm", nick: other });
        }
      }
      renderChannels();
      break;
    }
    case "dm_message_updated": {
      const m = msg.message;
      const other = msg.nick || dmOtherNick(m, state.name);
      const key = dmListKey(other);
      const list = (state.dms[key] ||= []);
      const i = list.findIndex((x) => x.id === m.id);
      if (i >= 0) list[i] = m;
      else state.dms[key] = mergeHistory(list, [m]); // chegou sem histórico
      clearPendingReactions(m.id); // servidor refletiu: trava solta
      // edição da última mensagem atualiza a prévia da lista de DMs
      {
        const loaded = state.dms[key] || [];
        const summary = state.dmSummaries.find((s) =>
          s.nick.toLowerCase() === String(other).toLowerCase());
        if (loaded.length && loaded[loaded.length - 1].id === m.id) {
          refreshDmSummaryFromList(other);
          renderChannels();
        } else if (summary && summary.last_timestamp === m.timestamp &&
            summary.last_from.toLowerCase() ===
              String(m.from || "").toLowerCase()) {
          upsertDmSummary({ ...summary,
            last_content: String(m.content || summary.last_content) });
          renderChannels();
        }
      }
      if (state.dmCurrent && state.dmCurrent.toLowerCase() === other.toLowerCase()) {
        if (!refreshMessageEl(m)) renderMessages(false);
      }
      break;
    }
    case "dm_message_deleted": {
      const other = msg.nick || msg.other ||
        (String(msg.from || "").toLowerCase() === state.name.toLowerCase()
          ? msg.to : msg.from);
      if (other) {
        const key = dmListKey(other);
        // item 65 (DM): apagar não-lida desconta o badge da conversa
        const goneDm = (state.dms[key] || [])
          .find((x) => x.id === msg.message_id) ||
          (msg.timestamp ? {
            id: msg.message_id, from: msg.from || "",
            from_id: msg.from_id || "", to: msg.to || "",
            content: "", timestamp: msg.timestamp,
          } : null);
        if (goneDm) {
          const plan = deleteUnreadPlan({
            message: goneDm, myUserId, myName: state.name,
            marker: readState.dms[String(other).toLowerCase()],
            isDm: true,
          });
          if (plan.unread) {
            for (const k of Object.keys(state.dmUnread))
              if (k.toLowerCase() === String(other).toLowerCase())
                state.dmUnread[k] = Math.max(0, state.dmUnread[k] - 1);
            if (layout.chatUnread > 0) layout.chatUnread--;
            updateLayout();
          }
        }
        state.dms[key] = (state.dms[key] || [])
          .filter((x) => x.id !== msg.message_id);
        const pins = dmPinsFor(other).filter((id) => id !== msg.message_id);
        setDmPins(other, pins);
        setDmPinMessages(other, dmPinMessagesFor(other)
          .filter((x) => x.id !== msg.message_id));
        if (state.dmSearch &&
            state.dmSearch.nick.toLowerCase() ===
              String(other).toLowerCase()) {
          state.dmSearch.messages = state.dmSearch.messages
            .filter((x) => x.id !== msg.message_id);
          if (!$("search-panel").classList.contains("hidden"))
            renderSearchPanel();
        }
        // prévia/ordem da lista não ficam mostrando mensagem apagada
        refreshDmSummaryFromList(other);
        renderChannels();
        if (replyingTo && replyingTo.id === msg.message_id) clearReply();
        if (state.dmCurrent &&
            state.dmCurrent.toLowerCase() === String(other).toLowerCase()) {
          renderMessages(false); updatePinsUi();
        }
      }
      break;
    }
    case "dm_pins_updated": {
      const other = msg.nick || msg.other;
      if (other) {
        setDmPins(other, Array.isArray(msg.pins) ? msg.pins : []);
        if (Array.isArray(msg.pin_messages))
          setDmPinMessages(other, msg.pin_messages);
        if (state.dmCurrent &&
            state.dmCurrent.toLowerCase() === String(other).toLowerCase()) {
          renderMessages(false); updatePinsUi();
        }
      }
      break;
    }
    case "dm_search_results": {
      const nick = msg.nick || "";
      const query = String(msg.query || "");
      const messages = Array.isArray(msg.messages) ? msg.messages : [];
      // 2.20.0 (19): só a pendência atual aceita; resposta velha/
      // duplicada não limpa timer, não sobrescreve cache nem mescla.
      // (Servidor não ecoa request id: duas buscas idênticas ao
      // mesmo tempo seguem indistinguíveis só no cliente.)
      const current = state.dmSearch;
      if (!dmSearchAcceptPlan(current,
          { nick, query, generation: current && current.generation }))
        break;
      if (current.timer) clearTimeout(current.timer);
      state.dmSearch = { ...current, nick, query, messages,
                         pending: false, failed: false, timer: null };
      // resultados entram na lista local (dedup por id no merge):
      // clicar num resultado rola até ele mesmo sem histórico aberto
      if (nick && messages.length) {
        const key = dmListKey(nick);
        state.dms[key] = mergeHistory(state.dms[key], messages);
      }
      // resposta velha (troquei de destino/consulta) não reabre painel
      if (state.dmCurrent &&
          state.dmCurrent.toLowerCase() === String(nick).toLowerCase() &&
          $("search-input").value.trim() === query &&
          !$("search-panel").classList.contains("hidden"))
        renderSearchPanel();
      break;
    }
    case "dm_typing": {
      state.dmTyping[msg.from] = Date.now() + 3500;
      renderTyping();
      break;
    }
    case "soundboard":
      if (!voice.afkMuted)
        playSoundboard(msg.sound, msg.from_name, msg.from_id === state.clientId);
      break;
    case "owner_ok":
      refreshUploadSession(msg.upload_session_token);
      if (pendingOwnerLogin !== null) {
        state.donoSenha = pendingOwnerLogin;
        try { fstSessionStorage.setItem("fst-dono-senha", pendingOwnerLogin); } catch {}
        pendingOwnerLogin = null;
        const donoField = $("set-dono-senha");
        if (donoField) donoField.value = "";
      }
      state.isOwner = true;
      state.myPermissions = PERMISSION_DEFS.map(([id]) => id);
      if (Array.isArray(msg.bans)) state.bans = normalizeBans(msg.bans);
      if (Array.isArray(msg.owner_log)) state.ownerLog = normalizeOwnerLog(msg.owner_log);
      if (Array.isArray(msg.owner_pins)) state.ownerPins = msg.owner_pins.map(String);
      toast("👑 Você entrou como dono do servidor.");
      updateAdminVisibility();
      updateOwnerSettingsUi();
      requestOwnerAdmin();
      renderChannels(); renderMembers();
      renderMessages(false); // preserva rolagem/edição/spoiler (2.7.0)
      break;
    case "owner_action_ok":
      refreshUploadSession(msg.upload_session_token);
      if (msg.message) toast("👑 " + msg.message);
      applyPendingFieldClears(msg.action); // item 79
      if (msg.action === "set_server_password" && pendingServerPassword !== null) {
        state.senha = pendingServerPassword;
        try {
          if (state.senha) fstStorage.setItem("fst-senha", state.senha);
          else fstStorage.removeItem("fst-senha");
        } catch {}
        pendingServerPassword = null;
        clearAdminPasswordFields();
      }
      if (msg.action === "set_owner_password" && pendingOwnerPassword !== null) {
        state.donoSenha = pendingOwnerPassword;
        try { fstSessionStorage.setItem("fst-dono-senha", state.donoSenha); } catch {}
        pendingOwnerPassword = null;
        clearAdminPasswordFields();
      }
      requestOwnerAdmin();
      if (adminIsOpen()) setTimeout(requestAdminSnapshot, 350);
      break;
    case "invite_created": {
      finishInvitePending();
      if (msg.invite && !state.invites.some((x) => x.id === msg.invite.id))
        state.invites = [msg.invite, ...state.invites];
      if (msg.code) {
        // código aparece UMA vez, só nesta tela — nunca é guardado
        $("admin-invite-code").value = msg.code;
        $("admin-invite-created").classList.remove("hidden");
        $("admin-invite-label").value = "";
        toast("🎟️ Convite criado! Copie o código agora — ele não aparece de novo.", 8000);
      } else if (msg.duplicate) {
        toast("🎟️ Esse convite já tinha sido criado (pedido repetido) — o código só aparece na primeira vez. Se perdeu, revogue e crie outro.", 8000);
      }
      if (state.admin) { state.admin.invites = state.invites; renderAdmin(); }
      break;
    }
    case "invite_revoked": {
      if (msg.invite) {
        state.invites = state.invites.map((x) =>
          x.id === msg.invite.id ? msg.invite : x);
        toast(msg.duplicate
          ? "🎟️ Esse convite já estava revogado."
          : "🎟️ Convite revogado. Quem já entrou continua dentro.");
      }
      if (state.admin) { state.admin.invites = state.invites; renderAdmin(); }
      break;
    }
    case "invites_updated":
      if (Array.isArray(msg.invites)) state.invites = msg.invites;
      if (state.admin) { state.admin.invites = state.invites; renderAdmin(); }
      break;
    case "admin_snapshot":
      // captura a edição em andamento ANTES de trocar o snapshot
      // (as chaves usam os ids do snapshot velho) — item 15
      // 2.20.0 (59): fechado, snapshot não guarda edição velha
      pendingAdminEdits = adminIsOpen() ? captureAdminEdits() : null;
      state.admin = msg;
      state.adminAt = Date.now(); // (19) idade dos dados na tela
      if (Array.isArray(msg.invites)) state.invites = msg.invites;
      if (Array.isArray(msg.bans)) state.bans = normalizeBans(msg.bans);
      if (Array.isArray(msg.owner_log)) state.ownerLog = normalizeOwnerLog(msg.owner_log);
      renderAdmin();
      renderOwnerAdmin();
      break;
    case "admin_announcement": {
      const text = `📣 ${msg.from || "Dono"}: ${msg.message || ""}`;
      $("admin-banner-text").textContent = text;
      $("admin-banner").classList.remove("hidden");
      toast(text, 8000);
      playSound("mention");
      break;
    }
    case "admin_backup_token":
      downloadAdminBackup(msg.token);
      break;
    case "roles_updated":
      if (Array.isArray(msg.roles)) state.roles = msg.roles;
      if (msg.user_roles && typeof msg.user_roles === "object") state.userRoles = msg.user_roles;
      if (!state.isOwner) {
        const myRole = roleForName(state.name);
        state.myPermissions = (myRole && myRole.permissions) || [];
      }
      updateAdminVisibility();
      renderChannels(); renderMembers(); renderVoiceTiles();
      renderMessages(false); // preserva rolagem/edição/spoiler (2.7.0)
      applyChannelLimitsUi();
      refreshOpenPanels(); // item 79
      break;
    case "server_updated": {
      const prevServer = { ...(state.server || {}) };
      if (msg.server && typeof msg.server === "object") state.server = { ...state.server, ...msg.server };
      if (Array.isArray(msg.channels)) state.channels = msg.channels;
      if (Array.isArray(msg.categories)) state.categories = msg.categories;
      if (!state.dmCurrent && !channelById(state.currentChannel)) {
        const firstText = state.channels.find((c) => c.type === "text");
        if (firstText) state.currentChannel = firstText.id;
      }
      applyRulesLive(prevServer,
        typeof msg.rules_pending === "boolean" ? msg.rules_pending
        : msg.server && typeof msg.server.rules_pending === "boolean"
          ? msg.server.rules_pending : undefined);
      applyServerIdentity();
      renderChannels(); renderMembers();
      refreshOpenPanels();
      break;
    }
    case "rules_updated": {
      // evento específico de regras (frente do servidor): aceita
      // server inteiro ou campos soltos
      const prevServer = { ...(state.server || {}) };
      const patch = msg.server && typeof msg.server === "object"
        ? msg.server : msg;
      for (const k of ["rules_enabled", "rules_text", "rules_version",
                       "rules_accepted_count"])
        if (k in patch) state.server[k] = patch[k];
      applyRulesLive(prevServer,
        typeof msg.rules_pending === "boolean" ? msg.rules_pending : undefined);
      refreshOpenPanels();
      break;
    }
    case "owner_notice": {
      if (msg.message) toast("👑 " + msg.message, 6000);
      // banido/expulso/desconectado em voz (36): sai local já (o
      // socket cai em seguida e NÃO pode gravar "quero voltar");
      // castigo para câmera/tela/prévia e fico ouvindo na sala
      {
        const eviction = voiceEvictionPlan(msg.action);
        if (eviction.clearWant) state.wantVoiceChannel = null;
        if (eviction.leaveVoice &&
            (voice.channelId || voice.joinPendingGen !== null))
          leaveVoice(false);
        else if (eviction.stopCapture) {
          if (voice.camStream) stopCamera(true);
          if (voice.screenStream) stopScreen(true);
          stopPreviewLoop();
          voice.speaking = false;
          updateVoiceButtons(); updateSpeakingUi();
        }
      }
      if ((msg.action === "move" || msg.action === "afk_move") && msg.channel_id &&
          voice.channelId !== msg.channel_id) {
        // o servidor já me moveu na presença; aqui refaço a parte local
        // (peers da sala nova) entrando na sala de destino
        voice.channelId = null;
        teardownAllPeers();
        joinVoice(msg.channel_id).catch(() => {});
      }
      if (msg.action === "server_mute") { voice.serverMuted = true; voice.muted = true; }
      if (msg.action === "server_unmute") voice.serverMuted = false;
      if (msg.action === "server_deafen") { voice.serverDeafened = true; voice.deafened = true; voice.muted = true; }
      if (msg.action === "server_undeafen") voice.serverDeafened = false;
      updateMicGate(); updateVoiceButtons();
      for (const peer of voice.peers.values()) applyPeerVolume(peer);
      break;
    }
    case "channels_updated": {
      // 2.18.0 (item 40): canal que sumiu da lista (apagado ou acesso
      // perdido) limpa mensagens/fixadas/rascunho/resposta pendente/
      // nao-lidas aqui — o case channel_deleted era morto (servidor
      // manda a lista filtrada) e o rascunho orfao ressuscitava se o
      // id fosse reusado (ex.: sala AFK recriada com o mesmo id).
      const removedIds = Array.isArray(msg.channels)
        ? removedChannelIds(state.channels, msg.channels) : [];
      if (Array.isArray(msg.channels)) state.channels = msg.channels;
      for (const id of removedIds) {
        delete state.messages[id];
        delete state.pins[id];
        delete state.pinMessages[id];
        delete state.unread[id];
        delete state.unreadMentions[id];
        if (state.mentionsItems)
          state.mentionsItems = state.mentionsItems
            .filter((i) => i.channel_id !== id);
        deleteDraft("chan:" + id);
        deleteDraft("voice:" + id);
        pendingReplyByDest.delete("chan:" + id);
        pendingReplyByDest.delete("voice:" + id);
        delete state.typing[id];
      }
      if (removedIds.length) updateMentionsBadge();
      if (Array.isArray(msg.categories)) state.categories = msg.categories;
      // 2.16.0 (item 15): compondo num canal que foi apagado ou
      // virou privado — o texto digitado vem junto p/ a caixa do
      // novo destino (antes virava rascunho do canal morto e a
      // poda do próximo welcome apagava de vez), com aviso.
      const composingGone = !state.dmCurrent &&
        ((state.currentChannel && !channelById(state.currentChannel)) ||
         (state.voiceChatChannel && !channelById(state.voiceChatChannel)));
      const composingText = composingGone ? $("msg-input").value : "";
      const composingKey = composingGone ? draftKey() : "";
      if (state.voiceChatChannel && !channelById(state.voiceChatChannel))
        state.voiceChatChannel = null;
      if (!state.dmCurrent && !channelById(state.currentChannel)) {
        const firstText = state.channels.find((c) => c.type === "text");
        if (firstText) selectTextChannel(firstText.id);
      }
      if (composingText.trim()) {
        deleteDraft(composingKey);
        const input = $("msg-input");
        if (!input.value.trim()) input.value = composingText;
        else if (!input.value.includes(composingText.trim()))
          input.value = input.value.replace(/\n+$/, "") + "\n" + composingText;
        // sem destino novo, o texto fica só na caixa (não recria
        // rascunho do canal morto — 2.18.0, item 40)
        if (channelById(state.currentChannel))
          setDraft(draftKey(), input.value);
        resizeComposer();
        toast("⚠️ O canal onde você estava escrevendo não está mais disponível — seu texto veio junto para a caixa. Confira o destino antes de enviar.", 8000);
      }
      if (voice.channelId && !voice.channelId.startsWith("call:") && !channelById(voice.channelId)) leaveVoice(false);
      renderChannels(); renderMembers();
      applyChannelLimitsUi();
      refreshOpenPanels(); // item 79
      break;
    }
    case "rules_accepted": {
      state.rulesPending = false;
      state.rulesAcceptedVersion =
        Number((state.server || {}).rules_version) || 1;
      $("rules-modal").classList.add("hidden");
      toast("✅ Regras aceitas. Bem-vindo(a) ao " + (state.server.name || "FST") + "!");
      // 2.15.0 (item 3): entrada barrada pelas regras volta sozinha
      if (state.wantVoiceChannel && !voice.channelId) {
        const want = state.wantVoiceChannel;
        state.wantVoiceChannel = null;
        joinVoice(want).catch(() => {});
      }
      break;
    }
    case "screen_preview":
      // miniatura da live de quem ainda não estou assistindo
      if (msg.from_id && typeof msg.image === "string" &&
          msg.image.startsWith("data:image/")) {
        layout.previews[msg.from_id] = { image: msg.image, at: Date.now() };
        schedulePreviewExpiry(msg.from_id); // (11) expira sozinha
        renderVoiceTiles();
      }
      break;
    case "dm_call_ringing":
    case "dm_call_incoming":
    case "dm_call_accepted":
    case "dm_call_ended":
      handleDmCallEvent(msg);
      break;
    case "push_status": {
      // item 41: só aqui o "ativado" é verdade
      const pending = pendingPush;
      if (pending) {
        clearTimeout(pending.timer);
        pendingPush = null;
      }
      const endpoint = msg.endpoint || (pending && pending.endpoint) || "";
      if (pending && pending.action === "unsubscribe") {
        toast("🔕 Notificações desativadas neste aparelho.");
        if (endpoint &&
            pushConfirmedMatches(pushConfirmedMarker(), state.name, endpoint))
          setPushConfirmedMarker(null, null);
      } else if (msg.subscribed) {
        if (endpoint) setPushConfirmedMarker(state.name, endpoint);
        toast("🔔 Notificações ativadas neste aparelho (confirmado pelo servidor).");
      } else {
        if (msg.reason === "vapid_key_mismatch" &&
            pushVapidHealFor !== state.vapidPublicKey) {
          // 2.17.0 (item 26): refaz com a chave atual e reenvia (1x
          // por chave — se o servidor seguir recusando, não gira)
          pushVapidHealFor = state.vapidPublicKey;
          toast("🔔 A chave de notificações mudou — refazendo a inscrição deste aparelho…", 8000);
          setTimeout(syncPushSubscription, 0);
        } else if (msg.reason === "vapid_key_mismatch") {
          toast("🔔 O servidor recusou a inscrição deste aparelho (chave de notificações diferente) — notificações NÃO ativadas. Toque em Ativar nas configurações.", 9000);
        } else if (pending && pending.action === "subscribe")
          toast("🔔 O servidor não aceitou a inscrição deste aparelho — notificações NÃO ativadas. Tente de novo.", 8000);
        else
          toast("🔕 Notificações desativadas neste aparelho.");
        if (endpoint &&
            pushConfirmedMatches(pushConfirmedMarker(), state.name, endpoint))
          setPushConfirmedMarker(null, null);
      }
      refreshPushStatus();
      break;
    }
    case "push_test_result":
      toast(msg.message || (msg.delivered > 0
        ? "🔔 Teste enviado — confira a notificação neste aparelho."
        : "O teste não chegou a nenhum aparelho. Ative as notificações neste aparelho primeiro."), 6000);
      break;
    case "signal":
      handleSignal(msg).catch((e) => console.warn("signal", e));
      break;
    case "yt_state":
      applyYtState(msg, false, true);
      break;
  }
}

function updateMyPanel() {
  const prof = state.profile || {};
  const av = $("my-avatar");
  if (safeMediaUrl(prof.avatar, "image")) {
    av.innerHTML = `<img src="${escapeHtml(safeMediaUrl(prof.avatar, "image"))}" alt="" decoding="async" referrerpolicy="no-referrer" data-avatar-initial="${escapeHtml(avatarInitial(state.name))}" data-avatar-color="${colorFor(state.name)}">`;
    av.style.background = "transparent";
  } else {
    av.textContent = avatarInitial(state.name); // pós-2.21.2 (18)
    av.style.background = colorFor(state.name);
  }
  $("my-name").innerHTML = nameHtml(state.name || "Convidado", state.isOwner);
  $("my-name").title = state.name || "Convidado";
  const dot = $("my-status-dot");
  if (dot) dot.className = "status-dot " +
    (["online","away","busy","invisible","offline"].includes(prof.status) ? prof.status : "online");
  updateVoiceButtons();
}

// Nome/ícone do servidor (editável no painel) em toda a interface.
let lastServerIdentityName = null; // pós-2.29.0 (23)
function applyServerIdentity() {
  const srv = state.server || {};
  const name = srv.name || "FST";
  const subtitle = srv.subtitle || "";
  const icon = safeMediaUrl(srv.icon, "image") || "logo.png"; // 34
  document.title = subtitle ? `${name} — ${subtitle}` : name;
  const set = (id, fn) => { const el = $(id); if (el) fn(el); };
  // (23) decorativo: o nome já está no texto ao lado / no
  // aria-label do botão — alt repetia o nome no leitor de tela
  set("server-name-img", (el) => { el.referrerPolicy = "no-referrer"; el.dataset.imgFallbackSrc = "logo.png"; el.src = icon; el.alt = ""; });
  set("server-bar-img", (el) => { el.referrerPolicy = "no-referrer"; el.dataset.imgFallbackSrc = "logo.png"; el.src = icon; el.alt = ""; });
  set("server-bar-icon", (el) => {
    el.title = subtitle ? `${name} — ${subtitle}` : name;
    // (23) nome acessível acompanha o renomear (era fixo "FST …")
    el.setAttribute("aria-label",
      `${subtitle ? `${name} — ${subtitle}` : name} (servidor atual)`);
  });
  set("app-title", (el) => {
    el.textContent = subtitle ? `${name} — ${subtitle}` : name;
  });
  if (lastServerIdentityName !== null &&
      lastServerIdentityName !== name)
    announce(`O servidor foi renomeado para ${name}.`);
  lastServerIdentityName = name;
  set("server-name-title", (el) => { el.textContent = name; el.title = name; });
  set("server-name-subtitle", (el) => { el.textContent = subtitle; el.title = subtitle; });
  set("login-logo", (el) => { el.referrerPolicy = "no-referrer"; el.dataset.imgFallbackSrc = "logo.png"; el.src = icon; el.alt = name; });
  set("login-title", (el) => { el.textContent = subtitle ? `${name} — ${subtitle}` : name; });
  set("nick-save", (el) => { el.textContent = "Entrar no " + name; });
  set("about-server-logo", (el) => { el.referrerPolicy = "no-referrer"; el.dataset.imgFallbackSrc = "logo.png"; el.src = icon; el.alt = name; });
  set("about-server-name", (el) => { el.textContent = name; });
  set("about-server-subtitle", (el) => {
    el.textContent = subtitle ? `${subtitle} — Discord caseiro` : "Discord caseiro";
  });
}

// Menção/resposta direta avisa igual (item 26), respeitando
// settings.notifications e o silêncio (item 28): canal silenciado
// ou pessoa silenciada não faz som/toast/notificação nem de menção;
// só-menções avisa o direto normal.
// pós-2.23.0 (13): notificação da página aberta com tag por
// conversa (a nova substitui a anterior da mesma conversa, sem
// empilhar sem limite), clique leva à conversa e fallback pelo
// service worker — no Chrome Android o construtor Notification
// lança ("Illegal constructor") e só registration.showNotification
// funciona; antes a notificação simplesmente não aparecia.
function showPageNotification(title, body, dest) {
  const tag = dest && dest.kind === "dm"
    ? "fst-dm-" + String(dest.nick || "").toLowerCase()
    : dest && dest.kind === "channel"
    ? "fst-chan-" + String(dest.channelId || "")
    : "fst";
  const url = dest && dest.kind === "dm"
    ? "/?dm=" + encodeURIComponent(dest.nick || "")
    : dest && dest.kind === "channel"
    ? "/?canal=" + encodeURIComponent(dest.channelId || "")
    : "/";
  try {
    const n = new Notification(title, {
      body, icon: "logo.png", tag, renotify: true,
    });
    n.onclick = () => {
      try { window.focus(); } catch {}
      try { n.close(); } catch {}
      applyPushDest(dest);
    };
    return;
  } catch { /* construtor barrado: tenta pelo service worker */ }
  try {
    if (!("serviceWorker" in navigator)) return;
    navigator.serviceWorker.getRegistration()
      .then((reg) => reg && reg.showNotification(title, {
        body, icon: "/icon-192.png", badge: "/icon-192.png",
        tag, renotify: true, data: { url },
      }))
      .catch(() => {});
  } catch { /* sem notificação: toast/som já avisaram */ }
}
function maybeNotifyMention(m, kind) {
  const callKind = kind || messageCallKind(m, state.name, myUserId, myRoleId());
  if (!callKind || !state.name) return false;
  if (!notifyDecision({ prefs: state.notifyPrefs,
      channelId: m.channel_id, author: m.author, direct: true }).alert)
    return false;
  if (!settings.notifications) return true; // sem som/toast/bandeja
  const verb = callKind === "reply" ? "respondeu você"
    : callKind === "everyone" ? "mencionou @todos"
    : callKind === "role" ? "mencionou seu cargo" : "mencionou você";
  const title = callKind === "reply" ? "FST — resposta"
    : callKind === "everyone" ? "FST — @todos"
    : callKind === "role" ? "FST — seu cargo" : "FST — menção";
  const preview = spoilerSafeText(m.content) || "[anexo]"; // (4)
  playSound("mention");
  notifyTray(title, `${m.author} ${verb}: ${cutText(preview, 120)}`);
  toast(`${m.author} ${verb}: ${cutText(preview, 90)}`);
  if ("Notification" in window && Notification.permission === "granted" && document.hidden) {
    showPageNotification(title, `${m.author}: ${cutText(preview, 120)}`,
      { kind: "channel", channelId: m.channel_id });
  }
  return true;
}

// ---------------------------------------------------------------------------
// Canais / membros
// ---------------------------------------------------------------------------
function sortedChannelsClient(list) {
  return [...list].sort((a, b) =>
    (a.position || 0) - (b.position || 0) || a.name.localeCompare(b.name));
}
let presenceRenderQueued = false;
function schedulePresenceRender() {
  if (presenceRenderQueued) return;
  presenceRenderQueued = true;
  const run = () => {
    presenceRenderQueued = false;
    renderChannels(); renderMembers();
    renderVoiceTiles();
    refreshOpenPanels(); // item 79
  };
  if (typeof requestAnimationFrame === "function")
    requestAnimationFrame(run);
  else run();
}
function renderChannels() {
  const wrap = $("channel-list");
  const cats = [...(state.categories || [])].sort((a, b) =>
    (a.position || 0) - (b.position || 0) || a.name.localeCompare(b.name));
  const catIds = new Set(cats.map((c) => c.id));
  const canManage = can("manage_channels");
  const canCreate = canManage || !anyRoleHasPerm(state.roles, "manage_channels");
  const dragAttrs = (c) => canManage
    ? ` draggable="true" data-drag-channel="${escapeHtml(c.id)}" title="Arraste para reordenar ou mudar de categoria"` : "";
  // silêncio do canal (item 28): 🔕 silenciado / @ só-menções;
  // contador continua, só esmaecido no canal silenciado
  const notifyIndicator = (c) => {
    const mode = channelNotifyMode(state.notifyPrefs, c.id);
    if (mode === "muted")
      return `<span class="notify-indicator" title="Canal silenciado para você: sem som/toast/notificação, nem de menção">${icon("bellOff", "ic-inline")}</span>`;
    if (mode === "mentions")
      return `<span class="notify-indicator mentions-only" title="Só menções neste canal: mensagem comum não avisa">@</span>`;
    return "";
  };
  const notifyClass = (c) => {
    const mode = channelNotifyMode(state.notifyPrefs, c.id);
    return mode === "muted" ? " notify-muted"
      : mode === "mentions" ? " notify-mentions" : "";
  };
  const textRow = (c) => {
    const unread = state.unread[c.id] || 0;
    const mentionUnread = state.unreadMentions[c.id] || 0;
    const muted = channelNotifyMode(state.notifyPrefs, c.id) === "muted";
    return `<div class="channel ${!state.dmCurrent && !state.voiceChatChannel && c.id === state.currentChannel ? "active" : ""} ${unread ? "unread" : ""} ${mentionUnread && !muted ? "mention-unread" : ""}${notifyClass(c)}" data-draft-key="chan:${escapeHtml(c.id)}"${dragAttrs(c)}>
      <button type="button" class="row-primary" tabindex="-1" data-text-channel="${escapeHtml(c.id)}"${!state.dmCurrent && !state.voiceChatChannel && c.id === state.currentChannel ? ' aria-current="page"' : ""} aria-label="Canal de texto ${escapeHtml(c.name)}${unread ? `, ${unread} não-lida(s)` : ""}${draftText("chan:" + c.id).trim() ? ", rascunho não enviado" : ""}"><span class="hash">${c.private ? icon("lock","ic-chan") : icon("hash","ic-chan")}</span><span class="chan-name" title="${escapeHtml(c.name)}${c.topic ? " — " + escapeHtml(c.topic) : ""}">${escapeHtml(c.name)}</span>${c.slowmode_secs ? `<span class="slow-tag" title="Modo lento: uma mensagem a cada ${c.slowmode_secs}s por pessoa">🐌 ${c.slowmode_secs}s</span>` : ""}${notifyIndicator(c)}${draftIndicatorHtml("chan:" + c.id)}
      ${mentionUnread ? `<span class="badge mention-badge${muted ? " badge-muted" : ""}" title="${mentionUnread} menção(ões)/resposta(s) não-lida(s)${muted ? " (canal silenciado)" : ""}">@${unreadBadgeLabel(mentionUnread)}</span>` : ""}
      ${unread ? `<span class="badge${muted ? " badge-muted" : ""}">${unreadBadgeLabel(unread)}</span>` : ""}</button>
      <button class="chan-menu-btn" tabindex="-1" data-chan-menu="${escapeHtml(c.id)}" data-tip="Opções do canal" aria-label="Opções do canal ${escapeHtml(c.name)}" aria-haspopup="menu">⋯</button></div>`;
  };
  const voiceRow = (c) => {
    const occupants = state.users.filter((u) => u.voice_channel === c.id);
    // ocupação conta pessoas (user_id distintos), igual ao servidor
    const occupantCount = new Set(occupants.map((u) => u.user_id || u.id)).size;
    const occLabel = voiceOccupancyLabel(occupantCount, c.user_limit);
    const roomFull = voiceRoomIsFull(occupantCount, c.user_limit) &&
      voice.channelId !== c.id;
    const limitTag = (c.user_limit || c.bitrate_kbps)
      ? `<span class="voice-limit-tag${roomFull ? " full" : ""}" title="${c.user_limit ? `Limite da sala: ${c.user_limit} pessoa(s)${roomFull ? " — sala cheia" : ""}` : ""}${c.user_limit && c.bitrate_kbps ? " · " : ""}${c.bitrate_kbps ? `Bitrate máximo de envio nesta sala: ${c.bitrate_kbps} kbps` : ""}">${c.user_limit ? `👥 ${occLabel}` : ""}${c.user_limit && c.bitrate_kbps ? " · " : ""}${c.bitrate_kbps ? `🎚️ ${c.bitrate_kbps} kbps` : ""}</span>`
      : "";
    const unread = state.unread[c.id] || 0;
    const muted = channelNotifyMode(state.notifyPrefs, c.id) === "muted";
    let html = `<div class="channel ${voice.channelId === c.id ? "active" : ""}${notifyClass(c)}" data-draft-key="voice:${escapeHtml(c.id)}" title="${c.afk ? "Sala AFK: quem fica mudo por " + escapeHtml(afkMinutesLabel(state.server.afk_minutes || 60)) + " cai aqui" : "Clique para entrar na voz"}"${dragAttrs(c)}>
      <button type="button" class="row-primary" tabindex="-1" data-voice-channel="${escapeHtml(c.id)}"${voice.channelId === c.id ? ' aria-current="true"' : ""} aria-label="Canal de voz ${escapeHtml(c.name)}${voice.channelId === c.id ? ", você está aqui" : ""}${draftText("voice:" + c.id).trim() ? ", rascunho não enviado no chat da sala" : ""}"><span class="hash">${c.private ? icon("lock","ic-chan") : icon("vol","ic-chan")}</span><span class="chan-name" title="${escapeHtml(c.name)}">${escapeHtml(c.name)}</span>${c.afk ? `<span class="afk-tag" title="Sala AFK automática">AFK</span>` : ""}${limitTag}${notifyIndicator(c)}${draftIndicatorHtml("voice:" + c.id)}</button>
      <button tabindex="-1" class="chan-menu-btn voice-chat-btn ${state.voiceChatChannel === c.id ? "on" : ""}" data-voice-chat="${escapeHtml(c.id)}" data-tip="Chat da sala" aria-pressed="${state.voiceChatChannel === c.id}" aria-label="Chat de texto da sala ${escapeHtml(c.name)}">${icon("msg", "ic-inline")}${state.unreadMentions[c.id] ? `<span class="badge mention-badge${muted ? " badge-muted" : ""}">@</span>` : ""}${unread ? `<span class="badge${muted ? " badge-muted" : ""}">${unreadBadgeLabel(unread)}</span>` : ""}</button>
      <button class="chan-menu-btn" tabindex="-1" data-chan-menu="${escapeHtml(c.id)}" data-tip="Opções do canal" aria-label="Opções do canal ${escapeHtml(c.name)}" aria-haspopup="menu">⋯</button></div>`;
    if (occupants.length) {
      html += `<div class="voice-occupants" data-voice-occupants="${escapeHtml(c.id)}">` + occupants.map((u) => (u.id === state.clientId
        // pós-2.29.0 (23): eu mesmo não sou botão
        ? `<div class="occupant is-self" data-occupant="${escapeHtml(u.id)}" title="${escapeHtml(u.name)} (você)">`
        : `<div class="occupant" data-occupant="${escapeHtml(u.id)}" tabindex="-1" role="button" aria-haspopup="menu" aria-label="Opções de ${escapeHtml(u.name)} — ${escapeHtml(statusLabel(u.status))}${voiceStateLabel(u) ? ", " + escapeHtml(voiceStateLabel(u)) : ""}" title="${escapeHtml(u.name)} — clique para opções">`) + `
          ${avatarWithStatusHtml(u)}
          <span class="occ-name" title="${escapeHtml(u.name)}">${nameHtml(u.name, u.is_owner)}${u.id === state.clientId ? " (você)" : ""}</span>
          ${voice.channelId === c.id && u.id !== state.clientId ? qualityDotHtml(u.id) : ""}
          ${voice.channelId === c.id && voice.peers.get(u.id)?.iceWarn ? `<span class="occ-ice-warn" title="${escapeHtml(iceWarnText(u.name))}">⚠️ sem conexão direta</span>` : ""}
          <span class="occ-icons">${u.id !== state.clientId && isUserMuted(state.notifyPrefs, u.name) ? `<span title="Silenciado(a) para você (sem som/toast/notificação)">${icon("bellOff", "ic-inline")}</span>` : ""}${u.timeout_until_ms > Date.now() ? `<span class="occ-tag" title="De castigo (ninguém ouve)">castigo</span>` : ""}${u.muted || u.deafened || u.afk_muted || u.speak_blocked ? `<span title="${u.afk_muted ? "Mutado no AFK (ninguém ouve)" : u.speak_blocked ? "Sem permissão de falar nesta sala (ninguém ouve)" : u.server_muted || u.server_deafened ? "Mutado pelo dono (ninguém ouve)" : "Microfone mutado"}">${ICON_MIC_OFF}</span>` : ""}${u.deafened || u.afk_muted ? `<span title="${u.afk_muted ? "Mutado no AFK (não ouve ninguém)" : u.server_deafened ? "Ensurdecido pelo dono" : "Ensurdecido (headset mutado)"}">${ICON_HEADSET_OFF}</span>` : ""}${u.camera ? `<span title="Câmera ligada">${icon("video", "ic-inline")}</span>` : ""}${u.screen ? `<span class="occ-live" title="Transmitindo a tela">AO VIVO ${icon("eye", "ic-inline")} ${countWatchers(state.users, u.id)}</span>` : ""}</span>
        </div>`).join("") + `</div>`;
    }
    return html;
  };
  const groupHtml = (kind, catId) => {
    const list = sortedChannelsClient(state.channels.filter((c) =>
      c.type === kind && (catId ? c.category_id === catId
        : !c.category_id || !catIds.has(c.category_id))));
    return list.map(kind === "text" ? textRow : voiceRow).join("");
  };
  let html = "";
  const hasCats = cats.length > 0;
  // sem categorias: lista plana de sempre; com categorias: agrupado
  html += `<div class="chan-group" data-drop-cat=""><span>Canais de texto</span>${canCreate ? `<button tabindex="-1" data-create="text" data-tip="Criar canal de texto" aria-label="Criar canal de texto">＋</button>` : ""}</div>`;
  html += groupHtml("text", null);
  for (const cat of cats) {
    const collapsed = !!(settings.collapsedCats || {})[cat.id];
    const inner = groupHtml("text", cat.id) + groupHtml("voice", cat.id);
    // item 77: categoria dobrada mostra as não-lidas somadas
    const totals = categoryUnreadTotals(
      state.channels, cat.id, state.unread, state.unreadMentions);
    const catBadge = collapsed && totals.unread
      ? `<span class="badge cat-unread-badge${totals.mentions ? " mention-badge" : ""}" title="${totals.unread} não-lida(s) nesta categoria${totals.mentions ? `, ${totals.mentions} menção(ões)` : ""}">${totals.mentions ? "@" : ""}${unreadBadgeLabel(totals.unread)}</span>`
      : "";
    html += `<div class="chan-group chan-cat${collapsed && totals.unread ? " has-unread" : ""}" data-drop-cat="${escapeHtml(cat.id)}" title="${escapeHtml(cat.name)} — clique para ${collapsed ? "abrir" : "dobrar"} a categoria">
      <button type="button" class="row-primary" tabindex="-1" data-cat-head="${escapeHtml(cat.id)}" aria-expanded="${collapsed ? "false" : "true"}" aria-label="Categoria ${escapeHtml(cat.name)}${collapsed && totals.unread ? `, ${totals.unread} não-lida(s)` : ""}"><span class="chan-cat-name" title="${escapeHtml(cat.name)}">${collapsed ? "▸" : "▾"} ${escapeHtml(cat.name)}</span>${catBadge}</button>
      ${canManage ? `<button tabindex="-1" data-cat-menu="${escapeHtml(cat.id)}" data-tip="Opções da categoria" aria-label="Opções da categoria ${escapeHtml(cat.name)}" aria-haspopup="menu">⋯</button>` : ""}</div>`;
    if (!collapsed) html += inner || `<div class="chan-empty">categoria vazia</div>`;
  }
  // Lista de DMs (item 29): resumo do servidor + conversas
  // carregadas, última mensagem primeiro, prévia e horário
  // relativo; fechada neste aparelho some (a aberta, nunca some).
  const dmRows = mergeDmSummaries(state.dmSummaries, state.dms, state.name)
    .filter((row) => !isDmClosed(row.nick) ||
      (state.dmCurrent &&
       state.dmCurrent.toLowerCase() === row.nick.toLowerCase()));
  if (!dmRows.length) {
    // item 24: pista p/ começar uma DM
    html += `<div class="chan-group"><span>Mensagens diretas</span></div>
      <div class="chan-empty dm-empty-hint">Nenhuma DM ainda — clique numa pessoa na lista de membros para conversar só vocês dois.</div>`;
  }
  if (dmRows.length) {
    const nowMs = Date.now() + state.serverOffsetMs;
    html += `<div class="chan-group"><span>Mensagens diretas</span></div>`;
    for (const row of dmRows) {
      const nick = row.nick;
      const unread = dmUnreadFor(nick);
      const online = state.users.find((u) => u.name.toLowerCase() === nick.toLowerCase() &&
        (u.id === state.clientId || (u.status !== "invisible" && u.status !== "offline")));
      const mutedPerson = isUserMuted(state.notifyPrefs, nick);
      const preview = dmPreviewLabel(row, state.name);
      const when = relativeTimeLabel(row.last_timestamp, nowMs);
      html += `<div class="channel dm-row ${state.dmCurrent && state.dmCurrent.toLowerCase() === nick.toLowerCase() ? "active" : ""} ${unread ? "unread" : ""}${mutedPerson ? " notify-muted" : ""}" data-draft-key="dm:${escapeHtml(nick.toLowerCase())}" title="${escapeHtml(nick)}${preview ? " — " + escapeHtml(preview) : ""}">
        <button type="button" class="row-primary" tabindex="-1" data-dm="${escapeHtml(nick)}"${state.dmCurrent && state.dmCurrent.toLowerCase() === nick.toLowerCase() ? ' aria-current="page"' : ""} aria-label="Conversa com ${escapeHtml(nick)} — ${escapeHtml(online ? statusLabel(online.status) : "Offline")}${unread ? `, ${unread} não-lida(s)` : ""}${preview ? `. Última mensagem${when ? " " + escapeHtml(when) : ""}: ${escapeHtml(preview)}` : ""}${draftText("dm:" + nick.toLowerCase()).trim() ? ", rascunho não enviado" : ""}">${online ? avatarWithStatusHtml(online) : `<span class="avatar-wrap">${avatarHtml(nick)}${statusDotHtml("offline")}</span>`}
        <span class="dm-info"><span class="dm-name">${nameHtml(nick, !!(online && online.is_owner) || state.knownOwnerNames.has(nick.toLowerCase()))}${mutedPerson ? `<span class="notify-indicator" title="Pessoa silenciada para você: sem som/toast/notificação">${icon("bellOff", "ic-inline")}</span>` : ""}${draftIndicatorHtml("dm:" + nick.toLowerCase())}</span><span class="dm-preview" title="${escapeHtml(preview)}">${escapeHtml(preview)}</span></span>
        ${when ? `<span class="dm-time">${escapeHtml(when)}</span>` : ""}
        ${unread ? `<span class="badge${mutedPerson ? " badge-muted" : ""}">${unreadBadgeLabel(unread)}</span>` : ""}</button>
        <button class="dm-row-btn" tabindex="-1" data-dm-menu="${escapeHtml(nick)}" data-tip="Opções da conversa" aria-label="Opções da conversa com ${escapeHtml(nick)}" aria-haspopup="menu">⋯</button>
        <button class="dm-row-btn dm-close-btn" tabindex="-1" data-dm-close="${escapeHtml(nick)}" data-tip="Fechar conversa" aria-label="Fechar conversa com ${escapeHtml(nick)} neste aparelho">✕</button></div>`;
    }
  }
  html += `<div class="chan-group" data-drop-cat=""><span>Canais de voz</span>${canCreate ? `<button tabindex="-1" data-create="voice" data-tip="Criar canal de voz" aria-label="Criar canal de voz">＋</button>` : ""}</div>`;
  html += groupHtml("voice", null);
  if (canManage)
    html += `<div class="chan-group"><button class="chan-new-cat" tabindex="-1" data-new-category title="Criar categoria para agrupar canais">＋ Nova categoria</button></div>`;
  // item 76: reconcilia por chave (foco/rolagem preservados) e os
  // eventos são delegados uma vez só — presença nova não recria a
  // lista nem duplica listener. Durante um arrasto, o redesenho
  // espera o soltar (arrasto nunca é cancelado por presença).
  if (dragChannelId) { channelsRenderPending = true; return; }
  reconcileKeyedChildren(wrap, html, (node, i, prevVoiceKey) => {
    const d = node.dataset || {};
    const primary = node.querySelector && node.querySelector(".row-primary");
    const pd = (primary && primary.dataset) || {};
    if (pd.textChannel) return "text:" + pd.textChannel;
    if (pd.voiceChannel) return "voice:" + pd.voiceChannel;
    if (pd.dm) return "dm:" + pd.dm.toLowerCase();
    if (pd.catHead) return "cat:" + pd.catHead;
    if (node.classList.contains("voice-occupants"))
      return "occ:" + (d.voiceOccupants || prevVoiceKey);
    if (node.classList.contains("chan-group"))
      return "group:" + (d.dropCat || "") + ":" + node.textContent.trim();
    if (node.classList.contains("chan-empty"))
      return "empty:" + node.textContent.trim();
    return null;
  });
  wireChannelListOnce(wrap);
  wireRovingList(wrap,
    ".channel, .chan-cat, .chan-group, .occupant:not(.is-self)"); // (23)
  updateSpeakingUi();
  scheduleDrawerBadge();
}
let channelsRenderPending = false;
function wireChannelListOnce(wrap) {
  if (wrap.dataset.wired) return;
  wrap.dataset.wired = "1";
  wrap.addEventListener("click", (e) => {
    const closest = (sel) => e.target.closest && e.target.closest(sel);
    let el;
    if ((el = closest("[data-occupant]"))) {
      const u = userById(el.dataset.occupant);
      if (u && u.id !== state.clientId)
        openMemberMenu(u, e.clientX, e.clientY);
      return;
    }
    if ((el = closest("[data-voice-chat]"))) {
      e.stopPropagation(); selectVoiceChat(el.dataset.voiceChat); return;
    }
    if ((el = closest("[data-chan-menu]"))) {
      e.stopPropagation();
      openChannelMenu(el.dataset.chanMenu, e.clientX, e.clientY); return;
    }
    if ((el = closest("[data-cat-menu]"))) {
      e.stopPropagation();
      openCategoryMenu(el.dataset.catMenu, e.clientX, e.clientY); return;
    }
    if ((el = closest("[data-dm-menu]"))) {
      e.stopPropagation();
      openDmMenu(el.dataset.dmMenu, e.clientX, e.clientY); return;
    }
    if ((el = closest("[data-dm-close]"))) {
      e.stopPropagation(); closeDmConversation(el.dataset.dmClose); return;
    }
    if ((el = closest("[data-create]"))) {
      openChannelModal(el.dataset.create); return;
    }
    if (closest("[data-new-category]")) {
      askText("Nome da nova categoria:").then((name) => {
        if (name && name.trim())
          ownerAction("create_category", { name: name.trim() });
      });
      return;
    }
    if ((el = closest("[data-cat-head]"))) {
      const id = el.dataset.catHead;
      settings.collapsedCats = settings.collapsedCats || {};
      settings.collapsedCats[id] = !settings.collapsedCats[id];
      saveSettings();
      renderChannels();
      return;
    }
    if ((el = closest("[data-text-channel]"))) {
      selectTextChannel(el.dataset.textChannel); return;
    }
    if ((el = closest("[data-voice-channel]"))) {
      if (voice.channelId === el.dataset.voiceChannel) return;
      joinVoice(el.dataset.voiceChannel)
        .catch((err) => toast("Erro ao entrar na voz: " + err.message));
      return;
    }
    if ((el = closest("[data-dm]"))) selectDm(el.dataset.dm);
  });
  wrap.addEventListener("contextmenu", (e) => {
    const closest = (sel) => e.target.closest && e.target.closest(sel);
    if (closest("[data-occupant]")) return;
    let el;
    if ((el = closest("[data-text-channel]"))) {
      e.preventDefault();
      openChannelMenu(el.dataset.textChannel, e.clientX, e.clientY);
    } else if ((el = closest("[data-voice-channel]"))) {
      e.preventDefault();
      openChannelMenu(el.dataset.voiceChannel, e.clientX, e.clientY);
    } else if ((el = closest("[data-dm]"))) {
      e.preventDefault();
      openDmMenu(el.dataset.dm, e.clientX, e.clientY);
    }
  });
  wireChannelDrag(wrap);
}
// Arrastar canal (só dono): soltar sobre outro canal = antes dele;
// soltar sobre o cabeçalho de uma categoria/grupo = fim daquela lista.
// Delegado (item 76): os nós são reaproveitados entre redesenhos.
let dragChannelId = null;
function wireChannelDrag(wrap) {
  if (wrap.dataset.dragWired) return;
  wrap.dataset.dragWired = "1";
  const finishDrag = () => {
    dragChannelId = null;
    wrap.querySelectorAll(".drop-target")
      .forEach((el) => el.classList.remove("drop-target"));
    if (channelsRenderPending) {
      channelsRenderPending = false;
      renderChannels(); // presença que esperou o arrasto entra agora
    }
  };
  wrap.addEventListener("dragstart", (e) => {
    const el = e.target.closest && e.target.closest("[data-drag-channel]");
    if (!el || !can("manage_channels")) return;
    dragChannelId = el.dataset.dragChannel;
    e.dataTransfer.effectAllowed = "move";
    try { e.dataTransfer.setData("text/plain", dragChannelId); } catch {}
  });
  wrap.addEventListener("dragend", finishDrag);
  wrap.addEventListener("dragover", (e) => {
    if (!dragChannelId) return;
    const row = e.target.closest && e.target.closest("[data-drag-channel]");
    if (row && row.dataset.dragChannel !== dragChannelId) {
      const drag = channelById(dragChannelId);
      const target = channelById(row.dataset.dragChannel);
      if (!drag || !target || drag.type !== target.type) return;
      e.preventDefault();
      row.classList.add("drop-target");
      return;
    }
    const head = e.target.closest && e.target.closest("[data-drop-cat]");
    if (head) { e.preventDefault(); head.classList.add("drop-target"); }
  });
  wrap.addEventListener("dragleave", (e) => {
    const el = e.target.closest &&
      e.target.closest("[data-drag-channel],[data-drop-cat]");
    if (el) el.classList.remove("drop-target");
  });
  wrap.addEventListener("drop", (e) => {
    const row = e.target.closest && e.target.closest("[data-drag-channel]");
    const head = e.target.closest && e.target.closest("[data-drop-cat]");
    e.preventDefault();
    if (row && dragChannelId && row.dataset.dragChannel !== dragChannelId) {
      const drag = channelById(dragChannelId);
      const target = channelById(row.dataset.dragChannel);
      if (drag && target && drag.type === target.type) {
        const group = sortedChannelsClient(state.channels.filter((c) =>
          c.type === drag.type && c.id !== drag.id &&
          (c.category_id || null) === (target.category_id || null)));
        const index = Math.max(0, group.findIndex((c) => c.id === target.id));
        ownerAction("move_channel", {
          channel_id: drag.id, category_id: target.category_id || "", index,
        });
      }
    } else if (head && dragChannelId) {
      ownerAction("move_channel", {
        channel_id: dragChannelId, category_id: head.dataset.dropCat || "",
        index: 9999,
      });
    }
    finishDrag();
  });
}
function openCategoryMenu(catId, x, y) {
  const cat = (state.categories || []).find((c) => c.id === catId);
  if (!cat || !can("manage_channels")) return;
  const cats = [...state.categories].sort((a, b) => (a.position || 0) - (b.position || 0));
  const idx = cats.findIndex((c) => c.id === catId);
  const moveCat = (dir) => {
    const ids = cats.map((c) => c.id);
    const j = idx + dir;
    if (j < 0 || j >= ids.length) return;
    [ids[idx], ids[j]] = [ids[j], ids[idx]];
    ownerAction("reorder_categories", { ids });
  };
  openContextMenu(x, y,
    `<div class="ctx-head" title="${escapeHtml(cat.name)}">📁 ${escapeHtml(cat.name)}</div>
     <div class="ctx-sub">Categoria</div>`,
    [
      { label: "✏️ Renomear categoria", fn: async () => {
          const name = await askText("Novo nome da categoria:", cat.name);
          if (name && name.trim())
            ownerAction("rename_category", { category_id: cat.id, name: name.trim() });
        } },
      { label: "⬆️ Mover categoria para cima", fn: () => moveCat(-1) },
      { label: "⬇️ Mover categoria para baixo", fn: () => moveCat(1) },
      { label: "➕ Criar canal de texto aqui", fn: () => openChannelModal("text", cat.id) },
      { label: "➕ Criar canal de voz aqui", fn: () => openChannelModal("voice", cat.id) },
      { label: "🗑️ Apagar categoria", danger: true, fn: async () => {
          if (await askConfirm(`Apagar a categoria "${cat.name}"? Os canais continuam, só saem da categoria.`))
            ownerAction("delete_category", { category_id: cat.id });
        } },
    ], { rebuild: (rx, ry) => openCategoryMenu(cat.id, rx, ry) });
}

function renderMembers() {
  const wrap = $("member-rows") || $("member-list");
  // invisível aparece offline: some da lista dos outros (eu me vejo)
  const online = state.users.filter((u) => u.name &&
    (u.id === state.clientId || (u.status !== "invisible" && u.status !== "offline")));
  const nowMs = Date.now() + state.serverOffsetMs;
  // Offline (item 29): conhecidos do welcome que não estão online,
  // mais quem está invisível agora (aparece offline, como no
  // Discord) — sem duplicar online nem eu mesmo.
  const extraKnown = state.users
    .filter((u) => u.name && u.id !== state.clientId &&
      !online.some((o) => o.name.toLowerCase() === u.name.toLowerCase()))
    .map((u) => ({ name: u.name, last_seen_at: 0 }));
  const offline = offlineMembers(
    [...state.knownMembers, ...extraKnown],
    online.map((u) => u.name), state.name);
  const mutedTag = (name, isMe) => !isMe &&
      isUserMuted(state.notifyPrefs, name)
    ? ` <span class="notify-indicator" title="Silenciado(a) para você (sem som/toast/notificação)">${icon("bellOff", "ic-inline")}</span>` : "";
  const membersHtml = `<h4>Online — ${online.length}</h4>` + online.map((u) => {
    const vc = u.voice_channel ? channelById(u.voice_channel) : null;
    const sub = presenceSubLabel(u, vc ? vc.name : null, nowMs);
    const timeoutTag = u.timeout_until_ms > Date.now()
      ? ` <span class="timeout-tag" title="De castigo por mais ${escapeHtml(timeoutRemainingLabel(u.timeout_until_ms))}">castigo</span>` : "";
    const estado = [statusLabel(u.status),
      vc ? voiceStateLabel(u) : ""].filter(Boolean).join(", ");
    // pós-2.29.0 (23): eu mesmo não sou botão (clique não fazia nada)
    const isSelf = u.id === state.clientId;
    const openTag = isSelf
      ? `<div class="member is-self" data-member="${escapeHtml(u.id)}" title="${escapeHtml(u.name)} (você)${sub ? " — " + escapeHtml(sub) : ""}">`
      : `<div class="member" tabindex="-1" role="button" aria-haspopup="menu" data-member="${escapeHtml(u.id)}" aria-label="${escapeHtml(u.name)}${sub ? " — " + escapeHtml(sub) : ""}${estado ? " (" + escapeHtml(estado) + ")" : ""}" title="${escapeHtml(u.name)}${sub ? " — " + escapeHtml(sub) : ""} · clique para mensagem direta${isMod() ? " e ações de moderação" : ""}">`;
    return openTag + `
      ${avatarWithStatusHtml(u)}
      <div class="m-info"><b title="${escapeHtml(u.name)}">${nameHtml(u.name, u.is_owner)}${u.id === state.clientId ? " (você)" : ""}${mutedTag(u.name, u.id === state.clientId)}${timeoutTag}</b>
      <span class="m-activity" title="${escapeHtml(sub)}">${escapeHtml(sub)}</span></div>
    </div>`;
  }).join("") +
  (offline.length
    ? `<h4 class="member-section">Offline — ${offline.length}</h4>` +
      offline.map((m) => {
        const seen = lastSeenLabel(m.last_seen_at, nowMs);
        return `<div class="member offline" tabindex="-1" role="button" aria-haspopup="menu" data-offline-member="${escapeHtml(m.name)}" aria-label="${escapeHtml(m.name)} — ${escapeHtml(seen || "Offline")}" title="${escapeHtml(m.name)} — ${escapeHtml(seen || "Offline")} · clique para perfil/mensagem direta">
      <span class="avatar-wrap">${avatarHtml(m.name)}${statusDotHtml("offline")}</span>
      <div class="m-info"><b title="${escapeHtml(m.name)}">${nameHtml(m.name, state.knownOwnerNames.has(m.name.toLowerCase()))}${mutedTag(m.name, false)}</b>
      <span class="m-activity" title="${escapeHtml(seen || "Offline")}">${escapeHtml(seen || "Offline")}</span></div>
    </div>`;
      }).join("")
    : "");
  // item 76: reconcilia por chave; presença não derruba o foco
  reconcileKeyedChildren(wrap, membersHtml, (node) => {
    const d = node.dataset || {};
    if (d.member) return "member:" + d.member;
    if (d.offlineMember) return "offline:" + d.offlineMember.toLowerCase();
    if (node.tagName === "H4") return "head:" + node.textContent.trim();
    return null;
  });
  if (!wrap.dataset.wired) {
    wrap.dataset.wired = "1";
    wrap.addEventListener("click", (e) => {
      const on = e.target.closest && e.target.closest("[data-member]");
      if (on) {
        const u = userById(on.dataset.member);
        if (u && u.id !== state.clientId) openMemberMenu(u, e.clientX, e.clientY);
        return;
      }
      const off = e.target.closest &&
        e.target.closest("[data-offline-member]");
      if (off) openOfflineMemberMenu(off.dataset.offlineMember, e.clientX, e.clientY);
    });
  }
  wireRovingList(wrap, ".member:not(.is-self)"); // (23)
  updateSpeakingUi();
}

// Item 58: histórico que não responde é pedido de novo com espera
// crescente (teto 30s) enquanto o destino estiver aberto (ou for o
// destino de um salto pendente). Trocar de canal/DM não duplica: a
// chave única no mapa segura um pedido por destino, e destino que
// saiu da tela para de tentar (pede de novo ao reabrir).
function historyDestIsCurrent(key) {
  if (key.startsWith("chan:")) {
    const id = key.slice(5);
    return (!state.dmCurrent && state.currentChannel === id) ||
      (pendingJump && pendingJump.channel_id === id);
  }
  const nick = key.slice(3);
  return (!!state.dmCurrent &&
      state.dmCurrent.toLowerCase() === nick) ||
    (pendingJumpDm &&
      String(pendingJumpDm.nick).toLowerCase() === nick);
}
function historyIsLoaded(key) {
  return key.startsWith("chan:")
    ? state.loadedChannels.has(key.slice(5))
    : state.loadedDms.has(key.slice(3));
}
function clearHistoryRequests() {
  for (const entry of state.historyRequests.values())
    clearTimeout(entry.timer);
  state.historyRequests.clear();
}
function finishHistoryRequest(key) {
  const entry = state.historyRequests.get(key);
  if (entry) clearTimeout(entry.timer);
  state.historyRequests.delete(key);
  state.historyWarned.delete(key);
}
function scheduleHistoryRetry(key, sendFn) {
  const entry = state.historyRequests.get(key) || { attempt: 0, timer: null };
  state.historyRequests.set(key, entry);
  const sent = sendFn();
  // resposta tem prazo; sem resposta (ou sem conexão p/ pedir), espera
  // crescente e tenta de novo — só se o destino continua na tela
  const wait = sent ? HISTORY_RESPONSE_TIMEOUT_MS
    : historyRetryDelayMs(entry.attempt);
  clearTimeout(entry.timer);
  entry.timer = setTimeout(() => {
    if (historyIsLoaded(key) || !historyDestIsCurrent(key)) {
      finishHistoryRequest(key);
      if (historyDestIsCurrent(key)) renderMessages(false);
      return;
    }
    entry.attempt++;
    if (entry.attempt >= HISTORY_WARN_AFTER_ATTEMPTS &&
        !state.historyWarned.has(key)) {
      state.historyWarned.add(key);
      renderMessages(false); // placeholder vira aviso + tentar agora
    }
    scheduleHistoryRetry(key, sendFn);
  }, wait);
}
function requestChannelHistory(id) {
  if (!id || state.loadedChannels.has(id)) return;
  const key = "chan:" + id;
  if (state.historyRequests.has(key)) return; // já pedi, aguardando/retry
  scheduleHistoryRetry(key,
    () => send({ event: "request_history", channel_id: id }));
}
function requestDmHistory(nick) {
  if (!nick || state.loadedDms.has(nick.toLowerCase())) return;
  const key = "dm:" + nick.toLowerCase();
  if (state.historyRequests.has(key)) return;
  scheduleHistoryRetry(key,
    () => send({ event: "request_dm_history", nick }));
}
// Botão do placeholder demorado: zera a espera e pede já.
function retryHistoryNow() {
  if (state.dmCurrent) {
    const key = "dm:" + state.dmCurrent.toLowerCase();
    finishHistoryRequest(key);
    requestDmHistory(state.dmCurrent);
  } else {
    const key = "chan:" + state.currentChannel;
    finishHistoryRequest(key);
    requestChannelHistory(state.currentChannel);
  }
  renderMessages(false);
}
// Rascunho por destino (2.7.0: persistido neste aparelho): o texto
// digitado fica guardado no canal/DM/chat da sala onde foi escrito,
// sobrevive fechar/abrir e volta ao selecionar de novo. Chave
// versionada própria, com tetos e poda de destino inexistente.
// Item 64: rascunhos separados por apelido (idem leitura acima).
const DRAFTS_STORAGE_KEY = "fst-drafts-v2";
let draftsOwner = ownerKeyOf(settings.nick);
let draftsByOwner = {};
try {
  draftsByOwner = normalizeDraftsByOwner(
    JSON.parse(fstStorage.getItem(DRAFTS_STORAGE_KEY) || "null"),
    JSON.parse(fstStorage.getItem("fst-drafts-v1") || "null"),
    settings.nick);
  fstStorage.removeItem("fst-drafts-v1");
} catch { draftsByOwner = {}; }
const drafts = new Map(); // draftKey -> {text, at} (do apelido atual)
let draftPersistTimer = null; // Etapa B (77): debounce da gravação
for (const [k, v] of Object.entries(draftsForOwner(draftsByOwner, draftsOwner)))
  drafts.set(k, v);
// Troca o dono do estado local (rascunho + leitura) quando o apelido
// muda: o do apelido anterior fica guardado no nome dele, o novo
// começa com o dele. Chamado antes do hello e no welcome.
function ensureOwnerState(nick) {
  const key = ownerKeyOf(nick);
  if (!key) return;
  if (key !== readStateOwner) {
    saveReadState(); // grava o do dono anterior antes de trocar
    readStateOwner = key;
    readState = readStateForOwner(readStatesByOwner, key);
  }
  if (key !== draftsOwner) {
    persistDrafts(); // idem rascunhos do anterior
    draftsOwner = key;
    drafts.clear();
    for (const [k, v] of Object.entries(draftsForOwner(draftsByOwner, key)))
      drafts.set(k, v);
    updateDraftIndicators();
  }
}
let searchTimer = null;
function draftKey() {
  if (state.dmCurrent) return "dm:" + state.dmCurrent.toLowerCase();
  if (state.voiceChatChannel) return "voice:" + state.voiceChatChannel;
  return "chan:" + state.currentChannel;
}
function draftText(key) {
  const d = drafts.get(key);
  return d ? d.text : "";
}
function persistDrafts() {
  clearTimeout(draftPersistTimer); draftPersistTimer = null;
  // tetos aplicados a cada gravação (normalizeDrafts é a regra pura)
  const clean = normalizeDrafts({ drafts: Object.fromEntries(drafts) });
  drafts.clear();
  for (const [k, v] of Object.entries(clean)) drafts.set(k, v);
  if (!draftsOwner) return;
  draftsByOwner = withOwnerDrafts(
    draftsByOwner, draftsOwner, clean, Date.now());
  try {
    fstStorage.setItem(DRAFTS_STORAGE_KEY,
      JSON.stringify({ v: 2, owners: draftsByOwner }));
  } catch { /* aparelho sem espaço: o rascunho vive só nesta sessão */ }
}
function draftIndicatorHtml(key) {
  return draftText(key).trim()
    ? `<span class="draft-indicator" aria-hidden="true" title="Rascunho não enviado neste destino">✏️</span>`
    : "";
}
// Atualiza só os ✏️ da lista (digitar não redesenha a barra inteira).
// Pós-2.26.0 (16): os seletores antigos (:scope > .dm-info,
// :scope > .badge) não casavam com a estrutura real (tudo dentro de
// .row-primary) — o ✏️ dinâmico caía no fim da linha, depois dos
// botões ⋯/✕, e pulava de lugar no próximo redesenho. Agora entra
// exatamente onde o template põe: DM dentro do nome; canal dentro
// do botão principal, antes dos selos. O aria-label da linha
// acompanha (o emoji é decorativo p/ leitor de tela).
function updateDraftIndicators() {
  document.querySelectorAll("[data-draft-key]").forEach((row) => {
    const has = !!draftText(row.dataset.draftKey).trim();
    const primary = row.querySelector(":scope > .row-primary");
    if (primary) {
      const label = primary.getAttribute("aria-label") || "";
      const clean = label.replace(/, rascunho não enviado( no chat da sala)?$/, "");
      const next = has
        ? clean + (row.dataset.draftKey.startsWith("voice:")
            ? ", rascunho não enviado no chat da sala"
            : ", rascunho não enviado")
        : clean;
      if (next !== label) primary.setAttribute("aria-label", next);
    }
    let span = row.querySelector(".draft-indicator");
    if (!has) { if (span) span.remove(); return; }
    if (!span) {
      span = document.createElement("span");
      span.className = "draft-indicator";
      span.setAttribute("aria-hidden", "true");
      span.title = "Rascunho não enviado neste destino";
      span.textContent = "✏️";
    }
    const dmName = row.querySelector(".dm-info > .dm-name");
    if (dmName) {
      if (span.parentElement !== dmName) dmName.appendChild(span);
    } else if (primary) {
      const before = primary.querySelector(":scope > .badge");
      if (span.parentElement !== primary ||
          (before && span.nextElementSibling !== before))
        primary.insertBefore(span, before || null);
    }
  });
}
function schedulePersistDrafts() {
  // Etapa B (77): gravar no storage a cada tecla é caro (JSON de
  // todos os rascunhos); o mapa/indicador atualizam já, a gravação
  // espera 400ms de pausa (beforeunload/troca de destino gravam já)
  clearTimeout(draftPersistTimer);
  draftPersistTimer = setTimeout(() => {
    draftPersistTimer = null;
    persistDrafts();
  }, 400);
}
function flushDrafts() {
  if (!draftPersistTimer) return;
  clearTimeout(draftPersistTimer);
  draftPersistTimer = null;
  persistDrafts();
}
function setDraft(key, text) {
  if (!key) return;
  if (String(text ?? "").trim())
    drafts.set(key, { text: cutText(String(text), DRAFT_MAX_CHARS), at: Date.now() });
  else
    drafts.delete(key);
  schedulePersistDrafts();
  updateDraftIndicators();
}
function deleteDraft(key) {
  if (drafts.delete(key)) persistDrafts();
  updateDraftIndicators();
}
function saveDraft() {
  const input = $("msg-input");
  if (!input) return;
  setDraft(draftKey(), input.value);
}
function restoreDraft() {
  const input = $("msg-input");
  if (!input) return;
  const text = draftText(draftKey());
  if (input.value !== text) input.value = text;
  closeAutocomplete();
  resizeComposer();
  updateDraftIndicators();
}
// Poda: canal apagado / pessoa que não existe mais não guarda rascunho
// para sempre. Só roda com o welcome na mão (destinos conhecidos).
function pruneDraftsToKnown() {
  if (!drafts.size) return;
  const valid = new Set([draftKey()]);
  for (const c of state.channels) {
    valid.add((c.type === "voice" ? "voice:" : "chan:") + c.id);
    valid.add("chan:" + c.id);
  }
  for (const nick of Object.keys(state.dms)) valid.add("dm:" + nick.toLowerCase());
  for (const nick of Object.keys(state.profiles || {}))
    valid.add("dm:" + nick.toLowerCase());
  for (const u of state.users) if (u.name) valid.add("dm:" + u.name.toLowerCase());
  // offline conhecido / conversa só no resumo também guarda rascunho
  for (const m of state.knownMembers) valid.add("dm:" + m.name.toLowerCase());
  for (const s of state.dmSummaries) valid.add("dm:" + s.nick.toLowerCase());
  const clean = normalizeDrafts({ drafts: Object.fromEntries(drafts) }, valid);
  if (Object.keys(clean).length !== drafts.size) {
    drafts.clear();
    for (const [k, v] of Object.entries(clean)) drafts.set(k, v);
    persistDrafts();
  }
}
// Caixa multilinha: cresce com o texto até o teto e rola por dentro;
// vazia, volta a 1 linha.
let charCounterWasOver = false;
function updateCharCounter() {
  const el = $("char-counter");
  const input = $("msg-input");
  if (!el || !input) return;
  const st = composerCharState(input.value);
  const text = st.show ? st.label : "";
  if (el.textContent !== text) el.textContent = text;
  el.classList.toggle("hidden", !st.show);
  el.classList.toggle("over", st.over);
  // 2.20.0 (56): anuncia só ao passar do limite (não a cada tecla)
  if (st.over && !charCounterWasOver)
    announce("Mensagem acima do limite de caracteres.", true);
  charCounterWasOver = !!st.over;
}
let composerOneLinePx = 0;
let composerLastKey = "";
function resizeComposer() {
  const input = $("msg-input");
  if (!input) return;
  updateCharCounter();
  // pos-2.22.0 (15): mesmo texto + mesma largura = mesma altura;
  // nao forca reflow (height auto + scrollHeight) a cada tecla/chamada
  const key = input.clientWidth + "|" + settings.fontSize +
    "|" + settings.density + "\n" + input.value;
  if (key === composerLastKey) return;
  composerLastKey = key;
  if (!input.value) {
    // vazia volta a 1 linha (placeholder longo não estica a caixa)
    if (!composerOneLinePx) {
      const cs = getComputedStyle(input);
      composerOneLinePx = Math.ceil((parseFloat(cs.lineHeight) || 21) +
        (parseFloat(cs.paddingTop) || 0) +
        (parseFloat(cs.paddingBottom) || 0));
    }
    input.style.height = composerOneLinePx + "px";
    input.style.overflowY = "hidden";
    return;
  }
  input.style.height = "auto";
  const full = input.scrollHeight;
  input.style.height = composerHeight(full) + "px";
  input.style.overflowY = full > COMPOSER_MAX_HEIGHT ? "auto" : "hidden";
}
// Pins da DM por apelido (chave pode vir com outra caixa do servidor).
function dmListKey(nick) {
  const found = Object.keys(state.dms)
    .find((k) => k.toLowerCase() === String(nick || "").toLowerCase());
  return found || String(nick || "");
}
function dmPinsFor(nick) {
  const key = Object.keys(state.dmPins)
    .find((k) => k.toLowerCase() === String(nick || "").toLowerCase());
  return key ? state.dmPins[key] : [];
}
function setDmPinMessages(nick, messages) {
  for (const k of Object.keys(state.dmPinMessages))
    if (k.toLowerCase() === String(nick).toLowerCase())
      delete state.dmPinMessages[k];
  state.dmPinMessages[String(nick)] =
    (messages || []).filter((m) => m && m.id);
}
function dmPinMessagesFor(nick) {
  const key = Object.keys(state.dmPinMessages)
    .find((k) => k.toLowerCase() === String(nick || "").toLowerCase());
  return key ? state.dmPinMessages[key] : [];
}
function setDmPins(nick, pins) {
  for (const k of Object.keys(state.dmPins))
    if (k.toLowerCase() === String(nick).toLowerCase()) delete state.dmPins[k];
  state.dmPins[String(nick)] = (pins || []).map(String);
}
// Cabeçalho de pins/busca conforme o destino (DM também tem os dois).
function updateHeadToolsForDest() {
  $("btn-pins").classList.remove("hidden");
  $("search-input").classList.remove("hidden");
  if (state.dmCurrent) {
    setTip($("btn-pins"), "Mensagens fixadas desta conversa");
    $("search-input").placeholder = "🔍 Buscar nesta conversa";
    $("search-input").title =
      "Busca no servidor, em toda esta conversa direta";
    $("search-input").setAttribute("aria-label",
      "Buscar em toda esta conversa direta");
    $("btn-search-mobile")?.setAttribute("aria-label",
      "Buscar nesta conversa");
  } else {
    setTip($("btn-pins"), "Mensagens fixadas deste canal");
    // Pós-2.26.0 (5): a busca de canal é local, só nas mensagens
    // já carregadas — o texto antigo ("guardadas") prometia o
    // histórico inteiro e "nada encontrado" enganava.
    $("search-input").placeholder = "🔍 Buscar nas mensagens carregadas";
    $("search-input").title =
      "Busca só nas mensagens já carregadas deste canal (role para cima para carregar as antigas)";
    $("search-input").setAttribute("aria-label",
      "Buscar nas mensagens já carregadas deste canal");
    $("btn-search-mobile")?.setAttribute("aria-label",
      "Buscar nas mensagens carregadas deste canal");
  }
}
// Botão de anexar acompanha a permissão do canal atual (item 56);
// DM sempre pode. O servidor confere de novo no upload/mensagem.
function updateAttachPermission() {
  const btn = $("attach-btn");
  if (!btn) return;
  const chan = currentTextChannel();
  const allowed = !chan || iCanInChannel(chan, "attach");
  // pós-2.28.0 (11): sem disabled — botão desabilitado não recebe
  // hover/foco e o motivo (tooltip) nunca aparecia. aria-disabled
  // mantém focável, o tooltip mostra o motivo e o clique explica.
  btn.disabled = false;
  btn.setAttribute("aria-disabled", allowed ? "false" : "true");
  btn.classList.toggle("is-disabled", !allowed);
  setTip(btn, allowed
    ? "Enviar imagem ou arquivo (ou cole com Ctrl+V, ou arraste para a conversa)"
    : "Sem permissão para anexar arquivos neste canal");
}
// Pós-2.26.0 (19): título/tópico/placeholder do destino atual numa
// fonte só. Antes cada caminho escrevia o seu e o texto envelhecia:
// canal renomeado/tópico novo não chegava ao cabeçalho (só o nome),
// o placeholder do chat da sala virava "Conversar em #…" e entrar/
// sair da sala não trocava "Entre na sala… para escrever".
function syncDestHeader() {
  const title = $("channel-title"), topic = $("channel-topic");
  if (!title || !topic) return;
  if (state.dmCurrent) {
    title.textContent = state.dmCurrent;
    title.title = state.dmCurrent;
    topic.textContent = "Mensagem direta (só vocês dois)";
    $("msg-input").placeholder = `Mensagem para @${state.dmCurrent}`;
  } else if (state.voiceChatChannel) {
    const c = channelById(state.voiceChatChannel);
    if (!c) return;
    title.textContent = c.name;
    title.title = c.name;
    topic.textContent =
      "Chat de texto da sala de voz — só quem está na sala escreve; o histórico fica guardado.";
    $("msg-input").placeholder = voice.channelId === c.id
      ? `Conversar no chat da sala ${c.name}`
      : `Entre na sala ${c.name} para escrever aqui`;
  } else {
    const c = channelById(state.currentChannel);
    if (!c) return;
    title.textContent = c.name;
    title.title = c.name;
    topic.textContent =
      (c.private ? "🔒 canal privado" : "") +
      (c.slowmode_secs ? `${c.private ? " · " : ""}🐌 modo lento ${c.slowmode_secs}s` : "") +
      (c.topic ? `${c.private || c.slowmode_secs ? " · " : ""}${c.topic}` : "");
    $("msg-input").placeholder = `Conversar em #${c.name}`;
  }
  topic.title = topic.textContent;
}
function selectTextChannel(id, opts = {}) {
  saveDraft();
  if (!opts.keepReply) stashReplyForCurrentDest();
  state.currentChannel = id;
  requestChannelHistory(id);
  state.dmCurrent = null;
  $("btn-dm-call").classList.add("hidden");
  state.voiceChatChannel = null;
  markChannelRead(id);
  if (!opts.keepReply) clearReply();
  closeHeadPanels();
  clearTimeout(searchTimer);
  $("search-input").value = "";
  updateHeadToolsForDest();
  if (channelById(id)) {
    document.querySelector("#chat-header .hash").innerHTML = icon("hash");
    syncDestHeader();
  }
  restoreDraft();
  updateAttachPermission();
  renderChannels(); renderMessages(); renderTyping(); updatePinsUi();
  tryRestorePendingReply();
  if (stageIsActive() && !layout.chatOpen) setChatOpen(true);
  closeDrawer();
  focusComposer(); // item 78: no celular não abre o teclado
}

// Chat de texto da sala de voz: mesma conversa de sempre, ligada à
// sala. Só quem está na sala escreve (o servidor confere); o histórico
// fica guardado e aparece ao entrar/abrir.
function selectVoiceChat(id, opts = {}) {
  const c = channelById(id);
  if (!c) return;
  saveDraft();
  if (!opts.keepReply) stashReplyForCurrentDest();
  state.voiceChatChannel = id;
  state.currentChannel = id;
  requestChannelHistory(id);
  state.dmCurrent = null;
  $("btn-dm-call").classList.add("hidden");
  markChannelRead(id);
  if (!opts.keepReply) clearReply();
  closeHeadPanels();
  clearTimeout(searchTimer);
  $("search-input").value = "";
  updateHeadToolsForDest();
  document.querySelector("#chat-header .hash").innerHTML = icon("vol");
  syncDestHeader();
  restoreDraft();
  updateAttachPermission();
  renderChannels(); renderMessages(); renderTyping(); updatePinsUi();
  tryRestorePendingReply();
  if (stageIsActive() && !layout.chatOpen) setChatOpen(true);
  closeDrawer();
  focusComposer(); // item 78: no celular não abre o teclado
}
function selectDm(nick, opts = {}) {
  if (!nick) return;
  if (String(nick).toLowerCase() ===
      String(state.name || "").toLowerCase()) {
    if (!opts.keepReply) toast("Essa conversa seria com você mesmo. 🙂");
    return;
  }
  saveDraft();
  if (!opts.keepReply) stashReplyForCurrentDest();
  // abrir a DM reabre conversa fechada neste aparelho (item 29)
  if (isDmClosed(nick)) setDmClosed(nick, false);
  state.dmCurrent = nick;
  requestDmHistory(nick);
  state.voiceChatChannel = null;
  markDmRead(nick);
  const key = dmListKey(nick);
  if (!state.dms[key]) state.dms[key] = [];
  if (!opts.keepReply) clearReply();
  closeHeadPanels();
  clearTimeout(searchTimer); // busca pendente não reabre sobre a DM
  $("search-input").value = "";
  state.dmSearch = null;
  updateHeadToolsForDest(); // 📌 e busca também na DM (2.7.0)
  $("btn-dm-call").classList.remove("hidden");
  document.querySelector("#chat-header .hash").innerHTML = icon("at");
  syncDestHeader();
  restoreDraft();
  updateAttachPermission();
  renderChannels(); renderMessages(); renderTyping(); updatePinsUi();
  tryRestorePendingReply();
  if (stageIsActive() && !layout.chatOpen) setChatOpen(true);
  closeDrawer();
  focusComposer(); // item 78: no celular não abre o teclado
}
// Fechar conversa da lista (item 29): some só neste aparelho; volta
// com mensagem nova ou ao abrir a DM. Fechar a aberta volta ao canal
// de texto atual (rascunho da DM fica guardado pelo selectTextChannel).
function closeDmConversation(nick) {
  if (!nick || String(nick).toLowerCase() ===
      String(state.name || "").toLowerCase()) return;
  // item 11: a linha focada (✕/nome/⋯) some da lista — guarda a
  // posição p/ o vizinho herdar o foco em vez de cair no body
  const list = $("channel-list");
  const ae = document.activeElement;
  const row = ae && list && list.contains(ae) && ae.closest
    ? ae.closest(".channel") : null;
  const rowIndex = row
    ? [...list.querySelectorAll(".channel")].indexOf(row) : -1;
  setDmClosed(nick, true);
  if (state.dmCurrent &&
      state.dmCurrent.toLowerCase() === String(nick).toLowerCase()) {
    const current = channelById(state.currentChannel);
    const target = current && current.type === "text"
      ? current : state.channels.find((c) => c.type === "text");
    if (target) selectTextChannel(target.id);
    else { state.dmCurrent = null; renderChannels(); renderMessages(); }
  } else {
    renderChannels();
  }
  if (rowIndex >= 0) {
    const now = document.activeElement;
    // selectTextChannel já focou o compositor (desktop): não rouba.
    // Sem destino (celular não foca compositor; linha sumiu), o
    // vizinho da lista — se ela está visível — ou o botão da gaveta.
    if (!now || now === document.body || !document.contains(now)) {
      const rows = list
        ? [...list.querySelectorAll(".channel .row-primary")] : [];
      const neighbor =
        rows[focusNeighborIndex(rowIndex, rows.length)];
      const target = [neighbor, $("btn-drawer"), $("msg-input")]
        .find((el) => el && elementVisibleForFocus(el));
      if (target) target.focus({ preventScroll: true });
    }
  }
  toast(`Conversa com ${nick} fechada neste aparelho. Ela volta se chegar mensagem nova ou você abrir a DM de novo.`);
}

// ---------------------------------------------------------------------------
// Chat
// ---------------------------------------------------------------------------
const REACTION_EMOJIS = ["👍", "❤️", "😂", "😮", "😢", "🔥"];

const timeFmt = new Intl.DateTimeFormat("pt-BR",
  { hour: "2-digit", minute: "2-digit" });
const dateFmt = new Intl.DateTimeFormat("pt-BR");
const dateLongFmt = new Intl.DateTimeFormat("pt-BR",
  { day: "numeric", month: "long", year: "numeric" });
const formatTimeCache = new Map(); // minuto -> "HH:MM"
function formatTime(ts) {
  if (!Number.isFinite(Number(ts)) || Number(ts) <= 0) return "--:--";
  const minute = Math.floor(Number(ts) / 60000);
  let hm = formatTimeCache.get(minute);
  if (hm === undefined) {
    hm = timeFmt.format(new Date(ts));
    if (formatTimeCache.size > 2000) formatTimeCache.clear();
    formatTimeCache.set(minute, hm);
  }
  return hm; // 2.9.0: hora curta; a data vai no divisor
}
function formatTimeFull(ts) {
  if (!Number.isFinite(Number(ts)) || Number(ts) <= 0) return "data desconhecida";
  return `${dateFmt.format(new Date(ts))} às ${formatTime(ts)}`;
}
function dateDividerHtml(ts) {
  const kind = dateDividerKind(ts, Date.now());
  const label = kind === "hoje" ? "Hoje"
    : kind === "ontem" ? "Ontem"
    : kind === "invalida" ? "Data desconhecida"
    : dateLongFmt.format(new Date(ts));
  return `<div class="date-divider" role="separator" aria-label="${escapeHtml(label)}"><span>${escapeHtml(label)}</span></div>`;
}
function unreadDividerHtml() {
  return `<div class="date-divider unread-divider" role="separator" aria-label="Mensagens novas"><span class="novo-badge">NOVO</span><span>Mensagens novas</span></div>`;
}

// Item 14: apelidos conhecidos com espaço (online, conhecidos do
// welcome, DMs recentes, eu) p/ o destaque da menção casar o nome
// inteiro. Só os com espaço: o resto a regex já cobre.
function spacedMentionNames() {
  const names = [state.name, state.dmCurrent,
    ...(state.users || []).map((u) => u && u.name),
    ...(state.knownMembers || []).map((m) => m && m.name),
    ...(state.dmSummaries || []).map((s) => s && s.nick)];
  return [...new Set(names.filter((n) =>
    typeof n === "string" && n.trim().includes(" ")))];
}
// pos-2.22.0 (38): formatContent e pura; o mesmo texto (re-render
// da conversa, bio, regras) nao e reformatado. LRU simples c/ teto.
const renderContentCache = new Map();
function renderContent(content) {
  const text = String(content ?? "");
  // item 14: o destaque depende dos apelidos com espaço conhecidos
  // agora — eles entram na chave, senão o cache devolvia o destaque
  // cortado de antes de a pessoa ser conhecida
  const names = text.includes("@") ? spacedMentionNames() : [];
  const key = names.length
    ? names.join("\n").length + ":" + names.join("\n") + "\0" + text
    : text;
  const hit = renderContentCache.get(key);
  if (hit !== undefined) {
    renderContentCache.delete(key);
    renderContentCache.set(key, hit); // LRU: recente fica
    return hit;
  }
  // formatação estilo Discord com escape total do HTML do usuário
  // (ver formatContent na lógica pura; testado contra XSS)
  const html = formatContent(content, 0, null, names);
  if (key.length <= 4000) {
    renderContentCache.set(key, html);
    while (renderContentCache.size > 600)
      renderContentCache.delete(renderContentCache.keys().next().value);
  }
  return html;
}
// 2.20.0 (16): revelar spoiler também fora da mensagem (regras/bio):
// clique/Enter revela e só então o texto sai do aria-hidden.
// Auditoria pós-2.32.0 (32): revelado RECOLHE no mesmo gesto
// (aria-expanded volta a false e o texto volta ao aria-hidden) —
// antes era só ida. Sem aria-label no revelado: o nome acessível é
// o próprio conteúdo; o title avisa que clicar oculta de novo.
function revealSpoilerEl(sp) {
  if (!sp) return;
  sp.classList.add("revealed");
  sp.setAttribute("aria-expanded", "true");
  sp.removeAttribute("aria-label");
  sp.setAttribute("title", "Spoiler — clique para ocultar");
  sp.querySelector(".md-spoiler-text")?.removeAttribute("aria-hidden");
}
function unrevealSpoilerEl(sp) {
  if (!sp) return;
  sp.classList.remove("revealed");
  sp.setAttribute("aria-expanded", "false");
  sp.setAttribute("aria-label", "Spoiler — ativar para revelar");
  sp.setAttribute("title", "Spoiler — clique para revelar");
  sp.querySelector(".md-spoiler-text")?.setAttribute("aria-hidden", "true");
}
// Devolve true se ficou revelado. Seleção de texto em andamento
// dentro do spoiler não alterna (arrastar p/ copiar não oculta).
function toggleSpoilerEl(sp) {
  if (!sp) return false;
  const sel = typeof window !== "undefined" && window.getSelection
    ? window.getSelection() : null;
  if (sel && !sel.isCollapsed && sel.anchorNode &&
      sp.contains(sel.anchorNode))
    return sp.classList.contains("revealed");
  if (sp.classList.contains("revealed")) {
    unrevealSpoilerEl(sp);
    return false;
  }
  revealSpoilerEl(sp);
  return true;
}
function wireSpoilers(root) {
  if (!root) return;
  root.querySelectorAll("[data-spoiler]").forEach((sp) => {
    sp.tabIndex = 0;
    sp.addEventListener("click", () => toggleSpoilerEl(sp));
  });
}

// Dimensões de imagem já vistas neste aparelho: re-render reserva o
// espaço exato (aspect-ratio) e a rolagem não pula. Sem dimensão
// conhecida, o CSS reserva uma caixa 4/3 com teto — ao carregar, a
// dimensão fica guardada p/ as próximas vezes (sem redimensionar a
// caixa atual, que é o que faria a leitura pular).
const attachmentDims = new Map();
try {
  const saved = JSON.parse(fstStorage.getItem("fst-att-dims-v1") || "{}");
  for (const [k, v] of Object.entries(saved)) {
    if (attachmentDims.size >= 200) break; // Etapa B (78): teto já na carga
    if (Array.isArray(v) && v[0] > 0 && v[1] > 0) attachmentDims.set(k, v);
  }
} catch { /* sem cache: caixa reservada padrão do CSS */ }
function rememberAttachmentDims(key, w, h) {
  if (!key || !(w > 0) || !(h > 0)) return;
  if (attachmentDims.get(key)?.join("x") === `${w}x${h}`) return;
  attachmentDims.set(key, [w, h]);
  while (attachmentDims.size > 200)
    attachmentDims.delete(attachmentDims.keys().next().value);
  try {
    fstStorage.setItem("fst-att-dims-v1",
      JSON.stringify(Object.fromEntries(attachmentDims)));
  } catch { /* cache é só conforto de rolagem */ }
}
function attachmentHtml(a) {
  if (!a) return "";
  // 34: esquema nao seguro nunca vira href/src — anexo estranho
  // aparece como cartao sem link, nao como javascript: clicavel
  const safe = safeMediaUrl(a.url, a.kind === "image" ? "image" : "file");
  const url = escapeHtml(safe);
  const name = escapeHtml(a.name);
  if (a.kind === "image" && safe) {
    const dims = attachmentDims.get(a.id || a.url);
    const sizeAttrs = dims
      ? ` width="${dims[0]}" height="${dims[1]}" style="aspect-ratio:${dims[0]} / ${dims[1]};width:min(420px,100%,${dims[0]}px)"`
      : "";
    const animated = isAnimatedImageName(a.name) || isAnimatedImageName(safe);
    return `<div class="msg-attachment"><img class="att-img" src="${url}" alt="${name}" title="${name} (${formatBytes(a.size)}) — clique para ampliar" data-lightbox="${url}" data-att-key="${escapeHtml(a.id || a.url)}"${animated ? ` data-animated-src="${url}"` : ""} loading="lazy" tabindex="-1" role="button" aria-label="Ampliar imagem ${name}" decoding="async" referrerpolicy="no-referrer"${sizeAttrs}></div>`;
  }
  const mime = String(a.mime || ""); // Etapa B (77): sem mime não lança
  const icon = mime === "application/pdf" ? "📕"
    : mime === "application/zip" ? "🗜️"
    : mime.startsWith("audio/") ? "🎵"
    : mime.startsWith("video/") ? "🎬" : "📄";
  const inner = `
    <span class="att-icon">${icon}</span>
    <span><span class="att-name" title="${name}">${name}</span><br><span class="att-size">${formatBytes(a.size)}</span></span>
    <span class="att-dl" title="Baixar">⬇️</span>`;
  return safe
    ? `<div class="msg-attachment"><a class="att-card" href="${url}" download="${name}">${inner}</a></div>`
    : `<div class="msg-attachment"><span class="att-card" aria-label="Anexo ${name} (link indisponível)">${inner}</span></div>`;
}
function reactionLabel(emoji) {
  return emoji === "fst-logo"
    ? `<img src="logo.png" alt="FST" title="FST" decoding="async">`
    : escapeHtml(emoji);
}
function reactionEmojiName(emoji) {
  return emoji === "fst-logo" ? "o logo do FST" : emoji;
}
// Item 13: emojis com que EU já reagi nesta mensagem (inclui o
// otimista ainda sem eco do servidor) — é o estado do aria-pressed
// dos botões de reagir (chip, barra de hover e folha do toque).
function myReactionEmojis(m) {
  const mine = new Set();
  for (const r of (m && m.reactions) || [])
    if ((r.users || []).includes(myUserId)) mine.add(r.emoji);
  for (const [key, pending] of pendingReactions) {
    const [mid, emoji] = key.split("\n");
    if (m && mid === m.id) {
      if (pending.wantMine) mine.add(emoji);
      else mine.delete(emoji);
    }
  }
  return mine;
}

// --- folha de ações da mensagem no toque (2.10.0 item 8) ---
// No celular/toque: um ⋯ discreto (ou segurar a mensagem) abre esta
// folha de baixo para cima, com alvos grandes — nada de 11 botõezinhos
// flutuando sobre o texto. No desktop o hover continua como sempre.
let msgSheetReturnFocus = null;
function closeMsgSheet() {
  const wrap = $("msg-sheet-wrap");
  if (!wrap || wrap.classList.contains("hidden")) return;
  wrap.classList.add("hidden");
  if (msgSheetReturnFocus && document.contains(msgSheetReturnFocus))
    msgSheetReturnFocus.focus();
  msgSheetReturnFocus = null;
}
async function copyMessageText(text) {
  try {
    await navigator.clipboard.writeText(text);
    toast("Texto copiado.");
    return;
  } catch {}
  const ta = document.createElement("textarea");
  ta.value = text;
  ta.style.position = "fixed"; ta.style.opacity = "0";
  document.body.appendChild(ta);
  ta.select();
  try {
    if (document.execCommand("copy")) toast("Texto copiado.");
    else toast("Não consegui copiar neste aparelho.");
  } catch { toast("Não consegui copiar neste aparelho."); }
  ta.remove();
}
function openMsgSheet(m, ctx) {
  closeDrawerForOverlay("sheet");
  const wrap = $("msg-sheet-wrap");
  if (!wrap) return;
  msgSheetReturnFocus = ctx.returnFocus || null;
  const author = messageAuthorName(m);
  const preview = cutText(spoilerSafeText(m.content ||
    (m.attachment ? "[anexo]" : "")).replace(/\s+/g, " "), 90); // (4)
  $("msg-sheet-head").innerHTML =
    `<b>${escapeHtml(author)}</b>${preview ? " · " + escapeHtml(preview) : ""}`;
  const reactRow = $("msg-sheet-reactions");
  const myReacts = myReactionEmojis(m); // item 13: aria-pressed
  reactRow.innerHTML = REACTION_EMOJIS.map((e) =>
    `<button type="button" data-sheet-react="${e}" aria-label="Reagir com ${e}" aria-pressed="${myReacts.has(e)}">${e}</button>`).join("") +
    `<button type="button" data-sheet-react="fst-logo" aria-label="Reagir com o logo do FST" aria-pressed="${myReacts.has("fst-logo")}"><img src="logo.png" alt="FST"></button>` +
    `<button type="button" data-sheet-react-more aria-label="Reagir com outro emoji">${icon("smile")}</button>`;
  reactRow.querySelectorAll("[data-sheet-react]").forEach((btn) =>
    btn.addEventListener("click", () => {
      closeMsgSheet();
      sendReaction(currentMessageVersion(m), btn.dataset.sheetReact);
    }));
  reactRow.querySelector("[data-sheet-react-more]").addEventListener("click", (e) => {
    closeMsgSheet();
    openEmojiPanel(e.clientX, e.clientY, Object.assign(
      (emoji) => sendReaction(currentMessageVersion(m), emoji),
      { reaction: true }));
  });
  const labels = {
    reply: [icon("reply"), "Responder"],
    pin: [icon("pin"), "Fixar mensagem"],
    unpin: [icon("pin"), "Desafixar mensagem"],
    copy: [icon("copy"), "Copiar texto"],
    edit: [icon("edit"), "Editar mensagem"],
    delete: [icon("trash"), ctx.mine ? "Apagar mensagem" : "Apagar mensagem (moderação)"],
  };
  const actions = messageSheetActions({
    mine: ctx.mine, canDelete: ctx.canDelete, canPin: ctx.canPin,
    isPinned: ctx.isPinned, hasContent: !!String(m.content || "").trim(),
  });
  const box = $("msg-sheet-actions");
  box.innerHTML = actions.map((a) =>
    `<button type="button" class="msg-sheet-action${a === "delete" ? " danger" : ""}" data-sheet-action="${a}">${labels[a][0]}<span>${labels[a][1]}</span></button>`).join("");
  box.querySelectorAll("[data-sheet-action]").forEach((btn) =>
    btn.addEventListener("click", () => {
      const act = btn.dataset.sheetAction;
      const cur = currentMessageVersion(m);
      closeMsgSheet();
      if (act === "reply") setReply(cur);
      else if (act === "pin" || act === "unpin") ctx.togglePin();
      else if (act === "copy") copyMessageText(cur.content || "");
      else if (act === "edit") {
        const el = $("messages").querySelector(
          `.msg[data-message-id="${CSS.escape(cur.id)}"]`);
        const openBox = el && el.querySelector(".msg-edit-box textarea");
        if (openBox) openBox.focus(); // já editando: não perde o rascunho
        else if (el) startEditMessage(el, cur);
      } else if (act === "delete") ctx.deleteMessage();
    }));
  wrap.classList.remove("hidden");
  const first = wrap.querySelector(".msg-sheet-action, [data-sheet-react]");
  if (first) first.focus();
}


// Auditoria pos-2.22.0 (10): a barra de acoes de cada mensagem
// nascia oculta com ~11 botoes e ~20 listeners por mensagem (300 no
// DOM). Agora ela so e montada no hover/foco daquela mensagem e os
// eventos sao delegados uma vez so no #messages. O visual (hover/
// focus-within, folha no toque, Assistir etc.) nao muda.
const msgElSource = new WeakMap(); // div -> mensagem (fallback)
// pós-2.23.0 (4): assinatura do que o nó da mensagem mostra. Nó
// com a mesma assinatura é reaproveitado no re-render (foco,
// seleção de texto, GIF/imagem e editor sobrevivem a evento
// alheio); mudou qualquer coisa visível, o nó é refeito.
const msgElSignature = new WeakMap(); // div -> assinatura
function messageElSignature(m, grouped, pinned) {
  const author = messageAuthorName(m);
  const role = m.system ? null : roleForName(author);
  const pending = [];
  for (const [key, entry] of pendingReactions) {
    const [mid, emoji] = key.split("\n");
    if (mid === m.id) pending.push([emoji, !!entry.wantMine]);
  }
  try {
    return JSON.stringify([
      m.id, m.content || "", !!m.edited, m.timestamp || 0,
      author, messageAuthorId(m), !!m.system,
      m.reply_to || null, m.attachment || null,
      m.link_preview || null, m.reactions || [], pending,
      !!grouped, !!pinned, messageCallKind(m, state.name, myUserId, myRoleId()),
      avatarUrlFor(author), isOwnerName(author),
      role ? [role.name, readableRoleColor(role.color),
        (role.permissions || []).length > 0] : null,
      m.system ? (state.server && state.server.icon) || "" : "",
      myUserId, state.name || "",
      // item 14: apelido com espaço que vira conhecido depois
      // redesenha a mensagem p/ destacar o nome inteiro
      m.content && m.content.includes("@")
        ? spacedMentionNames().join("\n") : "",
    ]);
  } catch { return null; } // sem assinatura: sempre refaz
}
function msgContext(div) {
  const stored = msgElSource.get(div);
  const m = stored ? currentMessageVersion(stored) : null;
  if (!m) return null;
  const isDm = isDmMessage(m);
  const otherNick = isDm ? dmOtherNick(m, state.name) : null;
  const mine = messageAuthorId(m) === myUserId;
  const canDelete = mine || (!isDm && can("delete_messages"));
  const canPin = isDm || can("pin_messages") ||
    !anyRoleHasPerm(state.roles, "pin_messages");
  const isPinned = isDm
    ? dmPinsFor(otherNick).includes(m.id)
    : (state.pins[m.channel_id] || []).includes(m.id);
  const togglePin = () => {
    const pinnedNow = isDm
      ? dmPinsFor(otherNick).includes(m.id)
      : (state.pins[m.channel_id] || []).includes(m.id);
    const sent = isDm
      ? send({ event: pinnedNow ? "dm_unpin_message" : "dm_pin_message",
               to: otherNick, message_id: m.id })
      : send({ event: pinnedNow ? "unpin_message" : "pin_message",
               channel_id: m.channel_id, message_id: m.id });
    if (!sent) toast("Sem conexão — não deu para fixar/desafixar agora.");
  };
  const deleteMessage = async () => {
    if (!await askConfirm("Apagar esta mensagem para todo mundo?")) return;
    const sent = isDm
      ? send({ event: "dm_delete_message", to: otherNick, message_id: m.id })
      : send({ event: "delete_message", channel_id: m.channel_id, message_id: m.id });
    if (!sent) toast("Sem conexão — a mensagem não foi apagada.");
  };
  return { m, isDm, otherNick, mine, canDelete, canPin, isPinned,
           togglePin, deleteMessage };
}
function ensureMsgActions(div) {
  if (!div || div.dataset.actionsBuilt) return;
  const bar = div.querySelector(":scope > .msg-actions");
  const ctx = msgContext(div);
  if (!bar || !ctx) return;
  div.dataset.actionsBuilt = "1";
  const myReacts = myReactionEmojis(ctx.m); // item 13: aria-pressed
  bar.innerHTML = `
      <button data-reply tabindex="-1" title="Responder" aria-label="Responder">${icon("reply")}</button>
      ${ctx.canPin ? `<button data-pin tabindex="-1" class="${ctx.isPinned ? "pinned" : ""}" title="${ctx.isPinned ? "Desafixar" : "Fixar"} mensagem" aria-label="${ctx.isPinned ? "Desafixar" : "Fixar"} mensagem">${icon("pin")}</button>` : ""}
      ${REACTION_EMOJIS.map((e) => `<button data-react="${e}" tabindex="-1" title="Reagir com ${e}" aria-label="Reagir com ${e}" aria-pressed="${myReacts.has(e)}">${e}</button>`).join("")}
      <button data-react-logo tabindex="-1" title="Reagir com o logo do FST" aria-label="Reagir com o logo do FST" aria-pressed="${myReacts.has("fst-logo")}"><img src="logo.png" alt="FST" decoding="async"></button>
      <button data-react-more tabindex="-1" title="Reagir com outro emoji" aria-label="Reagir com outro emoji">${icon("smile")}</button>
      ${ctx.mine ? `<button data-edit tabindex="-1" title="Editar" aria-label="Editar mensagem">${icon("edit")}</button>` : ""}
      ${ctx.canDelete ? `<button data-delete tabindex="-1" title="${ctx.mine ? "Apagar" : "Apagar (moderação)"}" aria-label="${ctx.mine ? "Apagar mensagem" : "Apagar mensagem (moderação)"}">${icon("trash")}</button>` : ""}`;
}
let msgPressTimer = null, msgPressStart = null, longPressedMsg = null;
let reactionPressTimer = null, longPressedReaction = null;
function wireMessagesDelegation() {
  const wrap = $("messages");
  if (!wrap || wrap.dataset.msgDelegated) return;
  wrap.dataset.msgDelegated = "1";
  const msgOf = (e) => e.target.closest && e.target.closest(".msg");
  // hover/foco montam a barra antes da pintura daquele frame
  wrap.addEventListener("pointerover", (e) => {
    const div = msgOf(e);
    if (div) ensureMsgActions(div);
  }, { passive: true });
  wrap.addEventListener("focusin", (e) => {
    const div = msgOf(e);
    if (div) ensureMsgActions(div);
  });
  wrap.addEventListener("click", (e) => {
    if (longPressedMsg) { // foi segurar p/ folha, nao clique
      longPressedMsg = null;
      e.preventDefault(); e.stopPropagation();
      return;
    }
    const div = msgOf(e);
    if (!div) return;
    const closest = (sel) => e.target.closest && e.target.closest(sel);
    let el;
    if ((el = closest("[data-spoiler]"))) {
      const spoilers = [...div.querySelectorAll("[data-spoiler]")];
      const ctx = msgContext(div);
      // (32) alterna: recolher também sai do conjunto de revelados,
      // senão o próximo render revelava de novo sozinho
      const revealed = toggleSpoilerEl(el);
      if (ctx) {
        const key = spoilerKey(
          ctx.m.id, spoilers.indexOf(el), el.textContent);
        if (revealed) {
          revealedSpoilers.add(key);
          while (revealedSpoilers.size > 500)
            revealedSpoilers.delete(revealedSpoilers.values().next().value);
        } else revealedSpoilers.delete(key);
      }
      return;
    }
    if ((el = closest("[data-lightbox]"))) {
      openLightbox(el.dataset.lightbox, el.alt);
      return;
    }
    const ctx = msgContext(div);
    if (!ctx) return;
    const { m } = ctx;
    if ((el = closest("[data-reaction]"))) {
      if (longPressedReaction === el) {
        longPressedReaction = null;
        e.preventDefault(); e.stopPropagation();
        return;
      }
      sendReaction(m, el.dataset.reaction);
    } else if (closest("[data-msg-dots]")) {
      e.stopPropagation();
      openMsgSheet(m, { ...ctx, returnFocus: closest("[data-msg-dots]") });
    } else if (closest("[data-reply]")) setReply(m);
    else if (closest("[data-pin]")) ctx.togglePin();
    else if ((el = closest("[data-react]")))
      sendReaction(m, el.dataset.react);
    else if (closest("[data-react-logo]")) sendReaction(m, "fst-logo");
    else if (closest("[data-react-more]"))
      openEmojiPanel(e.clientX, e.clientY, Object.assign(
        (emoji) => sendReaction(m, emoji), { reaction: true }));
    else if (closest("[data-edit]")) startEditMessage(div, m);
    else if (closest("[data-delete]")) ctx.deleteMessage();
    else if (closest("[data-reply-target]")) {
      if (ctx.isDm) jumpToDmMessage(ctx.otherNick, m.reply_to.id);
      else jumpToMessage(m.channel_id, m.reply_to.id);
    } else if ((el = closest("[data-profile-author]")))
      openProfileCard(el.dataset.profileAuthor);
  }, true);
  wrap.addEventListener("keydown", (e) => {
    const el = e.target.closest && e.target.closest("[data-lightbox]");
    if (el && (e.key === "Enter" || e.key === " ")) {
      e.preventDefault();
      openLightbox(el.dataset.lightbox, el.alt);
    }
  });
  // chip de reacao: segurar 500ms mostra quem reagiu, sem alternar
  wrap.addEventListener("pointerdown", (e) => {
    const chip = e.target.closest && e.target.closest("[data-reaction]");
    if (chip) {
      longPressedReaction = null;
      clearTimeout(reactionPressTimer);
      reactionPressTimer = setTimeout(() => {
        longPressedReaction = chip;
        toast(`Quem reagiu com ${reactionEmojiName(chip.dataset.reaction)}: ${chip.dataset.who}`, 6000);
      }, 500);
      return;
    }
    // toque: segurar a mensagem abre a folha de acoes
    if (e.pointerType === "mouse") return; // desktop: hover de sempre
    const div = msgOf(e);
    if (!div) return;
    if (e.target.closest("button, a, input, textarea, select, [data-spoiler], .reply-quote, [data-lightbox]")) return;
    longPressedMsg = null;
    msgPressStart = { x: e.clientX, y: e.clientY };
    clearTimeout(msgPressTimer);
    msgPressTimer = setTimeout(() => {
      const ctx = msgContext(div);
      if (!ctx) return;
      longPressedMsg = div;
      openMsgSheet(ctx.m, { ...ctx,
        returnFocus: div.querySelector("[data-msg-dots]") });
    }, 500);
  });
  wrap.addEventListener("pointermove", (e) => {
    if (msgPressStart &&
        Math.hypot(e.clientX - msgPressStart.x,
                   e.clientY - msgPressStart.y) > 10)
      clearTimeout(msgPressTimer); // rolou a conversa: nao e segurar
  }, { passive: true });
  const clearPress = () => {
    clearTimeout(msgPressTimer);
    clearTimeout(reactionPressTimer);
  };
  wrap.addEventListener("pointerup", clearPress);
  wrap.addEventListener("pointercancel", clearPress);
  wrap.addEventListener("pointerout", (e) => {
    const div = msgOf(e);
    if (div && !(e.relatedTarget && div.contains(e.relatedTarget)))
      clearPress();
  });
  wrap.addEventListener("contextmenu", (e) => {
    const chip = e.target.closest && e.target.closest("[data-reaction]");
    if (chip) {
      e.preventDefault();
      clearTimeout(reactionPressTimer);
      toast(`Quem reagiu com ${reactionEmojiName(chip.dataset.reaction)}: ${chip.dataset.who}`, 6000);
      return;
    }
    if (msgOf(e) && window.matchMedia("(hover: none)").matches)
      e.preventDefault();
  });
  // imagem de anexo/previa: load/error nao borbulham, mas capturam
  wrap.addEventListener("load", (e) => {
    const img = e.target;
    if (!img.classList) return;
    if (img.classList.contains("att-img"))
      rememberAttachmentDims(img.dataset.attKey,
        img.naturalWidth, img.naturalHeight);
    if ((img.classList.contains("att-img") ||
         img.classList.contains("link-preview-img")) &&
        isNearBottom(wrap))
      scrollMessages(); // carregou estando no fim: continua no fim
  }, true);
  wrap.addEventListener("error", (e) => {
    const img = e.target;
    if (img.classList && img.classList.contains("link-preview-img")) {
      // imagem quebrada mantem a caixa reservada (nao pula a rolagem)
      img.style.visibility = "hidden";
      img.setAttribute("aria-hidden", "true");
    }
  }, true);
}

function messageEl(m, opts = {}) {
  const isDm = isDmMessage(m); // DM tem from/to, sem channel_id
  const otherNick = isDm ? dmOtherNick(m, state.name) : null;
  const author = messageAuthorName(m);
  const authorId = messageAuthorId(m);
  const mine = authorId === myUserId;
  // @apelido, resposta, @todos ou @meu-cargo destacam igual (26/48)
  const callKind = messageCallKind(m, state.name, myUserId, myRoleId());
  const mentioned = !!callKind;
  const div = document.createElement("div");
  const grouped = !!opts.grouped && !m.system;
  div.className = "msg" + (mentioned ? " mentioned" : "") +
    (callKind === "reply" ? " replied-to-me" : "") +
    (m.system ? " system-msg" : "") + (grouped ? " grouped" : "");
  div.dataset.messageId = m.id;
  // item 14: uma mensagem por vez na ordem do Tab (roving); as ações
  // dela entram no Tab quando ela está focada, não as 11 de todas
  div.tabIndex = -1;
  // item 27: focável com aria-label precisa de papel — sem ele o
  // leitor anunciava um genérico. Mensagem é um article (conteúdo
  // próprio dentro do log), e o aria-label resume autor/hora/texto.
  div.setAttribute("role", "article");
  let shownReactions = m.reactions || [];
  for (const [key, pending] of pendingReactions.size ? pendingReactions : []) {
    const [mid, emoji] = key.split("\n");
    if (mid === m.id)
      shownReactions = optimisticReactions(
        shownReactions, emoji, myUserId, pending.wantMine, state.name);
  }
  const reactions = shownReactions.map((r) => {
    const pending = pendingReactions.has(reactionPendingKey(m.id, r.emoji));
    const who = reactionWhoLabel(r);
    const label = `Reagir com ${reactionEmojiName(r.emoji)}: ` +
      `${r.users.length} reação(ões). Quem reagiu: ${who}` +
      (pending ? " (enviando…)" : "");
    // item 13: alterna a minha reação — estado vai no aria-pressed
    // (antes só a cor/borda dizia que eu já tinha reagido)
    return `<button tabindex="-1" class="reaction ${r.users.includes(myUserId) ? "mine" : ""} ${pending ? "pending" : ""}" data-reaction="${escapeHtml(r.emoji)}" data-who="${escapeHtml(who)}" title="${escapeHtml(label)}" aria-label="${escapeHtml(label)}" aria-pressed="${r.users.includes(myUserId)}">${reactionLabel(r.emoji)} ${r.users.length}</button>`;
  }).join("");
  // Etapa B (77): conjunto de fixadas montado 1x por render (opts),
  // não varredura da lista a cada mensagem
  const isPinned = opts.pinnedIds
    ? opts.pinnedIds.has(m.id)
    : isDm
    ? dmPinsFor(otherNick).includes(m.id)
    : (state.pins[m.channel_id] || []).includes(m.id);
  // pós-2.28.0 (8): rótulo seguro (spoiler oculto, anexo/reação)
  div.setAttribute("aria-label",
    messageAriaLabel(m, author, shownReactions, { pinned: isPinned }));
  const quote = m.reply_to
    ? `<div class="reply-quote" data-reply-target="${escapeHtml(m.reply_to.id)}" tabindex="-1" role="button" aria-label="Ir até a mensagem original de ${escapeHtml(m.reply_to.author)}" title="Ir até a mensagem original — @${escapeHtml(m.reply_to.author)}: ${escapeHtml(spoilerSafeText(m.reply_to.content))}">↩ <b>@${escapeHtml(m.reply_to.author)}</b> ${escapeHtml(spoilerSafeText(m.reply_to.content))}</div>`
    : "";
  // DM completa (2.7.0): mesmas ações do canal; apagar/editar só a
  // própria, fixar qualquer um dos dois (o servidor confere tudo) —
  // permissões da barra/folha são calculadas em msgContext, na hora.
  // Etapa A (14): sem cargo, nada de cor inline por nome (hsl 45%
  // chegava a 1,37:1); quem manda e o CSS (.plain-name/.msg-author
  // em --text-strong). Com cargo, a cor vai na variavel --role-color.
  const authorRole = m.system ? null : roleForName(author);
  const authorColor = authorRole && validRoleColor(authorRole.color)
    ? readableRoleColor(authorRole.color) : null;
  const jumbo = !m.attachment && isJumboEmoji(m.content);
  div.innerHTML = `
    ${grouped
      ? `<span class="msg-grouped-time" title="${formatTimeFull(m.timestamp)}">${formatTime(m.timestamp)}</span>`
      : m.system
      ? `<div class="avatar"><img src="${escapeHtml(safeMediaUrl(state.server.icon, "image") || "logo.png")}" alt="" decoding="async" loading="lazy" referrerpolicy="no-referrer" data-img-fallback-src="logo.png"></div>`
      : avatarHtml(author)}
    <div class="msg-body">
      ${quote}
      ${grouped ? "" : `<div class="msg-head"><span class="msg-author"${authorColor ? ` data-role-color-src="${escapeHtml(authorRole.color)}" style="--role-color:${authorColor}"` : ""}>${m.system ? escapeHtml(author) : nameHtml(author, isOwnerName(author))}</span>${m.system ? ' <span class="role-badge system-badge" title="Mensagem automática do servidor">sistema</span>' : ""}
      <span class="msg-time" title="${formatTimeFull(m.timestamp)}">${formatTime(m.timestamp)}</span>${isPinned ? `<span class="msg-pin-mark" title="Mensagem fixada">${icon("pin","ic-inline")}</span>` : ""}</div>`}
      ${m.content ? `<div class="msg-content${jumbo ? " jumbo" : ""}">${renderContent(m.content)}${m.edited ? ' <span class="msg-edited">(editado)</span>' : ""}</div>` : ""}
      ${linkPreviewCardHtml(m.link_preview)}
      ${attachmentHtml(m.attachment)}
      ${reactions ? `<div class="reactions">${reactions}</div>` : ""}
    </div>
    <button type="button" class="msg-dots" data-msg-dots tabindex="-1" aria-label="Ações da mensagem" aria-haspopup="dialog">${icon("dots")}</button>
    <div class="msg-actions"></div>`;
  msgElSource.set(div, m);
  msgElSignature.set(div, messageElSignature(m, grouped, isPinned));
  wireMessagesDelegation();
  // 32: link fora do Tab (centenas de paradas era o defeito);
  // spoiler ja nasce tabindex=-1 no formatContent
  if ((m.content && (m.content.includes("http") ||
        m.content.includes("||"))) || m.attachment || m.link_preview)
    div.querySelectorAll("a[href], [data-spoiler]")
      .forEach((el) => { el.tabIndex = -1; });
  if (m.attachment && m.attachment.kind === "image") {
    const img = div.querySelector("[data-lightbox]");
    if (img && img.complete && img.naturalWidth)
      rememberAttachmentDims(img.dataset.attKey,
        img.naturalWidth, img.naturalHeight);
  }
  if (m.content && m.content.includes("||"))
    div.querySelectorAll("[data-spoiler]").forEach((sp, index) => {
      if (revealedSpoilers.has(spoilerKey(m.id, index, sp.textContent)))
        revealSpoilerEl(sp);
    });
  // clicar no nome/avatar abre o cartao de perfil (delegado;
  // nao nas mensagens do sistema)
  if (!m.system) {
    const head = div.querySelector(".msg-author");
    const av = div.querySelector(":scope > .avatar");
    for (const el of [head, av]) {
      if (!el) continue;
      el.classList.add("clickable-profile");
      el.dataset.profileAuthor = author;
      el.title = "Ver perfil de " + author;
      el.tabIndex = -1; // 32: roving — so a msg atual entra no Tab
      el.setAttribute("role", "button");
      el.setAttribute("aria-label", "Ver perfil de " + author);
      el.setAttribute("aria-haspopup", "dialog");
    }
  }
  return div;
}

// Editor aberto sobrevive a re-render (2.7.0): captura texto, seleção
// e foco; restaura se a mensagem continua na lista. Eco do meu
// próprio salvar (conteúdo novo == o que eu digitei) fecha o editor.
function captureOpenEditor() {
  const ta = document.querySelector("#messages .msg-edit-box textarea");
  if (!ta) return null;
  const msgEl = ta.closest(".msg");
  if (!msgEl) return null;
  return {
    messageId: msgEl.dataset.messageId,
    value: ta.value,
    saving: msgEl.dataset.editSaving === "1",
    original: msgEl.dataset.editOriginal ?? null,
    selectionStart: ta.selectionStart,
    selectionEnd: ta.selectionEnd,
    focused: document.activeElement === ta,
  };
}
function restoreOpenEditor(cap, list) {
  if (!cap) return;
  const m = (list || []).find((x) => x.id === cap.messageId);
  if (!m) return; // mensagem sumiu da lista: editor fecha com ela
  if (cap.original !== null && m.content !== cap.original &&
      cap.value.trim() === m.content)
    return; // o servidor refletiu o meu salvar: editor cumpriu o papel
  const el = $("messages")
    .querySelector(`.msg[data-message-id="${CSS.escape(m.id)}"]`);
  if (el) startEditMessage(el, m, cap);
}
function currentMessageVersion(m) {
  const list = isDmMessage(m)
    ? (state.dms[dmListKey(dmOtherNick(m, state.name))] || [])
    : (state.messages[m.channel_id] || []);
  return list.find((x) => x.id === m.id) || m;
}
// Item 57: editor aberto atual, p/ destravar em recusa/desconexão.
// Salvar trava só até o servidor refletir, recusar, a conexão cair ou
// o prazo vencer — nunca para sempre com o texto preso.
let openEditor = null; // {messageId, unlock}
function unlockOpenEditor(messageId, note) {
  if (!openEditor) return;
  if (messageId && openEditor.messageId !== messageId) return;
  openEditor.unlock(note);
}
function startEditMessage(div, m, restore = null) {
  const body = div.querySelector(".msg-body");
  if (!body) return;
  const initial = restore ? restore.value : (m.content || "");
  const lines = String(initial).split("\n").length;
  div.dataset.editOriginal = m.content || "";
  body.innerHTML = `<div class="msg-edit-box">
      <textarea rows="${Math.min(8, Math.max(2, lines))}" tabindex="-1" aria-label="Editar mensagem"></textarea>
      <div class="msg-edit-actions">
        <button class="btn-small" tabindex="-1" data-save>Salvar</button>
        <button class="btn-small" tabindex="-1" data-cancel>Cancelar</button>
      </div>
      <span class="msg-edit-counter hidden"></span>
      <small class="msg-edit-hint">Enter salva · Shift+Enter quebra linha · Esc cancela</small></div>`;
  const input = body.querySelector("textarea");
  const saveBtn = body.querySelector("[data-save]");
  const counter = body.querySelector(".msg-edit-counter");
  input.value = initial; // quebras de linha preservadas, sem achatar
  const resizeEdit = () => {
    input.style.height = "auto";
    input.style.height = Math.min(240, Math.max(44, input.scrollHeight)) + "px";
    const st = composerCharState(input.value);
    counter.textContent = st.show ? st.label : "";
    counter.classList.toggle("hidden", !st.show);
    counter.classList.toggle("over", st.over);
  };
  resizeEdit();
  input.addEventListener("input", resizeEdit);
  if (!restore || restore.focused) {
    input.focus();
    const start = restore && restore.selectionStart != null
      ? Math.min(restore.selectionStart, input.value.length)
      : input.value.length;
    const endPos = restore && restore.selectionEnd != null
      ? Math.min(restore.selectionEnd, input.value.length)
      : input.value.length;
    try { input.setSelectionRange(start, endPos); } catch {}
  }
  let saving = !!(restore && restore.saving);
  let saveTimer = null;
  const setSaving = (on) => {
    saving = on;
    div.dataset.editSaving = on ? "1" : "";
    saveBtn.disabled = on;
    saveBtn.textContent = on ? "Salvando…" : "Salvar";
    clearTimeout(saveTimer);
    if (on) {
      // sem eco nem recusa em 15s (servidor mudo/recusa silenciosa):
      // destrava mantendo o texto, p/ tentar de novo ou cancelar
      saveTimer = setTimeout(() => {
        if (!saving) return;
        setSaving(false);
        toast("O servidor não respondeu à edição — o texto ficou no editor, tente salvar de novo.", 6000);
      }, 15000);
    }
  };
  openEditor = {
    messageId: m.id,
    cancel: () => cancel(),
    unlock: (note) => {
      if (!saving) return;
      setSaving(false);
      if (note) toast(note, 6000);
      input.focus();
    },
  };
  if (saving) setSaving(true);
  let saveConfirming = false;
  const save = async () => {
    if (saving || saveConfirming) return; // clique duplo não salva 2x
    saveConfirming = true;
    try { await saveInner(); } finally { saveConfirming = false; }
  };
  const saveInner = async () => {
    const content = input.value.trim();
    if (composerCharState(content).over) {
      toast(`Edição com ${messageCharCount(content)} caracteres — o limite é ${MESSAGE_MAX_CHARS}. Nada foi cortado.`, 7000);
      return;
    }
    const editPlan = editSavePlan(content, m.content);
    if (editPlan === "empty") {
      // 58: nao cancela em silencio — editor fica, texto original
      // continua valendo; apagar a mensagem e o botao de apagar
      toast("A edição ficou vazia — nada foi apagado. Escreva algo, ou cancele a edição (para apagar a mensagem, use Apagar).", 7000);
      input.focus();
      return;
    }
    if (editPlan === "save") {
      const payload = isDmMessage(m)
        ? { event: "dm_edit_message", to: dmOtherNick(m, state.name),
            message_id: m.id, content }
        : { event: "edit_message", channel_id: m.channel_id,
            message_id: m.id, content };
      // @todos/@cargo novo na edição confirma igual ao envio (48);
      // recusar mantém o editor aberto com o texto
      if (!isDmMessage(m) &&
          !await confirmMassMentionIfNeeded(content, payload, m)) return;
      setSaving(true);
      const sent = send(payload);
      if (!sent) {
        setSaving(false);
        toast("Sem conexão — a edição ficou aberta, tente de novo ao reconectar.");
      }
      // com envio, o editor fecha quando o servidor refletir
      // (message_updated/dm_message_updated); recusa destrava (57)
    } else {
      clearTimeout(saveTimer);
      if (openEditor && openEditor.messageId === m.id) openEditor = null;
      refreshMessageEl(currentMessageVersion(m), { preserveEditor: false });
    }
  };
  const cancel = () => {
    clearTimeout(saveTimer);
    if (openEditor && openEditor.messageId === m.id) openEditor = null;
    refreshMessageEl(currentMessageVersion(m), { preserveEditor: false });
  };
  saveBtn.addEventListener("click", save);
  body.querySelector("[data-cancel]").addEventListener("click", cancel);
  input.addEventListener("keydown", (e) => {
    if (e.isComposing) return; // IME: Enter confirma a composição
    const action = editKeyAction(e.key, e.shiftKey);
    if (action === "save") { e.preventDefault(); save(); }
    if (action === "cancel") { e.preventDefault(); cancel(); }
    // "newline" (Shift+Enter): comportamento padrão do textarea
  });
  syncMessageRovingTabindex(div); // 32: editor entra no roving da msg
}
// Rolagem preservada (2.7.0): captura fim/âncora antes de mexer no
// DOM e restaura depois — quem lê histórico não é arrastado.
function captureScrollState() {
  const wrap = $("messages");
  if (!wrap) return null;
  const nearBottom = isNearBottom(wrap);
  let anchor = null;
  if (!nearBottom) {
    const wrapTop = wrap.getBoundingClientRect().top;
    for (const el of wrap.querySelectorAll(".msg")) {
      const rect = el.getBoundingClientRect();
      if (rect.bottom > wrapTop) {
        anchor = { id: el.dataset.messageId, delta: rect.top - wrapTop };
        break;
      }
    }
  }
  return { nearBottom, scrollTop: wrap.scrollTop, anchor };
}
function restoreScrollState(cap) {
  const wrap = $("messages");
  if (!wrap) return;
  if (!cap || cap.nearBottom) { scrollMessages(); return; }
  if (cap.anchor) {
    const el = wrap.querySelector(
      `.msg[data-message-id="${CSS.escape(cap.anchor.id)}"]`);
    if (el) {
      const delta = el.getBoundingClientRect().top -
        wrap.getBoundingClientRect().top;
      wrap.scrollTop = anchoredScrollTop(wrap.scrollTop, cap.anchor.delta, delta);
      return;
    }
  }
  wrap.scrollTop = cap.scrollTop;
}
// Troca só o quadro da mensagem (reação/prévia/edição) sem redesenhar
// a conversa inteira, sem perder rolagem, edição aberta (desta ou de
// outra mensagem) nem spoiler já revelado.
function refreshMessageEl(m, opts = {}) {
  const wrap = $("messages");
  const el = wrap.querySelector(`.msg[data-message-id="${CSS.escape(m.id)}"]`);
  if (!el) return false;
  const capEditor = opts.preserveEditor === false ? null : captureOpenEditor();
  const capScroll = captureScrollState();
  const wasCurrent = el.tabIndex === 0 ||
    el.contains(document.activeElement);
  const fresh = messageEl(m, { grouped: el.classList.contains("grouped") });
  el.replaceWith(fresh);
  if (capEditor && capEditor.messageId === m.id)
    restoreOpenEditor(capEditor, [m]);
  restoreScrollState(capScroll);
  syncMessageRovingTabindex(wasCurrent ? fresh : undefined); // 32
  return true;
}
// Reação: feedback imediato do estado pretendido + trava curta por
// mensagem+emoji — clique duplo não alterna duas vezes. A trava solta
// quando o servidor reflete (message_updated/dm_message_updated) ou
// em 4s sem resposta. Vale p/ canal e DM.
function sendReaction(m, emoji) {
  if (!emoji) return;
  const key = reactionPendingKey(m.id, emoji);
  if (pendingReactions.has(key)) return; // já enviando esta reação
  const entry = (m.reactions || []).find((r) => r.emoji === emoji);
  const wantMine = !(entry && entry.users.includes(myUserId));
  const timer = setTimeout(() => {
    pendingReactions.delete(key);
    refreshMessageEl(currentMessageVersion(m)); // volta ao estado do servidor
  }, 4000);
  pendingReactions.set(key, { wantMine, timer });
  refreshMessageEl(m);
  const sent = isDmMessage(m)
    ? send({ event: "dm_reaction", to: dmOtherNick(m, state.name),
             message_id: m.id, emoji })
    : send({ event: "reaction", channel_id: m.channel_id,
             message_id: m.id, emoji });
  if (!sent) {
    clearTimeout(timer);
    pendingReactions.delete(key);
    refreshMessageEl(m);
    toast("Sem conexão — a reação não foi enviada.");
  }
}
function clearPendingReactions(messageId) {
  for (const [key, pending] of [...pendingReactions]) {
    if (key.split("\n")[0] === messageId) {
      clearTimeout(pending.timer);
      pendingReactions.delete(key);
    }
  }
}

// Mensagem nova não arrasta quem lê histórico (2.7.0): botão flutuante
// com contador; trocar de destino ou chegar ao fim zera.
let newMessagesCount = 0;
let lastRenderedDestKey = null;
function updateNewMessagesButton() {
  const btn = $("new-messages-btn");
  if (!btn) return;
  btn.textContent = newMessagesLabel(newMessagesCount);
  btn.classList.toggle("hidden", !newMessagesCount);
}
function clearNewMessages() {
  if (!newMessagesCount) return;
  newMessagesCount = 0;
  updateNewMessagesButton();
}
function scrollMessages() {
  const wrap = $("messages");
  if (wrap) wrap.scrollTop = wrap.scrollHeight;
  clearNewMessages();
}
// 31: janela deslizante do DOM por conversa (teto MESSAGE_DOM_MAX);
// a memoria guarda ate MESSAGE_MEMORY_MAX e rolar p/ cima revela
// as anteriores da memoria, sem pedir historico de novo.
let messageWindow = { destKey: null, start: 0, shown: 0 };
function currentMessageList() {
  return state.dmCurrent
    ? (state.dms[dmListKey(state.dmCurrent)] || [])
    : (state.messages[state.currentChannel] || []);
}
// Auditoria pos-2.22.0 (4): antes cada mensagem nova/foco varria as
// ate 300 mensagens x filhos p/ repor tabindex=-1 que ja nascia assim.
// Agora so a anterior e a atual trocam; filhos nascem -1 (messageEl,
// editor) e setas andam dentro da mensagem atual.
let rovingMsgEl = null;
function syncMessageRovingTabindex(currentEl) {
  const wrap = $("messages");
  if (!wrap) return;
  let current = currentEl && wrap.contains(currentEl) ? currentEl : null;
  if (!current && rovingMsgEl && wrap.contains(rovingMsgEl))
    current = rovingMsgEl;
  if (!current) {
    const ae = document.activeElement;
    current = ae && ae.closest ? ae.closest(".msg") : null;
    if (current && !wrap.contains(current)) current = null;
  }
  if (!current) { // desenho novo: ultima mensagem e a parada do Tab
    let el = wrap.lastElementChild;
    while (el && !el.classList.contains("msg"))
      el = el.previousElementSibling;
    current = el;
  }
  if (!current) { rovingMsgEl = null; return; }
  if (rovingMsgEl && rovingMsgEl !== current &&
      wrap.contains(rovingMsgEl))
    rovingMsgEl.tabIndex = -1;
  current.tabIndex = 0;
  rovingMsgEl = current;
}
function revealOlderMessages() {
  const list = currentMessageList();
  if (!messageWindow.start) return false;
  const plan = messageWindowPlan(list.length,
    messageWindow.start, messageWindow.shown, "older");
  messageWindow = { destKey: draftKey(), start: plan.start, shown: plan.shown };
  renderMessages(false); // ancora de rolagem preserva a leitura
  return true;
}
function revealNewerMessages() {
  const list = currentMessageList();
  if (messageWindow.start + messageWindow.shown >= list.length)
    return false;
  const plan = messageWindowPlan(list.length,
    messageWindow.start, messageWindow.shown, "newer");
  messageWindow = { destKey: draftKey(), start: plan.start, shown: plan.shown };
  renderMessages(false);
  return true;
}
function jumpWindowToEnd() {
  const list = currentMessageList();
  const plan = messageWindowPlan(list.length, 0, 0, "end");
  messageWindow = { destKey: draftKey(), start: plan.start, shown: plan.shown };
  renderMessages(false);
  scrollMessages();
}
// pós-2.23.0 (4): captura foco (elemento + seleção de campo) e
// seleção de texto dentro da lista; restaura depois da
// reconciliação se o nó continuou no DOM mas perdeu o foco.
function captureMessagesFocus(wrap) {
  const ae = document.activeElement;
  const cap = { el: null, start: null, end: null, range: null };
  if (ae && ae !== document.body && wrap.contains(ae)) {
    cap.el = ae;
    if (typeof ae.selectionStart === "number") {
      cap.start = ae.selectionStart;
      cap.end = ae.selectionEnd;
    }
  }
  try {
    const sel = window.getSelection && window.getSelection();
    if (sel && sel.rangeCount && !sel.isCollapsed &&
        wrap.contains(sel.anchorNode))
      cap.range = sel.getRangeAt(0).cloneRange();
  } catch { /* sem seleção */ }
  return cap;
}
function restoreMessagesFocus(wrap, cap) {
  if (!cap) return;
  if (cap.el && wrap.contains(cap.el) &&
      document.activeElement !== cap.el) {
    try { cap.el.focus({ preventScroll: true }); } catch { cap.el.focus(); }
    if (cap.start != null && typeof cap.el.setSelectionRange === "function") {
      try { cap.el.setSelectionRange(cap.start, cap.end); } catch {}
    }
  }
  if (cap.range && wrap.contains(cap.range.startContainer)) {
    try {
      const sel = window.getSelection();
      if (sel && (sel.isCollapsed || !wrap.contains(sel.anchorNode))) {
        sel.removeAllRanges();
        sel.addRange(cap.range);
      }
    } catch { /* seleção não restaurável */ }
  }
}
function renderMessages(scroll = true) {
  const wrap = $("messages");
  const destKey = draftKey();
  const destChanged = lastRenderedDestKey !== null &&
    lastRenderedDestKey !== destKey;
  const capEditor = captureOpenEditor();
  const capScroll = destChanged || lastRenderedDestKey === null
    ? null : captureScrollState();
  // pós-2.23.0 (4): foco/seleção dentro da lista p/ restaurar se
  // um nó reaproveitado precisar se mover (mover derruba o foco)
  const capFocus = captureMessagesFocus(wrap);
  if (destChanged) wrap.innerHTML = "";
  const list = state.dmCurrent
    ? (state.dms[dmListKey(state.dmCurrent)] || [])
    : (state.messages[state.currentChannel] || []);
  const loading = state.dmCurrent
    ? !state.loadedDms.has(state.dmCurrent.toLowerCase())
    : !state.loadedChannels.has(state.currentChannel);
  if (loading && !list.length) {
    wrap.innerHTML = "";
    const key = state.dmCurrent
      ? "dm:" + state.dmCurrent.toLowerCase()
      : "chan:" + state.currentChannel;
    wrap.innerHTML = state.historyWarned.has(key)
      ? `<p class="muted msg-placeholder" style="padding:16px">O histórico está demorando para chegar (conexão?). Continuo tentando sozinho. <button class="btn-small" data-history-retry>Tentar agora</button></p>`
      : `<p class="muted msg-placeholder" style="padding:16px">Carregando histórico…</p>`;
    wrap.querySelector("[data-history-retry]")
      ?.addEventListener("click", retryHistoryNow);
  } else if (state.dmCurrent && !list.length) {
    // item 24: cabeçalho grande do começo da DM + pista
    const nick = state.dmCurrent;
    wrap.innerHTML = `<div class="empty-state channel-start msg-placeholder">
      <div class="empty-state-icon">${avatarHtml(nick, "avatar empty-state-avatar")}</div>
      <b class="empty-state-title" title="${escapeHtml(nick)}">${escapeHtml(nick)}</b>
      <p class="empty-state-text">Este é o começo da sua conversa com <b>@${escapeHtml(nick)}</b>. Diga oi! 👋<br>
      <small>Identidade é por apelido: quem entrar com o apelido de um dos dois vê esta conversa.</small></p>
    </div>`;
  } else if (!list.length) {
    const chan = channelById(state.currentChannel);
    const chanName = chan ? chan.name : "";
    const isVoiceChat = !!state.voiceChatChannel;
    wrap.innerHTML = `<div class="empty-state channel-start msg-placeholder">
      <div class="empty-state-icon" aria-hidden="true">${isVoiceChat ? icon("vol") : icon("hash")}</div>
      <b class="empty-state-title" title="${escapeHtml(chanName)}">Bem-vindo ao ${isVoiceChat ? "chat da sala " : "#"}${escapeHtml(chanName)}!</b>
      <p class="empty-state-text">Este é o começo ${isVoiceChat ? "do chat de texto da sala" : "do canal"} <b>${isVoiceChat ? "🔊" : "#"}${escapeHtml(chanName)}</b>.${chan && chan.topic ? ` <span title="${escapeHtml(chan.topic)}">${escapeHtml(chan.topic)}</span>` : ""} Diga oi! 👋</p>
    </div>`;
  }
  {
    // 31: so a janela entra no DOM; destino novo abre no fim
    // historico que chega com a leitura no fim: janela acompanha o
    // fim (senao mostrava as antigas e escondia as novas); com
    // editor aberto, janela fica p/ nao perder a edicao
    const plan = (destChanged || messageWindow.destKey !== destKey ||
        (!capEditor && (!capScroll || capScroll.nearBottom)))
      ? messageWindowPlan(list.length, 0, 0, "initial")
      : messageWindowPlan(list.length,
          messageWindow.start, messageWindow.shown, null);
    messageWindow = { destKey, start: plan.start, shown: plan.shown };
    const visible = list.slice(plan.start, plan.end);
    let prev = plan.start > 0 ? list[plan.start - 1] : null;
    let firstMsgPlaced = false; // Etapa B (77): sem querySelector por msg
    const mark = unreadDividerMark && unreadDividerMark.key === destKey
      ? unreadDividerMark : null;
    // indice da 1a nao-lida; se caiu na parte oculta, o divisor
    // NOVO ancora no topo da janela (nao-lidas nao somem — 31)
    let unreadIdx = -1;
    if (mark) {
      const afterIdx = mark.afterId
        ? list.findIndex((m) => m.id === mark.afterId) : -1;
      unreadIdx = afterIdx >= 0 ? afterIdx + 1
        : list.findIndex((m) => (m.timestamp || 0) > (mark.ts || 0));
      if (unreadIdx >= list.length) unreadIdx = -1;
    }
    const pinnedIds = new Set(state.dmCurrent
      ? dmPinsFor(state.dmCurrent)
      : (state.pins[state.currentChannel] || []));
    // pós-2.23.0 (4): nós desejados na ordem, reaproveitando os
    // inalterados que já estão no DOM (mesmo destino)
    const existingMsgs = new Map();
    const existingDividers = new Map();
    let existingOlderBtn = null;
    if (!destChanged) {
      for (const el of wrap.children) {
        if (el.classList.contains("msg") && el.dataset.messageId)
          existingMsgs.set(el.dataset.messageId, el);
        else if (el.dataset && el.dataset.dividerKey)
          existingDividers.set(el.dataset.dividerKey, el);
        else if (el.classList.contains("msg-older-btn"))
          existingOlderBtn = el;
      }
    }
    const desired = [];
    if (plan.hiddenOlder > 0) {
      const btn = existingOlderBtn || document.createElement("button");
      if (!existingOlderBtn) {
        btn.type = "button";
        btn.className = "btn-small msg-older-btn";
        btn.addEventListener("click", revealOlderMessages);
      }
      btn.textContent =
        `↑ Mostrar mensagens anteriores (${plan.hiddenOlder} ocultas)`;
      desired.push(btn);
    }
    visible.forEach((m, vi) => {
      const idx = plan.start + vi;
      if (!prev || !sameMessageDay(prev.timestamp, m.timestamp)) {
        const key = "date:" + new Date(m.timestamp).toDateString();
        let divider = existingDividers.get(key);
        if (!divider) {
          const div = document.createElement("div");
          div.innerHTML = dateDividerHtml(m.timestamp);
          divider = div.firstElementChild;
          divider.dataset.dividerKey = key;
        }
        desired.push(divider);
        prev = null; // dia novo quebra o agrupamento
      }
      if (unreadIdx >= 0 && idx === Math.max(unreadIdx, plan.start)) {
        let divider = existingDividers.get("unread");
        if (!divider) {
          const div = document.createElement("div");
          div.innerHTML = unreadDividerHtml();
          divider = div.firstElementChild;
          divider.dataset.dividerKey = "unread";
        }
        desired.push(divider);
        prev = null;
      }
      const grouped = shouldGroupMessage(prev, m);
      const signature = messageElSignature(m, grouped, pinnedIds.has(m.id));
      const existing = existingMsgs.get(m.id);
      const msgEl = existing && signature !== null &&
          msgElSignature.get(existing) === signature
        ? existing
        : messageEl(m, { grouped, pinnedIds });
      msgEl.classList.toggle("msg-first", !firstMsgPlaced);
      firstMsgPlaced = true;
      desired.push(msgEl);
      prev = m;
    });
    if (visible.length) {
      // reconcilia sem mover quem já está no lugar (mover derruba
      // foco/seleção e reinicia GIF); o que sobrou sai
      let cursor = wrap.firstChild;
      for (const node of desired) {
        if (cursor === node) cursor = cursor.nextSibling;
        else wrap.insertBefore(node, cursor);
      }
      while (cursor) {
        const next = cursor.nextSibling;
        cursor.remove();
        cursor = next;
      }
    }
  }
  lastRenderedDestKey = destKey;
  if (destChanged) clearNewMessages();
  // edição aberta continua se a mensagem segue na lista (mesmo
  // destino); se o nó foi reaproveitado, o editor já está lá —
  // recriar perderia foco/seleção à toa (pós-2.23.0 item 4)
  const editorKept = !destChanged && capEditor &&
    !!wrap.querySelector(".msg-edit-box textarea");
  if (!destChanged && !editorKept) restoreOpenEditor(capEditor, list);
  restoreMessagesFocus(wrap, capFocus);
  if (destChanged || !capScroll)
    scrollMessages();
  else
    restoreScrollState(capScroll);
  syncMessageRovingTabindex();
  // `scroll` mantido p/ compatibilidade dos chamadores: destino novo
  // abre no fim; mesmo destino preserva a posição de leitura.
  void scroll;
}
function appendMessageEl(m) {
  const wrap = $("messages");
  if (m.id && wrap.querySelector(`.msg[data-message-id="${CSS.escape(m.id)}"]`))
    return false; // já está na tela (duplicada)
  const destList = currentMessageList();
  const idx = destList.findIndex((x) => x.id === m.id);
  // 31: lendo historico antigo (janela nao encosta no fim): a nova
  // nao entra no DOM agora — conta no botao e aparece ao descer
  if (messageWindow.destKey === draftKey() && idx >= 0 &&
      messageWindow.start + messageWindow.shown < idx) {
    if (messageAuthorId(m) === myUserId) {
      jumpWindowToEnd(); // minha mensagem sempre aparece
      return true;
    }
    newMessagesCount++;
    updateNewMessagesButton();
    return true;
  }
  const nearBottom = isNearBottom(wrap);
  const mine = messageAuthorId(m) === myUserId;
  const firstMsg = !wrap.querySelector(".msg");
  wrap.querySelectorAll(".msg-placeholder").forEach((el) => el.remove());
  const lastMsg = destList[destList.length - 1];
  const prevMsg = (lastMsg && lastMsg.id !== m.id
    ? lastMsg : destList[destList.length - 2]) || null;
  if (prevMsg && !sameMessageDay(prevMsg.timestamp, m.timestamp)) {
    wrap.insertAdjacentHTML("beforeend", dateDividerHtml(m.timestamp));
    const divider = wrap.lastElementChild;
    if (divider) divider.dataset.dividerKey =
      "date:" + new Date(m.timestamp).toDateString();
  }
  const el = messageEl(m, {
    grouped: prevMsg && sameMessageDay(prevMsg.timestamp, m.timestamp) &&
      shouldGroupMessage(prevMsg, m),
  });
  if (firstMsg && !prevMsg) el.classList.add("msg-first");
  wrap.appendChild(el);
  if (messageWindow.destKey === draftKey()) {
    messageWindow.shown++;
    // 31: teto do DOM — poda as mais antigas da janela preservando
    // a ancora de quem le historico e o foco do roving
    let msgs = wrap.querySelectorAll(".msg");
    while (msgs.length > MESSAGE_DOM_MAX) {
      const old = msgs[0];
      const removedH = old.offsetHeight;
      const focusInside = old.contains(document.activeElement);
      const prevDiv = old.previousElementSibling;
      const nextEl = old.nextElementSibling;
      old.remove();
      if (prevDiv && prevDiv.classList.contains("date-divider") &&
          nextEl && nextEl.classList.contains("date-divider"))
        prevDiv.remove();
      messageWindow.start++;
      messageWindow.shown--;
      if (!nearBottom && !mine)
        wrap.scrollTop = Math.max(0, wrap.scrollTop - removedH);
      msgs = wrap.querySelectorAll(".msg");
      if (focusInside && msgs[0]) msgs[0].focus();
    }
    // botao "anteriores" acompanha a poda
    const olderBtn = wrap.querySelector(".msg-older-btn");
    if (messageWindow.start > 0 && !olderBtn) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "btn-small msg-older-btn";
      btn.textContent =
        `↑ Mostrar mensagens anteriores (${messageWindow.start} ocultas)`;
      btn.addEventListener("click", revealOlderMessages);
      wrap.insertBefore(btn, wrap.firstChild);
    } else if (olderBtn) {
      olderBtn.textContent =
        `↑ Mostrar mensagens anteriores (${messageWindow.start} ocultas)`;
    }
  }
  syncMessageRovingTabindex();
  if (shouldAutoScroll({ nearBottom, mine })) {
    scrollMessages();
  } else {
    newMessagesCount++;
    updateNewMessagesButton();
  }
  return true;
}

const lastTypingSentByDest = new Map();
function onTypingInput() {
  const now = Date.now();
  const key = draftKey();
  if (now - (lastTypingSentByDest.get(key) || 0) > 2500) {
    lastTypingSentByDest.set(key, now);
    if (state.dmCurrent) send({ event: "dm_typing", to: state.dmCurrent });
    else send({ event: "typing", channel_id: state.currentChannel });
  }
}
function renderTyping() {
  const now = Date.now();
  const names = state.dmCurrent
    ? Object.entries(state.dmTyping)
        .filter(([nick, until]) => until > now &&
          nick.toLowerCase() === state.dmCurrent.toLowerCase())
        .map(([nick]) => nick)
    : Object.values(state.typing[state.currentChannel] || {})
        .filter((t) => t.until > now).map((t) => t.name);
  const typingText = typingLabel(names); // Etapa A (35)
  const typingBar = $("typing-bar");
  // 2.20.0 (56): live region só muda quando o texto muda
  if (typingBar.textContent !== typingText)
    typingBar.textContent = typingText;
  const title = names.length > 2 ? names.join(", ") : "";
  if (typingBar.title !== title) typingBar.title = title;
}
// pós-2.29.0 (11): miniatura de prévia vale 12s (quadro a cada
// ~4s); vencida, some com o selo AO VIVO do quadro não-assistido
// mesmo sem nenhum outro redesenho acontecer.
const PREVIEW_TTL_MS = 12000;
const previewExpiryTimers = new Map();
function schedulePreviewExpiry(fromId) {
  clearTimeout(previewExpiryTimers.get(fromId));
  previewExpiryTimers.set(fromId, setTimeout(() => {
    previewExpiryTimers.delete(fromId);
    const pv = layout.previews[fromId];
    if (pv && Date.now() - pv.at >= PREVIEW_TTL_MS) {
      delete layout.previews[fromId];
      renderVoiceTiles();
    }
  }, PREVIEW_TTL_MS + 50));
}
setInterval(() => {
  pruneStaleMaps();
  if (!document.hidden) renderTyping(); // aba oculta: nada p/ desenhar
}, 1200);
// Item 75: mapas de sessão com poda — digitando expirado, prévia
// velha/fora da sala e carimbos antigos não crescem p/ sempre.
function pruneStaleMaps() {
  const now = Date.now();
  for (const [chanId, byUser] of Object.entries(state.typing)) {
    for (const [uid, t] of Object.entries(byUser || {}))
      if (!t || t.until <= now) delete byUser[uid];
    if (!byUser || !Object.keys(byUser).length) delete state.typing[chanId];
  }
  for (const [nick, until] of Object.entries(state.dmTyping))
    if (!until || until <= now) delete state.dmTyping[nick];
  for (const [k, v] of lastTypingSentByDest)
    if (now - v > 60000) lastTypingSentByDest.delete(k);
  const inRoom = new Set(state.users
    .filter((u) => u.voice_channel === voice.channelId)
    .map((u) => u.id));
  let previewPruned = false;
  for (const id of Object.keys(layout.previews)) {
    const pv = layout.previews[id];
    // (11) TTL único da miniatura (era 30s aqui e 12s no quadro)
    if (!pv || now - pv.at > PREVIEW_TTL_MS || !inRoom.has(id)) {
      delete layout.previews[id];
      previewPruned = true;
    }
  }
  if (previewPruned) renderVoiceTiles(); // selo/miniatura somem já
  pruneMapToSize(pendingReplyByDest, 50);
  // Etapa B (78): os demais mapas de sessão também têm teto/poda
  for (const [k, v] of pendingSends)
    if (!v || now - v.at > 120000) pendingSends.delete(k);
  for (const [k, v] of pendingAttachmentSends)
    if (v.state === "sent" && now - v.at > 120000)
      pendingAttachmentSends.delete(k);
  pruneMapToSize(state.historyWarned, 100);
  pruneMapToSize(state.knownOwnerNames, 500);
  pruneMapToSize(layout.notWatching, 200);
  pruneMapToSize(layout.seenScreens, 200);
  pruneMapToSize(modalFocusReturn, 50);
  for (const id of [...layout.pendingWatch])
    if (!inRoom.has(id)) layout.pendingWatch.delete(id);
  for (const id of [...layout.pendingCameraWatch])
    if (!inRoom.has(id)) layout.pendingCameraWatch.delete(id);
}

let replyingTo = null; // mensagem que estou respondendo (canal ou DM)
// Item 68: cada envio leva um client_msg_id; o servidor devolve o
// mesmo id no restore (recusa) e num ack (postou). Assim "ok" repetido
// legítimo não some: a recusa do segundo não se confunde com o eco do
// primeiro. Pendente velho (>2min, servidor antigo sem ack) expira.
const pendingSends = new Map(); // client_msg_id -> {destKey, content, at}
const ackedSends = new Set(); // ids confirmados (teto, FIFO)
function newClientMsgId() {
  return crypto.randomUUID ? crypto.randomUUID()
    : "c" + Date.now().toString(36) + Math.random().toString(16).slice(2, 14);
}
function registerPendingSend(id, destKey, content) {
  const now = Date.now();
  for (const [k, v] of pendingSends)
    if (now - v.at > 120000) pendingSends.delete(k);
  pendingSends.set(id, { destKey, content: String(content || ""), at: now });
}
// 35: anexo que ja subiu e a mensagem ainda nao confirmou.
// queued = nunca saiu pelo WS (reenvia sozinho ao reconectar);
// sent = saiu, aguardando ack/eco; uncertain = caiu sem ack
// (pode ter postado — oferece reenvio manual, sem re-upload).
const pendingAttachmentSends = new Map(); // client_msg_id -> entry
function trackAttachmentSend(entry) {
  pendingAttachmentSends.set(entry.id, entry);
  while (pendingAttachmentSends.size > 20)
    pendingAttachmentSends.delete(pendingAttachmentSends.keys().next().value);
}
function attachmentAlreadyPosted(entry) {
  const lists = entry.payload.event === "dm_message"
    ? [state.dms[dmListKey(entry.payload.to)] || []]
    : [state.messages[entry.payload.channel_id] || []];
  return lists[0].some((m) => m.attachment &&
    m.attachment.id === entry.payload.attachment_id &&
    messageAuthorId(m) === myUserId);
}
function flushQueuedAttachmentSends() {
  const plan = attachmentFlushPlan(
    [...pendingAttachmentSends.values()], state.authed);
  let sent = 0;
  for (const id of plan.send) {
    const entry = pendingAttachmentSends.get(id);
    if (!entry) continue;
    if (attachmentAlreadyPosted(entry)) {
      pendingAttachmentSends.delete(id);
      continue;
    }
    if (send(entry.payload)) {
      entry.state = "sent";
      entry.at = Date.now();
      registerPendingSend(entry.id, entry.destKey, entry.content);
      sent++;
    }
  }
  if (sent)
    toast(`📎 ${sent} anexo(s) que tinham subido foram enviados agora, sem precisar subir de novo.`, 7000);
  renderPendingAttachmentBar();
}
function renderPendingAttachmentBar() {
  if (sendingFiles) return; // barra de progresso manda agora
  const bar = $("attach-bar");
  if (!bar) return;
  const entry = [...pendingAttachmentSends.values()]
    .find((e) => e.state === "uncertain" && !attachmentAlreadyPosted(e));
  // limpa confirmados que apareceram no historico
  for (const [id, e] of [...pendingAttachmentSends])
    if (e.state === "uncertain" && attachmentAlreadyPosted(e))
      pendingAttachmentSends.delete(id);
  if (!entry) {
    if (bar.dataset.pendingAttachment) {
      bar.classList.add("hidden");
      bar.textContent = "";
      delete bar.dataset.pendingAttachment;
    }
    return;
  }
  bar.dataset.pendingAttachment = entry.id;
  bar.innerHTML = "";
  const label = document.createElement("span");
  label.className = "attach-label";
  label.textContent = `📎 "${entry.name}" subiu, mas a conexão caiu antes de confirmar o envio. Confira se já apareceu na conversa; se não, reenvie sem subir de novo.`;
  const resend = document.createElement("button");
  resend.type = "button";
  resend.className = "btn-small";
  resend.textContent = "Reenviar anexo";
  resend.addEventListener("click", () => {
    if (attachmentAlreadyPosted(entry)) {
      pendingAttachmentSends.delete(entry.id);
      toast("Esse anexo já está na conversa — não enviei de novo.");
      renderPendingAttachmentBar();
      return;
    }
    if (!send(entry.payload)) {
      toast("Sem conexão ainda — o anexo continua guardado aqui para reenviar.");
      return;
    }
    entry.state = "sent";
    entry.at = Date.now();
    registerPendingSend(entry.id, entry.destKey, entry.content);
    toast("📎 Anexo reenviado (sem subir o arquivo de novo).");
    renderPendingAttachmentBar();
  });
  const discard = document.createElement("button");
  discard.type = "button";
  discard.className = "btn-small";
  discard.textContent = "Descartar";
  discard.addEventListener("click", () => {
    pendingAttachmentSends.delete(entry.id);
    renderPendingAttachmentBar();
  });
  bar.append(label, resend, discard);
  bar.classList.remove("hidden");
}
function ackPendingSend(id) {
  if (!id) return;
  pendingAttachmentSends.delete(id); // 35: confirmou, nao reenvia
  pendingSends.delete(id);
  ackedSends.add(id);
  while (ackedSends.size > 200) ackedSends.delete(ackedSends.values().next().value);
}
// Servidor antigo (sem ack): eco da minha mensagem limpa o pendente
// mais antigo igual daquele destino — só higiene do registro.
function ackPendingSendByEcho(destKey, content) {
  for (const [id, v] of pendingSends) {
    if (v.destKey === destKey && v.content.trim() === String(content || "").trim()) {
      ackPendingSend(id);
      return;
    }
  }
}
function setReply(m, opts = {}) {
  replyingTo = m;
  const text = spoilerSafeText(m.content).trim() || // (4)
    (m.attachment ? `[anexo: ${m.attachment.name}]` : "");
  $("reply-bar-text").textContent =
    `Respondendo a @${messageAuthorName(m)}: ${cutText(text, 90)}`;
  $("reply-bar-text").title =
    `Respondendo a @${messageAuthorName(m)}: ${text}`;
  $("reply-bar").classList.remove("hidden");
  if (stageIsActive() && !layout.chatOpen) setChatOpen(true);
  // restore automático não rouba foco/teclado (item 78)
  if (opts.focus !== false) focusComposer(true);
}
function clearReply(forgetPending = false) {
  replyingTo = null;
  if (forgetPending) pendingReplyByDest.delete(draftKey());
  const bar = $("reply-bar");
  if (bar) bar.classList.add("hidden");
}
// Trocar de destino no meio de uma resposta: guarda p/ quando voltar
// (igual ao rascunho), em vez de perder a citação.
function stashReplyForCurrentDest() {
  if (replyingTo) pendingReplyByDest.set(draftKey(), replyingTo.id);
}
// Resposta guardada pelo restore p/ outro destino: volta ao abrir
// aquele destino (se a original já estiver no histórico carregado).
function tryRestorePendingReply() {
  if (replyingTo) return;
  const key = draftKey();
  const messageId = pendingReplyByDest.get(key);
  if (!messageId) return;
  const list = state.dmCurrent
    ? (state.dms[dmListKey(state.dmCurrent)] || [])
    : (state.messages[state.currentChannel] || []);
  const original = list.find((m) => m.id === messageId);
  if (!original) return; // histórico ainda não chegou; tenta de novo nele
  pendingReplyByDest.delete(key);
  setReply(original, { focus: false });
}
function highlightMessageEl(el) {
  // pós-2.23.0 (37): reduzir-movimento vale também aqui (rolagem
  // suave ignorava o ajuste; a animação o CSS já desliga e o
  // fundo estático .highlight continua marcando a mensagem)
  const reduce = document.body.classList.contains("reduce-motion") ||
    (typeof matchMedia === "function" &&
      matchMedia("(prefers-reduced-motion: reduce)").matches);
  el.scrollIntoView({ behavior: reduce ? "auto" : "smooth", block: "center" });
  el.classList.remove("highlight");
  void el.offsetWidth; // reinicia a animação
  el.classList.add("highlight");
  setTimeout(() => el.classList.remove("highlight"), 1900);
}
// Rola até a mensagem e destaca; false se ela não está no histórico carregado.
function jumpToMessage(channelId, messageId) {
  if (state.dmCurrent || channelId !== state.currentChannel) {
    const chan = channelById(channelId);
    if (chan && chan.type === "voice") selectVoiceChat(channelId);
    else selectTextChannel(channelId);
  }
  if (stageIsActive() && !layout.chatOpen) setChatOpen(true);
  let el = document.querySelector(`.msg[data-message-id="${CSS.escape(messageId)}"]`);
  const chanList = state.messages[channelId] || [];
  const chanIdx = chanList.findIndex((m) => m.id === messageId);
  if (!el && chanIdx >= 0) {
    const plan = messageWindowPlan(chanList.length, 0, 0, { around: chanIdx });
    messageWindow = { destKey: draftKey(), start: plan.start, shown: plan.shown };
    renderMessages(false);
    el = document.querySelector(`.msg[data-message-id="${CSS.escape(messageId)}"]`);
  }
  if (!el) {
    if (!state.loadedChannels.has(channelId)) {
      pendingJump = { channel_id: channelId, message_id: messageId };
      requestChannelHistory(channelId);
      toast("Carregando o histórico para ir até a mensagem…");
    } else {
      toast("Essa mensagem não está mais no histórico guardado deste canal.");
    }
    return false;
  }
  highlightMessageEl(el);
  return true;
}
function jumpToDmMessage(nick, messageId) {
  if (!state.dmCurrent ||
      state.dmCurrent.toLowerCase() !== String(nick).toLowerCase())
    selectDm(nick);
  if (stageIsActive() && !layout.chatOpen) setChatOpen(true);
  let el = document.querySelector(`.msg[data-message-id="${CSS.escape(messageId)}"]`);
  const list = state.dms[dmListKey(nick)] || [];
  const dmIdx = list.findIndex((m) => m.id === messageId);
  if (!el && dmIdx >= 0) {
    const plan = messageWindowPlan(list.length, 0, 0, { around: dmIdx });
    messageWindow = { destKey: draftKey(), start: plan.start, shown: plan.shown };
    renderMessages(false);
    el = document.querySelector(`.msg[data-message-id="${CSS.escape(messageId)}"]`);
  }
  if (!el) {
    if (!state.loadedDms.has(String(nick).toLowerCase())) {
      pendingJumpDm = { nick, message_id: messageId };
      requestDmHistory(nick);
      toast("Carregando o histórico para ir até a mensagem…");
    } else {
      toast("Essa mensagem não está mais no histórico guardado desta conversa.");
    }
    return false;
  }
  highlightMessageEl(el);
  return true;
}

// 2.17.0 (item 24): painel reconstruído via innerHTML (fixadas,
// menções, busca) perdia rolagem e foco a cada atualização — quem
// navegava por teclado/toque voltava ao topo/body. Captura antes e
// restaura depois: rolagem igual e foco no item equivalente
// (mesmo data-*), se ele ainda existir.
function capturePanelState(panel) {
  if (!panel) return null;
  const ae = document.activeElement;
  let focusSel = null;
  let itemIndex = -1, itemControl = "";
  if (ae && panel.contains(ae) && ae.dataset) {
    for (const [k, v] of Object.entries(ae.dataset)) {
      const attr = "data-" + k.replace(/[A-Z]/g, (c) => "-" + c.toLowerCase());
      focusSel = v ? `[${attr}="${CSS.escape(v)}"]` : `[${attr}]`;
      break;
    }
    if (!focusSel && ae.className)
      focusSel = "." + String(ae.className).trim().split(/\s+/).join(".");
    // item 11: posição na lista p/ o vizinho herdar o foco se o
    // item focado sumir (desafixar, mensagem apagada, busca nova)
    const item = ae.closest && ae.closest(".panel-item");
    if (item) {
      itemIndex = [...panel.querySelectorAll(".panel-item")]
        .indexOf(item);
      itemControl = ae.hasAttribute("data-unpin") ? "unpin" : "primary";
    }
  }
  return { scrollTop: panel.scrollTop, focusSel, itemIndex, itemControl };
}
function restorePanelState(panel, cap) {
  if (!panel || !cap) return;
  if (cap.focusSel) {
    const el = panel.querySelector(cap.focusSel);
    if (el && document.activeElement !== el)
      el.focus({ preventScroll: true });
    else if (!el) {
      // item 11: o focado sumiu — destino é o vizinho da lista (ou
      // o 1º botão do painel, ou o próprio painel), nunca o body.
      // Se o foco já foi p/ fora do painel (busca digitando), não
      // rouba: só age com foco no body ou ainda dentro do painel.
      const ae = document.activeElement;
      if (!ae || ae === document.body || panel.contains(ae)) {
        const items = [...panel.querySelectorAll(".panel-item")];
        const neighbor =
          items[focusNeighborIndex(cap.itemIndex, items.length)];
        const target = (neighbor && (
            (cap.itemControl === "unpin" &&
              neighbor.querySelector("[data-unpin]")) ||
            neighbor.querySelector(".row-primary, button"))) ||
          panel.querySelector("button:not([disabled])");
        if (target) target.focus({ preventScroll: true });
        else if (!panel.classList.contains("hidden")) {
          panel.tabIndex = -1;
          panel.focus({ preventScroll: true });
        }
      }
    }
  }
  panel.scrollTop = cap.scrollTop;
}
function closeHeadPanels() {
  $("pins-panel").classList.add("hidden");
  $("search-panel").classList.add("hidden");
  $("mentions-panel").classList.add("hidden");
  // 2.20.0 (54/56): expanded/busy acompanham o fechamento
  $("btn-pins")?.setAttribute("aria-expanded", "false");
  $("btn-mentions")?.setAttribute("aria-expanded", "false");
  $("search-input")?.setAttribute("aria-expanded", "false");
  $("search-panel")?.setAttribute("aria-busy", "false");
}
let lastSearchAnnounced = "";
let searchAnnounceTimer = null;
function syncSearchPanelA11y(busy, announcement) {
  const panel = $("search-panel");
  const input = $("search-input");
  const open = panel && !panel.classList.contains("hidden");
  if (panel) panel.setAttribute("aria-busy", busy ? "true" : "false");
  if (input) input.setAttribute("aria-expanded", open ? "true" : "false");
  // pós-2.28.0 (7): um anúncio só, agrupado — digitar não
  // enfileira "3 resultados", "2 resultados", "1 resultado"…
  if (announcement && announcement !== lastSearchAnnounced) {
    clearTimeout(searchAnnounceTimer);
    searchAnnounceTimer = setTimeout(() => {
      searchAnnounceTimer = null;
      if (!panel || panel.classList.contains("hidden")) return;
      if (announcement === lastSearchAnnounced) return;
      lastSearchAnnounced = announcement;
      announce(announcement);
    }, 600);
  }
}
// Caixa de menções (2.5.0): últimas menções a mim no histórico do
// servidor; clicar vai até a mensagem e marca como lida neste aparelho.
let mentionsLoadTimer = null;
let mentionsLoadAttempts = 0;
function requestMentionsWithRetry() {
  clearTimeout(mentionsLoadTimer);
  if (state.mentionsItems) return;
  send({ event: "request_mentions" });
  mentionsLoadTimer = setTimeout(() => {
    if (state.mentionsItems) return;
    mentionsLoadAttempts++;
    if (mentionsLoadAttempts < 3) {
      requestMentionsWithRetry();
    } else if (!$("mentions-panel").classList.contains("hidden")) {
      renderMentionsPanel(); // vira aviso + botão, não "Carregando…" eterno
    }
  }, 8000);
}
function renderMentionsPanel() {
  const panel = $("mentions-panel");
  const cap = capturePanelState(panel); // 2.17.0 (item 24)
  const items = state.mentionsItems;
  if (!items) {
    panel.innerHTML = mentionsLoadAttempts >= 3
      ? `<h4>@ Menções</h4><p class="panel-empty">O servidor não respondeu à caixa de menções (conexão?). <button class="btn-small" data-mentions-retry>Tentar de novo</button></p>`
      : `<h4>@ Menções</h4><p class="panel-empty">Carregando…</p>`;
    panel.querySelector("[data-mentions-retry]")
      ?.addEventListener("click", () => {
        mentionsLoadAttempts = 0;
        renderMentionsPanel();
        requestMentionsWithRetry();
      });
    restorePanelState(panel, cap);
    return;
  }
  const unread = countUnreadMentions(items, readState);
  panel.innerHTML = `<h4>@ Menções (${items.length})${unread ? ` · ${unread} não-lida(s)` : ""}</h4>` +
    (items.length
      ? `<div class="mentions-actions"><button class="btn-small" data-mentions-read-all>Marcar todas como lidas</button></div>` +
        items.map((item) => {
          const isReply = item.is_reply || item.kind === "reply";
          const mutedChan = channelNotifyMode(state.notifyPrefs, item.channel_id) === "muted";
          return `
      <div class="panel-item ${mentionIsUnread(item, readState) ? "mention-unread-item" : ""}${mutedChan ? " mention-muted-item" : ""}" title="Ir até a mensagem — ${escapeHtml(item.author)} em #${escapeHtml(item.channel_name)}: ${escapeHtml(spoilerSafeText(item.content) || "[anexo]")}">
        <button type="button" class="row-primary" tabindex="-1" data-mention-jump="${escapeHtml(item.message_id)}" aria-label="${escapeHtml(jumpMessageAriaLabel({
            author: item.author,
            context: (isReply ? "respondeu você" :
              item.kind === "everyone" ? "mencionou @todos" :
              item.kind === "role" ? "mencionou seu cargo" :
              "mencionou você") + " em " +
              (item.channel_kind === "voice" ? "sala de voz " : "#") +
              item.channel_name,
            timeLabel: formatTime(item.timestamp),
            content: item.content, hasAttachment: true }))}">${avatarHtml(item.author)}
        <div class="p-body">
          <div class="p-head"><b>${escapeHtml(item.author)}</b> ${isReply ? "respondeu você" : item.kind === "everyone" ? "mencionou @todos" : item.kind === "role" ? "mencionou seu cargo" : "mencionou você"} em ${item.channel_kind === "voice" ? "🔊" : "#"}${escapeHtml(item.channel_name)} · ${formatTime(item.timestamp)}${isReply ? ' <span class="mention-kind">↩ resposta</span>' : ""}${mutedChan ? ' <span class="mention-kind" title="Canal silenciado para você">🔕</span>' : ""}${mentionIsUnread(item, readState) ? ' <span class="mention-new">nova</span>' : ""}</div>
          <div class="p-text">${escapeHtml(spoilerSafeText(item.content) || "[anexo]")}</div>
        </div></button>
      </div>`;
        }).join("")
      : `<div class="empty-state compact panel-empty-state">
          <b class="empty-state-title">Nenhuma menção ainda</b>
          <p class="empty-state-text">Quando chamarem com @${escapeHtml(state.name || "seu-apelido")}, @todos, @seu-cargo ou responderem uma mensagem sua, aparece aqui.</p>
        </div>`);
  panel.querySelector("[data-mentions-read-all]")?.addEventListener("click", () => {
    readState.mentions_ts = items.length
      ? Math.max(...items.map((i) => Number(i.timestamp) || 0))
      : Date.now() + state.serverOffsetMs;
    readState.mentions_read_ids = [];
    saveReadState();
    updateMentionsBadge();
    renderMentionsPanel();
  });
  panel.querySelectorAll("[data-mention-jump]").forEach((el) =>
    el.addEventListener("click", () => {
      const item = items.find((i) => i.message_id === el.dataset.mentionJump);
      if (!item) return;
      markMentionItemsRead((i) => i.message_id === item.message_id);
      closeHeadPanels();
      const chan = channelById(item.channel_id);
      if (chan && chan.type === "voice") selectVoiceChat(item.channel_id);
      else selectTextChannel(item.channel_id);
      if (state.loadedChannels.has(item.channel_id)) {
        jumpToMessage(item.channel_id, item.message_id);
      } else {
        pendingJump = { channel_id: item.channel_id, message_id: item.message_id };
      }
    }));
  restorePanelState(panel, cap); // 2.17.0 (item 24)
  wireRovingList(panel, ".panel-item");
}
function updatePinsUi() {
  const n = state.dmCurrent
    ? dmPinsFor(state.dmCurrent).length
    : (state.pins[state.currentChannel] || []).length;
  const badge = $("pins-count");
  badge.textContent = unreadBadgeLabel(n); // (18) teto 99+
  badge.classList.toggle("hidden", !n);
  $("btn-pins")?.setAttribute("aria-label",
    n ? `Mensagens fixadas (${n})` : "Mensagens fixadas");
  if (!$("pins-panel").classList.contains("hidden")) renderPinsPanel();
}
function renderPinsPanel() {
  const panel = $("pins-panel");
  const cap = capturePanelState(panel); // 2.17.0 (item 24)
  const isDm = !!state.dmCurrent;
  const chan = channelById(state.currentChannel);
  const list = isDm
    ? (state.dms[dmListKey(state.dmCurrent)] || [])
    : (state.messages[state.currentChannel] || []);
  const pinIds = isDm ? dmPinsFor(state.dmCurrent)
    : (state.pins[state.currentChannel] || []);
  // item 66: conteúdo vem do histórico carregado OU do pin_messages
  // que o servidor manda junto; id sem conteúdo (servidor antigo)
  // ainda aparece na lista e pode ser desafixado.
  const pinMessages = isDm ? dmPinMessagesFor(state.dmCurrent)
    : (state.pinMessages[state.currentChannel] || []);
  const items = pinnedPanelItems(pinIds, list, pinMessages);
  const title = isDm
    ? `📌 Fixadas na conversa com @${escapeHtml(state.dmCurrent)} (${pinIds.length})`
    : `📌 Fixadas em #${escapeHtml(chan ? chan.name : "")} (${pinIds.length})`;
  const touch = typeof matchMedia === "function" &&
    matchMedia("(hover: none), (pointer: coarse)").matches;
  const emptyHow = touch
    ? "Segure uma mensagem e toque em Fixar."
    : "Passe o mouse numa mensagem e aperte 📌 para fixar.";
  const empty = `<div class="empty-state compact panel-empty-state">
      <b class="empty-state-title">Nenhuma fixada ainda</b>
      <p class="empty-state-text">Nenhuma mensagem fixada ${isDm ? "nesta conversa" : "neste canal"}. ${emptyHow}</p>
    </div>`;
  panel.innerHTML = `<h4>${title}</h4>` +
    (items.length ? items.map(({ id, message: m }) => m ? `
      <div class="panel-item" title="Ir até a mensagem de ${escapeHtml(messageAuthorName(m))}">
        <button type="button" class="row-primary" tabindex="-1" data-jump="${escapeHtml(m.id)}" aria-label="${escapeHtml(jumpMessageAriaLabel({
            author: messageAuthorName(m),
            context: isDm ? "na conversa com @" + state.dmCurrent
              : "em #" + (chan ? chan.name : ""),
            timeLabel: formatTime(m.timestamp),
            content: m.content,
            attachmentName: m.attachment ? m.attachment.name : "",
            hasAttachment: !!m.attachment }))}">${avatarHtml(messageAuthorName(m))}
        <div class="p-body">
          <div class="p-head"><b>${escapeHtml(messageAuthorName(m))}</b> · ${formatTime(m.timestamp)}</div>
          <div class="p-text" title="${escapeHtml(spoilerSafeText(m.content) || (m.attachment ? "[anexo: " + m.attachment.name + "]" : ""))}">${escapeHtml(spoilerSafeText(m.content) || (m.attachment ? "[anexo: " + m.attachment.name + "]" : ""))}</div>
        </div></button>
        <button class="p-unpin" tabindex="-1" data-unpin="${escapeHtml(m.id)}" title="Desafixar" aria-label="Desafixar mensagem de ${escapeHtml(messageAuthorName(m))}">✕</button>
      </div>` : `
      <div class="panel-item pin-missing">
        <div class="p-body">
          <div class="p-head"><b>Mensagem fixada antiga</b></div>
          <div class="p-text">O conteúdo não está no histórico carregado aqui (servidor antigo ou mensagem fora do histórico guardado). Dá para desafixar pelo ✕.</div>
        </div>
        <button class="p-unpin" tabindex="-1" data-unpin="${escapeHtml(id)}" title="Desafixar" aria-label="Desafixar mensagem antiga">✕</button>
      </div>`).join("")
      : empty);
  panel.querySelectorAll("[data-jump]").forEach((el) =>
    el.addEventListener("click", (e) => {
      if (e.target.closest("[data-unpin]")) return;
      closeHeadPanels();
      // fixada fora do histórico carregado: entra na lista local
      // (ordem de tempo) p/ o salto achar a mensagem
      const m = pinMessages.find((x) => x.id === el.dataset.jump);
      if (m) {
        if (isDm) {
          const key = dmListKey(state.dmCurrent);
          state.dms[key] = mergeHistory(state.dms[key], [m]);
        } else {
          state.messages[state.currentChannel] = mergeHistory(
            state.messages[state.currentChannel], [m]);
        }
      }
      if (isDm) jumpToDmMessage(state.dmCurrent, el.dataset.jump);
      else jumpToMessage(state.currentChannel, el.dataset.jump);
    }));
  panel.querySelectorAll("[data-unpin]").forEach((btn) =>
    btn.addEventListener("click", () => {
      const sent = isDm
        ? send({ event: "dm_unpin_message", to: state.dmCurrent,
               message_id: btn.dataset.unpin })
        : send({ event: "unpin_message", channel_id: state.currentChannel,
               message_id: btn.dataset.unpin });
      if (!sent) toast("Sem conexão — não deu para desafixar agora.");
    }));
  restorePanelState(panel, cap); // 2.17.0 (item 24)
  wireRovingList(panel, ".panel-item");
}
// Item 67: busca na DM nunca fica "Buscando…" para sempre — prazo de
// 8s por tentativa, até 3 tentativas, depois aviso com botão. Trocar
// de conversa/consulta ou fechar o painel cancela o retry.
let dmSearchGeneration = 0;
function startDmSearch(nick, query, attempt = 1) {
  const panel = $("search-panel");
  // item 11: "Tentar de novo" focado some no redesenho — o foco
  // volta p/ o campo de busca em vez de cair no body
  if (panel.contains(document.activeElement))
    $("search-input").focus({ preventScroll: true });
  if (state.dmSearch && state.dmSearch.timer)
    clearTimeout(state.dmSearch.timer);
  const entry = { nick, query, messages: [], pending: true,
                  attempt, failed: false, timer: null,
                  generation: ++dmSearchGeneration }; // 2.20.0 (19)
  state.dmSearch = entry;
  if (!send({ event: "search_dm", to: nick, query })) {
    entry.pending = false;
    entry.failed = true;
    panel.innerHTML = `<h4>🔍 Sem conexão para buscar agora.</h4>
      <p class="panel-empty">Confira a conexão e tente de novo.
      <button class="btn-small" data-search-retry>Tentar de novo</button></p>`;
    panel.classList.remove("hidden");
    syncSearchPanelA11y(false, "Sem conexão para buscar agora.");
    panel.querySelector("[data-search-retry]")
      ?.addEventListener("click", () => startDmSearch(nick, query, 1));
    return;
  }
  panel.innerHTML = `<h4>🔍 Buscando na conversa com @${escapeHtml(nick)}…${attempt > 1 ? ` (tentativa ${attempt} de ${DM_SEARCH_MAX_ATTEMPTS})` : ""}</h4>`;
  panel.classList.remove("hidden");
  syncSearchPanelA11y(true, "Buscando na conversa…");
  entry.timer = setTimeout(() => {
    if (state.dmSearch !== entry || !entry.pending) return;
    const stillHere = state.dmCurrent &&
      state.dmCurrent.toLowerCase() === nick.toLowerCase() &&
      $("search-input").value.trim() === query &&
      !$("search-panel").classList.contains("hidden");
    if (!stillHere) { entry.pending = false; return; }
    const plan = dmSearchRetryPlan(attempt);
    if (plan.retry) {
      startDmSearch(nick, query, plan.nextAttempt);
      return;
    }
    entry.pending = false;
    entry.failed = true;
    panel.innerHTML = `<h4>🔍 A busca não respondeu.</h4>
      <p class="panel-empty">O servidor não devolveu os resultados desta conversa (conexão?). Nada foi perdido.
      <button class="btn-small" data-search-retry>Tentar de novo</button></p>`;
    panel.classList.remove("hidden");
    syncSearchPanelA11y(false, "A busca não respondeu.");
    panel.querySelector("[data-search-retry]")
      ?.addEventListener("click", () => startDmSearch(nick, query, 1));
  }, DM_SEARCH_TIMEOUT_MS);
}
function renderSearchPanel(forceRefresh = false) {
  const panel = $("search-panel");
  const cap = capturePanelState(panel); // 2.17.0 (item 24)
  const query = $("search-input").value.trim();
  if (query.length < 2) {
    // item 11: painel some com o foco dentro — devolve p/ a busca
    if (panel.contains(document.activeElement))
      $("search-input").focus({ preventScroll: true });
    panel.classList.add("hidden");
    lastSearchAnnounced = "";
    syncSearchPanelA11y(false);
    return;
  }
  if (state.dmCurrent) {
    // busca na DM é no servidor (search_dm); cache por conversa+consulta
    const cached = !forceRefresh && state.dmSearch &&
      state.dmSearch.nick.toLowerCase() === state.dmCurrent.toLowerCase() &&
      state.dmSearch.query === query
      ? state.dmSearch : null;
    if (!cached) {
      startDmSearch(state.dmCurrent, query, 1);
      return;
    }
    if (cached.pending) {
      panel.innerHTML = `<h4>🔍 Buscando na conversa com @${escapeHtml(state.dmCurrent)}…${cached.attempt > 1 ? ` (tentativa ${cached.attempt} de ${DM_SEARCH_MAX_ATTEMPTS})` : ""}</h4>`;
      panel.classList.remove("hidden");
      syncSearchPanelA11y(true, "Buscando na conversa…");
      restorePanelState(panel, cap);
      return;
    }
    if (cached.failed) {
      panel.innerHTML = `<h4>🔍 A busca não respondeu.</h4>
        <p class="panel-empty">O servidor não devolveu os resultados desta conversa (conexão?). Nada foi perdido.
        <button class="btn-small" data-search-retry>Tentar de novo</button></p>`;
      panel.classList.remove("hidden");
      syncSearchPanelA11y(false, "A busca não respondeu.");
      panel.querySelector("[data-search-retry]")
        ?.addEventListener("click", () =>
          startDmSearch(state.dmCurrent, query, 1));
      restorePanelState(panel, cap);
      return;
    }
    const results = cached.messages;
    panel.innerHTML =
      `<h4>🔍 ${results.length} resultado(s) na conversa com @${escapeHtml(state.dmCurrent)}</h4>` +
      (results.length ? results.map((m) => `
        <div class="panel-item" title="Ir até a mensagem de ${escapeHtml(messageAuthorName(m))}">
          <button type="button" class="row-primary" tabindex="-1" data-jump="${escapeHtml(m.id)}" aria-label="${escapeHtml(jumpMessageAriaLabel({
              author: messageAuthorName(m),
              context: "na conversa com @" + state.dmCurrent,
              timeLabel: formatTime(m.timestamp),
              content: m.content,
              attachmentName: m.attachment ? m.attachment.name : "",
              hasAttachment: !!m.attachment }))}">${avatarHtml(messageAuthorName(m))}
          <div class="p-body">
            <div class="p-head"><b>${escapeHtml(messageAuthorName(m))}</b> · ${formatTime(m.timestamp)}</div>
            <div class="p-text">${m.content ? highlightSnippet(m.content, query)
              : escapeHtml(m.attachment ? "[anexo: " + m.attachment.name + "]" : "")}</div>
          </div></button>
        </div>`).join("")
        : `<p class="panel-empty">Nada encontrado nesta conversa para “${escapeHtml(query)}”.</p>`);
    panel.classList.remove("hidden");
    syncSearchPanelA11y(false,
      `${results.length} resultado(s) na conversa.`);
    panel.querySelectorAll("[data-jump]").forEach((el) =>
      el.addEventListener("click", () => {
        closeHeadPanels();
        jumpToDmMessage(state.dmCurrent, el.dataset.jump);
      }));
    restorePanelState(panel, cap); // 2.17.0 (item 24)
  wireRovingList(panel, ".panel-item");
    return;
  }
  const chan = channelById(state.currentChannel);
  const loaded = state.messages[state.currentChannel] || [];
  const results = searchMessages(loaded, query);
  // (5) escopo na cara do resultado, não só no title do campo
  const scopeNote = `<p class="panel-empty search-scope">Busca só nas ${loaded.length} mensagem(ns) já carregadas deste canal — role para cima para carregar as antigas e buscar de novo.${results.length >= 50 ? " Mostrando as 50 mais recentes." : ""}</p>`;
  panel.innerHTML = `<h4>🔍 ${results.length} resultado(s) em #${escapeHtml(chan ? chan.name : "")}</h4>` + scopeNote +
    (results.length ? results.map((m) => `
      <div class="panel-item" title="Ir até a mensagem de ${escapeHtml(messageAuthorName(m))}">
        <button type="button" class="row-primary" tabindex="-1" data-jump="${escapeHtml(m.id)}" aria-label="${escapeHtml(jumpMessageAriaLabel({
            author: m.author,
            context: "em #" + (chan ? chan.name : ""),
            timeLabel: formatTime(m.timestamp),
            content: m.content,
            attachmentName: m.attachment ? m.attachment.name : "",
            hasAttachment: !!m.attachment }))}">${avatarHtml(m.author)}
        <div class="p-body">
          <div class="p-head"><b>${escapeHtml(m.author)}</b> · ${formatTime(m.timestamp)}</div>
          <div class="p-text">${highlightSnippet(m.content, query)}</div>
        </div></button>
      </div>`).join("")
      : `<p class="panel-empty">Nada encontrado nas mensagens carregadas deste canal para “${escapeHtml(query)}”.</p>`);
  panel.classList.remove("hidden");
  syncSearchPanelA11y(false,
    `${results.length} resultado(s) nas mensagens carregadas do canal.`);
  panel.querySelectorAll("[data-jump]").forEach((el) =>
    el.addEventListener("click", () => {
      closeHeadPanels();
      jumpToMessage(state.currentChannel, el.dataset.jump);
    }));
  restorePanelState(panel, cap); // 2.17.0 (item 24)
  wireRovingList(panel, ".panel-item");
}

// Recusa do servidor pedindo confirmação de massa (item 48): usa o
// restore p/ não perder texto/resposta/anexo e reenvia confirmado
// só se a pessoa aceitar; na edição, reabre o editor se recusar.
let massRefusalInFlight = false;
async function handleMassMentionRefusal(msg) {
  if (massRefusalInFlight) return; // confirmação já aberta: não duplica
  massRefusalInFlight = true;
  try {
    if (msg.restore && msg.restore.kind === "channel") {
      const r = msg.restore;
      const det = detectMassMentionsClient(r.content || "", state.roles);
      const text = massMentionConfirmText(det) ||
        "📣 Esta mensagem menciona muita gente (@todos ou um cargo inteiro). Enviar assim mesmo?";
      if (await askConfirm(text, { neutral: true, okLabel: "Enviar mesmo assim" })) {
        const clientMsgId = newClientMsgId();
        const payload = { event: "message", channel_id: r.channel_id,
          content: r.content || "", confirm_mass_mention: true,
          client_msg_id: clientMsgId };
        if (r.reply_to_id) payload.reply_to_id = r.reply_to_id;
        if (r.attachment_id) payload.attachment_id = r.attachment_id;
        if (send(payload)) {
          registerPendingSend(clientMsgId,
            (channelById(r.channel_id)?.type === "voice" ? "voice:" : "chan:") + r.channel_id,
            r.content || "");
          // o texto confirmado sai da caixa/rascunho daquele destino
          const chan = channelById(r.channel_id);
          const key = (chan && chan.type === "voice" ? "voice:" : "chan:") + r.channel_id;
          if (draftKey() === key && $("msg-input").value.trim() ===
              String(r.content || "").trim()) {
            $("msg-input").value = "";
            resizeComposer();
          }
          deleteDraft(key);
          clearReply(true);
          return;
        }
        toast("Sem conexão — sua mensagem ficou guardada, tente de novo ao reconectar.");
      }
      applyRestore(r); // recusou: texto volta p/ a caixa/rascunho
      toast("Envio cancelado — seu texto ficou guardado na caixa.");
      return;
    }
    if (msg.message_id && msg.channel_id) {
      // edição recusada: o texto novo está no editor aberto
      const el = document.querySelector(
        `.msg[data-message-id="${CSS.escape(msg.message_id)}"]`);
      const ta = el && el.querySelector(".msg-edit-box textarea");
      const content = ta ? ta.value.trim() : "";
      const list = state.messages[msg.channel_id] || [];
      const original = list.find((x) => x.id === msg.message_id);
      if (!content || !original) {
        toast(msg.message || "Confirme a menção em massa para salvar.");
        return;
      }
      const det = detectMassMentionsClient(content, state.roles);
      if (await askConfirm(massMentionConfirmText(det) ||
          "📣 Esta edição menciona muita gente. Salvar assim mesmo?",
          { neutral: true, okLabel: "Salvar mesmo assim" })) {
        send({ event: "edit_message", channel_id: msg.channel_id,
               message_id: msg.message_id, content,
               confirm_mass_mention: true });
      } else if (el) {
        // reabre o editor destravado com o texto digitado
        startEditMessage(el, original, { value: content, focused: true });
        toast("Edição mantida aberta — nada foi salvo.");
      }
      return;
    }
    toast(msg.message || "Confirme a menção em massa para enviar.");
  } finally {
    massRefusalInFlight = false;
  }
}
// Confirmação de menção em massa (item 48): quem não é dono nem
// moderador confirma antes de enviar @todos/@cargo; recusar mantém
// o texto na caixa (quem chama não limpa nada). Devolve true se pode
// enviar (e marca payload.confirm_mass_mention quando confirmou).
let massConfirmInFlight = false;
async function confirmMassMentionIfNeeded(content, payload, old) {
  if (isMod()) return true; // dono/moderador não confirma (servidor idem)
  const det = detectMassMentionsClient(content, state.roles);
  if (!det.everyone && !det.roleIds.length) return true;
  if (old && !massMentionIsNewClient(
      old.mention_everyone, old.mention_role_ids, det)) return true;
  if (massConfirmInFlight) return false; // modal já aberto: não duplica envio
  massConfirmInFlight = true;
  try {
  if (!await askConfirm(massMentionConfirmText(det), { neutral: true, okLabel: "Enviar mesmo assim" })) return false;
  } finally { massConfirmInFlight = false; }
  if (payload) payload.confirm_mass_mention = true;
  return true;
}
let chatSendInFlight = false;
async function sendChat() {
  if (chatSendInFlight) return;
  chatSendInFlight = true;
  try { await sendChatInner(); }
  finally { chatSendInFlight = false; }
}
async function sendChatInner() {
  const input = $("msg-input");
  const content = input.value.trim();
  if (!content) return;
  if (composerCharState(content).over) {
    // item 69: acima do limite não envia nem corta — avisa e mantém
    toast(`Mensagem com ${messageCharCount(content)} caracteres — o limite é ${MESSAGE_MAX_CHARS}. Envie em partes; nada foi cortado.`, 7000);
    updateCharCounter();
    return;
  }
  if (/^\/ajuda\b/i.test(content)) {
    input.value = "";
    deleteDraft(draftKey());
    closeAutocomplete();
    resizeComposer();
    toast("Comandos da casa: " + HOUSE_COMMANDS.map((c) => c.usage).join(" · "), 9000);
    return;
  }
  if (state.rulesPending) {
    if (!maybeShowRules())
      toast("📜 Aceite as regras ao sair da voz/chamada para voltar a conversar. Seu texto ficou na caixa.", 7000);
    return;
  }
  if (state.voiceChatChannel && voice.channelId !== state.voiceChatChannel) {
    toast("Entre na sala de voz para escrever no chat dela.");
    return;
  }
  if (!state.authed) { toast("Você ainda não entrou. Aguarde a conexão."); return; }
  if (!state.dmCurrent &&
      !iCanInChannel(channelById(state.currentChannel), "speak")) {
    toast("🔇 Você não tem permissão para enviar mensagens neste canal.", 6000);
    return;
  }
  const clientMsgId = newClientMsgId();
  let sent;
  if (state.dmCurrent) {
    const payload = { event: "dm_message", to: state.dmCurrent, content,
      client_msg_id: clientMsgId };
    if (replyingTo && isDmMessage(replyingTo) &&
        dmOtherNick(replyingTo, state.name).toLowerCase() ===
          state.dmCurrent.toLowerCase())
      payload.reply_to_id = replyingTo.id;
    sent = send(payload);
  } else {
    const payload = { event: "message", channel_id: state.currentChannel, content,
      client_msg_id: clientMsgId };
    if (replyingTo && replyingTo.channel_id === state.currentChannel)
      payload.reply_to_id = replyingTo.id;
    if (!await confirmMassMentionIfNeeded(content, payload)) return; // texto fica na caixa
    sent = send(payload);
  }
  if (!sent) {
    toast("Sem conexão — sua mensagem ficou no campo, tente de novo ao reconectar.");
    return;
  }
  registerPendingSend(clientMsgId, draftKey(), content);
  clearReply(true);
  input.value = "";
  deleteDraft(draftKey());
  closeAutocomplete();
  resizeComposer(); // volta a 1 linha
}
// Erro com restore (2.7.0): o servidor devolve o que foi recusado e o
// texto não some — volta à caixa, junta ao digitado ou vira rascunho
// do destino, com a resposta pendente restaurada quando der.
function applyRestore(restore) {
  if (!restore || typeof restore !== "object") return "";
  const content = String(restore.content ?? "");
  let restoreKey = null;
  let deadChannelRestore = false;
  let list = [];
  if (restore.kind === "dm" && restore.to) {
    restoreKey = "dm:" + String(restore.to).toLowerCase();
    list = state.dms[dmListKey(restore.to)] || [];
  } else if (restore.kind === "channel" && restore.channel_id) {
    const chan = channelById(restore.channel_id);
    restoreKey = (chan && chan.type === "voice" ? "voice:" : "chan:") +
      restore.channel_id;
    list = state.messages[restore.channel_id] || [];
    // 2.16.0 (item 15): canal apagado/privado — o texto volta p/
    // a caixa atual em vez de rascunho de destino morto
    const plan = restoreDestPlan({ kind: "channel",
      channelKnown: !!chan, currentKey: draftKey(), restoreKey });
    if (plan.deadChannel) {
      restoreKey = plan.key;
      deadChannelRestore = true;
    }
  }
  if (!restoreKey) return "";
  const nowServer = Date.now() + state.serverOffsetMs;
  const foundByText = list.some((m) =>
    messageAuthorId(m) === myUserId &&
    Math.abs(nowServer - (m.timestamp || 0)) < 60000 &&
    ((content.trim() && String(m.content || "").trim() === content.trim()) ||
     (restore.attachment_id && m.attachment &&
      m.attachment.id === restore.attachment_id)) &&
    (!restore.reply_to_id ||
     (m.reply_to && m.reply_to.id === restore.reply_to_id)));
  // item 68: com client_msg_id a decisão é exata; sem ele (servidor
  // antigo), dois envios iguais recentes não deixam a heurística de
  // texto engolir o segundo.
  const identicalRecentSends = [...pendingSends.values()].filter((v) =>
    v.destKey === restoreKey &&
    v.content.trim() === content.trim() &&
    Date.now() - v.at < 60000).length;
  const alreadyPosted = restorePostedPlan({
    clientMsgId: restore.client_msg_id || "",
    pendingIds: [...pendingSends.keys()],
    ackedIds: [...ackedSends],
    foundById: false, // ack é a prova de postou; sem ack, não postou
    foundByText,
    identicalRecentSends,
  });
  if (restore.client_msg_id) {
    pendingSends.delete(restore.client_msg_id);
    pendingAttachmentSends.delete(restore.client_msg_id); // 35
  }
  const input = $("msg-input");
  const currentKey = draftKey();
  const decision = restoreDecision({
    content, currentKey, restoreKey,
    currentValue: input ? input.value : "",
    existingDraft: draftText(restoreKey),
    alreadyPosted,
  });
  if (decision.action === "ignore-posted") return "";
  let note = "";
  if (decision.action === "fill-current" ||
      decision.action === "merge-current") {
    input.value = decision.text;
    setDraft(currentKey, decision.text);
    resizeComposer();
    closeAutocomplete();
    note = decision.action === "merge-current"
      ? " Seu texto foi juntado ao que já estava na caixa."
      : " Seu texto voltou para a caixa.";
  } else if (decision.action === "save-draft" ||
             decision.action === "merge-draft") {
    setDraft(restoreKey, decision.text);
    note = decision.action === "merge-draft"
      ? " Seu texto foi juntado ao rascunho daquele destino (✏️ na lista)."
      : " Seu texto ficou guardado como rascunho daquele destino (✏️ na lista).";
  } else if (decision.action !== "ignore-empty") {
    note = " Seu texto já estava guardado.";
  }
  if (decision.text.length > 2000)
    note += " Ficou maior que o limite de uma mensagem: envie em partes.";
  if (deadChannelRestore && decision.action !== "ignore-empty")
    note += " O canal de destino não está mais disponível: confira o destino antes de enviar de novo.";
  if (restore.attachment_id && decision.action !== "ignore-posted")
    note += " O anexo não voltou junto: envie o arquivo de novo.";
  if (restore.reply_to_id && !deadChannelRestore) {
    const original = list.find((m) => m.id === restore.reply_to_id);
    if (original && currentKey === restoreKey &&
        decision.action !== "ignore-empty") {
      setReply(original);
    } else if (original || decision.action === "ignore-empty") {
      pendingReplyByDest.set(restoreKey, restore.reply_to_id);
      if (currentKey === restoreKey) tryRestorePendingReply();
      else note += " A resposta também ficou guardada para quando você voltar àquele destino.";
    }
  }
  return note;
}


// ---------------------------------------------------------------------------
// Leva 2: anexos, emoji, menus (DM/dono), soundboard, foto de perfil
// ---------------------------------------------------------------------------
function uploadHeaders(filename) {
  return {
    "X-FST-Name": encodeURIComponent(state.name),
    "X-FST-User-Id": myUserId,
    "X-FST-Device-Secret": myDeviceSecret,
    "X-FST-Filename": encodeURIComponent(filename),
    "X-FST-Senha": encodeURIComponent(state.senha || ""),
    "X-FST-Pin": encodeURIComponent(state.pinCode || ""),
  };
}
// pós-2.23.0 (14): upload com progresso de verdade (XHR — fetch
// não expõe progresso de envio). Mesmo prazo, mesmo cancelar
// (sinal externo) e mesmos erros em português do fetchComPrazo.
function xhrUploadJson(url, headers, blob, kind, sinal, onProgress) {
  return new Promise((resolve, reject) => {
    const xhr = new XMLHttpRequest();
    let userCancelled = false;
    const fail = (code, timedOut) => {
      const err = new Error(fetchErrorText(kind,
        code === "network" ? "" : "AbortError", userCancelled, timedOut));
      err.code = code;
      reject(err);
    };
    xhr.open("POST", url, true);
    xhr.timeout = fetchTimeoutFor(kind);
    for (const [k, v] of Object.entries(headers))
      xhr.setRequestHeader(k, v);
    if (xhr.upload && typeof onProgress === "function") {
      xhr.upload.addEventListener("progress", (e) => {
        try {
          onProgress(e.lengthComputable && e.total > 0
            ? Math.min(100, Math.round((e.loaded / e.total) * 100))
            : null, e.loaded || 0, e.total || blob.size || 0);
        } catch { /* barra é enfeite: nunca quebra o upload */ }
      });
    }
    const onAbort = () => {
      userCancelled = true;
      try { xhr.abort(); } catch {}
    };
    if (sinal) {
      if (sinal.aborted) { onAbort(); fail("cancelled", false); return; }
      sinal.addEventListener("abort", onAbort, { once: true });
    }
    const cleanup = () => {
      if (sinal) sinal.removeEventListener("abort", onAbort);
    };
    xhr.addEventListener("load", () => {
      cleanup();
      let data = {};
      try { data = JSON.parse(xhr.responseText || "{}"); } catch {}
      resolve({ ok: xhr.status >= 200 && xhr.status < 300,
        status: xhr.status, data });
    });
    xhr.addEventListener("error", () => { cleanup(); fail("network", false); });
    xhr.addEventListener("timeout", () => { cleanup(); fail("timeout", true); });
    xhr.addEventListener("abort", () => {
      cleanup();
      fail(userCancelled ? "cancelled" : "timeout", !userCancelled);
    });
    xhr.send(blob);
  });
}
async function uploadBlob(blob, filename, avatar = false, channelId = "", sinal, dmTo = "", onProgress = null) {
  const check = validateUploadFile({ name: filename, size: blob.size }, avatar);
  if (!check.ok) throw new Error(check.error);
  const headers = { ...uploadHeaders(filename),
    "Content-Type": blob.type || check.mime };
  // anexo de canal: servidor confere a permissão já no upload (56)
  if (channelId && !avatar) headers["X-FST-Channel-Id"] = channelId;
  // anexo de DM vinculado à conversa (item 46 da auditoria 2.12.0)
  if (dmTo && !avatar) headers["X-FST-Dm-To"] = encodeURIComponent(dmTo);
  const { ok, status, data } = await xhrUploadJson(
    avatar ? "/api/avatar" : "/api/upload",
    headers, blob, avatar ? "avatar" : "upload", sinal, onProgress);
  if (!ok) throw new Error(data.error || `O servidor recusou o arquivo (erro ${status}).`);
  return data; // {id,name,size,mime,kind,url}
}
// Envia arquivos um a um; o texto digitado vai junto do primeiro.
// Destino, legenda e resposta são capturados no INÍCIO: trocar de
// canal/DM durante o upload não desvia o arquivo, e um segundo
// envio simultâneo espera o primeiro terminar (trava simples).
let sendingFiles = false;
let uploadAbort = null; // AbortController do upload em andamento (37)
async function sendFiles(files) {
  const list = [...files].filter(Boolean);
  if (!list.length) return;
  if (sendingFiles) {
    toast("📎 Já tem um envio em andamento — aguarde ele terminar.");
    return;
  }
  if (!state.authed) { toast("Você ainda não entrou. Aguarde a conexão."); return; }
  if (state.rulesPending) { maybeShowRules(); return; }
  if (state.voiceChatChannel && voice.channelId !== state.voiceChatChannel) {
    toast("Entre na sala de voz para escrever no chat dela.");
    return;
  }
  if (!state.dmCurrent &&
      !iCanInChannel(channelById(state.currentChannel), "attach")) {
    toast("📎 Você não tem permissão para anexar arquivos neste canal.", 6000);
    return;
  }
  const destDm = state.dmCurrent;
  const destChannel = state.currentChannel;
  const destKey = draftKey();
  const rawCaption = $("msg-input").value;
  const caption = rawCaption.trim();
  const replyId = replyingTo && (destDm
    ? isDmMessage(replyingTo) &&
      dmOtherNick(replyingTo, state.name).toLowerCase() === destDm.toLowerCase()
    : replyingTo.channel_id === destChannel)
    ? replyingTo.id : null;
  if (composerCharState(caption).over) {
    toast(`Legenda com ${messageCharCount(caption)} caracteres — o limite é ${MESSAGE_MAX_CHARS}. Encurte ou envie o texto em partes; o arquivo não foi enviado.`, 7000);
    return;
  }
  const confirmPayload = {};
  sendingFiles = true; // trava já: confirmar é assíncrono agora
  if (!destDm && caption &&
      !await confirmMassMentionIfNeeded(caption, confirmPayload)) {
    sendingFiles = false;
    return;
  }
  const bar = $("attach-bar");
  uploadAbort = new AbortController();
  let first = true;
  let entregues = 0;
  try {
    for (const file of list) {
      const name = file.name || `print-${new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-")}.png`;
      // item 37: barra com botão Cancelar — upload travado não prende
      // os próximos anexos até recarregar a página
      bar.innerHTML = "";
      const label = document.createElement("span");
      label.className = "attach-label"; // Etapa A (36): reticencias
      label.title = name;
      label.textContent = `Enviando ${name} (${formatBytes(file.size)})…`;
      const cancelBtn = document.createElement("button");
      cancelBtn.type = "button";
      cancelBtn.className = "btn-small attach-cancel";
      cancelBtn.textContent = "Cancelar envio";
      cancelBtn.addEventListener("click", () => {
        if (uploadAbort) uploadAbort.abort();
      });
      // pós-2.23.0 (14): barra + percentual do envio
      const progress = document.createElement("progress");
      progress.className = "attach-progress";
      progress.max = 100;
      progress.value = 0;
      progress.setAttribute("aria-label", "Progresso do envio de " + name);
      const pct = document.createElement("span");
      pct.className = "attach-pct";
      pct.textContent = "0%";
      bar.append(label, progress, pct, cancelBtn);
      bar.classList.remove("hidden");
      try {
        const up = await uploadBlob(file, name, false,
          destDm ? "" : destChannel, uploadAbort.signal, destDm || "",
          (percent, loaded, total) => {
            if (percent == null) {
              progress.removeAttribute("value"); // indeterminado
              pct.textContent = formatBytes(loaded) +
                (total ? " de " + formatBytes(total) : "");
            } else {
              progress.value = percent;
              pct.textContent = percent + "%";
            }
            label.textContent = `Enviando ${name} (${formatBytes(file.size)})…`;
          });
        const content = first ? caption : "";
        const clientMsgId = newClientMsgId();
        let sent;
        if (destDm) {
          const payload = { event: "dm_message", to: destDm, content, attachment_id: up.id, client_msg_id: clientMsgId };
          if (first && replyId) payload.reply_to_id = replyId;
          sent = send(payload);
        } else {
          const payload = { event: "message", channel_id: destChannel, content, attachment_id: up.id, client_msg_id: clientMsgId };
          if (first && replyId) payload.reply_to_id = replyId;
          if (first && confirmPayload.confirm_mass_mention)
            payload.confirm_mass_mention = true;
          sent = send(payload);
        }
        // 35: subiu mas nao entregou = fila p/ reconectar (sem
        // re-upload); entregou = aguarda ack/eco p/ nao duplicar
        trackAttachmentSend({
          id: clientMsgId,
          payload: destDm
            ? { event: "dm_message", to: destDm, content,
                attachment_id: up.id, client_msg_id: clientMsgId,
                ...(first && replyId ? { reply_to_id: replyId } : {}) }
            : { event: "message", channel_id: destChannel, content,
                attachment_id: up.id, client_msg_id: clientMsgId,
                ...(first && replyId ? { reply_to_id: replyId } : {}),
                ...(first && confirmPayload.confirm_mass_mention
                  ? { confirm_mass_mention: true } : {}) },
          destKey, content, name,
          state: sent ? "sent" : "queued", at: Date.now(),
        });
        if (!sent)
          toast("📎 O arquivo subiu, mas a conexão caiu — envio guardado e retoma sozinho ao reconectar, sem subir de novo.", 8000);
        registerPendingSend(clientMsgId, destKey, content);
        entregues++;
        if (first) {
          deleteDraft(destKey);
          // só limpa o campo se ele ainda mostra a legenda capturada
          // (texto novo digitado durante o upload não some)
          if (draftKey() === destKey && $("msg-input").value === rawCaption) {
            $("msg-input").value = "";
            resizeComposer();
          }
          if (replyingTo && replyingTo.id === replyId) clearReply(true);
        }
        first = false;
      } catch (e) {
        toast("📎 " + e.message, 7000);
        // prazo/cancelamento/rede: para a fila aqui (os próximos
        // travariam igual) e libera o envio — legenda fica no campo
        if (e.code === "timeout" || e.code === "cancelled" ||
            e.code === "network") {
          const restantes = list.length - entregues;
          if (restantes > 1)
            toast(`📎 ${restantes} arquivo(s) não foram enviados. Tente de novo quando a conexão voltar.`, 7000);
          break;
        }
      }
    }
  } finally {
    sendingFiles = false;
    uploadAbort = null;
    bar.classList.add("hidden");
    bar.textContent = "";
    delete bar.dataset.pendingAttachment;
    renderPendingAttachmentBar(); // 35: uncertain volta a aparecer
    // 29: foco so volta se nenhum modal aberto e compositor visivel
    const input = $("msg-input");
    if (uploadFocusPlan({
      modalOpen: !!topOpenModal() ||
        !$("msg-sheet-wrap").classList.contains("hidden") ||
        !$("lightbox").classList.contains("hidden"),
      composerVisible: !!(input && input.offsetParent !== null),
    })) focusComposer();
  }
}
// Etapa A (34): lightbox com botao de fechar visivel, legenda
// (nome do arquivo), foco no fechar ao abrir e retorno do foco
// ao fechar — antes era so a imagem, sem saida evidente no toque.
let lightboxReturnFocus = null;
function openLightbox(url, caption) {
  const safe = safeMediaUrl(url, "image"); // 34
  if (!safe) return;
  closeDrawerForOverlay("lightbox");
  const img = $("lightbox-img");
  // pós-2.29.0 (6): estado da imagem anterior (GIF congelado por
  // "reduzir animações") não vaza p/ a nova — sem limpar, o
  // frozenSrc velho impedia congelar a nova e o sync restaurava a
  // antiga por cima. Limpa antes de trocar; o load congela a nova
  // se reduzir animações estiver ligado.
  delete img.dataset.frozenSrc;
  delete img.dataset.animatedSrc;
  img.src = safe;
  if (img.complete && img.naturalWidth) freezeAnimatedImage(img);
  img.alt = caption || "Imagem ampliada";
  const cap = $("lightbox-caption");
  if (cap) {
    cap.textContent = caption || "";
    // pós-2.31.1 (30): legenda longa é cortada com reticências
    // (CSS) — o title mostra o nome inteiro ao passar o mouse
    if (caption) cap.title = caption;
    else cap.removeAttribute("title");
    cap.classList.toggle("hidden", !caption);
  }
  if (!lightboxReturnFocus || !document.contains(lightboxReturnFocus))
    lightboxReturnFocus = document.activeElement;
  $("lightbox").classList.remove("hidden");
  const closeBtn = $("lightbox-close");
  if (closeBtn) closeBtn.focus();
}
function closeLightbox() {
  const box = $("lightbox");
  if (!box || box.classList.contains("hidden")) return;
  box.classList.add("hidden");
  // Etapa B (77): não retém a imagem ampliada na memória/DOM fechado
  const img = $("lightbox-img");
  if (img) {
    img.removeAttribute("src"); img.alt = "";
    delete img.dataset.frozenSrc; // (6) idem ao fechar
    delete img.dataset.animatedSrc;
  }
  const cap = $("lightbox-caption");
  if (cap) { cap.textContent = ""; cap.removeAttribute("title"); }
  if (lightboxReturnFocus && document.contains(lightboxReturnFocus) &&
      lightboxReturnFocus.offsetParent !== null)
    lightboxReturnFocus.focus();
  lightboxReturnFocus = null;
}

// --- seletor de emoji (inserir no texto ou reagir) ---
let emojiPickCallback = null;
let emojiReturnFocus = null;
let emojiPanelBuilt = false;
function buildEmojiPanelOnce(panel) {
  if (emojiPanelBuilt) return;
  emojiPanelBuilt = true;
  let html = "";
  for (const cat of EMOJI_CATEGORIES) {
    html += `<h5>${escapeHtml(cat.label)}</h5><div class="emoji-grid">`;
    if (cat.id === "fst")
      html += `<button data-emoji=":fst:" tabindex="-1" title="Logo do FST" aria-label="Logo do FST"><img src="logo.png" alt="FST" decoding="async"></button>`;
    html += cat.emojis.map((e) =>
      `<button data-emoji="${e}" tabindex="-1" title="${e}" aria-label="Emoji ${e}">${e}</button>`).join("");
    html += `</div>`;
  }
  panel.innerHTML = html;
  panel.addEventListener("click", (e) => {
    const btn = e.target.closest && e.target.closest("[data-emoji]");
    if (!btn) return;
    const picked = btn.dataset.emoji;
    const cb = emojiPickCallback;
    closeEmojiPanel();
    if (cb) cb(picked === ":fst:" && cb.reaction ? "fst-logo" : picked);
  });
  panel.addEventListener("keydown", (e) => {
    const btn = e.target.closest && e.target.closest("[data-emoji]");
    if (!btn) return;
    const btns = [...panel.querySelectorAll("[data-emoji]")];
    const i = btns.indexOf(btn);
    // 2.20.0 (65): colunas reais da grade deste emoji (mesma
    // linha = mesmo offsetTop), nao estimativa por largura
    const grid = btn.closest(".emoji-grid");
    const gridBtns = grid ? [...grid.querySelectorAll("[data-emoji]")] : btns;
    const firstTop = gridBtns[0] ? gridBtns[0].offsetTop : btn.offsetTop;
    const cols = Math.max(1,
      gridBtns.filter((b) => b.offsetTop === firstTop).length);
    // pos-2.21.2 (16): Home/End dentro desta grade/categoria
    const next = emojiPanelNextIndex(i, e.key, cols, btns.length,
      gridBtns.length ? btns.indexOf(gridBtns[0]) : 0,
      gridBtns.length);
    if (next < 0) return;
    e.preventDefault();
    const target = btns[next];
    btns.forEach((b) => { b.tabIndex = -1; });
    target.tabIndex = 0;
    target.focus();
  });
}
function openEmojiPanel(x, y, onPick) {
  // pós-2.28.0 (6): pelo teclado (0,0) ancora no botão focado
  const anchor = anchoredPoint(x, y, true);
  x = anchor.keyboard ? anchor.x - 40 : x;
  y = anchor.keyboard ? anchor.y : y;
  closeDrawerForOverlay("emoji");
  closeStageMoreMenu();
  closeSoundboardPanel();
  emojiPickCallback = onPick;
  if (!emojiReturnFocus || !document.contains(emojiReturnFocus))
    emojiReturnFocus = document.activeElement;
  const panel = $("emoji-panel");
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-label", "Escolher emoji");
  buildEmojiPanelOnce(panel); // pos-2.22.0 (14): nao reconstrói
  // item 6: mede o painel real (com teto e rolagem) e ancora acima
  // do ponto, sempre dentro da tela
  panel.style.width = Math.min(340, Math.max(0, innerWidth - 16)) + "px";
  positionFloating(panel, x + 40, y, { alignRight: true, preferAbove: true });
  const btns = [...panel.querySelectorAll("[data-emoji]")];
  btns.forEach((b, i) => { b.tabIndex = i === 0 ? 0 : -1; });
  // Etapa A (68): abrir move o foco p/ dentro do painel (setas
  // navegam); fechar devolve (closeEmojiPanel ja fazia o retorno).
  if (btns[0]) btns[0].focus();
}
function closeEmojiPanel(opts = {}) {
  const panel = $("emoji-panel");
  if (!panel || panel.classList.contains("hidden")) return;
  panel.classList.add("hidden");
  if (opts.restoreFocus !== false && emojiReturnFocus &&
      document.contains(emojiReturnFocus) &&
      emojiReturnFocus.offsetParent !== null &&
      panel.contains(document.activeElement))
    emojiReturnFocus.focus();
  emojiReturnFocus = null;
}
function insertAtCursor(input, text) {
  const start = input.selectionStart ?? input.value.length;
  const end = input.selectionEnd ?? input.value.length;
  input.value = input.value.slice(0, start) + text + input.value.slice(end);
  const pos = start + text.length;
  input.focus();
  input.setSelectionRange(pos, pos);
  if (input.id === "msg-input") { saveDraft(); resizeComposer(); }
}


// --- autocompletar na caixa de mensagem (@ # : /) ---
let autocomplete = null; // {ctx, items, index}
function autocompleteItems(ctx) {
  const q = ctx.query;
  if (ctx.kind === "command")
    return HOUSE_COMMANDS.filter((c) => foldStartsWith(c.name, q))
      .map((c) => ({ label: "/" + c.name, hint: c.desc, insert: "/" + c.name + " " }));
  if (ctx.kind === "mention") {
    const mass = [];
    if (!state.dmCurrent) {
      if (foldStartsWith("todos", q) || foldText("todos").includes(foldText(q)))
        mass.push({ label: "@todos", hint: "avisa todo mundo", insert: "@todos " });
      for (const role of state.roles || []) {
        const token = roleMentionToken(role.name);
        if (token && foldText(token).includes(foldText(q)) &&
            !mass.some((x) => x.label.toLowerCase() === ("@" + token).toLowerCase()))
          mass.push({ label: "@" + token, hint: "cargo " + role.name,
                      insert: "@" + token + " " });
      }
    }
    const names = new Map();
    for (const u of state.users) if (u.name) names.set(u.name.toLowerCase(), u.name);
    // pós-2.23.0 (37): offline com a capitalização de verdade
    // (knownMembers/resumos guardam o apelido como ele é; a chave
    // de profiles é minúscula e sugeria "@rafael" p/ "Rafael")
    for (const m of state.knownMembers || [])
      if (m.name && !names.has(m.name.toLowerCase()))
        names.set(m.name.toLowerCase(), m.name);
    for (const dm of state.dmSummaries || [])
      if (dm.nick && !names.has(dm.nick.toLowerCase()))
        names.set(dm.nick.toLowerCase(), dm.nick);
    for (const key of Object.keys(state.profiles || {}))
      if (!names.has(key)) names.set(key, key);
    // pós-2.23.0 (37): não sugere a si mesmo
    names.delete(String(state.name || "").toLowerCase());
    const people = [...names.values()]
      .filter((n) => foldText(n).includes(foldText(q)) &&
        !mass.some((x) => x.label.toLowerCase() === ("@" + n).toLowerCase()))
      .sort((a, b) => a.localeCompare(b))
      .map((n) => ({ label: "@" + n, hint: "", insert: "@" + n + " " }));
    return [...mass, ...people].slice(0, 8);
  }
  if (ctx.kind === "channel")
    // pós-2.23.0 (37): sala de voz também aparece, mas sem '#'
    // (o '#' é do canal de texto; voz entra com 🔊)
    return state.channels.filter((c) =>
        foldText(c.name).includes(foldText(q)))
      .slice(0, 8)
      .map((c) => c.type === "voice"
        ? { label: "🔊 " + c.name, hint: "sala de voz", insert: c.name + " " }
        : { label: "#" + c.name, hint: c.topic || "", insert: "#" + c.name + " " });
  // emoji pelo nome
  return Object.entries(EMOJI_NAMES)
    .filter(([name]) => foldStartsWith(name, q) || foldText(name).includes(foldText(q)))
    .slice(0, 8)
    .map(([name, emoji]) => ({
      label: (emoji === ":fst:" ? "FST" : emoji) + " :" + name + ":",
      hint: "", insert: emoji === ":fst:" ? ":fst: " : emoji + " ",
    }));
}
function closeAutocomplete() {
  autocomplete = null;
  const box = $("autocomplete-box");
  if (box) box.classList.add("hidden");
  const input = $("msg-input");
  if (input) {
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
  }
}
function updateAutocomplete() {
  const input = $("msg-input");
  const box = $("autocomplete-box");
  if (!input || !box) return;
  const ctx = autocompleteContext(input.value, input.selectionStart);
  if (!ctx) { closeAutocomplete(); return; }
  const items = autocompleteItems(ctx);
  if (!items.length) { closeAutocomplete(); return; }
  const keepIndex = autocomplete && autocomplete.ctx.kind === ctx.kind &&
    autocomplete.ctx.start === ctx.start
    ? Math.min(autocomplete.index, items.length - 1) : 0;
  autocomplete = { ctx, items, index: keepIndex };
  box.innerHTML = items.map((it, i) =>
    `<div class="ac-item ${i === keepIndex ? "active" : ""}" data-ac="${i}"
       id="ac-option-${i}" role="option"
       aria-selected="${i === keepIndex ? "true" : "false"}"
       aria-posinset="${i + 1}" aria-setsize="${items.length}">
       <span>${escapeHtml(it.label)}</span>${it.hint ? `<small>${escapeHtml(it.hint)}</small>` : ""}
     </div>`).join("");
  box.classList.remove("hidden");
  input.setAttribute("aria-expanded", "true");
  input.setAttribute("aria-activedescendant", "ac-option-" + keepIndex);
  box.querySelectorAll("[data-ac]").forEach((btn) =>
    btn.addEventListener("mousedown", (e) => {
      e.preventDefault();
      applyAutocomplete(Number(btn.dataset.ac));
    }));
}
function applyAutocomplete(index) {
  if (!autocomplete) return;
  const input = $("msg-input");
  const item = autocomplete.items[index ?? autocomplete.index];
  if (!item) return;
  const start = autocomplete.ctx.start;
  const cursor = input.selectionStart ?? input.value.length;
  input.value = input.value.slice(0, start) + item.insert + input.value.slice(cursor);
  const pos = start + item.insert.length;
  input.focus();
  input.setSelectionRange(pos, pos);
  closeAutocomplete();
  saveDraft();
  resizeComposer();
  onTypingInput();
}
// Auditoria pós-2.32.0 (31): seta só move a seleção nas opções que
// já estão na tela (antes reconstruía a lista e refazia listeners a
// cada seta, e o leitor de tela relia a lista inteira).
function syncAutocompleteSelection() {
  if (!autocomplete) return;
  const box = $("autocomplete-box");
  const input = $("msg-input");
  if (!box || !input) return;
  box.querySelectorAll("[data-ac]").forEach((el, i) => {
    const active = i === autocomplete.index;
    el.classList.toggle("active", active);
    el.setAttribute("aria-selected", active ? "true" : "false");
    if (active && el.scrollIntoView)
      el.scrollIntoView({ block: "nearest" });
  });
  input.setAttribute("aria-activedescendant",
    "ac-option-" + autocomplete.index);
}
// Teclas do autocompletar: true = consumiu a tecla.
function autocompleteKeydown(e) {
  if (!autocomplete) return false;
  if (e.key === "ArrowDown" || e.key === "ArrowUp") {
    e.preventDefault();
    const n = autocomplete.items.length;
    autocomplete.index = (autocomplete.index + (e.key === "ArrowDown" ? 1 : -1) + n) % n;
    syncAutocompleteSelection(); // (31) sem reconstruir as opções
    return true;
  }
  // (31) Tab NÃO é capturado: fecha a lista e o foco anda p/ o
  // próximo controle (aceitar é Enter/clique) — capturar o Tab
  // prendia quem navega por teclado na caixa de mensagem.
  if (e.key === "Tab") {
    closeAutocomplete();
    return false;
  }
  if (e.key === "Enter") {
    e.preventDefault();
    applyAutocomplete();
    return true;
  }
  if (e.key === "Escape") {
    e.preventDefault();
    e.stopPropagation();
    closeAutocomplete();
    return true;
  }
  return false;
}

// --- cartão de perfil completo ---
function memberSinceLabel(name) {
  const ts = state.memberSince[String(name || "").toLowerCase()];
  if (!ts) return "";
  return new Date(ts).toLocaleDateString("pt-BR",
    { day: "2-digit", month: "long", year: "numeric" });
}
let profileCardNick = null; // p/ atualizar ao vivo (item 79)
let profileCardHtml = ""; // pos-2.22.0 (12): assinatura do cartao
function openProfileCard(name) {
  const nick = String(name || "").trim();
  if (!nick) return;
  // pós-2.23.0 (38): spoiler da bio não fica revelado ao trocar
  // de perfil nem ao reabrir o cartão depois de fechar (a
  // atualização ao vivo do MESMO perfil aberto continua sem fechar)
  const resetSpoilers = profileCardNick !== nick ||
    $("profile-modal").classList.contains("hidden");
  profileCardNick = nick;
  const prof = state.profiles[nick.toLowerCase()] || {};
  const online = state.users.find((u) => u.name.toLowerCase() === nick.toLowerCase());
  const status = online ? online.status : (prof.status === "invisible" ? "offline" : prof.status || "offline");
  const activity = online && online.game
    ? presenceSubLabel(online, null, Date.now() + state.serverOffsetMs)
    : (online ? online.activity : prof.activity);
  const since = memberSinceLabel(nick);
  const isMe = nick.toLowerCase() === String(state.name || "").toLowerCase();
  const visiblyOnline = online && online.status !== "invisible" &&
    online.status !== "offline";
  const known = state.knownMembers.find((m) =>
    m.name.toLowerCase() === nick.toLowerCase());
  const seen = !visiblyOnline && known
    ? lastSeenLabel(known.last_seen_at, Date.now() + state.serverOffsetMs)
    : "";
  const mutedPerson = !isMe && isUserMuted(state.notifyPrefs, nick);
  const cardHtml = `
    <div class="pc-banner">${safeMediaUrl(prof.banner, "image")
      ? `<img src="${escapeHtml(safeMediaUrl(prof.banner, "image"))}" alt="" decoding="async" loading="lazy" referrerpolicy="no-referrer" data-img-remove="1">` : ""}</div>
    <div class="pc-body">
      <div class="pc-avatar">${avatarHtml(nick, "avatar pc-avatar-img", prof.avatar)}${statusDotHtml(status)}</div>
      <div class="pc-name" title="${escapeHtml(nick)}">${nameHtml(nick, !!(online && online.is_owner) || state.knownOwnerNames.has(nick.toLowerCase()))}</div>
      <div class="pc-sub" title="${escapeHtml(statusLabel(status))}${activity ? " · " + escapeHtml(activity) : ""}${seen ? " · " + escapeHtml(seen) : ""}">${escapeHtml(statusLabel(status))}${activity ? " · " + escapeHtml(activity) : ""}${seen ? " · " + escapeHtml(seen) : ""}${mutedPerson ? " · 🔕 silenciado(a) para você" : ""}</div>
      ${prof.bio ? `<div class="pc-bio">${renderContent(prof.bio)}</div>` : ""}
      ${since ? `<div class="pc-since">No servidor desde ${escapeHtml(since)}</div>` : ""}
      <div class="pc-actions">
        ${isMe
          ? `<button class="btn-small" data-pc="edit">✏️ Editar meu perfil</button>`
          : `<button class="btn-small" data-pc="dm">💬 Enviar DM</button>
             <button class="btn-small" data-pc="mention">@ Mencionar</button>
             <button class="btn-small" data-pc="mute">${mutedPerson ? "🔔 Dessilenciar" : "🔕 Silenciar pessoa"}</button>`}
        <button class="btn-small" data-pc="close">Fechar</button>
      </div>
    </div>`;
  // pos-2.22.0 (12): presenca de outra pessoa nao reconstrói o
  // cartao (banner/avatar recarregavam e o spoiler revelado fechava)
  if (cardHtml !== profileCardHtml) {
    profileCardHtml = cardHtml;
    $("profile-card").innerHTML = cardHtml;
    wireSpoilers($("profile-card"));
    $("profile-card").querySelectorAll("[data-pc]").forEach((btn) =>
      btn.addEventListener("click", () => {
        const act = btn.dataset.pc;
        if (act === "mute") {
          togglePersonMuted(nick);
          openProfileCard(nick);
          return;
        }
        $("profile-modal").classList.add("hidden");
        if (act === "dm") selectDm(nick);
        else if (act === "edit") openSettings();
        else if (act === "mention") {
          const input = $("msg-input");
          insertAtCursor(input, "@" + nick + " ");
          if (stageIsActive() && !layout.chatOpen) setChatOpen(true);
        }
      }));
  }
  if (resetSpoilers)
    $("profile-card").querySelectorAll("[data-spoiler]")
      .forEach(unrevealSpoilerEl);
  closeDrawerForOverlay("modal");
  $("profile-modal").classList.remove("hidden");
}

// --- regras do servidor (aceite na primeira entrada) ---
let rulesRenderedKey = null; // (33) assinatura do texto já montado
function maybeShowRules() {
  const modal = $("rules-modal");
  if (!modal) return;
  const srv = state.server || {};
  // 2.15.0 (item 3): pendente DENTRO da voz/chamada não é
  // derrubado nem trancado atrás do modal — continua onde está
  // (avisado no applyRulesLive) e a tela aparece ao sair/desligar
  const inVoiceOrCall = !!voice.channelId ||
    ["ringing-out", "ringing-in", "accepting", "active"]
      .includes(dmCall.phase);
  const show = state.authed && state.rulesPending && !state.isOwner &&
    srv.rules_enabled && String(srv.rules_text || "").trim() &&
    !inVoiceOrCall;
  if (!show) { modal.classList.add("hidden"); return false; }
  closeDrawerForOverlay("rules");
  $("rules-title").textContent = "📜 Regras do " + (srv.name || "servidor");
  // Auditoria pós-2.32.0 (33): reconstruir com o modal aberto
  // resetava rolagem, spoiler revelado e foco a cada atualização
  // do servidor. Texto igual = não reconstrói; texto novo preserva
  // rolagem, spoilers revelados (pelo conteúdo) e o foco.
  const rulesKey = String(srv.name || "") + "\n" +
    String(srv.rules_text || "");
  const textEl = $("rules-text");
  if (rulesKey !== rulesRenderedKey) {
    const wasOpen = !modal.classList.contains("hidden");
    const scrollTop = wasOpen ? textEl.scrollTop : 0;
    const revealed = wasOpen
      ? [...textEl.querySelectorAll("[data-spoiler].revealed")]
          .map((sp) => sp.textContent)
      : [];
    const ae = document.activeElement;
    const focusSpoilerIdx = wasOpen && ae &&
        textEl.contains(ae) && ae.hasAttribute("data-spoiler")
      ? [...textEl.querySelectorAll("[data-spoiler]")].indexOf(ae)
      : -1;
    const focusAccept = wasOpen && ae === $("rules-accept");
    rulesRenderedKey = rulesKey;
    textEl.innerHTML = renderContent(srv.rules_text);
    wireSpoilers(textEl);
    if (revealed.length)
      textEl.querySelectorAll("[data-spoiler]").forEach((sp) => {
        const at = revealed.indexOf(sp.textContent);
        if (at >= 0) { revealed.splice(at, 1); revealSpoilerEl(sp); }
      });
    modal.classList.remove("hidden");
    if (wasOpen) {
      textEl.scrollTop = scrollTop;
      if (focusSpoilerIdx >= 0) {
        const sp = textEl.querySelectorAll("[data-spoiler]")
          [focusSpoilerIdx];
        if (sp) sp.focus({ preventScroll: true });
        else $("rules-accept")?.focus({ preventScroll: true });
      } else if (focusAccept)
        $("rules-accept")?.focus({ preventScroll: true });
    }
  } else {
    // reabertura (estava fechado): spoiler/rolagem voltam ao início,
    // igual à reconstrução de antes; aberto, nada é tocado (33)
    if (modal.classList.contains("hidden")) {
      textEl.querySelectorAll("[data-spoiler].revealed")
        .forEach(unrevealSpoilerEl);
      textEl.scrollTop = 0;
    }
    modal.classList.remove("hidden");
  }
  return true;
}

// Item 80: regras mudaram comigo dentro — modal na hora, sem
// precisar sair e entrar. Servidor manda no explícito; sem ele,
// versão/texto novo pede aceite (rulesLiveDecision).
function applyRulesLive(prevServer, explicitPending) {
  const decision = rulesLiveDecision({
    prev: prevServer || {}, next: state.server || {},
    isOwner: state.isOwner,
    explicitPending: typeof explicitPending === "boolean"
      ? explicitPending : undefined,
    acceptedVersion: state.rulesAcceptedVersion,
  });
  const wasPending = state.rulesPending;
  // sem mudança de regras, não mexe numa pendência que já existia
  if (decision.changed || typeof explicitPending === "boolean" ||
      !(state.server && state.server.rules_enabled))
    state.rulesPending = decision.pending;
  if (state.rulesPending && !wasPending) {
    if (voice.channelId || dmCall.phase)
      toast("📜 As regras do servidor mudaram. Você continua na voz/chamada; ao sair, aceite as regras para voltar a conversar e entrar de novo.", 9000);
    else
      toast("📜 As regras do servidor mudaram — aceite para continuar conversando.", 7000);
  }
  maybeShowRules();
}

// Item 79: painéis abertos refletem presença/permissão nova sem
// fechar nem perder o foco — perfil, menu, busca, fixadas, menções
// e o snapshot do admin (com a edição em andamento preservada).
let adminSnapshotTimer = null;
function scheduleAdminSnapshot() {
  if (!adminIsOpen()) return;
  clearTimeout(adminSnapshotTimer);
  adminSnapshotTimer = setTimeout(requestAdminSnapshot, 350);
}
function refreshOpenPanels() {
  const profileModal = $("profile-modal");
  if (profileModal && !profileModal.classList.contains("hidden") &&
      profileCardNick) {
    const ae = document.activeElement;
    const act = ae && profileModal.contains(ae) ? ae.dataset.pc : null;
    openProfileCard(profileCardNick);
    if (act) {
      const btn = profileModal.querySelector(`[data-pc="${act}"]`);
      if (btn) btn.focus();
    }
  }
  refreshContextMenu();
  if (!$("pins-panel").classList.contains("hidden")) renderPinsPanel();
  if (!$("mentions-panel").classList.contains("hidden")) renderMentionsPanel();
  if (!$("search-panel").classList.contains("hidden") &&
      $("search-input").value.trim().length >= 2)
    renderSearchPanel(false); // DM usa o cache; canal relê a lista local
  updateAttachPermission();
  updateVoiceButtons();
  scheduleAdminSnapshot();
}

// --- menu de contexto (membro / canal) ---
// Estado do menu aberto p/ atualizar ao vivo (item 79): quem abriu
// registra como reconstruir; presença/permissão nova reconstrói sem
// fechar na cara da pessoa (exceto arrastando um slider).
let contextMenuState = null; // {rebuild, x, y}
let contextMenuReturnFocus = null;
let contextMenuRefreshPending = false; // 2.17.0 (item 24)
function openContextMenu(x, y, headHtml, items, opts = {}) {
  // pós-2.28.0 (6): pelo teclado (Enter/Menu = 0,0) o menu nasce
  // junto ao elemento focado e o foco entra nele (setas/Esc já
  // funcionam com o foco dentro; fechar devolve ao gatilho)
  const anchor = anchoredPoint(x, y);
  if (anchor.keyboard && !opts.keepAnchor) { x = anchor.x; y = anchor.y; }
  const keyboardOpen = anchor.keyboard;
  closeDrawerForOverlay("menu"); // menu de canal/DM/membro por cima (item 1)
  closeStageMoreMenu();
  closeSoundboardPanel();
  closeEmojiPanel({ restoreFocus: false });
  const menu = $("context-menu");
  // 2.17.0 (item 24): reconstrução preserva rolagem e o item focado
  // (pelo rótulo — índice muda quando item entra/sai)
  const wasOpen = !menu.classList.contains("hidden");
  const capMenu = wasOpen ? capturePanelState(menu) : null;
  const focusedLabel = wasOpen && menu.contains(document.activeElement)
    ? document.activeElement.textContent.trim() : "";
  if (!opts.keepReturnFocus &&
      (!contextMenuReturnFocus || !menu.contains(document.activeElement)))
    contextMenuReturnFocus = document.activeElement;
  contextMenuState = opts.rebuild
    ? { rebuild: opts.rebuild, x, y } : null;
  menu.className = opts.className || ""; // estilo e pelo #context-menu
  // Auditoria pós-2.32.0 (18): menu só admite menuitem/separador.
  // Com slider/checkbox dentro, o contêiner é um diálogo não-modal
  // (os controles mantêm o papel nativo); só ações = menu de verdade.
  const hasFormControl = items.some((it) => it.slider || it.checkbox);
  menu.setAttribute("role", hasFormControl ? "dialog" : "menu");
  menu.setAttribute("aria-label", opts.label || "Opções");
  // item 27: o cabeçalho (nome/subtítulo) não é item de menu —
  // dentro de role=menu ele era filho inválido e o leitor tropeçava
  // nele entre os menuitems. Ele vira só visual (aria-hidden) e o
  // texto dele entra no nome do menu/diálogo logo abaixo.
  menu.innerHTML =
    (headHtml ? `<div class="ctx-head-wrap" aria-hidden="true">${headHtml}</div>` : "") +
    items.map((it, i) =>
    it.sep ? `<div class="ctx-sep" role="separator"></div>`
      : it.slider ? `<label class="ctx-slider"><span>${escapeHtml(it.slider.label)}</span><input type="range" min="0" max="200" step="5" value="${clampUserVolume(it.slider.value)}" data-ctx-slider="${i}" data-unit="%" aria-valuetext="${clampUserVolume(it.slider.value)}%" aria-label="${escapeHtml(String(it.slider.label).replace(/^[^\wÀ-ÿ]+/, ""))}"><b data-ctx-slider-label="${i}">${clampUserVolume(it.slider.value)}%</b></label>`
      : it.checkbox ? `<label class="ctx-slider ctx-check"><span>${escapeHtml(it.checkbox.label)}</span><input type="checkbox" ${it.checkbox.checked ? "checked" : ""} data-ctx-check="${i}"></label>`
      : `<button class="ctx-item ${it.danger ? "danger" : ""}"${hasFormControl ? "" : ' role="menuitem"'} tabindex="-1" data-ctx="${i}"${it.title ? ` title="${escapeHtml(it.title)}"` : ""}>${escapeHtml(it.label)}</button>`
  ).join("");
  // item 27: nome do menu/diálogo = cabeçalho visual (aria-hidden)
  if (!opts.label) {
    const headText = [...menu.querySelectorAll(".ctx-head, .ctx-sub")]
      .map((el) => el.textContent.trim()).filter(Boolean).join(" — ");
    if (headText) menu.setAttribute("aria-label", "Opções: " + headText);
  }
  menu.querySelectorAll("[data-ctx-slider]").forEach((input) =>
    input.addEventListener("input", () => {
      const it = items[Number(input.dataset.ctxSlider)];
      const lbl = menu.querySelector(
        `[data-ctx-slider-label="${input.dataset.ctxSlider}"]`);
      if (lbl) lbl.textContent = clampUserVolume(input.value) + "%";
      if (it && it.slider && it.slider.onInput)
        it.slider.onInput(clampUserVolume(input.value));
    }));
  menu.querySelectorAll("[data-ctx-check]").forEach((input) =>
    input.addEventListener("change", () => {
      const it = items[Number(input.dataset.ctxCheck)];
      if (it && it.checkbox && it.checkbox.onChange)
        it.checkbox.onChange(input.checked);
    }));
  // item 6: mede o menu real (teto + rolagem) e posiciona dentro
  // da tela — menu de moderação comprido não nasce fora dela
  positionFloating(menu, x, y, { preferAbove: !!opts.preferAbove });
  const focusables = [...menu.querySelectorAll(
    ".ctx-item, [data-ctx-slider], [data-ctx-check]")];
  menu.querySelectorAll("[data-ctx]").forEach((btn) =>
    btn.addEventListener("click", () => {
      const it = items[Number(btn.dataset.ctx)];
      closeContextMenu();
      if (it && it.fn) it.fn();
    }));
  menu.onkeydown = (e) => {
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
    if (!focusables.length) return;
    e.preventDefault();
    const idx = focusables.indexOf(document.activeElement);
    // pós-2.28.0 (6): seta dá a volta nas pontas (padrão de menu)
    const next = e.key === "Home" ? 0
      : e.key === "End" ? focusables.length - 1
      : idx < 0 ? (e.key === "ArrowDown" ? 0 : focusables.length - 1)
      : (idx + (e.key === "ArrowDown" ? 1 : -1) +
          focusables.length) % focusables.length;
    focusables[next].focus();
  };
  // foco inicial no primeiro item quando abriu pelo teclado ou
  // quando quem chamou pediu (menu da pessoa/⋯ do palco); em
  // reconstrução, o foco volta p/ o mesmo item (2.17.0, item 24)
  if (wasOpen && focusedLabel) {
    const same = focusables.find(
      (el) => el.textContent.trim() === focusedLabel);
    if (same) same.focus({ preventScroll: true });
    if (capMenu) menu.scrollTop = capMenu.scrollTop;
  } else if ((opts.focusFirst || keyboardOpen) && focusables.length)
    focusables[0].focus();
  // atualização adiada (cursor/foco dentro) aplica ao sair do menu
  if (!menu.dataset.refreshWired) {
    menu.dataset.refreshWired = "1";
    const maybeRefresh = () => {
      if (!contextMenuRefreshPending) return;
      if (menu.matches(":hover") || menu.contains(document.activeElement))
        return;
      contextMenuRefreshPending = false;
      refreshContextMenu();
    };
    menu.addEventListener("mouseleave", maybeRefresh);
    menu.addEventListener("focusout", () =>
      setTimeout(maybeRefresh, 0));
  }
}
function closeContextMenu(opts = {}) {
  const menu = $("context-menu");
  if (!menu || menu.classList.contains("hidden")) {
    contextMenuState = null;
    return;
  }
  menu.classList.add("hidden");
  contextMenuState = null;
  contextMenuRefreshPending = false;
  if (opts.restoreFocus !== false && contextMenuReturnFocus &&
      document.contains(contextMenuReturnFocus) &&
      contextMenuReturnFocus.offsetParent !== null &&
      (menu.contains(document.activeElement) ||
       !document.activeElement ||
       document.activeElement === document.body))
    contextMenuReturnFocus.focus();
  contextMenuReturnFocus = null;
}
// Item 79: menu aberto acompanha presença/permissão nova.
// 2.17.0 (item 24): mas NÃO reconstrói com o cursor ou o foco
// dentro do menu — item entrando/saindo mudava o alvo sob o clique
// e dava p/ moderar a pessoa/ação errada. Adia p/ quando sair.
function refreshContextMenu() {
  const menu = $("context-menu");
  if (!menu || menu.classList.contains("hidden") || !contextMenuState)
    return;
  const ae = document.activeElement;
  if (menu.matches(":hover") || (ae && menu.contains(ae))) {
    contextMenuRefreshPending = true;
    return;
  }
  contextMenuRefreshPending = false;
  const { rebuild, x, y } = contextMenuState;
  rebuild(x, y);
}
function ownerAction(action, extra = {}) {
  const sent = send({ event: "owner_action", action, ...extra });
  if (!sent) toast("Sem conexão — a ação não foi enviada. Tente de novo ao reconectar.");
  return sent;
}
// Item 79: campo de moderação/admin só limpa depois que o servidor
// confirma (owner_action_ok da mesma ação) — recusou/caiu, o texto
// continua lá p/ corrigir e tentar de novo.
const pendingFieldClears = new Map(); // action -> [{id, value, checked, reset}]
function clearFieldAfterConfirm(action, id, resetValue = "") {
  const el = $(id);
  if (!el) return;
  const list = pendingFieldClears.get(action) || [];
  list.push({ id, value: el.value, checked: !!el.checked, reset: resetValue });
  pendingFieldClears.set(action, list);
}
function applyPendingFieldClears(action) {
  const list = pendingFieldClears.get(action);
  if (!list) return;
  pendingFieldClears.delete(action);
  for (const item of list) {
    const el = $(item.id);
    if (!el) continue;
    // só limpa se a pessoa não digitou outra coisa no meio-tempo
    if (el.type === "checkbox") {
      if (!!el.checked === item.checked) el.checked = false;
    } else if (el.value === item.value) {
      el.value = item.reset;
    }
  }
}
async function promptTimeout(name, targetId, identity) {
  const mins = await askText(
    `Castigo para ${name}: quantos minutos?`, "10",
    "De 1 a 10080 minutos (7 dias). Ex.: 10, 60, 1440.");
  if (mins === null) return;
  const duration = Math.floor(Number(mins) || 0);
  if (duration < 1 || duration > 10080) { toast("Use de 1 a 10080 minutos."); return; }
  const reason = await askText("Motivo do castigo (opcional, a pessoa vê):", "");
  if (reason === null) return;
  ownerAction("timeout", {
    ...(targetId ? { target_id: targetId } : identity),
    duration_minutes: duration, reason: reason.trim(),
  });
}
function mutePersonMenuItem(nick) {
  return isUserMuted(state.notifyPrefs, nick)
    ? { label: "🔔 Dessilenciar pessoa", fn: () => togglePersonMuted(nick) }
    : { label: "🔕 Silenciar pessoa", fn: () => togglePersonMuted(nick) };
}
// Menu de quem está offline (item 29): mesmo fluxo do online
// (perfil/DM), sem ações de moderação que precisam de sessão viva.
function openOfflineMemberMenu(nick, x, y) {
  if (!nick || nick.toLowerCase() ===
      String(state.name || "").toLowerCase()) return;
  const known = state.knownMembers.find((m) =>
    m.name.toLowerCase() === nick.toLowerCase());
  const seen = known
    ? lastSeenLabel(known.last_seen_at, Date.now() + state.serverOffsetMs)
    : "";
  openContextMenu(x, y,
    `<div class="ctx-head">${nameHtml(nick, state.knownOwnerNames.has(nick.toLowerCase()))}</div>
     <div class="ctx-sub">Offline${seen ? " · " + escapeHtml(seen) : ""}${isUserMuted(state.notifyPrefs, nick) ? " · 🔕 silenciado(a) para você" : ""}</div>`,
    [
      { label: "👤 Ver perfil", fn: () => openProfileCard(nick) },
      { label: "💬 Mensagem direta", fn: () => selectDm(nick) },
      mutePersonMenuItem(nick),
    ], { rebuild: (rx, ry) => openOfflineMemberMenu(nick, rx, ry) });
}
// Menu da linha de DM (itens 28/29): perfil, abrir, silenciar, fechar.
function openDmMenu(nick, x, y) {
  if (!nick || nick.toLowerCase() ===
      String(state.name || "").toLowerCase()) return;
  const online = state.users.find((u) =>
    u.name.toLowerCase() === nick.toLowerCase() &&
    u.status !== "invisible" && u.status !== "offline");
  openContextMenu(x, y,
    `<div class="ctx-head">${nameHtml(nick, !!(online && online.is_owner) || state.knownOwnerNames.has(nick.toLowerCase()))}</div>
     <div class="ctx-sub">Mensagem direta${online ? " · online" : " · offline"}${isUserMuted(state.notifyPrefs, nick) ? " · 🔕 silenciado(a) para você" : ""}</div>`,
    [
      { label: "👤 Ver perfil", fn: () => openProfileCard(nick) },
      { label: "💬 Abrir conversa", fn: () => selectDm(nick) },
      mutePersonMenuItem(nick),
      { sep: true },
      { label: "✕ Fechar conversa neste aparelho",
        fn: () => closeDmConversation(nick) },
    ], { rebuild: (rx, ry) => openDmMenu(nick, rx, ry) });
}
function openMemberMenu(u, x, y) {
  const items = [
    { label: `👤 Ver perfil`, fn: () => openProfileCard(u.name) },
    { label: `💬 Mensagem direta`, fn: () => selectDm(u.name) },
    mutePersonMenuItem(u.name),
  ];
  if (voice.channelId && u.voice_channel === voice.channelId) {
    items.push({ sep: true });
    items.push({ slider: {
      label: "🎙️ Volume da voz", value: userVolumeFor(u.id),
      onInput: (v) => {
        settings.userVolumes[u.user_id || u.id] = v;
        saveSettingsDebounced();
        const peer = voice.peers.get(u.id);
        if (peer) applyPeerVolume(peer);
        renderVoiceTiles();
      },
    } });
    items.push({ slider: {
      label: "🖥️ Volume da transmissão", value: screenVolumeFor(u.id),
      onInput: (v) => { setScreenVolume(u.id, v); renderVoiceTiles(); },
    } });
    items.push({ label: "🩺 Por que não ouço essa pessoa?",
                 fn: () => openVoiceDiag(u) });
  }
  if (!u.is_owner && isMod()) {
    items.push({ sep: true });
    if (can("move_voice")) {
      items.push(u.server_muted
        ? { label: "🎙️ Liberar microfone", fn: () => ownerAction("server_unmute", { target_id: u.id }) }
        : { label: "🔇 Mutar forçado", fn: () => ownerAction("server_mute", { target_id: u.id }) });
      items.push(u.server_deafened
        ? { label: "🎧 Liberar áudio", fn: () => ownerAction("server_undeafen", { target_id: u.id }) }
        : { label: "🔕 Ensurdecer forçado", fn: () => ownerAction("server_deafen", { target_id: u.id }) });
      if (u.voice_channel) {
        for (const c of state.channels.filter((c) => c.type === "voice" && c.id !== u.voice_channel))
          items.push({ label: `↪️ Mover para ${c.private ? "🔒" : "🔊"} ${c.name}`, fn: () => ownerAction("move", { target_id: u.id, channel_id: c.id }) });
        items.push({ label: "📞 Desconectar da voz", danger: true, fn: () => ownerAction("disconnect_voice", { target_id: u.id }) });
      }
    }
    if (can("timeout")) {
      if (u.timeout_until_ms > Date.now())
        items.push({ label: "⏳ Remover castigo", fn: () => ownerAction("untimeout", { target_id: u.id }) });
      else
        items.push({ label: "⏳ Castigo temporário…", fn: () => promptTimeout(u.name, u.id) });
    }
    if (can("kick"))
      items.push({ label: "🚪 Expulsar do servidor", danger: true, fn: async () => {
        if (await askConfirm(`Expulsar ${u.name} do servidor? A pessoa cai agora, mas pode entrar de novo depois.`))
          ownerAction("kick", { target_id: u.id });
      } });
    if (state.isOwner)
      items.push({ label: "⛔ Banir do servidor (dono)", danger: true, fn: async () => {
        if (await askConfirm(`Banir ${u.name} do servidor? A pessoa cai e não consegue entrar de novo até você desbanir no painel.`))
          ownerAction("ban", { target_id: u.id });
      } });
  }
  const vc = u.voice_channel ? channelById(u.voice_channel) : null;
  openContextMenu(x, y,
    `<div class="ctx-head">${nameHtml(u.name, u.is_owner)}</div>
     <div class="ctx-sub" title="${escapeHtml(presenceSubLabel(u, null, Date.now() + state.serverOffsetMs))}${vc ? " · 🔊 " + escapeHtml(vc.name) : ""}">${escapeHtml(presenceSubLabel(u, null, Date.now() + state.serverOffsetMs))}${vc ? " · 🔊 " + escapeHtml(vc.name) : ""}${u.speak_blocked ? " · 🔇 sem permissão de falar" : ""}${u.server_muted ? " · mutado pelo dono" : ""}${u.server_deafened ? " · ensurdecido pelo dono" : ""}</div>`,
    items, { rebuild: (rx, ry) => {
      const fresh = userById(u.id);
      if (fresh) openMemberMenu(fresh, rx, ry);
      else closeContextMenu();
    } });
}
async function promptSlowmode(c) {
  const secs = await askText(
    `Modo lento em #${c.name}: segundos entre mensagens`,
    String(c.slowmode_secs || 0),
    "0 desliga, máximo 3600. Dono/moderadores são isentos.");
  if (secs === null) return;
  const n = Math.floor(Number(secs) || 0);
  if (n < 0 || n > 3600) { toast("Use de 0 a 3600 segundos."); return; }
  ownerAction("set_slowmode", { channel_id: c.id, seconds: n });
}
async function promptChannelPrivacy(c) {
  if (c.private) {
    if (await askConfirm(`Tornar "${c.name}" público? Todo mundo volta a ver o canal.`))
      ownerAction("set_channel_privacy", { channel_id: c.id, private: false, allowed_role_ids: [] });
    return;
  }
  if (!state.roles.length) {
    toast("Crie um cargo no painel (Admin → Cargos) antes de privatizar um canal.", 6000);
    return;
  }
  const list = state.roles.map((r, i) => `${i + 1}. ${r.name}`).join("\n");
  const answer = await askText(
    `Tornar "${c.name}" privado`, "1",
    `Quais cargos podem ver/entrar? Números separados por vírgula (dono e quem tem "ver canais privados" sempre veem):\n${list}`);
  if (answer === null) return;
  const ids = answer.split(",").map((s) => state.roles[Number(s.trim()) - 1])
    .filter(Boolean).map((r) => r.id);
  if (!ids.length) { toast("Nenhum cargo válido escolhido."); return; }
  ownerAction("set_channel_privacy", { channel_id: c.id, private: true, allowed_role_ids: ids });
}
// ---------- diagnóstico "por que não ouço fulano?" (item 86) ----------
let diagUserId = null;
let diagGen = 0;
function openVoiceDiag(u) {
  if (!u) return;
  closeDrawerForOverlay("modal");
  diagUserId = u.id;
  $("diag-modal").classList.remove("hidden");
  renderVoiceDiag();
}
function closeVoiceDiag() {
  diagUserId = null;
  diagGen++;
  $("diag-modal").classList.add("hidden");
}
function diagTrackState(stream, kind) {
  if (!stream) return "não recebida";
  const tracks = kind === "audio" ? stream.getAudioTracks() : stream.getVideoTracks();
  if (!tracks.length) return "não recebida";
  const t = tracks[0];
  if (t.readyState === "ended") return "encerrada";
  return t.muted ? "recebida, mas pausada/muda no momento" : "recebida e ativa";
}
async function renderVoiceDiag() {
  const gen = ++diagGen;
  const u = userById(diagUserId);
  const body = $("diag-body");
  if (!u) { body.innerHTML = `<p class="hint">Essa pessoa saiu da sala.</p>`; return; }
  $("diag-title").textContent = `🩺 Por que não ouço ${u.name}?`;
  body.innerHTML = `<p class="hint">Medindo a conexão…</p>`;
  const peer = voice.peers.get(u.id) || null;
  let summary = summarizePeerDiag([]);
  if (peer && peer.pc) {
    try {
      const reports = [];
      (await peer.pc.getStats()).forEach((r) => reports.push(r));
      summary = summarizePeerDiag(reports);
    } catch { /* sem stats: segue só com presença/volumes */ }
  }
  if (gen !== diagGen || diagUserId !== u.id) return; // fechou/trocou
  const now = Date.now();
  const d = {
    name: u.name,
    muted: !!u.muted,
    deafened: !!u.deafened,
    afkMuted: !!u.afk_muted,
    timeout: !!(u.timeout_until_ms > now),
    serverMuted: !!(u.server_muted || u.server_deafened),
    speakBlocked: !!u.speak_blocked,
    myDeafened: voice.deafened || voice.serverDeafened,
    myAfkMuted: voice.afkMuted,
    myVolumePct: userVolumeFor(u.id),
    hasPeer: !!peer,
    iceState: peer && peer.pc ? peer.pc.iceConnectionState : "",
    relay: summary.relay,
    lossPct: summary.lossPct,
    rttMs: summary.rttMs,
    micTrack: peer ? diagTrackState(peer.remote.micStream, "audio") : "não recebida",
    micTrackState: !peer || !peer.remote.micStream ||
        !peer.remote.micStream.getAudioTracks().length ? "missing"
      : peer.remote.micStream.getAudioTracks()[0].muted ? "muted" : "ok",
    connectionState: peer && peer.pc ? peer.pc.connectionState : "",
  };
  const yn = (b) => b ? "sim" : "não";
  const connLabel = !peer
    ? "sem conexão direta aberta (não estou na sala com essa pessoa ou ela não entrou na voz)"
    : summary.candidatePair
      ? `${summary.relay ? "via relay (TURN — caminho indireto)" : "direta (peer-to-peer)"}` +
        ` · ${summary.localCandidateType || "?"} ↔ ${summary.remoteCandidateType || "?"}` +
        `${summary.protocol ? " · " + summary.protocol.toUpperCase() : ""}`
      : "conectando… (ainda sem caminho escolhido)";
  const num = (v, suffix) => v === null || v === undefined ? "—" : v + suffix;
  const row = (k, v) => `<div class="diag-row"><span>${k}</span><b>${escapeHtml(String(v))}</b></div>`;
  body.innerHTML =
    `<div class="diag-reason">${escapeHtml(diagReason(d))}</div>` +
    row("Conexão", connLabel) +
    (peer ? row("Estado da conexão", `${peer.pc.connectionState} / ICE ${peer.pc.iceConnectionState}`) : "") +
    row("Codec de áudio", summary.audioCodec || "—") +
    row("Codec de vídeo", summary.videoCodec || "—") +
    row("Perda de pacotes (áudio)", num(summary.lossPct, "%")) +
    row("Jitter", num(summary.jitterMs, " ms")) +
    row("Latência (RTT)", num(summary.rttMs, " ms")) +
    row("Trilha do microfone", d.micTrack) +
    row("Trilha da tela", peer ? diagTrackState(peer.remote.screenStream, "video") : "não recebida") +
    row("Áudio da tela", peer ? diagTrackState(peer.remote.screenStream, "audio") : "não recebida") +
    row("Trilha da câmera", peer ? diagTrackState(peer.remote.camStream, "video") : "não recebida") +
    row("Mutado(a)", yn(d.muted)) +
    row("Ensurdecido(a)", yn(d.deafened)) +
    row("Mutado no AFK", yn(d.afkMuted)) +
    row("De castigo", yn(d.timeout)) +
    row("Mutado pelo dono", yn(d.serverMuted)) +
    row("Sem permissão de falar na sala", yn(d.speakBlocked)) +
    row("Você ensurdecido", yn(d.myDeafened)) +
    row("Seu volume da voz dele(a)", d.myVolumePct + "%") +
    row("Seu volume da transmissão dele(a)", screenVolumeFor(u.id) + "%") +
    (settings.duckingEnabled
      ? `<p class="hint">Ducking ligado (${settings.duckingIntensity}%): a tela/YouTube abaixam enquanto alguém fala — a voz nunca abaixa.</p>`
      : "");
}
function openChannelMenu(channelId, x, y) {
  const c = channelById(channelId);
  if (!c) return; // silenciar é para todo mundo (item 28)
  const group = sortedChannelsClient(state.channels.filter((x) =>
    x.type === c.type && (x.category_id || null) === (c.category_id || null)));
  const idx = group.findIndex((x) => x.id === c.id);
  const moveInGroup = (dir) => {
    const j = idx + dir;
    if (j < 0 || j >= group.length) return;
    // move_channel insere antes do índice no grupo sem o canal:
    // subir = índice do vizinho; descer = depois do vizinho
    ownerAction("move_channel", {
      channel_id: c.id, category_id: c.category_id || "",
      index: dir < 0 ? j : j,
    });
  };
  const mode = channelNotifyMode(state.notifyPrefs, c.id);
  const modeItem = (value, label) => ({
    label: (mode === value ? "✓ " : "") + label,
    fn: () => setChannelNotifyMode(c.id, value),
  });
  const items = [
    modeItem("all", "🔔 Avisar tudo"),
    modeItem("mentions", "🔔 Só menções"),
    modeItem("muted", "🔕 Silenciar canal"),
  ];
  const modItemsStart = items.length;
  if (can("manage_channels")) items.push(
    { label: "✏️ Renomear canal", fn: async () => {
        const name = await askText("Novo nome do canal:", c.name);
        if (name && name.trim()) ownerAction("rename_channel", { channel_id: c.id, name: name.trim() });
      } },
    { label: "📝 Editar tópico", fn: async () => {
        const topic = await askText("Tópico do canal (vazio apaga):", c.topic || "");
        if (topic !== null)
          ownerAction("set_channel_topic", { channel_id: c.id, topic: topic.trim() });
      } },
    { label: c.private ? "🔓 Tornar público" : "🔒 Tornar privado…", fn: () => promptChannelPrivacy(c) },
    { label: "⚙️ Permissões e limites…", fn: () => openAdmin("channels") },
    { label: "⬆️ Mover para cima", fn: () => moveInGroup(-1) },
    { label: "⬇️ Mover para baixo", fn: () => moveInGroup(1) },
  );
  if (c.type === "text" && can("timeout"))
    items.push({ label: `🐌 Modo lento${c.slowmode_secs ? ` (${c.slowmode_secs}s)` : ""}…`,
      fn: () => promptSlowmode(c) });
  for (const cat of can("manage_channels") ? (state.categories || []) : []) {
    if (cat.id !== c.category_id)
      items.push({ label: `📁 Mover para a categoria ${cat.name}`,
        fn: () => ownerAction("move_channel", {
          channel_id: c.id, category_id: cat.id, index: 9999 }) });
  }
  if (c.category_id && can("manage_channels"))
    items.push({ label: "📁 Tirar da categoria",
      fn: () => ownerAction("move_channel", {
        channel_id: c.id, category_id: "", index: 9999 }) });
  if (can("manage_channels")) items.push({ label: "🗑️ Apagar canal", danger: true, fn: async () => {
      if (await askConfirm(`Apagar o canal "${c.name}" para todo mundo?${c.type === "text" ? " O histórico dele some junto." : " Quem estiver na voz sai."}`))
        ownerAction("delete_channel", { channel_id: c.id });
    } });
  if (items.length > modItemsStart) items.splice(modItemsStart, 0, { sep: true });
  const modeLabel = mode === "muted" ? "🔕 silenciado para você"
    : mode === "mentions" ? "@ só menções para você" : "avisando tudo";
  openContextMenu(x, y,
    `<div class="ctx-head" title="${escapeHtml(c.name)}">${c.private ? "🔒" : c.type === "voice" ? "🔊" : "#"} ${escapeHtml(c.name)}</div>
     <div class="ctx-sub">${c.private ? "Canal privado — só cargos autorizados veem" : "Opções do canal"} · ${modeLabel}${c.slowmode_secs ? ` · 🐌 modo lento ${c.slowmode_secs}s` : ""}</div>`,
    items, { rebuild: (rx, ry) => {
      if (channelById(c.id)) openChannelMenu(c.id, rx, ry);
      else closeContextMenu();
    } });
}

// --- soundboard: sons sintetizados (WebAudio, sem arquivos) ---
function playSoundboard(sound, fromName, isMe) {
  // no AFK não ouve soundboard (o servidor nem entrega; trava local
  // cobre a corrida de cair no AFK com o evento a caminho)
  if (!canHearSoundboard({
    enabled: settings.soundboardEnabled,
    volume: settings.soundboardVolume,
    deafened: voice.deafened, afkMuted: voice.afkMuted,
  })) return;
  const meta = SOUNDBOARD_SOUNDS.find((x) => x.id === sound);
  $("sb-last").textContent = `${fromName} tocou ${meta ? meta.label : sound}`;
  if (!isMe) toast(`🎛️ ${fromName} tocou ${meta ? meta.label : sound}`, 2600);
  if (!settings.soundboardEnabled || settings.soundboardVolume <= 0) return;
  if (voice.deafened) return; // ensurdecido não ouve o soundboard
  const ctx = ensureSoundCtx();
  if (!ctx) return;
  const master = ctx.createGain();
  master.gain.value = (settings.soundboardVolume / 100) * 0.5;
  master.connect(ctx.destination);
  const t0 = ctx.currentTime + 0.02;
  let lastEnd = t0;
  const tone = (type, f0, f1, start, dur, vol = 0.9) => {
    lastEnd = Math.max(lastEnd, start + dur + 0.05);
    const o = ctx.createOscillator(), g = ctx.createGain();
    o.type = type;
    o.frequency.setValueAtTime(f0, start);
    if (f1 && f1 !== f0) o.frequency.exponentialRampToValueAtTime(Math.max(20, f1), start + dur);
    g.gain.setValueAtTime(0, start);
    g.gain.linearRampToValueAtTime(vol, start + 0.015);
    g.gain.exponentialRampToValueAtTime(0.001, start + dur);
    o.connect(g); g.connect(master);
    o.onended = () => { try { o.disconnect(); } catch {} try { g.disconnect(); } catch {} };
    o.start(start); o.stop(start + dur + 0.05);
  };
  const noise = (start, dur, vol = 0.7, freq = 1800) => {
    lastEnd = Math.max(lastEnd, start + dur + 0.05);
    const len = Math.max(1, Math.floor(ctx.sampleRate * dur));
    const buf = ctx.createBuffer(1, len, ctx.sampleRate);
    const d = buf.getChannelData(0);
    for (let i = 0; i < len; i++) d[i] = (Math.random() * 2 - 1) * (1 - i / len);
    const src = ctx.createBufferSource(); src.buffer = buf;
    const filter = ctx.createBiquadFilter(); filter.type = "bandpass"; filter.frequency.value = freq;
    const g = ctx.createGain(); g.gain.value = vol;
    src.connect(filter); filter.connect(g); g.connect(master);
    src.onended = () => {
      try { src.disconnect(); } catch {}
      try { filter.disconnect(); } catch {}
      try { g.disconnect(); } catch {}
    };
    src.start(start);
  };
  switch (sound) {
    case "buzina": // duas notas de buzina de carro
      tone("sawtooth", 370, 370, t0, 0.55, 0.5);
      tone("sawtooth", 466, 466, t0, 0.55, 0.5);
      break;
    case "palmas":
      for (let i = 0; i < 7; i++) noise(t0 + i * 0.13 + Math.random() * 0.03, 0.07, 0.8, 1500);
      break;
    case "vaia": // "buuu" descendente
      tone("sawtooth", 220, 130, t0, 0.9, 0.55);
      tone("sawtooth", 226, 134, t0, 0.9, 0.4);
      noise(t0, 0.9, 0.12, 500);
      break;
    case "sininho":
      tone("sine", 1568, 1568, t0, 0.7, 0.8);
      tone("sine", 2093, 2093, t0 + 0.12, 0.6, 0.5);
      break;
    case "erro": // buzzer de resposta errada
      tone("square", 140, 140, t0, 0.45, 0.6);
      tone("square", 147, 147, t0, 0.45, 0.4);
      break;
    case "tambor":
      tone("sine", 160, 48, t0, 0.35, 1);
      noise(t0, 0.08, 0.5, 900);
      tone("sine", 160, 48, t0 + 0.22, 0.3, 0.8);
      break;
    case "apito": {
      const o = ctx.createOscillator(), g = ctx.createGain(), lfo = ctx.createOscillator(), lg = ctx.createGain();
      o.type = "sine"; o.frequency.value = 2200;
      lfo.frequency.value = 28; lg.gain.value = 180;
      lfo.connect(lg); lg.connect(o.frequency);
      g.gain.setValueAtTime(0, t0);
      g.gain.linearRampToValueAtTime(0.5, t0 + 0.03);
      g.gain.setValueAtTime(0.5, t0 + 0.45);
      g.gain.exponentialRampToValueAtTime(0.001, t0 + 0.6);
      o.connect(g); g.connect(master);
      lastEnd = Math.max(lastEnd, t0 + 0.7);
      o.onended = () => {
        try { o.disconnect(); } catch {}
        try { lfo.disconnect(); } catch {}
        try { lg.disconnect(); } catch {}
        try { g.disconnect(); } catch {}
      };
      o.start(t0); lfo.start(t0); o.stop(t0 + 0.65); lfo.stop(t0 + 0.65);
      break;
    }
    case "risada": // "ha ha ha" sintetizado: chirps descendentes
      for (let i = 0; i < 5; i++)
        tone("triangle", 700 - i * 45, 430 - i * 30, t0 + i * 0.16, 0.13, 0.85);
      break;
  }
  // item 75: ganho master do soundboard desliga ao fim do som
  setTimeout(() => { try { master.disconnect(); } catch {} },
    Math.max(50, (lastEnd - ctx.currentTime) * 1000 + 100));
}
function renderSoundboard() {
  if (!setInnerHtmlIfChanged($("soundboard-grid"),
      SOUNDBOARD_SOUNDS.map((x) =>
        `<button data-sb="${x.id}">${x.label}</button>`).join("")))
    return; // grade igual: botões e ouvintes ficam
  $("soundboard-grid").querySelectorAll("[data-sb]").forEach((btn) =>
    btn.addEventListener("click", () => {
      if (!voice.channelId) { toast("Entre num canal de voz para usar o soundboard."); return; }
      send({ event: "soundboard", sound: btn.dataset.sb });
    }));
  wireRovingGrid($("soundboard-grid"), "[data-sb]");
}

// --- foto de perfil: recorta quadrado e reduz p/ 256px no navegador ---
// 2.20.0 (60): geração — upload velho não sobrescreve o novo nem
// aplica no perfil se o apelido trocou no meio.
const avatarUploadGate = createGenerationGate();
const bannerUploadGate = createGenerationGate();
// pós-2.21.2 (11): confere origem e dimensões do cabeçalho ANTES
// de decodificar; já decodificada, confere de novo.
async function loadProfileImage(file) {
  const check = profileImageSourceCheck(file);
  if (!check.ok) throw new Error(check.error);
  try {
    const head = new Uint8Array(
      await file.slice(0, 262144).arrayBuffer());
    const size = imageHeaderSize(head);
    if (size) {
      const dimCheck = decodedImageSizeCheck(size.width, size.height);
      if (!dimCheck.ok) throw new Error(dimCheck.error);
    }
  } catch (e) {
    if (e && /grande demais/.test(e.message || "")) throw e;
    // cabeçalho ilegível: a conferência pós-decode abaixo decide
  }
  const url = URL.createObjectURL(file);
  try {
    const img = await new Promise((res, rej) => {
      const i = new Image();
      i.onload = () => res(i);
      i.onerror = () => rej(new Error("Não consegui ler essa imagem."));
      i.src = url;
    });
    const dimCheck = decodedImageSizeCheck(
      img.naturalWidth, img.naturalHeight);
    if (!dimCheck.ok) throw new Error(dimCheck.error);
    return img;
  } finally {
    URL.revokeObjectURL(url);
  }
}
async function uploadAvatarFile(file) {
  const generation = avatarUploadGate.begin();
  const nickAtStart = state.name;
  try {
    const img = await loadProfileImage(file); // pós-2.21.2 (11)
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    const canvas = document.createElement("canvas");
    canvas.width = 256; canvas.height = 256;
    canvas.getContext("2d").drawImage(img,
      (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side,
      0, 0, 256, 256);
    const blob = await new Promise((res) => canvas.toBlob(res, "image/jpeg", 0.85));
    if (!blob) throw new Error("Não consegui preparar a foto neste navegador.");
    const up = await uploadBlob(blob, "foto.jpg", true);
    if (!avatarUploadGate.isCurrent(generation) ||
        state.name !== nickAtStart) return;
    if (!state.profile) state.profile = { avatar: null, status: "online", activity: "" };
    state.profile.avatar = up.url;
    state.profiles[state.name.toLowerCase()] = state.profile;
    updateMyPanel(); renderMembers(); renderChannels(); renderVoiceTiles();
    refreshAvatarPreview();
    toast("📸 Foto de perfil atualizada.");
  } catch (e) {
    if (avatarUploadGate.isCurrent(generation) &&
        state.name === nickAtStart)
      toast("📸 " + (e.message || "Não consegui enviar a foto."), 6000);
  }
}
async function uploadBannerFile(file) {
  const generation = bannerUploadGate.begin();
  const nickAtStart = state.name;
  try {
    const img = await loadProfileImage(file); // pós-2.21.2 (11)
    // recorta no formato do banner (800x240) e reduz aqui no navegador
    const targetRatio = 800 / 240;
    const ratio = img.naturalWidth / img.naturalHeight;
    let sw = img.naturalWidth, sh = img.naturalHeight, sx = 0, sy = 0;
    if (ratio > targetRatio) { sw = img.naturalHeight * targetRatio; sx = (img.naturalWidth - sw) / 2; }
    else { sh = img.naturalWidth / targetRatio; sy = (img.naturalHeight - sh) / 2; }
    const canvas = document.createElement("canvas");
    canvas.width = 800; canvas.height = 240;
    canvas.getContext("2d").drawImage(img, sx, sy, sw, sh, 0, 0, 800, 240);
    const blob = await new Promise((res) => canvas.toBlob(res, "image/jpeg", 0.82));
    if (!blob) throw new Error("Não consegui preparar o banner neste navegador.");
    const check = validateUploadFile({ name: "banner.jpg", size: blob.size }, true);
    if (!check.ok) throw new Error(check.error);
    const { ok, status, data } = await fetchJsonComPrazo("/api/banner", {
      method: "POST",
      headers: { ...uploadHeaders("banner.jpg"), "Content-Type": "image/jpeg" },
      body: blob,
    }, "banner");
    if (!ok) throw new Error(data.error || ("O servidor recusou o banner (erro " + status + ")."));
    if (!bannerUploadGate.isCurrent(generation) ||
        state.name !== nickAtStart) return;
    if (!state.profile) state.profile = { avatar: null, status: "online", activity: "" };
    state.profile.banner = data.url;
    state.profiles[state.name.toLowerCase()] = state.profile;
    refreshBannerPreview();
    toast("🖼️ Banner do perfil atualizado.");
  } catch (e) {
    if (bannerUploadGate.isCurrent(generation) &&
        state.name === nickAtStart)
      toast("🖼️ " + (e.message || "Não consegui enviar o banner."), 6000);
  }
}
function refreshBannerPreview() {
  const el = $("set-banner-preview");
  if (!el) return;
  // pós-2.21.2 (19): prévia também passa pelo safeMediaUrl
  const url = safeMediaUrl(state.profile && state.profile.banner, "image");
  el.innerHTML = url ? `<img src="${escapeHtml(url)}" alt="" decoding="async" referrerpolicy="no-referrer" data-img-remove="1">` : "";
  el.classList.toggle("empty", !url);
}
function refreshAvatarPreview() {
  const el = $("set-avatar-preview");
  if (!el) return;
  const url = safeMediaUrl(state.profile && state.profile.avatar, "image");
  if (url) { el.innerHTML = `<img src="${escapeHtml(url)}" alt="" decoding="async" referrerpolicy="no-referrer" data-avatar-initial="${escapeHtml(avatarInitial(state.name))}" data-avatar-color="${colorFor(state.name)}">`; el.style.background = "transparent"; }
  else {
    el.textContent = avatarInitial(state.name); // pós-2.21.2 (18)
    el.style.background = colorFor(state.name);
  }
}
// --- dono: banidos + registro de ações (servidor pode ainda não ter:
// a UI pede, espera um pouco e avisa sem quebrar) ---
let ownerAdminTimers = [];
function requestOwnerAdmin() {
  if (state.bans === "sem-resposta") state.bans = null; // tenta de novo
  if (state.ownerLog === "sem-resposta") state.ownerLog = null;
  renderOwnerAdmin();
  if (!state.isOwner) return;
  const askedBans = send({ event: "owner_action", action: "list_bans" });
  const askedLog = send({ event: "owner_action", action: "owner_log" });
  send({ event: "owner_action", action: "list_pins" });
  ownerAdminTimers.forEach(clearTimeout);
  ownerAdminTimers = [];
  // sem resposta em 4s: marca como "sem resposta" (servidor antigo)
  if (askedBans && state.bans === null)
    ownerAdminTimers.push(setTimeout(() => {
      if (state.bans === null) { state.bans = "sem-resposta"; renderOwnerAdmin(); }
    }, 4000));
  if (askedLog && state.ownerLog === null)
    ownerAdminTimers.push(setTimeout(() => {
      if (state.ownerLog === null) { state.ownerLog = "sem-resposta"; renderOwnerAdmin(); }
    }, 4000));
}
function fmtOwnerWhen(at) {
  if (at === null || at === undefined || at === "") return "";
  const n = Number(at);
  const d = Number.isFinite(n) && n > 0
    ? new Date(n < 1e12 ? n * 1000 : n) : new Date(at);
  return Number.isNaN(d.getTime()) ? String(at)
    : d.toLocaleString("pt-BR", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
}
function renderOwnerAdmin() {
  const wrap = $("owner-admin");
  if (!wrap) return;
  wrap.classList.toggle("hidden", !state.isOwner);
  if (!state.isOwner) return;
  const bansEl = $("owner-bans"), logEl = $("owner-log");
  if (state.bans === null) bansEl.innerHTML = `<p class="set-sub">Pedindo a lista de banidos ao servidor…</p>`;
  else if (state.bans === "sem-resposta")
    bansEl.innerHTML = `<p class="set-sub">O servidor não respondeu à lista de banidos (pode ser uma versão sem esse recurso ainda).</p>`;
  else if (!state.bans.length) bansEl.innerHTML = `<p class="set-sub">Ninguém banido. 🎉</p>`;
  else bansEl.innerHTML = state.bans.map((b, i) => `
    <div class="owner-row">
      <span><b>${escapeHtml(b.nick)}</b>${b.at ? ` <small class="set-sub">banido em ${escapeHtml(fmtOwnerWhen(b.at))}</small>` : ""}</span>
      <button class="btn-small" data-unban="${i}">Desbanir</button>
    </div>`).join("");
  bansEl.querySelectorAll("[data-unban]").forEach((btn) =>
    btn.addEventListener("click", async () => {
      const b = Array.isArray(state.bans) ? state.bans[Number(btn.dataset.unban)] : null;
      if (!b) return;
      if (!await askConfirm(`Desbanir ${b.nick}? A pessoa volta a poder entrar.`)) return;
      send({ event: "owner_action", action: "unban", nick: b.nick, user_id: b.user_id });
      state.bans = state.bans.filter((x) => x !== b); // otimista; a lista é repedida
      renderOwnerAdmin();
      toast(`Pedido de desbanimento de ${b.nick} enviado.`);
      setTimeout(requestOwnerAdmin, 700);
    }));
  const pinsEl = $("owner-pins");
  if (pinsEl) {
    if (!Array.isArray(state.ownerPins) || !state.ownerPins.length)
      pinsEl.innerHTML = `<p class="set-sub empty-note">Nenhum apelido com código pessoal.</p>`;
    else pinsEl.innerHTML = state.ownerPins.map((nick, i) => `
    <div class="owner-row">
      <span>🔐 <b>${escapeHtml(nick)}</b></span>
      <button class="btn-small" data-reset-pin="${i}">Remover código</button>
    </div>`).join("");
    pinsEl.querySelectorAll("[data-reset-pin]").forEach((btn) =>
      btn.addEventListener("click", () => {
        const nick = state.ownerPins[Number(btn.dataset.resetPin)];
        if (nick) resetPinAsOwner(nick);
      }));
  }
  if (state.ownerLog === null) logEl.innerHTML = `<p class="set-sub">Pedindo o registro ao servidor…</p>`;
  else if (state.ownerLog === "sem-resposta")
    logEl.innerHTML = `<p class="set-sub">O servidor não respondeu ao registro de ações (pode ser uma versão sem esse recurso ainda).</p>`;
  else if (!state.ownerLog.length) logEl.innerHTML = `<p class="set-sub empty-note">Nenhuma ação de dono registrada ainda.</p>`;
  else logEl.innerHTML = state.ownerLog.slice(-50).reverse().map((e) => `
    <div class="owner-row"><span>${e.at ? `<small class="set-sub">${escapeHtml(fmtOwnerWhen(e.at))}</small> ` : ""}<b>${escapeHtml(e.actor)}</b> · ${escapeHtml(e.action)}${e.target ? ` · ${escapeHtml(e.target)}` : ""}</span></div>`).join("");
}
async function resetPinAsOwner(nick) {
  if (!await askConfirm(`Remover o código pessoal de ${nick}? A pessoa cai se estiver dentro e volta a entrar sem código (pode definir um novo depois).`)) return false;
  if (!send({ event: "owner_action", action: "reset_pin", name: nick })) {
    toast("Sem conexão — o pedido não foi enviado.");
    return false;
  }
  toast(`Pedido de remoção do código de ${nick} enviado.`);
  setTimeout(requestOwnerAdmin, 700);
  return true;
}
// --- painel do admin (dono completo; moderador limitado; snapshot do servidor) ---
let pendingServerPassword = null;
let pendingOwnerPassword = null;
function adminIsOpen() {
  const el = $("admin-modal");
  return !!el && !el.classList.contains("hidden");
}
function updateAdminVisibility() {
  const btn = $("btn-admin");
  if (btn) {
    btn.classList.toggle("hidden", !isMod());
    btn.innerHTML = icon(state.isOwner ? "crown" : "shield");
    setTip(btn, state.isOwner ? "Painel do admin (dono)" : "Painel do admin (moderador)");
  }
  const row = $("owner-panel-row");
  if (row) row.classList.toggle("hidden", !isMod());
  const sessionsTab = $("admin-tab-sessions");
  if (sessionsTab) sessionsTab.classList.toggle("hidden", !state.isOwner);
  const serverTab = document.querySelector('[data-admin-tab="server"]');
  if (serverTab) serverTab.classList.toggle("hidden", !state.isOwner);
  const invitesTab = $("admin-tab-invites");
  if (invitesTab) invitesTab.classList.toggle("hidden", !state.isOwner);
  if (!isMod() && adminIsOpen()) closeAdmin();
}
function openAdmin(tab) {
  if (!isMod()) { toast("O painel é para o dono e moderadores (cargo com permissão)."); return; }
  if (!ensureLazyModal("admin")) return; // pós-2.23.0 (15)
  closeDrawerForOverlay("modal");
  closeSettings(); // fecha de verdade: para teste de mic/câmera junto
  $("admin-modal").classList.remove("hidden");
  updateAdminScrollHint = attachScrollHint(
    document.querySelector(".admin-content"),
    document.querySelector(".admin-layout"));
  if (tab) setAdminTab(tab);
  requestAnimationFrame(updateAdminTabsHint);
  renderAdmin();
  requestAdminSnapshot();
}
function closeAdmin() { $("admin-modal")?.classList.add("hidden"); }
function requestAdminSnapshot() {
  if (!isMod()) return;
  if (!send({ event: "owner_action", action: "admin_snapshot" }))
    toast("Você ainda não entrou. Aguarde a conexão.");
}
// 2.17.0 (item 30): abas do admin em fileira (celular) ganham pista
// de que rolam — degradê na borda enquanto houver aba escondida
function updateAdminTabsHint() {
  const nav = document.querySelector(".admin-nav");
  if (!nav) return;
  const more = nav.scrollWidth - nav.clientWidth - nav.scrollLeft > 8;
  nav.classList.toggle("has-more-right", more);
  const back = nav.scrollLeft > 8;
  nav.classList.toggle("has-more-left", back);
}
function setAdminTab(tab) {
  state.adminTab = tab;
  document.querySelectorAll("[data-admin-tab]").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.adminTab === tab);
    btn.setAttribute("aria-selected",
      btn.dataset.adminTab === tab ? "true" : "false"); // Etapa A (68)
  });
  for (const name of ["overview", "people", "roles", "channels", "invites", "log", "sessions", "server"]) {
    const pane = $("admin-pane-" + name);
    if (pane) pane.classList.toggle("hidden", name !== tab);
  }
  if (tab === "log" || tab === "sessions" || tab === "invites") requestAdminSnapshot(); // fresco ao abrir
  const nav = document.querySelector(".admin-nav");
  syncTablist(nav, "[data-admin-tab]");
  const activeBtn = document.querySelector(
    `[data-admin-tab="${tab}"]`);
  if (activeBtn)
    activeBtn.scrollIntoView({ block: "nearest", inline: "nearest" });
  requestAnimationFrame(() => { updateAdminScrollHint(); updateAdminTabsHint(); });
}
function clearAdminPasswordFields() {
  for (const id of ["admin-server-password-new", "admin-server-password-confirm",
                    "admin-owner-password-new", "admin-owner-password-confirm",
                    "admin-current-owner-password"]) {
    const el = $(id);
    if (el) el.value = "";
  }
}
async function downloadAdminBackup(token) {
  if (!token) { toast("Não recebi o token do backup. Tente de novo."); return; }
  try {
    const blob = await fetchComPrazo("/api/admin/backup", {
      method: "POST",
      headers: { "X-FST-Backup-Token": token },
    }, "backup", async (r) => {
      if (!r.ok) {
        const j = await r.json().catch(() => ({}));
        const err = new Error(j.error || ("HTTP " + r.status));
        err.code = "http"; // wrapper nao troca pela mensagem de rede
        throw err;
      }
      return r.blob();
    });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "fst-backup-" + new Date().toISOString().slice(0, 10) + ".json";
    document.body.appendChild(a);
    a.click();
    a.remove();
    setTimeout(() => URL.revokeObjectURL(url), 4000);
    toast("⬇️ Backup baixado (sem hashes de senhas/códigos).");
  } catch (e) {
    toast("Não consegui baixar o backup: " + e.message, 6000);
  }
}
function adminChannelName(id) {
  const c = (state.admin && state.admin.channels || []).find((x) => x.id === id) ||
            channelById(id);
  return c ? c.name : id;
}
// --- painel sem apagar edição em andamento (item 15) ---
// Snapshot novo redesenha as abas (innerHTML): sem isto, cargo sendo
// editado (nome/cor/permissões), categoria nova e qualquer campo de
// texto em foco/digitado voltavam ao valor do servidor. Captura os
// campos sujos (digitados) ou em foco, por chave estável, e restaura
// depois do redesenho. Campo que já bate com o servidor limpa o
// "sujo" sozinho (salvar e receber o snapshot não trava a edição).
let pendingAdminEdits = null;
let adminDirtyTracking = false;
// (7) selects cujo valor só vale ao clicar Salvar do grupo
const ADMIN_SAVE_LATER_SELECTS = new Set([
  "admin-welcome-channel", "admin-afk-channel", "admin-automod-action",
]);
function adminFieldDesc(el) {
  const snap = state.admin || {};
  const roleAt = (i) => (snap.roles || [])[Number(i)];
  const personAt = (i) => (snap.people || [])[Number(i)];
  const channelAt = (i) => (snap.channels || [])[Number(i)];
  if (el.id) return { id: el.id };
  if (el.dataset.roleName !== undefined) {
    const r = roleAt(el.dataset.roleName);
    return r ? { roleId: r.id, field: "name" } : null;
  }
  if (el.dataset.roleColor !== undefined) {
    const r = roleAt(el.dataset.roleColor);
    return r ? { roleId: r.id, field: "color" } : null;
  }
  if (el.dataset.rolePosition !== undefined) {
    const r = roleAt(el.dataset.rolePosition);
    return r ? { roleId: r.id, field: "position" } : null;
  }
  if (el.dataset.rolePerm !== undefined) {
    const r = roleAt(el.dataset.rolePerm);
    return r ? { roleId: r.id, perm: el.value } : null;
  }
  if (el.dataset.newRolePerm !== undefined)
    return { newRolePerm: el.value };
  if (el.dataset.adminRole !== undefined) {
    const person = personAt(el.dataset.adminRole);
    return person ? { personName: person.name, field: "role" } : null;
  }
  if (el.dataset.adminMoveTarget !== undefined) {
    const person = personAt(el.dataset.adminMoveTarget);
    return person ? { personName: person.name, field: "move-target" } : null;
  }
  if (el.dataset.adminChanCat !== undefined) {
    const c = channelAt(el.dataset.adminChanCat);
    return c ? { channelId: c.id, field: "category" } : null;
  }
  if (el.dataset.chanLimit !== undefined) {
    const c = channelAt(el.dataset.chanLimit);
    return c ? { channelId: c.id, field: "user_limit" } : null;
  }
  if (el.dataset.chanBitrate !== undefined) {
    const c = channelAt(el.dataset.chanBitrate);
    return c ? { channelId: c.id, field: "bitrate_kbps" } : null;
  }
  if (el.dataset.chanPerm !== undefined) {
    const c = channelAt(el.dataset.chanIndex);
    return c ? { channelId: c.id, field: el.dataset.chanPerm + ":" + el.value } : null;
  }
  return null;
}
function adminEditableFields() {
  const modal = $("admin-modal");
  if (!modal) return [];
  return [...modal.querySelectorAll("input, select, textarea")]
    .filter((el) => el.type !== "password" && el.type !== "file");
}
function captureAdminEdits() {
  const out = new Map();
  const modal = $("admin-modal");
  const content = modal && modal.querySelector(".admin-content");
  const nav = modal && modal.querySelector(".admin-nav");
  out.scrollTop = content ? content.scrollTop : 0;
  out.navScrollLeft = nav ? nav.scrollLeft : 0;
  out.navScrollTop = nav ? nav.scrollTop : 0;
  // 2.20.0 (59): foco de qualquer focável (botão/select/campo)
  const active = document.activeElement;
  if (modal && active && modal.contains(active) && active !== modal) {
    out.focusDesc = {
      id: active.id || "",
      tag: active.tagName,
      dataset: { ...(active.dataset || {}) },
      ariaLabel: active.getAttribute && active.getAttribute("aria-label") || "",
      text: cutText((active.textContent || "").trim(), 80),
    };
  }
  for (const el of adminEditableFields()) {
    // pós-2.29.0 (7): select de "salvar depois" (boas-vindas/AFK/
    // automod) preserva a edição suja igual aos outros campos —
    // antes o snapshot de 350ms reconstruía e revertia a escolha
    // antes de a pessoa clicar Salvar. Select de ação imediata
    // continua sem restaurar VALOR (servidor manda), só o foco (59).
    // Item 3: "mover para outra sala" também é salvar-depois (só
    // vale ao clicar Mover) — sem id, ele ficava fora da lista e o
    // snapshot resetava a sala escolhida p/ a primeira opção.
    const saveLater = ADMIN_SAVE_LATER_SELECTS.has(el.id) ||
      el.dataset.adminMoveTarget !== undefined;
    if (el.tagName === "SELECT" && !saveLater) {
      if (document.activeElement === el) {
        const key = adminEditKey(adminFieldDesc(el));
        if (key) out.set(key, { focused: true, focusOnly: true });
      }
      continue;
    }
    const focused = document.activeElement === el;
    if (!focused && !el.dataset.adminDirty) continue;
    const key = adminEditKey(adminFieldDesc(el));
    if (!key) continue;
    out.set(key, {
      value: el.value, checked: !!el.checked,
      dirty: !!el.dataset.adminDirty, focused,
      selectionStart: focused && typeof el.selectionStart === "number"
        ? el.selectionStart : null,
      selectionEnd: focused && typeof el.selectionEnd === "number"
        ? el.selectionEnd : null,
    });
  }
  return out;
}
function restoreAdminEdits(captured) {
  if (!captured) return;
  for (const el of adminEditableFields()) {
    const key = adminEditKey(adminFieldDesc(el));
    if (!key || !captured.has(key)) continue;
    const saved = captured.get(key);
    if (saved.focusOnly) {
      if (document.activeElement !== el) el.focus({ preventScroll: true });
      continue;
    }
    // item 3: mover já aconteceu (a pessoa já está na sala que eu
    // tinha escolhido): a seleção cumpriu o papel e limpa, em vez
    // de voltar como "(canal removido)" — a sala só saiu das opções
    // porque é onde a pessoa está agora
    if (el.dataset.adminMoveTarget !== undefined && saved.value) {
      const person = ((state.admin && state.admin.people) || [])
        .find((p) => p.name ===
          (adminFieldDesc(el) || {}).personName);
      if (person && (person.voice_channels || []).includes(saved.value)) {
        delete el.dataset.adminDirty;
        continue;
      }
    }
    const decision = adminRestoreDecision(saved,
      { value: el.value, checked: !!el.checked });
    if (decision.restore) {
      if (el.type === "checkbox" || el.type === "radio") el.checked = saved.checked;
      else if (el.tagName === "SELECT" && saved.value &&
          ![...el.options].some((o) => o.value === saved.value)) {
        // (7) canal escolhido foi apagado no meio: o valor sujo
        // continua visível/selecionado (pessoa troca ou salva e o
        // servidor recusa) em vez de sumir em silêncio
        const opt = document.createElement("option");
        opt.value = saved.value;
        opt.textContent = "(canal removido)";
        el.appendChild(opt);
        el.value = saved.value;
      } else el.value = saved.value;
      if (decision.keepDirty) el.dataset.adminDirty = "1";
      else delete el.dataset.adminDirty;
    } else {
      delete el.dataset.adminDirty; // já bate com o servidor
    }
    if (saved.focused && document.activeElement !== el) {
      el.focus({ preventScroll: true });
      if (saved.selectionStart !== null && typeof el.setSelectionRange === "function") {
        try { el.setSelectionRange(saved.selectionStart, saved.selectionEnd); } catch {}
      }
    }
  }
}
function restoreAdminFocusAndScroll(captured) {
  if (!captured) return;
  const modal = $("admin-modal");
  if (!modal) return;
  const desc = captured.focusDesc;
  if (desc && !modal.contains(document.activeElement)) {
    const candidates = [...modal.querySelectorAll(
      "button, [href], input, select, textarea, [tabindex]")]
      .filter(isVisibleFocusable);
    const match = candidates.find((el) => desc.id && el.id === desc.id) ||
      candidates.find((el) => el.tagName === desc.tag &&
        Object.entries(desc.dataset || {}).length &&
        Object.entries(desc.dataset).every(([k, v]) =>
          el.dataset[k] === v)) ||
      candidates.find((el) => el.tagName === desc.tag &&
        desc.ariaLabel &&
        el.getAttribute("aria-label") === desc.ariaLabel) ||
      candidates.find((el) => el.tagName === desc.tag && desc.text &&
        cutText((el.textContent || "").trim(), 80) === desc.text);
    if (match) match.focus({ preventScroll: true });
    else {
      const pane = modal.querySelector(
        ".admin-pane:not(.hidden), [role='tabpanel']:not(.hidden)");
      if (pane) pane.focus({ preventScroll: true });
    }
  }
  const content = modal.querySelector(".admin-content");
  const nav = modal.querySelector(".admin-nav");
  if (content && typeof captured.scrollTop === "number")
    content.scrollTop = captured.scrollTop;
  if (nav) {
    if (typeof captured.navScrollLeft === "number")
      nav.scrollLeft = captured.navScrollLeft;
    if (typeof captured.navScrollTop === "number")
      nav.scrollTop = captured.navScrollTop;
  }
}
function trackAdminDirty() {
  if (adminDirtyTracking) return;
  adminDirtyTracking = true;
  const modal = $("admin-modal");
  if (!modal) return;
  const mark = (e) => {
    const el = e.target;
    if (el && el.matches && el.matches("input, select, textarea") &&
        el.type !== "password" && el.type !== "file")
      el.dataset.adminDirty = "1";
  };
  modal.addEventListener("input", mark);
  modal.addEventListener("change", mark);
}
function renderAdmin() {
  if (!adminIsOpen()) { pendingAdminEdits = null; return; }
  trackAdminDirty();
  const snap = state.admin;
  // edição em andamento: a captura do handler do snapshot (chaves do
  // snapshot velho) manda; redesenho local captura aqui mesmo
  const edits = pendingAdminEdits || captureAdminEdits();
  pendingAdminEdits = null;
  const sub = $("admin-subtitle");
  // (19) "atualizado agora" envelhecia mentindo com o painel
  // aberto; a hora do snapshot diz a idade real dos números
  const snapTime = state.adminAt
    ? new Date(state.adminAt).toLocaleTimeString("pt-BR")
    : "";
  if (sub) sub.textContent = snap
    ? `${state.isOwner ? "👑 Dono" : "🛡️ Moderador (limitado às suas permissões)"} · servidor v${snap.overview.version} · ligado há ${formatUptime(snap.overview.uptime_ms)}${snapTime ? ` · dados de ${snapTime}` : ""}`
    : "Pedindo os dados ao servidor…";
  if (!snap) return;
  renderAdminOverview(snap);
  renderAdminPeople(snap);
  renderAdminRoles(snap);
  renderAdminChannels(snap);
  renderAdminLog(snap);
  if (state.isOwner) { renderAdminInvites(snap); renderAdminSessions(snap); renderAdminServer(snap); }
  restoreAdminEdits(edits);
  restoreAdminFocusAndScroll(edits); // 2.20.0 (59)
  updateWelcomePreview();
}
function renderAdminOverview(snap) {
  const o = snap.overview;
  const cards = [
    [formatUptime(o.uptime_ms), "servidor ligado há"],
    ["v" + o.version, "versão do servidor"],
    [`${o.online_people} (${o.online_sessions} sessões)`, "online no snapshot"],
    [o.in_voice, "em canal de voz"],
    [o.streaming, "transmitindo tela"],
    [o.known_people, "pessoas conhecidas"],
    [o.total_messages, "mensagens nos canais"],
    // total de DMs, data.json e uploads são só do dono: o servidor
    // manda null p/ moderador e o card nem aparece
    ...(o.total_dm_messages == null ? [] : [[o.total_dm_messages, "mensagens diretas"]]),
    [`${o.text_channels} texto · ${o.voice_channels} voz`, "canais"],
    ...(o.data_file_bytes == null ? [] : [[formatBytes(o.data_file_bytes), "tamanho do data.json"]]),
    ...(o.upload_files == null ? [] : [[`${o.upload_files} arquivos · ${formatBytes(o.upload_bytes)}`, "pasta de uploads"]]),
    [`${o.banned} banidos · ${o.kicked} expulsos`, "moderação ativa"],
    [`${activeTimeoutsCount(o)} castigo(s) · ${o.private_channels || 0} canal(is) privado(s)`, "permissões"],
  ];
  $("admin-overview").innerHTML =
    `<div class="admin-cards">` + cards.map(([v, label]) =>
      `<div class="admin-card"><b>${escapeHtml(String(v))}</b><span>${escapeHtml(label)}</span></div>`
    ).join("") + `</div>
    <p class="set-sub">Os números vêm do servidor no momento em que o painel abre ou você clica em Atualizar. Identidade continua sendo por apelido (+ código pessoal): permissão de cargo vale para o apelido — quem tem poder deve ter código pessoal.</p>`;
}
function renderAdminPeople(snap) {
  const query = foldText(($("admin-people-search").value || "").trim());
  const voiceChannels = snap.channels.filter((c) => c.type === "voice");
  const rows = snap.people
    .map((person, index) => ({ person, index }))
    .filter(({ person }) => !query || foldText(person.name).includes(query));
  if (!rows.length) {
    $("admin-people").innerHTML = `<p class="set-sub">Ninguém encontrado.</p>`;
    return;
  }
  $("admin-people").innerHTML = rows.map(({ person: p, index }) => {
    const session = p.sessions && p.sessions[0];
    const isMe = p.online && p.sessions.includes(state.clientId);
    const canAct = !p.is_owner && !isMe;
    const personRole = (snap.roles || []).find((r) => r.id === p.role_id);
    const tags = [
      p.online ? `<span class="admin-tag on">online</span>` : `<span class="admin-tag">offline</span>`,
      personRole ? `<span class="admin-tag"${validRoleColor(personRole.color) ? ` data-role-color-src="${escapeHtml(personRole.color)}" data-role-color-mode="color-border" style="color:${readableRoleColor(personRole.color)};border:1px solid ${readableRoleColor(personRole.color)}"` : ""}>${escapeHtml(personRole.name)}</span>` : "",
      p.is_owner ? `<span class="admin-tag">👑 dono</span>` : "",
      p.has_pin ? `<span class="admin-tag">🔐 código</span>` : "",
      p.banned ? `<span class="admin-tag bad">banido</span>` : "",
      p.kicked_until_ms ? `<span class="admin-tag bad">expulso até ${escapeHtml(fmtOwnerWhen(p.kicked_until_ms))}</span>` : "",
      p.server_muted ? `<span class="admin-tag bad">${icon("crown", "ic-inline")} mutado pelo dono</span>` : "",
      p.server_deafened ? `<span class="admin-tag bad">👑🔕 ensurdecido</span>` : "",
      p.timeout_until_ms > Date.now() ? `<span class="admin-tag bad">⏳ castigo até ${escapeHtml(fmtOwnerWhen(p.timeout_until_ms))}</span>` : "",
      p.permissions && p.permissions.length ? `<span class="admin-tag">🛡️ moderador</span>` : "",
    ].join("");
    const where = p.voice_channels && p.voice_channels.length
      ? " · 🔊 " + p.voice_channels.map((id) => escapeHtml(adminChannelName(id))).join(", ")
      : "";
    const seen = p.last_seen_at ? ` · visto em ${escapeHtml(fmtOwnerWhen(p.last_seen_at))}` : "";
    const banInfo = p.banned && p.ban_reason ? ` · motivo: ${escapeHtml(p.ban_reason)}` : "";
    const moveOptions = voiceChannels
      .filter((c) => !(p.voice_channels || []).includes(c.id))
      .map((c) => `<option value="${escapeHtml(c.id)}">🔊 ${escapeHtml(c.name)}</option>`).join("");
    const actions = [];
    if (canAct && can("timeout")) {
      actions.push(p.timeout_until_ms > Date.now()
        ? `<button class="btn-small" data-admin-act="untimeout" data-person="${index}">Remover castigo</button>`
        : `<button class="btn-small" data-admin-act="timeout" data-person="${index}">⏳ Castigo…</button>`);
    }
    if (canAct && session && can("move_voice")) {
      actions.push(p.server_muted
        ? `<button class="btn-small" data-admin-act="server_unmute" data-person="${index}">Liberar mic</button>`
        : `<button class="btn-small" data-admin-act="server_mute" data-person="${index}">Mutar</button>`);
      actions.push(p.server_deafened
        ? `<button class="btn-small" data-admin-act="server_undeafen" data-person="${index}">Liberar áudio</button>`
        : `<button class="btn-small" data-admin-act="server_deafen" data-person="${index}">Ensurdecer</button>`);
      if (p.voice_channels && p.voice_channels.length) {
        if (moveOptions) actions.push(
          `<select data-admin-move-target="${index}" title="Mover para outra sala" aria-label="Mover ${escapeHtml(p.name)} para outra sala">${moveOptions}</select>` +
          `<button class="btn-small" data-admin-act="move" data-person="${index}">Mover</button>`);
        actions.push(`<button class="btn-small" data-admin-act="disconnect_voice" data-person="${index}">Sair da voz</button>`);
      }
    }
    if (canAct && session && state.isOwner)
      actions.push(`<button class="btn-small" data-admin-act="disconnect" data-person="${index}">Desconectar</button>`);
    if (canAct && (session || p.user_id) && can("kick"))
      actions.push(`<button class="btn-small" data-admin-act="kick" data-person="${index}">Expulsar 30min</button>`);
    if (canAct && p.user_id && state.isOwner && !p.banned)
      actions.push(`<button class="btn-small danger" data-admin-act="ban" data-person="${index}">Banir</button>`);
    if (p.banned && p.user_id && state.isOwner)
      actions.push(`<button class="btn-small" data-admin-act="unban" data-person="${index}">Desbanir</button>`);
    if (p.has_pin && state.isOwner)
      actions.push(`<button class="btn-small" data-admin-act="reset_pin" data-person="${index}">Remover código</button>`);
    if (!p.has_pin && state.isOwner)
      actions.push(`<button class="btn-small" data-admin-act="allow_pin" data-person="${index}" title="Libera a pessoa a definir o primeiro código pessoal neste apelido já existente">Liberar código</button>`);
    if (p.has_device_secret && p.user_id && state.isOwner)
      actions.push(`<button class="btn-small" data-admin-act="reset_device" data-person="${index}" title="Apaga o segredo deste aparelho; na próxima entrada ele recebe um novo">Resetar segredo do aparelho</button>`);
    const roleOptions = `<option value="">sem cargo</option>` +
      (snap.roles || []).map((r) =>
        `<option value="${escapeHtml(r.id)}" ${p.role_id === r.id ? "selected" : ""}>🏷️ ${escapeHtml(r.name)}</option>`).join("");
    return `<div class="admin-row">
      <div class="admin-main"><b>${escapeHtml(p.name)}</b>${isMe ? " (você)" : ""}${tags}
        <small>${escapeHtml(p.activity || statusLabel(p.status || "offline"))}${where}${seen}${banInfo}</small>
      </div>
      <div class="admin-actions">
        ${state.isOwner ? `<select data-admin-role="${index}" title="Cargo de ${escapeHtml(p.name)}" aria-label="Cargo de ${escapeHtml(p.name)}">${roleOptions}</select>` : ""}
        ${actions.join("")}</div>
    </div>`;
  }).join("");
  $("admin-people").querySelectorAll("[data-admin-act]").forEach((btn) =>
    btn.addEventListener("click", () => adminPersonAction(btn)));
  $("admin-people").querySelectorAll("[data-admin-role]").forEach((sel) =>
    sel.addEventListener("change", () => {
      const person = state.admin.people[Number(sel.dataset.adminRole)];
      if (person) ownerAction("assign_role", { name: person.name, role_id: sel.value });
    }));
}
function permCheckboxesHtml(prefix, index, selected, disabled) {
  const sel = new Set(selected || []);
  return `<div class="perm-grid">` + PERMISSION_DEFS.map(([id, label]) =>
    `<label class="set-check"><input type="checkbox" data-${prefix}-perm="${index}" value="${id}" ${sel.has(id) ? "checked" : ""} ${disabled ? "disabled" : ""}> ${label}</label>`
  ).join("") + `</div>`;
}
function collectPerms(selector) {
  return [...document.querySelectorAll(selector + ":checked")].map((el) => el.value);
}
function renderAdminRoles(snap) {
  const roles = snap.roles || [];
  const counts = {};
  for (const id of Object.values(snap.user_roles || {})) counts[id] = (counts[id] || 0) + 1;
  const newPerms = $("admin-new-role-perms");
  if (newPerms && (!newPerms.innerHTML ||
      newPerms.dataset.owner !== String(!!state.isOwner))) {
    newPerms.innerHTML = permCheckboxesHtml("new-role", 0, [], !state.isOwner);
    newPerms.dataset.owner = String(!!state.isOwner);
  }
  const createForm = document.querySelector("#admin-pane-roles .admin-row-form");
  if (createForm) createForm.classList.toggle("hidden", !state.isOwner);
  if (newPerms) newPerms.classList.toggle("hidden", !state.isOwner);
  const orderedRoles = roles.map((r, index) => ({ r, index }))
    .sort((a, b) => (b.r.position || 0) - (a.r.position || 0) ||
      a.r.name.localeCompare(b.r.name));
  $("admin-roles").innerHTML = roles.length ? orderedRoles.map(({ r, index }) => {
    const perms = r.permissions || [];
    const permText = perms.length
      ? "🛡️ " + PERMISSION_DEFS.filter(([id]) => perms.includes(id))
          .map(([, label]) => label).join(" · ")
      : "só visual — sem permissão";
    return `<div class="admin-row">
      <div class="admin-main">
        <b data-role-color-src="${escapeHtml(r.color)}" data-role-color-mode="color" style="color:${escapeHtml(readableRoleColor(r.color))}">${escapeHtml(r.name)}</b>
        <span class="admin-tag">${counts[r.id] || 0} pessoa(s)</span>
        <span class="admin-tag" title="Posição na hierarquia: maior = mais alto; moderador só age em quem está abaixo">🪜 posição ${r.position || 0}</span>
        <small>${escapeHtml(permText)}</small>
        ${permCheckboxesHtml("role", index, perms, !state.isOwner)}
      </div>
      ${state.isOwner ? `<div class="admin-actions">
        <input type="text" maxlength="24" value="${escapeHtml(r.name)}" data-role-name="${index}" title="Nome do cargo" aria-label="Nome do cargo ${escapeHtml(r.name)}">
        <input type="color" value="${validRoleColor(r.color) ? escapeHtml(r.color) : "#99aab5"}" data-role-color="${index}" title="Cor do cargo" aria-label="Cor do cargo ${escapeHtml(r.name)}">
        <input type="number" inputmode="numeric" min="-1000" max="1000" step="1" value="${r.position || 0}" data-role-position="${index}" title="Posição na hierarquia (maior = mais alto)" aria-label="Posição do cargo ${escapeHtml(r.name)} na hierarquia (maior = mais alto)" style="width:6.5em">
        <button class="btn-small" data-role-save="${index}">Salvar</button>
        <button class="btn-small danger" data-role-delete="${index}">🗑️ Apagar</button>
      </div>` : ""}
    </div>`;
  }).join("")
    : `<p class="set-sub empty-note">Nenhum cargo ainda.${state.isOwner ? " Crie o primeiro acima (ex.: Moderador, Membro) e atribua na aba Pessoas." : ""}</p>`;
  $("admin-roles").querySelectorAll("[data-role-save]").forEach((btn) =>
    btn.addEventListener("click", () => {
      const i = Number(btn.dataset.roleSave);
      const role = state.admin.roles[i];
      const name = document.querySelector(`[data-role-name="${i}"]`).value.trim();
      const color = document.querySelector(`[data-role-color="${i}"]`).value;
      const position = Math.floor(Number(
        document.querySelector(`[data-role-position="${i}"]`).value));
      if (!name) { toast("Dê um nome ao cargo."); return; }
      if (!Number.isFinite(position) || position < -1000 || position > 1000) {
        toast("🪜 A posição do cargo vai de −1000 a 1000 (maior = mais alto).");
        return;
      }
      ownerAction("update_role", {
        role_id: role.id, name, color, position,
        permissions: collectPerms(`[data-role-perm="${i}"]`),
      });
    }));
  $("admin-roles").querySelectorAll("[data-role-delete]").forEach((btn) =>
    btn.addEventListener("click", async () => {
      const role = state.admin.roles[Number(btn.dataset.roleDelete)];
      if (role && await askConfirm(`Apagar o cargo "${role.name}"? Quem tinha ele fica sem cargo (e sem as permissões).`))
        ownerAction("delete_role", { role_id: role.id });
    }));
}
async function adminPersonAction(btn) {
  const p = state.admin && state.admin.people[Number(btn.dataset.person)];
  if (!p) return;
  const action = btn.dataset.adminAct;
  const session = p.sessions && p.sessions[0];
  const identity = { name: p.name, user_id: p.user_id };
  if (action === "move") {
    const select = document.querySelector(`[data-admin-move-target="${btn.dataset.person}"]`);
    if (session && select) ownerAction("move", { target_id: session, channel_id: select.value });
    return;
  }
  if (["server_mute", "server_unmute", "server_deafen", "server_undeafen",
       "disconnect_voice"].includes(action)) {
    if (session) ownerAction(action, { target_id: session });
    return;
  }
  if (action === "timeout") { promptTimeout(p.name, session || null, identity); return; }
  if (action === "untimeout") {
    ownerAction("untimeout", session ? { target_id: session } : { name: p.name });
    return;
  }
  if (action === "disconnect") {
    if (await askConfirm(`Desconectar ${p.name} do servidor? A pessoa cai agora, mas pode entrar de novo.`))
      ownerAction("disconnect", identity);
    return;
  }
  if (action === "kick") {
    if (await askConfirm(`Expulsar ${p.name} por 30 minutos?`))
      ownerAction("kick", session ? { target_id: session } : identity);
    return;
  }
  if (action === "reset_device") {
    if (await askConfirm(`Resetar o segredo do aparelho de ${p.name}? As sessões desse aparelho caem e, na próxima entrada, ele recebe um segredo novo (volta a poder editar as próprias mensagens).`))
      ownerAction("reset_device_secret", identity);
    return;
  }
  if (action === "ban") {
    askText(`Banir ${p.name}? Motivo (opcional, a pessoa vê ao tentar entrar):`, "")
      .then((reason) => {
        if (reason !== null)
          ownerAction("ban", { ...identity, reason: reason.trim() });
      });
    return;
  }
  if (action === "unban") {
    if (await askConfirm(`Desbanir ${p.name}? A pessoa volta a poder entrar.`))
      ownerAction("unban", identity);
    return;
  }
  if (action === "allow_pin") {
    if (await askConfirm(`Liberar ${p.name} a definir o primeiro código pessoal? Só libere se você tem certeza de que é a pessoa dona do apelido.`))
      ownerAction("allow_pin", { name: p.name });
    return;
  }
  if (action === "reset_pin") {
    if (await askConfirm(`Remover o código pessoal de ${p.name}? A pessoa cai se estiver dentro e volta a entrar sem código.`))
      ownerAction("reset_pin", { name: p.name });
  }
}
// ---------- convites (item 55, só dono) ----------
// request_id evita convite duplicado em clique duplo/retry: o mesmo
// formulário reenviado usa o MESMO id e o servidor devolve o convite
// já criado (sem mostrar o código de novo).
let invitePending = null; // {requestId, signature, timer}
function inviteFormSignature() {
  return [$("admin-invite-label").value.trim(),
          $("admin-invite-expires").value,
          $("admin-invite-uses").value].join("|");
}
function createInviteFromForm() {
  if (!state.isOwner) return;
  const signature = inviteFormSignature();
  if (invitePending && invitePending.signature === signature) {
    toast("🎟️ Criando o convite… aguarde a resposta (clique duplo não cria outro).");
    return;
  }
  const requestId = (crypto && crypto.randomUUID)
    ? crypto.randomUUID()
    : "inv-" + Date.now() + "-" + Math.random().toString(36).slice(2);
  const btn = $("admin-invite-create");
  btn.disabled = true;
  const timer = setTimeout(() => {
    // sem resposta: libera o botão, mas guarda o request_id — se a
    // pessoa clicar de novo com o mesmo formulário, é o mesmo pedido
    btn.disabled = false;
    if (invitePending && invitePending.requestId === requestId)
      invitePending.timer = null;
  }, 8000);
  invitePending = { requestId, signature, timer };
  const sent = send({
    event: "invite_create",
    label: $("admin-invite-label").value.trim(),
    expires_in_hours: Number($("admin-invite-expires").value) || 0,
    max_uses: Number($("admin-invite-uses").value) || 0,
    request_id: requestId,
  });
  if (!sent) {
    clearTimeout(timer);
    invitePending = null;
    btn.disabled = false;
    toast("Sem conexão — o convite não foi criado. Tente de novo ao reconectar.");
  }
}
function finishInvitePending() {
  if (invitePending && invitePending.timer) clearTimeout(invitePending.timer);
  invitePending = null;
  const btn = $("admin-invite-create");
  if (btn) btn.disabled = false;
}
function renderAdminInvites(snap) {
  const box = $("admin-invites");
  if (!box) return;
  const warn = $("admin-invite-password-warn");
  const serverPasswordDefined = !!(snap && snap.passwords &&
    snap.passwords.server && snap.passwords.server.defined);
  if (warn) warn.classList.toggle("hidden", serverPasswordDefined);
  const invites = (snap && Array.isArray(snap.invites)) ? snap.invites : state.invites;
  if (!invites.length) {
    box.innerHTML = `<p class="set-sub empty-note">Nenhum convite criado ainda. Crie um acima e mande o código para a pessoa — ela cola no campo de senha da tela de entrada.</p>`;
    return;
  }
  const now = Date.now();
  box.innerHTML = invites.map((inv) => {
    const st = inviteStatus(inv, now);
    const tagCls = st.key === "active" ? "admin-tag on"
      : st.key === "revoked" ? "admin-tag bad" : "admin-tag";
    const validity = inv.expires_at
      ? `vale até ${fmtOwnerWhen(inv.expires_at)}` : "nunca expira";
    return `<div class="admin-row">
      <div class="admin-main"><b>🎟️ ${escapeHtml(inv.label || "(sem rótulo)")}</b>
        <span class="${tagCls}">${st.label}</span>
        <small>${inviteUsesLabel(inv)} · ${validity} · ${inv.bound_count || 0} aparelho(s) vinculado(s) · criado por ${escapeHtml(inv.created_by || "?")} em ${fmtOwnerWhen(inv.created_at)}</small>
      </div>
      <div class="admin-actions">${st.key === "active"
        ? `<button class="btn-small danger" data-invite-revoke="${escapeHtml(inv.id)}">Revogar</button>` : ""}
      </div>
    </div>`;
  }).join("");
  box.querySelectorAll("[data-invite-revoke]").forEach((btn) =>
    btn.addEventListener("click", async () => {
      const inv = state.invites.find((x) => x.id === btn.dataset.inviteRevoke);
      if (!inv || btn.disabled) return;
      if (!await askConfirm(`Revogar o convite "${inv.label || "(sem rótulo)"}"? Quem já entrou com ele continua dentro, mas ninguém novo usa esse código.`)) return;
      btn.disabled = true; // clique duplo não manda duas vezes
      if (!send({ event: "invite_revoke", id: inv.id })) {
        btn.disabled = false;
        toast("Sem conexão — o convite não foi revogado.");
      }
    }));
}
// Quem pode fazer X no canal (item 56): nenhum cargo marcado = todos.
function chanPermCheckboxesHtml(snap, index, kind, selected) {
  const sel = new Set(selected || []);
  const roles = snap.roles || [];
  if (!roles.length)
    return `<small class="set-sub">Nenhum cargo criado ainda — crie na aba Cargos para restringir.</small>`;
  return `<div class="perm-grid">` + roles.map((r) =>
    `<label class="set-check"><input type="checkbox" data-chan-perm="${kind}" data-chan-index="${index}" value="${escapeHtml(r.id)}" ${sel.has(r.id) ? "checked" : ""}> <span data-role-color-src="${escapeHtml(r.color)}" data-role-color-mode="color" style="color:${escapeHtml(readableRoleColor(r.color))}">${escapeHtml(r.name)}</span></label>`
  ).join("") + `</div>`;
}
function channelPermEditorHtml(snap, c, index) {
  const voice = c.type === "voice";
  return `<details class="chan-perm-editor">
    <summary>⚙️ Permissões e limites${c.user_limit ? ` · 👥 até ${c.user_limit}` : ""}${c.bitrate_kbps ? ` · 🎚️ ${c.bitrate_kbps} kbps` : ""}</summary>
    ${voice ? `<div class="chan-perm-row">
      <label class="set-label">Limite de pessoas na sala (0 = sem limite, máx. 99)
        <input type="number" inputmode="numeric" min="0" max="99" step="1" value="${c.user_limit || 0}" data-chan-limit="${index}">
      </label>
      <label class="set-label">Bitrate máximo de envio (kbps; 0 = sem teto do canal)
        <input type="number" inputmode="numeric" min="0" max="20000" step="1" value="${c.bitrate_kbps || 0}" data-chan-bitrate="${index}">
      </label>
      <small class="set-sub">O bitrate limita tela, câmera e áudio de quem está na sala (vale o menor entre o teto da sala e o ajuste de cada pessoa). Ex.: 64 = sala econômica, 8000 = tela em alta qualidade.</small>
    </div>` : ""}
    <p class="set-sub">Marque os cargos que podem — <b>nenhum marcado = todo mundo pode</b>. O dono sempre pode; moderador só pode se o cargo dele estiver marcado.</p>
    <b>${voice ? "🔇 Quem pode falar na sala" : "💬 Quem pode enviar mensagens"}</b>
    ${chanPermCheckboxesHtml(snap, index, "speak", c.speak_role_ids)}
    <b>📎 Quem pode anexar arquivos</b>
    ${chanPermCheckboxesHtml(snap, index, "attach", c.attach_role_ids)}
    ${voice ? `<b>🖥️ Quem pode compartilhar tela</b>
    ${chanPermCheckboxesHtml(snap, index, "screen", c.screen_role_ids)}` : ""}
    <button class="btn-small" data-chan-perm-save="${index}">💾 Salvar permissões e limites</button>
  </details>`;
}
function renderAdminChannels(snap) {
  const textCount = snap.channels.filter((c) => c.type === "text").length;
  const cats = [...(snap.categories || [])].sort((a, b) =>
    (a.position || 0) - (b.position || 0) || a.name.localeCompare(b.name));
  const catName = (id) => {
    const cat = cats.find((c) => c.id === id);
    return cat ? cat.name : "";
  };
  const manage = can("manage_channels");
  const createBox = document.querySelector("#admin-pane-channels .admin-create-channel");
  if (createBox) createBox.classList.toggle("hidden", !manage);
  let html = `<h4>Categorias</h4>
    ${manage ? `<div class="admin-row-form">
      <input id="admin-new-category-name" type="text" maxlength="32"
        aria-label="Nome da categoria nova"
        placeholder="Nome da categoria (ex.: Jogos, Conversa)" autocomplete="off">
      <button class="btn-small" id="admin-create-category">＋ Criar categoria</button>
    </div>` : ""}
    <p class="set-sub">Arraste os canais na barra lateral para reordenar e mudar de categoria — ou use os botões ↑ ↓ e o seletor aqui (funciona no celular). Clique no nome da categoria na barra lateral para dobrar/abrir (só para você).</p>`;
  html += cats.map((cat, ci) => `<div class="admin-row">
      <div class="admin-main"><b>📁 ${escapeHtml(cat.name)}</b>
        <small>${snap.channels.filter((c) => c.category_id === cat.id).length} canal(is)</small></div>
      <div class="admin-actions">${manage ? `
        <button class="btn-small${ci === 0 ? " is-disabled" : ""}" data-admin-cat="up" data-cat="${ci}" ${ci === 0 ? 'aria-disabled="true" data-tip="Já é a primeira categoria"' : 'title="Mover categoria para cima"'} aria-label="Mover categoria ${escapeHtml(cat.name)} para cima${ci === 0 ? " (já é a primeira)" : ""}">⬆️</button>
        <button class="btn-small${ci === cats.length - 1 ? " is-disabled" : ""}" data-admin-cat="down" data-cat="${ci}" ${ci === cats.length - 1 ? 'aria-disabled="true" data-tip="Já é a última categoria"' : 'title="Mover categoria para baixo"'} aria-label="Mover categoria ${escapeHtml(cat.name)} para baixo${ci === cats.length - 1 ? " (já é a última)" : ""}">⬇️</button>
        <button class="btn-small" data-admin-cat="rename" data-cat="${ci}">✏️ Renomear</button>
        <button class="btn-small danger" data-admin-cat="delete" data-cat="${ci}">🗑️ Apagar</button>` : ""}
      </div>
    </div>`).join("");
  html += `<h4>Canais</h4>`;
  // pós-2.21.2 (15): ordem da barra lateral, não UUID da categoria
  const ordered = adminChannelsOrdered(snap.channels, snap.categories);
  html += ordered.map((c) => {
    const index = snap.channels.indexOf(c);
    const info = c.type === "text"
      ? `${c.messages} mensagem(ns) guardada(s)${c.topic ? " · " + escapeHtml(c.topic) : ""}`
      : (c.occupants.length ? "na sala: " + c.occupants.map(escapeHtml).join(", ") : "sala vazia");
    const lastText = c.type === "text" && textCount <= 1;
    const group = ordered.filter((x) => x.type === c.type &&
      (x.category_id || null) === (c.category_id || null));
    const gi = group.findIndex((x) => x.id === c.id);
    return `<div class="admin-row">
      <div class="admin-main"><b>${c.private ? "🔒" : c.type === "voice" ? (c.afk ? "💤" : "🔊") : "#"} ${escapeHtml(c.name)}</b>
        <span class="admin-tag">${c.type === "voice" ? "voz" : "texto"}</span>${c.private ? `<span class="admin-tag">🔒 privado</span>` : ""}${c.slowmode_secs ? `<span class="admin-tag">🐌 ${c.slowmode_secs}s</span>` : ""}${c.afk ? `<span class="admin-tag on">sala AFK</span>` : ""}${c.category_id ? `<span class="admin-tag">📁 ${escapeHtml(catName(c.category_id))}</span>` : ""}${c.user_limit ? `<span class="admin-tag">👥 até ${c.user_limit}</span>` : ""}${c.bitrate_kbps ? `<span class="admin-tag">🎚️ ${c.bitrate_kbps} kbps</span>` : ""}${(c.speak_role_ids || []).length ? `<span class="admin-tag">🔇 falar restrito</span>` : ""}${(c.attach_role_ids || []).length ? `<span class="admin-tag">📎 anexo restrito</span>` : ""}${(c.screen_role_ids || []).length ? `<span class="admin-tag">🖥️ tela restrita</span>` : ""}
        <small>${info}</small>
        ${lastText ? '<small class="admin-note" id="admin-last-text-note">Último canal de texto — não dá para apagar.</small>' : ""}
        ${manage ? channelPermEditorHtml(snap, c, index) : ""}
      </div>
      <div class="admin-actions">${manage ? `
        <button class="btn-small${gi <= 0 ? " is-disabled" : ""}" data-admin-chan="up" data-channel="${index}" ${gi <= 0 ? 'aria-disabled="true" data-tip="Já é o primeiro do grupo"' : 'title="Mover para cima"'} aria-label="Mover canal ${escapeHtml(c.name)} para cima${gi <= 0 ? " (já é o primeiro do grupo)" : ""}">⬆️</button>
        <button class="btn-small${gi >= group.length - 1 ? " is-disabled" : ""}" data-admin-chan="down" data-channel="${index}" ${gi >= group.length - 1 ? 'aria-disabled="true" data-tip="Já é o último do grupo"' : 'title="Mover para baixo"'} aria-label="Mover canal ${escapeHtml(c.name)} para baixo${gi >= group.length - 1 ? " (já é o último do grupo)" : ""}">⬇️</button>
        <select data-admin-chan-cat="${index}" title="Categoria do canal" aria-label="Categoria do canal ${escapeHtml(c.name)}">
          <option value="" ${!c.category_id ? "selected" : ""}>Sem categoria</option>
          ${cats.map((cat) => `<option value="${escapeHtml(cat.id)}" ${c.category_id === cat.id ? "selected" : ""}>📁 ${escapeHtml(cat.name)}</option>`).join("")}
        </select>
        ${c.type === "voice" && !c.afk ? `<button class="btn-small" data-admin-chan="afk" data-channel="${index}" title="Quem ficar mudo tempo demais cai nesta sala">💤 Marcar como AFK</button>` : ""}
        <button class="btn-small" data-admin-chan="topic" data-channel="${index}">📝 Tópico</button>
        <button class="btn-small" data-admin-chan="privacy" data-channel="${index}">${c.private ? "🔓 Público" : "🔒 Privado…"}</button>
        <button class="btn-small" data-admin-chan="rename" data-channel="${index}">✏️ Renomear</button>
        <button class="btn-small danger${lastText ? " is-disabled" : ""}" data-admin-chan="delete" data-channel="${index}" ${lastText ? 'aria-disabled="true" data-tip="Não dá para apagar o último canal de texto" aria-describedby="admin-last-text-note"' : ""}>🗑️ Apagar</button>` : ""}
        ${c.type === "text" && can("timeout") ? `<button class="btn-small" data-admin-chan="slowmode" data-channel="${index}">🐌 Modo lento${c.slowmode_secs ? ` (${c.slowmode_secs}s)` : ""}…</button>` : ""}
      </div>
    </div>`;
  }).join("") || `<p class="set-sub empty-note">Nenhum canal.</p>`;
  $("admin-channels").innerHTML = html;
  const createCat = () => {
    const name = $("admin-new-category-name").value.trim();
    if (!name) { toast("Dê um nome à categoria."); return; }
    ownerAction("create_category", { name });
  };
  $("admin-create-category")?.addEventListener("click", createCat);
  $("admin-channels").querySelectorAll("[data-chan-perm-save]").forEach((btn) =>
    btn.addEventListener("click", () => {
      const index = Number(btn.dataset.chanPermSave);
      const c = state.admin.channels[index];
      if (!c || btn.disabled) return;
      const picked = (kind) => [...document.querySelectorAll(
        `[data-chan-perm="${kind}"][data-chan-index="${index}"]:checked`)]
        .map((el) => el.value);
      const payload = {
        channel_id: c.id,
        speak_role_ids: picked("speak"),
        attach_role_ids: picked("attach"),
      };
      if (c.type === "voice") {
        const limit = Math.floor(Number(document.querySelector(
          `[data-chan-limit="${index}"]`).value));
        const bitrate = Math.floor(Number(document.querySelector(
          `[data-chan-bitrate="${index}"]`).value));
        if (!Number.isFinite(limit) || limit < 0 || limit > 99) {
          toast("👥 O limite de pessoas vai de 0 (sem limite) a 99.");
          return;
        }
        if (!Number.isFinite(bitrate) || bitrate < 0 || bitrate > 20000 ||
            (bitrate > 0 && bitrate < 8)) {
          toast("🎚️ O bitrate é 0 (sem teto) ou de 8 a 20000 kbps.");
          return;
        }
        payload.user_limit = limit;
        payload.bitrate_kbps = bitrate;
        payload.screen_role_ids = picked("screen");
      }
      btn.disabled = true; // clique duplo não salva duas vezes
      setTimeout(() => { btn.disabled = false; }, 1500);
      ownerAction("set_channel_permissions", payload);
      toast(`⚙️ Permissões de ${c.name} salvas — valem na hora.`);
    }));
  $("admin-new-category-name")?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") createCat();
  });
  $("admin-channels").querySelectorAll("[data-admin-cat]").forEach((btn) =>
    btn.addEventListener("click", async () => {
      if (btn.getAttribute("aria-disabled") === "true") {
        toast(btn.dataset.tip || "Não dá para fazer isso agora.");
        return;
      }
      const cat = cats[Number(btn.dataset.cat)];
      if (!cat) return;
      const act = btn.dataset.adminCat;
      if (act === "up" || act === "down") {
        const ids = cats.map((c) => c.id);
        const i = ids.indexOf(cat.id), j = i + (act === "up" ? -1 : 1);
        if (j < 0 || j >= ids.length) return;
        [ids[i], ids[j]] = [ids[j], ids[i]];
        ownerAction("reorder_categories", { ids });
      } else if (act === "rename") {
        askText("Novo nome da categoria:", cat.name).then((name) => {
          if (name && name.trim())
            ownerAction("rename_category", { category_id: cat.id, name: name.trim() });
        });
      } else if (await askConfirm(`Apagar a categoria "${cat.name}"? Os canais continuam, só saem da categoria.`)) {
        ownerAction("delete_category", { category_id: cat.id });
      }
    }));
  $("admin-channels").querySelectorAll("[data-admin-chan-cat]").forEach((sel) =>
    sel.addEventListener("change", () => {
      const c = state.admin.channels[Number(sel.dataset.adminChanCat)];
      if (c) ownerAction("move_channel", {
        channel_id: c.id, category_id: sel.value, index: 9999 });
    }));
  $("admin-channels").querySelectorAll("[data-admin-chan]").forEach((btn) =>
    btn.addEventListener("click", async () => {
      if (btn.getAttribute("aria-disabled") === "true") {
        toast(btn.dataset.tip || "Não dá para fazer isso agora.");
        return;
      }
      const c = state.admin.channels[Number(btn.dataset.channel)];
      if (!c) return;
      const act = btn.dataset.adminChan;
      if (act === "up" || act === "down") {
        const group = ordered.filter((x) => x.type === c.type &&
          (x.category_id || null) === (c.category_id || null));
        const gi = group.findIndex((x) => x.id === c.id);
        ownerAction("move_channel", {
          channel_id: c.id, category_id: c.category_id || "",
          index: gi + (act === "up" ? -1 : 1),
        });
      } else if (act === "topic") {
        askText("Tópico do canal (vazio apaga):", c.topic || "")
          .then((topic) => {
            if (topic !== null)
              ownerAction("set_channel_topic", { channel_id: c.id, topic: topic.trim() });
          });
      } else if (act === "afk") {
        ownerAction("set_afk", {
          enabled: !!(state.admin.server && state.admin.server.afk_enabled),
          minutes: (state.admin.server && state.admin.server.afk_minutes) || 60,
          channel_id: c.id,
        });
        toast(`💤 "${c.name}" virou a sala AFK.`);
      } else if (act === "privacy") {
        promptChannelPrivacy(c);
      } else if (act === "slowmode") {
        promptSlowmode(c);
      } else if (act === "rename") {
        askText("Novo nome do canal:", c.name).then((name) => {
          if (name && name.trim())
            ownerAction("rename_channel", { channel_id: c.id, name: name.trim() });
        });
      } else if (await askConfirm(`Apagar o canal "${c.name}" para todo mundo?${c.type === "text" ? " O histórico dele some junto." : " Quem estiver na voz sai."}`)) {
        ownerAction("delete_channel", { channel_id: c.id });
      }
    }));
}

const ADMIN_ACTION_LABELS = {
  kick: "expulsou", ban: "baniu", unban: "desbaniu", disconnect: "desconectou",
  server_mute: "mutou", server_unmute: "liberou o mic de",
  server_deafen: "ensurdeceu", server_undeafen: "liberou o áudio de",
  disconnect_voice: "tirou da voz", move: "moveu",
  delete_channel: "apagou o canal", rename_channel: "renomeou o canal",
  create_channel: "criou o canal", reset_pin: "removeu o código de",
  announce: "enviou aviso", backup: "baixou backup",
  create_role: "criou o cargo", update_role: "editou o cargo",
  delete_role: "apagou o cargo", assign_role: "mudou o cargo de",
  set_server_identity: "editou o nome do servidor",
  set_server_icon: "trocou o ícone do servidor",
  clear_server_icon: "restaurou o ícone padrão",
  set_welcome: "editou as boas-vindas", set_afk: "configurou o AFK",
  create_category: "criou a categoria", rename_category: "renomeou a categoria",
  delete_category: "apagou a categoria", set_rules: "editou as regras",
  afk_move: "moveu para o AFK",
  timeout: "deu castigo em", untimeout: "removeu o castigo de",
  set_slowmode: "configurou modo lento em",
  set_channel_privacy: "mudou a privacidade de",
  disconnect_session: "derrubou a sessão de",
  set_automod: "configurou o automod", set_uploads_quota: "mudou a cota de uploads",
  cleanup_orphans: "limpou arquivos órfãos",
  automod_block: "🤖 automod barrou mensagem de",
  automod_flood: "🤖 automod pausou (flood)",
  delete_message: "apagou mensagem de",
  reset_device_secret: "resetou o segredo do aparelho de",
  set_server_password: "trocou a senha de entrada",
  set_owner_password: "trocou a senha de dono",
};
function renderAdminLog(snap) {
  const query = $("admin-log-search").value || "";
  const entries = (snap.owner_log || []).slice().reverse()
    .filter((e) => adminLogMatches(e, query));
  $("admin-log").innerHTML = entries.length ? entries.map((e) => `
    <div class="admin-row"><div class="admin-main">
      <small>${escapeHtml(fmtOwnerWhen(e.timestamp))}</small>
      <b>${escapeHtml(e.actor || "?")}</b> ${escapeHtml(ADMIN_ACTION_LABELS[e.action] || e.action || "?")}
      ${e.target_name ? `<b>${escapeHtml(e.target_name)}</b>` : ""}
      ${e.detail ? `<small>${escapeHtml(e.detail)}</small>` : ""}
    </div></div>`).join("")
    : `<p class="set-sub">${query ? "Nada no registro bate com a busca." : "Nenhuma ação de dono registrada ainda."}</p>`;
}
function renderAdminSessions(snap) {
  const el = $("admin-sessions");
  if (!el) return;
  const sessions = snap.sessions || [];
  el.innerHTML = sessions.length ? sessions.map((s, i) => {
    const mine = s.client_id === state.clientId;
    const tags = [
      s.is_owner ? `<span class="admin-tag">👑 dono</span>` : "",
      s.is_moderator && !s.is_owner ? `<span class="admin-tag">🛡️ moderador</span>` : "",
      mine ? `<span class="admin-tag on">esta sessão</span>` : "",
    ].join("");
    return `<div class="admin-row">
      <div class="admin-main"><b>${escapeHtml(s.name)}</b>${tags}
        <small>desde ${escapeHtml(fmtOwnerWhen(s.connected_at_ms))} · ${escapeHtml(s.device || "?")} · IP ${escapeHtml(s.ip_masked || s.ip || "?")}${s.voice_channel ? ` · 🔊 ${escapeHtml(adminChannelName(s.voice_channel))}` : ""}</small>
      </div>
      <div class="admin-actions">${mine ? "" :
        `<button class="btn-small danger" data-kill-session="${i}">Derrubar sessão</button>`}</div>
    </div>`;
  }).join("") : `<p class="set-sub empty-note">Nenhuma conexão aberta.</p>`;
  const loginsEl = $("admin-logins");
  if (loginsEl) {
    const logins = snap.login_history || [];
    loginsEl.innerHTML = logins.length ? logins.map((e) => `
      <div class="admin-row${e.new_device ? " login-new-device" : ""}">
        <div class="admin-main"><b>${escapeHtml(e.name)}</b>${e.new_device ? `<span class="admin-tag danger-tag">⚠️ aparelho novo</span>` : ""}
          <small>${escapeHtml(fmtOwnerWhen(e.timestamp))} · ${escapeHtml(e.device || "?")} · IP ${escapeHtml(e.ip_masked || "?")}</small>
        </div></button>
      </div>`).join("")
      : `<p class="set-sub empty-note">Nenhuma entrada registrada ainda.</p>`;
  }
  el.querySelectorAll("[data-kill-session]").forEach((btn) =>
    btn.addEventListener("click", async () => {
      const s = (state.admin.sessions || [])[Number(btn.dataset.killSession)];
      if (s && await askConfirm(`Derrubar a sessão de ${s.name} (${s.device})? Só essa conexão cai, sem banir; a pessoa pode voltar.`))
        ownerAction("disconnect_session", { client_id: s.client_id });
    }));
}
function renderAdminAutomodUploads(snap) {
  const am = snap.automod;
  if (am) {
    const fill = (id, v) => { const el = $(id); if (el && document.activeElement !== el) el.value = v ?? ""; };
    fill("admin-automod-words", (am.words || []).join("\n"));
    fill("admin-automod-action", am.action || "delete");
    const links = $("admin-automod-block-links");
    if (links && document.activeElement !== links) links.checked = !!am.block_links_no_role;
    fill("admin-automod-flood-count", am.flood_count ?? 8);
    fill("admin-automod-flood-window", am.flood_window_secs ?? 5);
    fill("admin-automod-flood-pause", am.flood_pause_secs ?? 30);
  }
  const up = snap.uploads;
  const el = $("admin-uploads");
  if (el && up) {
    const kinds = up.by_kind || {};
    const kindBytes = (k) => (kinds[k] && kinds[k].bytes) || 0;
    const pct = quotaPercent(up.bytes, up.quota_bytes);
    el.innerHTML = `
      <p class="set-sub"><b>${escapeHtml(formatBytes(up.bytes))}</b> de ${escapeHtml(formatBytes(up.quota_bytes))} (${pct}%) · ${up.files} arquivo(s)</p>
      <div class="quota-bar"><div style="width:${pct}%"></div></div>
      <p class="set-sub">Anexos ${escapeHtml(formatBytes(kindBytes("attachments")))} · avatares ${escapeHtml(formatBytes(kindBytes("avatars")))} · banners ${escapeHtml(formatBytes(kindBytes("banners")))} · ícone ${escapeHtml(formatBytes(kindBytes("server_icon")))}</p>
      <p class="set-sub">Órfãos conhecidos: <b>${up.orphan_files || 0} arquivo(s) · ${escapeHtml(formatBytes(up.orphan_bytes || 0))}</b> (a limpeza também varre arquivos soltos sem registro; nunca apaga arquivo referenciado).</p>`;
    const quotaInput = $("admin-uploads-quota-gb");
    if (quotaInput && document.activeElement !== quotaInput)
      quotaInput.value = ((up.quota_bytes || 0) / 1073741824).toFixed(2).replace(/\.00$/, "");
  }
}
function renderAdminServer(snap) {
  const srv = snap.server || {};
  // preenche sem atropelar o que o dono está digitando agora
  const fill = (id, value) => {
    const el = $(id);
    if (el && document.activeElement !== el) el.value = value ?? "";
  };
  const fillCheck = (id, value) => {
    const el = $(id);
    if (el && document.activeElement !== el) el.checked = !!value;
  };
  fill("admin-server-name", srv.name || "FST");
  fill("admin-server-subtitle", srv.subtitle || "");
  const iconPreview = $("admin-server-icon-preview");
  if (iconPreview) { iconPreview.referrerPolicy = "no-referrer"; iconPreview.dataset.imgFallbackSrc = "logo.png"; iconPreview.src = safeMediaUrl(srv.icon, "image") || "logo.png"; }
  fillCheck("admin-welcome-enabled", srv.welcome_enabled !== false);
  fill("admin-welcome-message", srv.welcome_message || "");
  const welcomeSel = $("admin-welcome-channel");
  if (welcomeSel && document.activeElement !== welcomeSel) {
    const current = srv.welcome_channel_id || "";
    welcomeSel.innerHTML = `<option value="">#geral (primeiro canal de texto)</option>` +
      snap.channels.filter((c) => c.type === "text").map((c) =>
        `<option value="${escapeHtml(c.id)}" ${c.id === current ? "selected" : ""}>#${escapeHtml(c.name)}</option>`).join("");
  }
  updateWelcomePreview();
  fillCheck("admin-link-preview-enabled", srv.link_preview_enabled !== false);
  fillCheck("admin-rules-enabled", !!srv.rules_enabled);
  fill("admin-rules-text", srv.rules_text || "");
  const rulesStatus = $("admin-rules-status");
  if (rulesStatus) rulesStatus.textContent = srv.rules_enabled
    ? `Regras ligadas (versão ${srv.rules_version || 1}) · ${srv.rules_accepted_count || 0} pessoa(s) já aceitaram esta versão.`
    : "Regras desligadas: ninguém vê tela de aceite.";
  fillCheck("admin-afk-enabled", srv.afk_enabled !== false);
  fill("admin-afk-minutes", srv.afk_minutes || 60);
  const afkSel = $("admin-afk-channel");
  if (afkSel && document.activeElement !== afkSel) {
    afkSel.innerHTML = snap.channels.filter((c) => c.type === "voice").map((c) =>
      `<option value="${escapeHtml(c.id)}" ${c.id === srv.afk_channel_id ? "selected" : ""}>${c.afk ? "💤" : "🔊"} ${escapeHtml(c.name)}</option>`).join("");
  }
  renderAdminAutomodUploads(snap);
  const pw = snap.passwords || {};
  $("admin-server-password-status").textContent =
    passwordSourceLabel(pw.server, "FST_SENHA");
  $("admin-owner-password-status").textContent =
    passwordSourceLabel(pw.owner, "FST_DONO_SENHA");
  // com variável no .bat os campos continuam abertos: a senha salva
  // aqui vale quando a variável sair (o status acima explica)
}
function updateWelcomePreview() {
  const el = $("admin-welcome-preview");
  const input = $("admin-welcome-message");
  if (!el || !input) return;
  el.textContent = "Prévia: " + welcomePreview(input.value, "Fulano");
}
// Ícone do servidor: recorta/reduz igual à foto de perfil e envia com a
// senha de dono (o servidor valida imagem e dono de novo).
async function uploadServerIconFile(file) {
  if (!state.donoSenha) {
    toast("Entre como dono com a senha para trocar o ícone (Configurações → Dono do servidor).", 6000);
    return;
  }
  try {
    const img = await loadProfileImage(file); // pós-2.21.2 (11)
    const side = Math.min(img.naturalWidth, img.naturalHeight);
    const canvas = document.createElement("canvas");
    canvas.width = 256; canvas.height = 256;
    canvas.getContext("2d").drawImage(img,
      (img.naturalWidth - side) / 2, (img.naturalHeight - side) / 2, side, side,
      0, 0, 256, 256);
    const blob = await new Promise((res) => canvas.toBlob(res, "image/jpeg", 0.85));
    if (!blob) throw new Error("Não consegui preparar a imagem neste navegador.");
    const { ok, status, data } = await fetchJsonComPrazo("/api/admin/server-icon", {
      method: "POST",
      headers: {
        ...uploadHeaders("icone.jpg"),
        "X-FST-Dono-Senha": encodeURIComponent(state.donoSenha),
        "Content-Type": "image/jpeg",
      },
      body: blob,
    }, "serverIcon");
    if (!ok) throw new Error(data.error || ("O servidor recusou o ícone (erro " + status + ")."));
    toast("🖼️ Ícone do servidor atualizado para todo mundo.");
    if (adminIsOpen()) setTimeout(requestAdminSnapshot, 350);
  } catch (e) {
    toast("🖼️ " + (e.message || "Não consegui enviar o ícone."), 6000);
  }
}
async function submitAdminPassword(kind, remove) {
  const current = $("admin-current-owner-password").value;
  if (!current) { toast("Digite sua senha de dono atual para confirmar."); return; }
  let next = "";
  if (!remove) {
    next = $(kind === "owner" ? "admin-owner-password-new" : "admin-server-password-new").value;
    const confirmValue = $(kind === "owner" ? "admin-owner-password-confirm" : "admin-server-password-confirm").value;
    if (next.length < 6 || next.length > 128) {
      toast("A nova senha precisa ter de 6 a 128 caracteres."); return;
    }
    if (next !== confirmValue) { toast("A confirmação não bate com a nova senha."); return; }
  }
  if (remove && !await askConfirm("Remover a senha de entrada? Qualquer pessoa com o link vai poder entrar (o código pessoal de cada apelido continua valendo).")) return;
  if (kind === "owner") pendingOwnerPassword = next;
  else pendingServerPassword = next;
  const sent = send({
    event: "owner_action",
    action: kind === "owner" ? "set_owner_password" : "set_server_password",
    new_password: next,
    current_owner_password: current,
  });
  if (!sent) {
    pendingOwnerPassword = pendingServerPassword = null;
    toast("Você ainda não entrou. Aguarde a conexão.");
  }
}

// Meu perfil: estado do código pessoal + definir/trocar/remover.
// O código novo só é gravado (localStorage + estado) quando o
// servidor confirma com pin_updated; erro/queda/timeout não grava
// nada e destrava os botões. Idem o código digitado na entrada:
// só grava após o welcome (pendingLoginPin).
let pendingPinUpdate = null; // código aguardando confirmação ("" = remover)
let pendingPinTimer = null;
let pendingLoginPin = null;
let pinInputEdited = false; // campo do código mexido à mão (item 3)
function finishPinUpdate(confirmed) {
  const next = pendingPinUpdate;
  pendingPinUpdate = null;
  clearTimeout(pendingPinTimer);
  pendingPinTimer = null;
  if (confirmed && next !== null) {
    state.pinCode = next;
    storeSavedPin(state.name, next);
    const cur = $("set-pin-current"), novo = $("set-pin-new");
    if (cur) cur.value = "";
    if (novo) novo.value = "";
  }
  updatePinSettingsUi();
}
function updatePinSettingsUi() {
  const status = $("pin-status");
  if (!status) return;
  status.textContent = state.hasPin
    ? "🔐 Seu apelido tem código pessoal: entrar com ele pede o código (lembrado neste navegador/app). Para trocar ou remover, digite o código atual."
    : "🔓 Seu apelido não tem código pessoal: quem tiver a senha do servidor pode entrar com ele e ler suas mensagens diretas.";
  $("pin-current-row").classList.toggle("hidden", !state.hasPin);
  $("set-pin-remove").classList.toggle("hidden", !state.hasPin);
  $("set-pin-save").textContent = pendingPinUpdate !== null
    ? "⏳ Aguardando confirmação do servidor…"
    : state.hasPin ? "Trocar código pessoal" : "Definir código pessoal";
  $("set-pin-save").disabled = pendingPinUpdate !== null;
  $("set-pin-remove").disabled = pendingPinUpdate !== null;
}
function submitPinUpdate(remove) {
  if (pendingPinUpdate !== null) return; // já aguardando confirmação
  const current = $("set-pin-current").value;
  const next = remove ? "" : $("set-pin-new").value;
  if (state.hasPin && !current) { toast("Digite seu código pessoal atual."); return; }
  if (!remove && !validPersonalCode(next)) {
    toast("O código pessoal precisa ter de 4 a 64 caracteres."); return;
  }
  if (!send({ event: "pin_update", current_code: current, new_code: next })) {
    toast("Você ainda não entrou. Aguarde a conexão."); return;
  }
  pendingPinUpdate = next;
  updatePinSettingsUi();
  clearTimeout(pendingPinTimer);
  pendingPinTimer = setTimeout(() => {
    if (pendingPinUpdate === null) return;
    finishPinUpdate(false);
    toast("O servidor não confirmou a troca do código — não gravei nada. Tente de novo.", 6000);
  }, 8000);
}
function updateOwnerSettingsUi() {
  const el = $("owner-status");
  if (!el) return;
  el.textContent = state.isOwner
    ? "👑 Você está como dono nesta sessão. Clique num membro ou no ⋯ de um canal para usar os poderes."
    : isMod()
      ? "🛡️ Você é moderador (cargo com permissão): use o botão Admin e o clique nas pessoas/canais. Senhas, backup e servidor seguem só do dono."
      : state.donoEnabled
      ? "Este servidor tem senha de dono. Digite abaixo para entrar como dono."
      : "Este servidor não tem senha de dono configurada (variável FST_DONO_SENHA) — ninguém é dono e o comportamento é o de sempre.";
  renderOwnerAdmin();
}

// ---------------------------------------------------------------------------
// Voz / vídeo / tela — WebRTC malha P2P com perfect negotiation
// ---------------------------------------------------------------------------
const SCREEN_PRESETS = {
  "480p30":  { width: 854,  height: 480,  fps: 30, bitrate: 1_200_000 },
  "720p30":  { width: 1280, height: 720,  fps: 30, bitrate: 2_500_000 },
  "720p60":  { width: 1280, height: 720,  fps: 60, bitrate: 4_500_000 },
  "1080p30": { width: 1920, height: 1080, fps: 30, bitrate: 5_000_000 },
  "1080p60": { width: 1920, height: 1080, fps: 60, bitrate: 8_000_000 },
};

function micConstraints() {
  const audio = {
    echoCancellation: settings.echo,
    // RNNoise forte substitui a supressão do navegador (duas juntas
    // comem a voz); no estéreo/música ele não entra e o navegador volta
    noiseSuppression: settings.noise && !(settings.noiseStrong && !settings.voiceStereo),
    autoGainControl: settings.agc,
  };
  if (settings.voiceStereo) audio.channelCount = { ideal: 2 };
  if (settings.micId) audio.deviceId = { ideal: settings.micId };
  return { audio, video: false };
}

let micAcquirePromise = null;
async function acquireMic() {
  if (micAcquirePromise) return micAcquirePromise;
  micAcquirePromise = (async () => {
    const stream = await navigator.mediaDevices.getUserMedia(micConstraints());
    setupMicPipeline(stream);
    return stream;
  })();
  try { return await micAcquirePromise; }
  finally { micAcquirePromise = null; }
}

// RNNoise local (supressão forte estilo Krisp): worklet + WASM servidos
// pelo próprio servidor FST (sem CDN), rodando no aparelho de cada um.
// Custo aproximado: um quadro de 10 ms processado por vez — fração de
// um núcleo moderno, bem menos que o jogo aberto. Exige 48 kHz.
let rnnoiseWasmPromise = null;
let rnnoiseWarned = false;
async function createRnnoiseNode(ctx) {
  if (!ctx.audioWorklet) throw new Error("sem AudioWorklet");
  if (ctx.sampleRate !== 48000) throw new Error("sampleRate " + ctx.sampleRate);
  if (!rnnoiseWasmPromise) {
    rnnoiseWasmPromise = (async () => {
      return fetchComPrazo("rnnoise.wasm", {}, "wasm", async (resp) => {
        if (!resp.ok) throw new Error("rnnoise.wasm " + resp.status);
        return resp.arrayBuffer();
      });
    })().catch((e) => {
      rnnoiseWasmPromise = null; // falha não fica guardada p/ sempre: tenta de novo
      throw e;
    });
  }
  const wasmBinary = await rnnoiseWasmPromise;
  if (!ctx._fstRnnoiseModule) {
    ctx._fstRnnoiseModule = ctx.audioWorklet.addModule("rnnoise-worklet.js")
      .catch((e) => {
        ctx._fstRnnoiseModule = null; // item 75: tenta de novo depois
        throw e;
      });
  }
  await ctx._fstRnnoiseModule;
  return new AudioWorkletNode(ctx, "@sapphi-red/web-noise-suppressor/rnnoise", {
    numberOfInputs: 1, numberOfOutputs: 1, outputChannelCount: [1],
    processorOptions: { wasmBinary, maxChannels: 1 },
  });
}
function destroyRnnoiseNode(node) {
  if (!node) return;
  try { node.port.postMessage("destroy"); } catch {}
  try { node.disconnect(); } catch {}
}
// Insere o RNNoise entre source e gain (assíncrono: a voz começa sem
// ele e o nó entra quando o WASM carrega; se falhar, segue sem e avisa
// uma vez). gen protege contra troca de pipeline no meio do caminho.
// Pós-2.26.0 (4): o RNNoise substitui a supressão do navegador nas
// constraints (micConstraints/teste desligam noiseSuppression). Se
// ele não carrega, o aviso prometia "supressão comum" mas nada
// reaplicava — a voz seguia SEM supressão nenhuma. O fallback
// reaplica na trilha viva; devolve se conseguiu pedir.
function reapplyCommonNoiseSuppression(track, enabled) {
  if (!track || !enabled || typeof track.applyConstraints !== "function")
    return false;
  track.applyConstraints({ noiseSuppression: true }).catch(() => {});
  return true;
}
function insertRnnoise(ctx, source, gain, isCurrent, attempt = 0, onFallback = null) {
  createRnnoiseNode(ctx).then((node) => {
    rnnoiseWarned = false; // funcionou: um erro futuro avisa de novo
    if (!isCurrent()) { destroyRnnoiseNode(node); return; }
    try { source.disconnect(gain); } catch {}
    source.connect(node);
    node.connect(gain);
    if (voice.micSource === source) voice.denoiseNode = node;
    else if (micTest && micTest.source === source) micTest.denoiseNode = node;
  }).catch((e) => {
    // item 75: uma segunda tentativa (rede/worklet tropeçou) antes
    // de desistir — só se o pipeline ainda é o mesmo
    if (attempt < 1 && isCurrent()) {
      setTimeout(() => {
        if (isCurrent())
          insertRnnoise(ctx, source, gain, isCurrent, attempt + 1, onFallback);
      }, 1500);
      return;
    }
    console.warn("RNNoise indisponível:", e);
    // (4) reaplica a supressão comum ANTES de prometer no aviso
    const commonBack = isCurrent() && onFallback ? onFallback() : false;
    if (!rnnoiseWarned) {
      rnnoiseWarned = true;
      toast(commonBack
        ? "Supressão forte (RNNoise) não carregou neste navegador — seguindo com a supressão comum."
        : "Supressão forte (RNNoise) não carregou neste navegador — seguindo sem supressão de ruído (ligue a comum nas configurações se quiser).", 6000);
    }
  });
}

function setupMicPipeline(rawStream) {
  if (voice.micRawStream) voice.micRawStream.getTracks().forEach((t) => t.stop());
  voice.micRawStream = rawStream;
  // item 74: mic que some (desplugado/ended) desliga e avisa — não
  // abre o padrão sozinho. stop() nosso não dispara ended; a guarda
  // de stream atual ignora trilha velha de troca anterior.
  const rawTrack = rawStream.getAudioTracks()[0];
  if (rawTrack) rawTrack.onended = () => {
    if (voice.micRawStream === rawStream && voice.channelId)
      handleMicLost();
  };
  if (!voice.audioCtx) {
    // 48 kHz: exigência do RNNoise e padrão de voz no WebRTC
    try { voice.audioCtx = new (window.AudioContext || window.webkitAudioContext)({ sampleRate: 48000 }); }
    catch { voice.audioCtx = new (window.AudioContext || window.webkitAudioContext)(); }
  }
  const ctx = voice.audioCtx;
  if (ctx.state === "suspended") ctx.resume().catch(() => {});
  if (voice.micSource) { try { voice.micSource.disconnect(); } catch {} }
  // Etapa B (25): gain/analyser antigos desconectam na troca de
  // pipeline (antes só a fonte saía e os nós vazavam ligados)
  if (voice.inputGain) { try { voice.inputGain.disconnect(); } catch {} }
  if (voice.micAnalyser) { try { voice.micAnalyser.disconnect(); } catch {} }
  destroyRnnoiseNode(voice.denoiseNode); voice.denoiseNode = null;
  voice.pipelineGen = (voice.pipelineGen || 0) + 1;
  const gen = voice.pipelineGen;
  voice.micSource = ctx.createMediaStreamSource(rawStream);
  voice.micAnalyser = ctx.createAnalyser();
  voice.micAnalyser.fftSize = 512;
  voice.inputGain = ctx.createGain();
  voice.inputGain.gain.value = settings.inputVol / 100;
  const dest = ctx.createMediaStreamDestination();
  if (settings.voiceStereo) {
    try { dest.channelCount = 2; dest.channelCountMode = "explicit"; } catch {}
  }
  voice.micSource.connect(voice.inputGain);
  voice.inputGain.connect(voice.micAnalyser); // medidor/VAD pós-processamento
  voice.inputGain.connect(dest);
  if (settings.noiseStrong && !settings.voiceStereo) {
    insertRnnoise(ctx, voice.micSource, voice.inputGain,
      () => voice.pipelineGen === gen && voice.micRawStream === rawStream,
      0, () => reapplyCommonNoiseSuppression(
        rawStream.getAudioTracks()[0], settings.noise));
  }
  voice.processedStream = dest.stream;
  voice.processedTrack = dest.stream.getAudioTracks()[0];
  // "speech" ajuda o navegador a tratar como voz (mono); no estéreo, sem dica
  voice.processedTrack.contentHint = settings.voiceStereo ? "" : "speech";
  updateMicGate();
  startMeterLoop();
}

let micRmsBuffer = null;
function micRms() {
  if (!voice.micAnalyser) return 0;
  // 2.20.0 (64): buffer reutilizado + stride (sem alocar por tick)
  if (!micRmsBuffer || micRmsBuffer.length !== voice.micAnalyser.fftSize)
    micRmsBuffer = new Uint8Array(voice.micAnalyser.fftSize);
  voice.micAnalyser.getByteTimeDomainData(micRmsBuffer);
  return speakingRms(micRmsBuffer, 4);
}
function vadThreshold() {
  // sensibilidade 0..100 -> limiar de RMS (mais sensível = limiar menor)
  return 0.06 * (1 - settings.vadSensitivity / 100) + 0.003;
}

function startMeterLoop() {
  if (voice.meterTimer) return;
  voice.meterTimer = setInterval(() => {
    const rms = micRms();
    // medidor nas configurações
    const fill = $("mic-meter-fill");
    if (fill && $("settings-modal") &&
        !$("settings-modal").classList.contains("hidden"))
      fill.style.width = clamp(rms * 400, 0, 100) + "%";
    if (!voice.channelId) return;
    if (state.myTimeout && state.myTimeout.until_ms <= Date.now()) {
      state.myTimeout = null;
      updateMicGate(); // castigo acabou: mic volta a valer
    }
    // atividade de voz
    if (settings.mode === "vad") {
      if (rms > vadThreshold()) voice.vadHangoverUntil = Date.now() + 350;
      const open = Date.now() < voice.vadHangoverUntil;
      if (open !== voice.vadOpen) { voice.vadOpen = open; updateMicGate(); }
    }
    const speakingNow = isMicGateOpen() && rms > vadThreshold() * 0.8;
    if (speakingNow !== voice.speaking) {
      voice.speaking = speakingNow;
      updateSpeakingUi();
    }
  }, 60);
}

function isMicGateOpen() {
  if (!voice.channelId || voice.muted || voice.deafened || voice.micLost ||
      voice.serverMuted || voice.serverDeafened || voice.afkMuted ||
      voice.speakBlocked) return false;
  if (state.myTimeout && state.myTimeout.until_ms > Date.now()) return false;
  return settings.mode === "ptt" ? voice.pttOpen : voice.vadOpen;
}
function updateMicGate() {
  if (voice.processedTrack)
    voice.processedTrack.enabled = isMicGateOpen() && !voice.connPaused;
  updateVoiceButtons();
}

// --- celular: voz em segundo plano onde a plataforma permite (40) ---
// Wake lock segura a tela acesa enquanto está na voz (solta ao sair;
// o navegador solta sozinho ao esconder a aba e a gente repega ao
// voltar). MediaSession mostra a chamada nos controles do sistema
// (play/pause = desmutar/mutar, stop = sair) onde existir. Onde não
// dá (Safari/iPhone sem tela, suspensão ao bloquear), avisa claro.
let voiceWakeLock = null;
// pós-2.31.1 (9): geração do pedido — sair da voz com o request
// ainda pendente invalidava nada e o lock chegava depois, com a
// tela acesa fora da voz. releaseVoiceWakeLock sobe a geração e
// o pedido tardio se solta sozinho ao resolver.
let voiceWakeLockGen = 0;
let voiceWakeLockPendingGen = 0;
let mobileVoiceWarned = false;
function currentMobileSupport() {
  return mobileVoiceSupport({
    userAgent: navigator.userAgent,
    maxTouchPoints: navigator.maxTouchPoints,
    hasDisplayMedia: !!(navigator.mediaDevices &&
      navigator.mediaDevices.getDisplayMedia),
    hasWakeLock: !!(navigator.wakeLock && navigator.wakeLock.request),
    hasMediaSession: "mediaSession" in navigator,
  });
}
async function acquireVoiceWakeLock() {
  const support = currentMobileSupport();
  if (!support.hasWakeLock || voiceWakeLock ||
      voiceWakeLockPendingGen || document.hidden) return;
  const gen = ++voiceWakeLockGen;
  voiceWakeLockPendingGen = gen;
  try {
    const lock = await navigator.wakeLock.request("screen");
    if (gen !== voiceWakeLockGen || !voice.channelId ||
        document.hidden) {
      // (9) saiu da voz (ou escondeu a aba) com o pedido em voo:
      // solta já em vez de segurar a tela fora da voz
      try { lock.release(); } catch {}
      return;
    }
    voiceWakeLock = lock;
    lock.addEventListener("release", () => {
      if (voiceWakeLock === lock) voiceWakeLock = null;
    });
  } catch {
    if (gen === voiceWakeLockGen) voiceWakeLock = null;
    /* sem permissão/bateria: segue sem */
  } finally {
    if (voiceWakeLockPendingGen === gen) voiceWakeLockPendingGen = 0;
  }
}
function releaseVoiceWakeLock() {
  voiceWakeLockGen++; // (9) pedido pendente não ressuscita o lock
  if (voiceWakeLock) {
    try { voiceWakeLock.release(); } catch {}
    voiceWakeLock = null;
  }
}
function updateMediaSession() {
  if (!("mediaSession" in navigator)) return;
  try {
    const plan = mediaSessionPlan(!!voice.channelId,
      voice.muted || voice.deafened || voice.afkMuted,
      $("voice-channel-name") ? $("voice-channel-name").textContent : "",
      state.server && state.server.name);
    navigator.mediaSession.playbackState = plan.playbackState;
    if (plan.playbackState === "none") {
      navigator.mediaSession.metadata = null;
      for (const action of ["play", "pause", "stop", "togglecallmute"]) {
        try { navigator.mediaSession.setActionHandler(action, null); } catch {}
      }
      return;
    }
    if (typeof MediaMetadata === "function") {
      navigator.mediaSession.metadata = new MediaMetadata({
        title: plan.title, artist: plan.artist,
        album: "FST — Discord caseiro",
        artwork: [{ src: "icon-192.png", sizes: "192x192", type: "image/png" }],
      });
    }
    const handlers = {
      play: () => { if (voice.muted) setMuted(false); },
      pause: () => { if (!voice.muted) setMuted(true); },
      stop: () => leaveVoice(true),
      togglecallmute: () => toggleMute(),
    };
    for (const [action, fn] of Object.entries(handlers)) {
      try { navigator.mediaSession.setActionHandler(action, fn); } catch {}
    }
  } catch { /* plataforma sem suporte completo: segue sem */ }
}
function warnMobileVoiceLimits() {
  if (mobileVoiceWarned) return;
  const support = currentMobileSupport();
  if (!support.warnings.length) return;
  mobileVoiceWarned = true;
  toast("📱 Aviso deste aparelho: " + support.warnings.join("; ") + ".", 9000);
}
document.addEventListener("visibilitychange", () => {
  if (document.hidden || !voice.channelId) return;
  // voltou p/ a aba/app: repega o wake lock e acorda os contextos
  // de áudio que o sistema pode ter suspendido em segundo plano
  acquireVoiceWakeLock();
  for (const ctx of [voice.audioCtx, voice.outputCtx, soundCtx]) {
    if (ctx && ctx.state === "suspended") ctx.resume().catch(() => {});
  }
  updateMediaSession();
});

let pendingVoiceJoin = null; // {channelId, prevChannelId, at, timer}
function clearPendingVoiceJoin() {
  if (pendingVoiceJoin && pendingVoiceJoin.timer)
    clearTimeout(pendingVoiceJoin.timer);
  pendingVoiceJoin = null;
}
function confirmPendingVoiceJoin() {
  clearPendingVoiceJoin();
}
// 2.15.0 (item 4): desfaz a entrada otimista recusada/não
// confirmada e deixa o estado consistente: sai do palco fantasma,
// volta p/ sala anterior (se havia) e avisa claro. Recusa por
// regras não tenta voltar (seria recusado de novo): guarda a sala
// desejada e mostra a tela de aceite — aceitou, entra sozinho.
// Se a sala recusada era a da chamada DM, a chamada encerra junto
// (nada de chamada órfã "ativa" fora da sala).
function rollbackPendingVoiceJoin(message, opts = {}) {
  const pending = pendingVoiceJoin;
  clearPendingVoiceJoin();
  if (!pending) return;
  const rulesRefusal = state.rulesPending ||
    /aceite as regras/i.test(String(message || ""));
  if (rulesRefusal) state.rulesPending = true;
  toast("🔊 " + (message || "Não deu para entrar nessa sala."), 7000);
  if (voice.channelId !== pending.channelId) return;
  const wasCallRoom = dmCall.phase === "active" &&
    dmCall.room === pending.channelId;
  if (wasCallRoom && dmCall.id)
    send({ event: "dm_call_end", call_id: dmCall.id });
  // Etapa B (8): troca recusada que volta p/ sala anterior mantém
  // câmera/tela/mic (o servidor nem me tirou de lá); sem volta, sai
  const willRejoin = !rulesRefusal && opts.rejoin !== false &&
    pending.prevChannelId &&
    pending.prevChannelId !== pending.channelId &&
    !pending.prevChannelId.startsWith("call:");
  leaveVoice(false, { switching: !!willRejoin });
  if (wasCallRoom) resetDmCall();
  if (rulesRefusal) {
    state.wantVoiceChannel = pending.prevChannelId || pending.channelId;
    maybeShowRules();
  } else if (opts.rejoin !== false && pending.prevChannelId &&
      pending.prevChannelId !== pending.channelId &&
      !pending.prevChannelId.startsWith("call:")) {
    joinVoice(pending.prevChannelId).catch(() => {});
  }
}
async function joinVoice(channelId) {
  // sala cheia (item 54): avisa claro ANTES de sair da sala atual;
  // dono entra p/ moderar e AFK/chamada DM são isentos (servidor idem)
  {
    const target = channelById(channelId);
    if (target && target.type === "voice" && !target.afk && !state.isOwner &&
        voice.channelId !== channelId) {
      const occupants = new Set(state.users
        .filter((u) => u.voice_channel === channelId && u.id !== state.clientId)
        .map((u) => u.user_id || u.id)).size;
      if (voiceRoomIsFull(occupants, target.user_limit)) {
        toast(`🔊 Sala cheia: ${occupants}/${target.user_limit} pessoas em ${target.name}. Espere alguém sair ou peça ao dono para aumentar o limite.`, 7000);
        return false;
      }
    }
  }
  // 2.15.0 (itens 3/4): regras pendentes barram entrada nova já
  // aqui, sem entrada otimista p/ desfazer (sala da chamada DM já
  // aceita é continuação e entra; quem está numa sala continua nela)
  const mePresence = state.users.find((u) => u.id === state.clientId);
  const targetChan = channelById(channelId);
  const continuation = channelId.startsWith("call:") ||
    voice.channelId === channelId ||
    (mePresence && mePresence.voice_channel === channelId) ||
    (!!voice.channelId &&
      (channelId === state.server.afk_channel_id ||
       !!(targetChan && targetChan.afk)));
  if (state.rulesPending && !continuation) {
    if (voice.channelId && voice.channelId !== channelId)
      toast("📜 Aceite as regras ao sair desta sala para poder trocar de sala.", 7000);
    else {
      state.wantVoiceChannel = channelId;
      maybeShowRules();
    }
    return false;
  }
  const prevChannelId = voice.channelId;
  const gen = ++voice.joinGen; // último clique vence
  state.wantVoiceChannel = null; // join explícito substitui a volta automática
  if (!state.authed || state.entryBlocked) {
    voice.joinPendingGen = null;
    toast("Entre primeiro (apelido) para usar a voz."); return false;
  }
  if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
    voice.joinPendingGen = null;
    toast("Este navegador/contexto não permite microfone. Use localhost ou HTTPS (veja o README).", 7000);
    return false;
  }
  // Etapa B (8): trocar de sala mantém câmera/tela/microfone e NÃO
  // sinaliza "fora de voz" p/ o app de PC (update adiado não pode
  // reiniciar no meio da troca)
  if (voice.channelId && voice.channelId !== channelId)
    leaveVoice(false, { switching: true });
  // leaveVoice acima incrementa a geração; este join continua sendo o atual
  voice.joinGen = gen;
  voice.joinPendingGen = gen;
  if (!voice.micRawStream) {
    try {
      await acquireMic();
      voice.micLost = false;
    } catch (e) {
      if (gen !== voice.joinGen) return false; // saiu/trocou no meio: não ressuscita
      voice.micLost = true; // desmutar tenta de novo (74)
      toast("Sem acesso ao microfone (" + e.name + "). Você entrou só para ouvir. Libere o microfone nas permissões do navegador.", 7000);
    }
  }
  if (gen !== voice.joinGen) {
    // saiu no meio (ninguém mais entrando): mic aberto no caminho fecha;
    // se outro join assumiu, o mic é dele e fica
    if (voice.joinPendingGen === null && !voice.channelId) teardownMicPipeline();
    return false;
  }
  if (voice.joinPendingGen === gen) voice.joinPendingGen = null;
  if (!state.authed) {
    // caiu durante a abertura do mic: volta para esta sala ao reconectar
    // (sair durante a queda limpa o wantVoiceChannel no leaveVoice)
    state.wantVoiceChannel = channelId;
    return false;
  }
  // castigo vigente não republica câmera/tela ao (re)entrar (36)
  if (state.myTimeout && state.myTimeout.until_ms > Date.now()) {
    if (voice.camStream) stopCamera(false);
    if (voice.screenStream) stopScreen(false);
    stopPreviewLoop();
  }
  voice.channelId = channelId;
  syncDestHeader(); // (19) "Entre na sala…" vira "Conversar…" já
  clearPendingVoiceJoin();
  const joinId = newClientMsgId(); // Etapa B (9): nonce desta tentativa
  pendingVoiceJoin = { channelId, prevChannelId, joinId,
    at: Date.now(), timer: null };
  // 2.15.0 (item 4): sem confirmação da presença nem recusa em 6s
  // (ex.: recusa engolida), desfaz em vez de expirar em silêncio e
  // deixar a voz fantasma até a próxima presença
  pendingVoiceJoin.timer = setTimeout(() => {
    if (!pendingVoiceJoin || pendingVoiceJoin.channelId !== channelId)
      return;
    if (!state.connected) {
      // caiu no meio: a reconexão decide (wantVoiceChannel do
      // fechamento) — não desfaz nem apaga o desejo de voltar
      clearPendingVoiceJoin();
      return;
    }
    const me = state.users.find((u) => u.id === state.clientId);
    if (me && me.voice_channel === channelId) {
      confirmPendingVoiceJoin();
      return;
    }
    rollbackPendingVoiceJoin(
      "A entrada na voz não foi confirmada pelo servidor. Tente de novo.");
  }, 6000);
  notifyAppVoiceState(true);
  // entrou direto no AFK: totalmente mutado já localmente (o servidor
  // confirma na presença); saiu dele para outra sala: limpa na hora.
  // Vale a sala configurada E a marcada afk na lista de canais.
  const ch = channelById(channelId);
  voice.afkMuted = channelId === state.server.afk_channel_id ||
    !!(ch && ch.afk);
  // Etapa B (8): live sobrevive à troca, mas não entra no AFK
  if (voice.afkMuted && (voice.camStream || voice.screenStream)) {
    stopCamera(false); stopScreen(false); stopPreviewLoop();
  }
  // sem permissão de falar já vale localmente; presença confirma
  voice.speakBlocked = !!ch && !iCanInChannel(ch, "speak");
  layout.chatOpen = false;      // palco ocupa o centro; no celular, aba Palco
  layout.membersOpen = false;
  layout.membersMobileOpen = false;
  closeDrawer();
  $("voice-status").classList.remove("hidden");
  const roomName = ch ? ch.name
    : channelId.startsWith("call:") ? `Chamada com ${dmCall.peer || "…"}` : "Voz";
  $("voice-channel-name").textContent = roomName;
  $("voice-channel-name").title = roomName;
  $("vs-channel").textContent = roomName;
  $("vs-channel").title = roomName;
  if (!send({ event: "voice_join", channel_id: channelId, join_id: joinId, muted: voice.muted, deafened: voice.deafened })) {
    // socket caiu no meio: sem envio não há entrada — desfaz já
    // (a reconexão volta p/ sala anterior pelo wantVoiceChannel
    // gravado no fechamento, se houver)
    rollbackPendingVoiceJoin(
      "Sem conexão com o servidor — a entrada na voz não foi confirmada.",
      { rejoin: false });
    if (prevChannelId && !prevChannelId.startsWith("call:"))
      state.wantVoiceChannel = prevChannelId;
    return false;
  }
  // o servidor zera câmera/tela no voice_join; se eu já estava
  // transmitindo (reconexão), republico na hora — senão a presença
  // dizia "sem tela" e quem voltava não via prévia nem contava
  sendVoiceState();
  if (voice.screenStream) startPreviewLoop(); // prévia na sala nova (8)
  playSound("join", { force: true });
  updateMicGate();
  updateLayout();
  renderChannels(); renderVoiceTiles();
  syncWatchState();
  acquireVoiceWakeLock();
  updateMediaSession();
  warnMobileVoiceLimits();
  return true; // entrada otimista feita (confirmação vem na presença)
}

// Desmonta o pipeline do microfone de verdade: RNNoise, source,
// gain, analisador e as trilhas (bruta e processada) param — nada
// fica capturando fora da sala. O AudioContext fica p/ reuso.
function teardownMicPipeline() {
  voice.pipelineGen = (voice.pipelineGen || 0) + 1; // RNNoise tardio não entra
  destroyRnnoiseNode(voice.denoiseNode);
  voice.denoiseNode = null;
  if (voice.micSource) { try { voice.micSource.disconnect(); } catch {} voice.micSource = null; }
  if (voice.inputGain) { try { voice.inputGain.disconnect(); } catch {} voice.inputGain = null; }
  if (voice.micAnalyser) { try { voice.micAnalyser.disconnect(); } catch {} voice.micAnalyser = null; }
  if (voice.processedTrack) { try { voice.processedTrack.stop(); } catch {} voice.processedTrack = null; }
  voice.processedStream = null;
  if (voice.micRawStream) {
    voice.micRawStream.getTracks().forEach((t) => t.stop());
    voice.micRawStream = null;
  }
}

// Item 74: microfone sumiu (devicechange/ended). Desliga de verdade
// (pipeline e senders), marca mutado/perdido e avisa — nenhum outro
// dispositivo abre sem a pessoa pedir (desmutar tenta de novo).
function handleMicLost() {
  if (!voice.channelId || voice.micLost) return;
  voice.micLost = true;
  voice.micLostNotified = false;
  voice.muted = true;
  voice.speaking = false; voice.vadOpen = false; voice.pttOpen = false;
  for (const peer of voice.peers.values()) {
    if (peer.senders.mic) {
      try { peer.pc.removeTrack(peer.senders.mic); } catch {}
      peer.senders.mic = null;
    }
  }
  teardownMicPipeline();
  sendVoiceState();
  updateMicGate(); updateVoiceButtons(); updateSpeakingUi();
  renderChannels(); renderVoiceTiles();
  toast("🎙️ O microfone em uso sumiu — desliguei ele (não abri outro sozinho). Clique no microfone para tentar de novo ou escolha outro em Configurações → Voz e vídeo.", 8000);
}
// Item 74: câmera sumiu — desliga, presença/botões acompanham e o
// quadro congelado some; a padrão só abre se a pessoa ligar de novo.
function handleCameraLost() {
  if (!voice.camStream) return;
  stopCamera(true);
  toast("📹 A câmera em uso sumiu — desliguei ela (não abri outra sozinho). Clique na câmera para tentar de novo ou escolha outra em Configurações → Voz e vídeo.", 8000);
}
function watchCameraTrackEnded(stream) {
  const track = stream && stream.getVideoTracks()[0];
  if (track) track.onended = () => {
    if (voice.camStream === stream) handleCameraLost();
  };
}

function leaveVoice(notify = true, opts = {}) {
  // Etapa B (8): switching = troca de sala (joinVoice em seguida):
  // câmera/tela/microfone continuam, app de PC não ouve "fora de
  // voz" e o estado de assistir sobrevive p/ a sala nova.
  const switching = !!opts.switching;
  // sair da voz com quadro em tela cheia: sai da tela cheia junto
  if (document.fullscreenElement && document.fullscreenElement.classList &&
      document.fullscreenElement.classList.contains("tile") && document.exitFullscreen)
    document.exitFullscreen().catch(() => {});
  voice.joinGen++; // join pendente não ressuscita depois de sair
  voice.joinPendingGen = null;
  if (!switching) voice.micSwitchGen++; // troca de mic em voo não ressuscita captura (40)
  stopPreviewLoop(); // prévia em voo é invalidada (60), mesmo sem tela
  state.wantVoiceChannel = null; // sair (mesmo durante a queda) não volta sozinho
  if (dmCall.phase === "active" && voice.channelId === dmCall.room) {
    // Etapa B (8/10): trocar p/ outra sala também encerra a chamada
    if ((notify || switching) && dmCall.id)
      send({ event: "dm_call_end", call_id: dmCall.id });
    dmCall.id = null; dmCall.phase = null; dmCall.room = null;
    hideCallModal();
  }
  const wasInVoice = !!voice.channelId;
  if (voice.channelId && notify) send({ event: "voice_leave" });
  voice.channelId = null;
  syncDestHeader(); // (19) idem ao sair
  voice.speakBlocked = false;
  clearPendingVoiceJoin();
  duckLastSpokeAt = 0;
  updateDucking();
  if (!switching) {
    notifyAppVoiceState(false); // troca não é sair da voz (8)
    releaseVoiceWakeLock();
    updateMediaSession();
  }
  voice.afkMuted = false;
  teardownAllPeers();
  if (!switching) {
    stopCamera(false);
    stopScreen(false);
    teardownMicPipeline();
    voice.micLost = false; // próxima entrada tenta o mic de novo
    clearTimeout(voice.pttReleaseTimer);
    voice.pttReleaseTimer = null;
    if (voice.meterTimer) { clearInterval(voice.meterTimer); voice.meterTimer = null; }
    voice.speaking = false; voice.vadOpen = false;
    voice.pttOpen = false; voice.pttDown = false;
    voice.vadHangoverUntil = 0;
    resetLiveWatchState();
  }
  voice.connPaused = false;
  voice.pausedTrackStates = null;
  layout.focusedKey = null;
  if (!switching && (!yt.server || !yt.server.current)) {
    layout.chatOpen = true; layout.membersOpen = true;
    layout.membersMobileOpen = false;
  }
  if (!switching) $("voice-status").classList.add("hidden");
  if (notify && wasInVoice && !switching)
    playSound("leave", { force: true });
  if (!switching) syncWatchState(); // fora da sala: limpa assistir
  updateLayout();
  renderChannels(); updateSpeakingUi(); updateVoiceButtons();
  // 2.15.0 (item 3): saiu da voz/chamada com regras pendentes, a
  // tela de aceite (adiada enquanto estava dentro) aparece agora
  if (!switching && state.rulesPending) maybeShowRules();
}

function sendVoiceState() {
  send({
    event: "voice_state",
    muted: voice.muted, deafened: voice.deafened,
    camera: !!voice.camStream, screen: !!voice.screenStream,
    screen_preview: settings.screenPreview !== false,
  });
}
// Prévia da minha transmissão: miniatura JPEG de 320px a cada ~4s,
// só se houver alguém na sala que ainda não clicou em Assistir.
// Custo: ~10–40 KB por quadro para cada pessoa vendo a prévia
// (o servidor repassa uma cópia para cada uma) — bem menos que a
// live de verdade, e quem só vê a prévia NÃO conta como espectador.
// O transmissor desliga em Configurações → Voz e vídeo → Tela.
let previewTimer = null;
function previewAudience() {
  if (!voice.channelId || !voice.screenStream) return 0;
  return state.users.filter((u) =>
    u.id !== state.clientId && u.voice_channel === voice.channelId &&
    !(u.watching || []).includes(state.clientId)).length;
}
let previewInFlight = false;
// pós-2.29.0 (11): video/canvas da prévia reusados entre quadros
// (antes: elemento + MediaStream + canvas novos a cada 4s)
let previewVideoEl = null;
let previewCanvasEl = null;
let previewTrackRef = null;
function releasePreviewCapture() {
  if (previewVideoEl) {
    try { previewVideoEl.pause(); } catch {}
    previewVideoEl.srcObject = null;
  }
  previewTrackRef = null;
}
async function sendScreenPreview() {
  if (previewInFlight) return; // captura anterior ainda em voo: não empilha
  if (settings.screenPreview === false || !voice.screenStream) return;
  if (!state.authed || state.entryBlocked) return;
  if (state.myTimeout && state.myTimeout.until_ms > Date.now()) return;
  if (!previewAudience()) return;
  if (state.ws && shouldDropPreview(state.ws.bufferedAmount)) return;
  const track = voice.screenStream.getVideoTracks()[0];
  if (!track || track.readyState !== "live") return;
  // item 60: captura é assíncrona — parar a transmissão/sair/castigo
  // no meio invalida o quadro; revalida após cada espera e antes de
  // enviar, senão o último quadro saía depois de parar
  const captured = { gen: voice.previewGen, channelId: voice.channelId,
    streamId: voice.screenStream.id };
  const stillValid = () => asyncCaptureStillValid(captured, {
    gen: voice.previewGen, channelId: voice.channelId,
    streamId: voice.screenStream ? voice.screenStream.id : null,
    authed: state.authed && !state.entryBlocked,
    enabled: settings.screenPreview !== false &&
      !(state.myTimeout && state.myTimeout.until_ms > Date.now()),
    trackLive: track.readyState === "live",
  });
  previewInFlight = true;
  if (!previewVideoEl) {
    previewVideoEl = document.createElement("video");
    previewVideoEl.muted = true;
    previewVideoEl.playsInline = true;
  }
  const video = previewVideoEl;
  try {
    if (previewTrackRef !== track) {
      previewTrackRef = track;
      video.srcObject = new MediaStream([track]);
    }
    await video.play();
    if (!stillValid()) return;
    // espera um quadro de verdade (no máximo ~600ms)
    await new Promise((res) => {
      if (video.readyState >= 2 && video.videoWidth) return res();
      // (10) limpa listener E timer em todos os caminhos: se o
      // timeout vencia sempre, um listener {once} por captura
      // acumulava no elemento reusado p/ sempre
      let timer = null;
      const done = () => {
        video.removeEventListener("loadeddata", done);
        if (timer) clearTimeout(timer);
        res();
      };
      video.addEventListener("loadeddata", done);
      timer = setTimeout(done, 600);
    });
    if (!stillValid() || !video.videoWidth) return;
    const w = 320;
    const h = Math.max(1, Math.round(w * video.videoHeight / video.videoWidth));
    if (!previewCanvasEl) previewCanvasEl = document.createElement("canvas");
    const canvas = previewCanvasEl;
    if (canvas.width !== w) canvas.width = w;
    if (canvas.height !== h) canvas.height = h;
    canvas.getContext("2d").drawImage(video, 0, 0, w, h);
    const image = canvas.toDataURL("image/jpeg", 0.55);
    if (image.length > 90 * 1024) return; // servidor recusaria
    if (!stillValid() || !previewAudience()) return;
    send({ event: "screen_preview", image });
  } catch { /* prévia é enfeite: nunca atrapalha a live */ }
  finally {
    previewInFlight = false;
    // (11) pausa entre quadros (não decodifica à toa), mas o
    // elemento/stream ficam p/ o próximo quadro reusar
    try { video.pause(); } catch {}
    if (!stillValid()) releasePreviewCapture();
  }
}
function startPreviewLoop() {
  stopPreviewLoop();
  if (settings.screenPreview === false) return;
  sendScreenPreview();
  previewTimer = setInterval(sendScreenPreview, 4000);
}
function stopPreviewLoop() {
  if (previewTimer) clearInterval(previewTimer);
  previewTimer = null;
  voice.previewGen++; // captura de prévia em voo não envia mais (60)
  releasePreviewCapture(); // (11) solta a trilha ao parar/sair
}

function reflectOwnVoiceState() {
  const me = state.users.find((u) => u.id === state.clientId);
  if (me) { me.muted = voice.muted; me.deafened = voice.deafened; }
  renderChannels(); renderVoiceTiles();
}
function setMuted(m) {
  if (!m && voice.afkMuted) {
    toast("💤 Você está no AFK, totalmente mutado — volte para outra sala para falar.", 5000);
    return;
  }
  if (!m && (voice.serverMuted || voice.serverDeafened)) {
    toast("👑 Você foi mutado pelo dono — só ele libera seu microfone.", 5000);
    return;
  }
  if (!m && voice.speakBlocked) {
    toast("🔇 Você não tem permissão de falar nesta sala — ninguém ouviria seu microfone aqui.", 5000);
    return;
  }
  if (!m && state.myTimeout && state.myTimeout.until_ms > Date.now()) {
    toast("⏳ Você está de castigo — o microfone volta quando o prazo acabar.", 5000);
    return;
  }
  if (!m && voice.micLost && voice.channelId) {
    // item 74: desmutar é o pedido da pessoa — só agora captura de novo
    reacquireMicAndReplace().then((ok) => {
      if (!ok || !voice.channelId) return;
      voice.muted = false;
      playSound("unmute", { force: true });
      updateMicGate(); sendVoiceState(); updateSpeakingUi();
      reflectOwnVoiceState(); updateMediaSession();
    }).catch(() => {});
    return;
  }
  const changed = m !== voice.muted;
  voice.muted = m;
  if (m) voice.speaking = false;
  if (changed) playSound(m ? "mute" : "unmute", { force: true });
  updateMicGate(); sendVoiceState(); updateSpeakingUi(); reflectOwnVoiceState();
  updateMediaSession();
}
// Botão/atalho do mic: ensurdecido, o clique desensurdece (e
// desmuta) em vez de só inverter o mudo por baixo do headset.
function toggleMute() {
  if (voice.deafened && !voice.serverDeafened && !voice.afkMuted) {
    setDeafened(false);
    if (voice.muted) setMuted(false);
    return;
  }
  if (voice.deafened) { setDeafened(false); return; } // avisa o motivo
  setMuted(!voice.muted);
}
function setDeafened(d) {
  if (!d && voice.afkMuted) {
    toast("💤 Você está no AFK, totalmente mutado — volte para outra sala para ouvir.", 5000);
    return;
  }
  if (!d && voice.serverDeafened) {
    toast("👑 Você foi ensurdecido pelo dono — só ele libera seu áudio.", 5000);
    return;
  }
  const changed = d !== voice.deafened;
  if (changed && d) playSound("deafen", { force: true });
  voice.deafened = d;
  if (d) voice.muted = true;
  if (changed && !d) playSound("undeafen", { force: true });
  for (const peer of voice.peers.values()) applyPeerVolume(peer);
  updateMicGate(); sendVoiceState(); updateSpeakingUi(); reflectOwnVoiceState();
}

// Indicador de ping (barrinhas + ms) ao lado dos botoes do painel
// do usuario, igual ao Discord. Mede o RTT do ping/pong com o servidor.
function updatePingIndicator() {
  const el = document.getElementById("ping-indicator");
  if (!el) return;
  const ms = state.pingMs;
  if (ms == null) { el.title = "Ping: medindo…"; return; }
  const level = ms < 80 ? "good" : ms < 180 ? "warn" : "bad";
  const bars = level === "good" ? 4 : level === "warn" ? 2 : 1;
  el.className = "ping-indicator " + level;
  el.innerHTML = [4, 7, 10, 13].map((h, i) =>
    `<span class="ping-bar${i < bars ? " on" : ""}" style="height:${h}px"></span>`).join("")
    + `<span class="ping-ms">${ms < 1 ? "&lt;1" : Math.round(ms)} ms</span>`;
  el.title = `Ping com o servidor: ${Math.round(ms)} ms`;
}

function updateVoiceButtons() {
  for (const id of ["btn-mic", "vc-mic"]) {
    const el = $(id);
    el.classList.toggle("off", voice.muted || voice.deafened || voice.serverMuted || voice.serverDeafened || voice.afkMuted || voice.speakBlocked || voice.micLost);
    el.innerHTML = voice.muted || voice.deafened || voice.serverMuted || voice.serverDeafened || voice.afkMuted || voice.speakBlocked || voice.micLost ? ICON_MIC_OFF : ICON_MIC;
    setTip(el, voice.afkMuted
      ? "Mutado no AFK (volte para outra sala para falar)"
      : voice.micLost
      ? "Microfone desligado (o aparelho sumiu) — clique para tentar de novo"
      : voice.speakBlocked
      ? "Sem permissão de falar nesta sala"
      : voice.serverMuted || voice.serverDeafened
      ? "Mutado pelo dono (só ele libera)"
      : voice.muted ? "Desmutar microfone" : "Mutar microfone");
  }
  for (const id of ["btn-deafen", "vc-deafen"]) {
    const el = $(id);
    el.classList.toggle("off", voice.deafened || voice.afkMuted);
    el.innerHTML = voice.deafened || voice.afkMuted ? ICON_HEADSET_OFF : ICON_HEADSET;
    setTip(el, voice.afkMuted
      ? "Mutado no AFK (volte para outra sala para ouvir)"
      : voice.deafened ? "Desensurdecer" : "Ensurdecer");
  }
  for (const id of ["vc-cam", "vs-cam"]) {
    const el = $(id);
    el.classList.toggle("on", !!voice.camStream);
    el.setAttribute("aria-pressed", voice.camStream ? "true" : "false");
    setTip(el, voice.camStream ? "Desligar câmera" : "Ligar câmera");
  }
  const canScreen = !voice.channelId || voice.channelId.startsWith("call:") ||
    iCanInChannel(channelById(voice.channelId), "screen");
  for (const id of ["vc-screen", "vs-screen"]) {
    const el = $(id);
    el.classList.toggle("on", !!voice.screenStream);
    el.setAttribute("aria-pressed", voice.screenStream ? "true" : "false");
    // pós-2.28.0 (11): aria-disabled focável (motivo no tooltip/
    // clique) em vez de disabled, que escondia o porquê
    el.disabled = false;
    el.setAttribute("aria-disabled",
      !canScreen && !voice.screenStream ? "true" : "false");
    el.classList.toggle("is-disabled", !canScreen && !voice.screenStream);
    // transmitindo, o mesmo botão é o parar (a barra do
    // Chrome/WebView2 não sai da tela; ver screenBarHint)
    setTip(el, screenButtonLabel(
      { sharing: !!voice.screenStream, canScreen }));
  }
  const prof = state.profile || {};
  $("my-status").textContent = voice.channelId
    ? (voice.afkMuted ? "No AFK · mutado"
      : voice.micLost ? "Na voz · mic desligado"
      : voice.speakBlocked ? "Na voz · sem falar" : "Na voz")
    : (prof.activity || statusLabel(prof.status || "online"));
  $("my-status").title = $("my-status").textContent;
}

// Bitrate do microfone e do áudio da tela via setParameters (sem
// reconectar). Chamado ao criar o peer, ao conectar e ao salvar config.
// Teto de bitrate da sala atual (item 54): 0 = sem teto do canal.
function currentRoomBitrateCapBps() {
  if (!voice.channelId || voice.channelId.startsWith("call:")) return 0;
  return channelBitrateCapBps(channelById(voice.channelId));
}
function applyAudioBitrates(peer) {
  const cap = currentRoomBitrateCapBps();
  const set = (sender, kbps) => {
    if (!sender) return;
    try {
      const params = sender.getParameters();
      if (!params.encodings || !params.encodings.length) params.encodings = [{}];
      params.encodings[0].maxBitrate = cappedBitrateBps(kbps * 1000, cap);
      sender.setParameters(params).catch(() => {});
    } catch {}
  };
  set(peer.senders.mic, [32, 64, 96, 128].includes(settings.voiceBitrateKbps) ? settings.voiceBitrateKbps : 64);
  set(peer.senders.screenAudio,
    settings.screenAudioStereo ? settings.screenAudioBitrateKbps : 128);
}
// Canal mudou (limite/bitrate/permissões): reaplica os tetos de
// envio e os botões de anexar/compartilhar sem reconectar.
function applyChannelLimitsUi() {
  applyAllAudioBitrates();
  for (const peer of voice.peers.values()) {
    applyCameraBitrate(peer.senders.cam);
    if (peer.senders.screen) applyScreenQualityToSender(peer.senders.screen, peer);
  }
  voice.screenBitrateApplied = null;
  applyScreenBitrateBudget();
  updateAttachPermission();
  updateVoiceButtons();
  // perdi a permissão de tela transmitindo: paro aqui também
  // (o servidor já recusa o voice_state; não fico "transmitindo" só local)
  if (voice.screenStream && voice.channelId &&
      !voice.channelId.startsWith("call:") &&
      !iCanInChannel(channelById(voice.channelId), "screen")) {
    stopScreen(true);
    toast("🖥️ Sua transmissão parou: você não tem permissão de compartilhar tela nesta sala.", 6000);
  }
}
function applyAllAudioBitrates() {
  for (const peer of voice.peers.values()) applyAudioBitrates(peer);
}
// Descrição local como vai para o outro lado: com estéreo ligado, pede
// opus stereo no SDP. (A descrição local do navegador não muda; quem
// recebe aplica a versão com stereo=1 — é o truque padrão do opus.)
function outgoingDescription(desc) {
  if (!desc) return desc;
  const wantStereo = settings.voiceStereo ||
    (settings.screenAudioStereo && voice.screenStream &&
     voice.screenStream.getAudioTracks().length > 0);
  if (!wantStereo) return desc;
  return { type: desc.type, sdp: mungeOpusStereo(desc.sdp) };
}

// --- peers ------------------------------------------------------------------
function localStreamInfo() {
  return {
    camera_stream_id: voice.camStream ? voice.camStream.id : null,
    screen_stream_id: voice.screenStream ? voice.screenStream.id : null,
  };
}
function announceStreams(peer) {
  send({ event: "signal", to: peer.id, type: "streams", ...localStreamInfo() });
}
function announceStreamsToAll() {
  for (const peer of voice.peers.values()) announceStreams(peer);
}
// Peço ao transmissor para reanunciar as trilhas e renegociar comigo.
// É o caminho de volta de quem saiu e retornou (ou entrou com a live
// já rolando) e a trilha não chegou/classificou: sem isso, o quadro
// ficava sem acesso à tela até o transmissor reiniciar a live.
function requestStreamsFrom(peerId, force = false) {
  const peer = voice.peers.get(peerId);
  if (!peer || !voice.channelId) return;
  const now = Date.now();
  if (now - peer.lastStreamRequestAt < (force ? 1000 : 5000)) return;
  peer.lastStreamRequestAt = now;
  send({ event: "signal", to: peerId, type: "request_streams" });
}
// Lado do transmissor: garante trilhas locais no peer, reanuncia e
// renegocia (com freio anti-rajada). Quem já assiste não é afetado:
// é o mesmo peer, só uma oferta nova com as mesmas trilhas.
async function renegotiateWithPeer(peer) {
  const now = Date.now();
  if (now - peer.lastRenegotiateAt < 2500) { announceStreams(peer); return; }
  peer.lastRenegotiateAt = now;
  let added = false;
  const ensureSender = (key, track, stream, apply) => {
    if (!track || track.readyState !== "live") return;
    const cur = peer.senders[key];
    if (cur && cur.track === track) return;
    if (cur) { try { peer.pc.removeTrack(cur); } catch {} }
    peer.senders[key] = peer.pc.addTrack(track, stream);
    if (apply) apply(peer.senders[key]);
    added = true;
  };
  ensureSender("mic", voice.processedTrack, voice.processedStream,
    () => applyAudioBitrates(peer));
  // vídeo só p/ quem assiste: pedir reanúncio não fura o Assistir
  if (syncOutgoingVideo(peer)) added = true;
  announceStreams(peer);
  // addTrack já dispara negotiationneeded; sem trilha nova, oferta
  // explícita para o outro lado receber ontrack/classificação de novo
  if (!added && !peer.makingOffer && peer.pc.signalingState === "stable") {
    try {
      peer.makingOffer = true;
      await peer.pc.setLocalDescription();
      send({ event: "signal", to: peer.id, type: "description",
        description: outgoingDescription(peer.pc.localDescription) });
    } catch (e) { console.warn("renegotiate", e); }
    finally { peer.makingOffer = false; }
  }
}

// Sem conexão direta persistente (CGNAT/firewall de um dos lados):
// mostra aviso no quadro/lista e tenta ICE restart com backoff.
// Só o lado impolite reinicia — o polite espera a oferta nova dele,
// senão os dois reiniciam ao mesmo tempo e colidem (glare).
// Item 59: esgotados os restarts (ou polite esperando demais), o
// peer morto é FECHADO E RECRIADO sozinho — antes só sair/reentrar
// resolvia. Recriação tem teto/backoff (peerRecoveryPlan) p/ não
// loopar; trilhas locais e estado de assistir sobrevivem porque o
// peer novo nasce pelo ensurePeer de sempre (mic + syncOutgoingVideo
// pela presença/watching, live continua só p/ quem clicou Assistir).
function onIceStuck(peer) {
  if (voice.peers.get(peer.id) !== peer) return;
  if (!peer.iceWarn) {
    peer.iceWarn = true;
    renderChannels(); renderVoiceTiles();
  }
  if (!peer.stuckSince) peer.stuckSince = Date.now();
  const plan = peerRecoveryPlan({
    polite: peer.polite, attempts: peer.iceRestartAttempts,
    recreations: peer.recreations, state: peer.pc.iceConnectionState,
  });
  if (plan.action === "recreate" && peer.polite && peer.iceRestartAttempts === 0)
    plan.delayMs = Math.max(0, plan.delayMs - (Date.now() - peer.stuckSince));
  if (plan.action === "none" || plan.action === "giveup") {
    disconnectRemoteAnalyser(peer); // Etapa B (23): speaking não prende
    return;
  }
  clearTimeout(peer.iceRestartTimer);
  disconnectRemoteAnalyser(peer);
  peer.iceRestartTimer = setTimeout(() => {
    if (voice.peers.get(peer.id) !== peer) return;
    const st = peer.pc.iceConnectionState;
    if (st === "connected" || st === "completed") return;
    if (plan.action === "recreate") { recreatePeer(peer); return; }
    try { peer.pc.restartIce(); peer.iceRestartAttempts++; } catch {}
    // se continuar travado, o próximo ciclo agenda de novo — e ao
    // esgotar os restarts o plano vira recriar, não desistir
    peer.iceRestartTimer = setTimeout(() => {
      if (voice.peers.get(peer.id) !== peer) return;
      const st2 = peer.pc.iceConnectionState;
      if (st2 === "failed" || st2 === "disconnected") onIceStuck(peer);
    }, 8000);
  }, plan.delayMs);
}
function recreatePeer(peer) {
  if (voice.peers.get(peer.id) !== peer) return;
  if (!voice.channelId || !state.authed || state.entryBlocked) return;
  const other = userById(peer.id);
  if (!other || other.voice_channel !== voice.channelId) return;
  const st = peer.pc.iceConnectionState;
  if (st === "connected" || st === "completed") return;
  const carry = {
    recreations: (peer.recreations || 0) + 1,
    lastRecreateAt: Date.now(),
    iceWarn: true, // aviso fica até conectar de verdade
  };
  closePeer(peer.id);
  const fresh = ensurePeer(peer.id, carry);
  announceStreams(fresh);
  syncOutgoingVideo(fresh); // assistir/tela/câmera como estavam
  // sem trilha local p/ ofertar (só ouvindo), quem renegocia é o
  // outro lado ao receber o pedido de reanúncio
  requestStreamsFrom(peer.id, true);
  renderChannels(); renderVoiceTiles();
}
function iceWarnText(name) {
  return `⚠️ Sem conexão direta com ${name} — a internet dele pode estar fechada (CGNAT). ` +
    `O FST tenta reconectar sozinho algumas vezes; se continuar, quem está no CGNAT ` +
    `precisa liberar no provedor/roteador (ou usar o app de PC na mesma rede de quem hospeda).`;
}

// --- teto de upload da live (item: live x upload) ---
// Espectadores = quem sinalizou watching (contador AO VIVO existente).
// Quem está na sala mas não clicou Assistir não entra na conta, como
// pedido; o teto total (~12 Mbps) é dividido por quem assiste.
function screenPreset() {
  return SCREEN_PRESETS[$("screen-quality").value] ||
    SCREEN_PRESETS[settings.screenQuality] || SCREEN_PRESETS["720p30"];
}
function effectiveScreenBitrate() {
  const watchers = countWatchers(state.users, state.clientId);
  // teto por espectador E teto do canal: vale o menor (item 54)
  return cappedBitrateBps(
    screenBitrateForWatchers(screenPreset().bitrate, watchers),
    currentRoomBitrateCapBps());
}
function applyScreenBitrateBudget() {
  if (!voice.screenStream) { voice.screenBitrateApplied = null; return; }
  const eff = effectiveScreenBitrate();
  if (eff === voice.screenBitrateApplied) return; // nada mudou
  const wasReduced = voice.screenBitrateApplied !== null &&
    voice.screenBitrateApplied < screenPreset().bitrate;
  voice.screenBitrateApplied = eff;
  for (const peer of voice.peers.values())
    if (peer.senders.screen) applyScreenQualityToSender(peer.senders.screen, peer);
  const reduced = eff < screenPreset().bitrate;
  updateScreenBitrateNote();
  // aviso sem spam: só ao ENTRAR no modo reduzido, no máx. 1x/30s;
  // o selo no quadro mostra o estado o tempo todo.
  if (reduced && !wasReduced && Date.now() - voice.screenReducedNoticedAt > 30000) {
    voice.screenReducedNoticedAt = Date.now();
    const watchers = countWatchers(state.users, state.clientId);
    toast(`📺 Qualidade da tela reduzida automaticamente para ~${(eff / 1e6).toFixed(1).replace(".", ",")} Mbps por espectador (${watchers} assistindo) para não estourar seu upload.`, 6000);
  }
}
function screenBitrateNoteText() {
  if (!voice.screenStream) return "";
  if (!countWatchers(state.users, state.clientId))
    return "👁 ninguém assistindo ainda — o vídeo não está sendo enviado (só a prévia)";
  const eff = effectiveScreenBitrate();
  const adapted = [...voice.peers.values()].some((p) => p.screenFactor < 1);
  if (eff >= screenPreset().bitrate && !adapted) return "";
  const parts = [];
  if (eff < screenPreset().bitrate)
    parts.push(currentRoomBitrateCapBps() && eff <= currentRoomBitrateCapBps()
      ? `teto da sala: ${Math.round(currentRoomBitrateCapBps() / 1000)} kbps`
      : `~${(eff / 1e6).toFixed(1).replace(".", ",")} Mbps/espectador p/ caber no upload`);
  if (adapted) parts.push("quem está com conexão fraca recebe menos, só ele");
  return `📺 qualidade ajustada: ${parts.join(" · ")}`;
}
function updateScreenBitrateNote() {
  document.querySelectorAll(".bitrate-note").forEach((el) => {
    const text = screenBitrateNoteText();
    el.textContent = text;
    el.classList.toggle("hidden", !text);
  });
}
// Câmera: teto fixo de 2,5 Mbps por peer (malha: cada um recebe cópia).
function applyCameraBitrate(sender) {
  if (!sender) return;
  try {
    const params = sender.getParameters();
    if (!params.encodings || !params.encodings.length) params.encodings = [{}];
    params.encodings[0].maxBitrate = cappedBitrateBps(
      CAMERA_MAX_BITRATE_BPS, currentRoomBitrateCapBps());
    sender.setParameters(params).catch(() => {});
  } catch {}
}

function ensurePeer(peerId, carry = null) {
  const existing = voice.peers.get(peerId);
  if (existing && existing.pc.connectionState !== "closed" &&
      existing.pc.signalingState !== "closed") return existing;
  if (existing) closePeer(peerId); // peer morto: nasce outro do zero
  const pc = new RTCPeerConnection({ iceServers: state.iceServers });
  const peer = {
    id: peerId,
    pc,
    polite: state.clientId > peerId, // desempate determinístico anti-glare
    makingOffer: false, ignoreOffer: false,
    senders: { mic: null, cam: null, screen: null, screenAudio: null },
    remote: { micStream: null, camStream: null, screenStream: null,
      screenAudioStream: null, unknownVideo: [], unknownAudio: [] },
    streamKinds: {}, // streamId -> "camera" | "screen"
    streamsAnnounced: false, // já recebi o anúncio de streams dele?
    signalQueue: Promise.resolve(), // sinalização em ordem, sem corrida
    signalPending: 0, // Etapa B (78): tamanho da fila (teto)
    lastStreamRequestAt: 0, lastRenegotiateAt: 0,
    audioEl: null, screenAudioEl: null,
    gainNodes: { mic: null, screen: null }, // GainNode p/ volume >100%
    analyser: null, analyserSource: null, speaking: false, iceRestartTimer: null,
    iceWarn: !!(carry && carry.iceWarn), iceRestartAttempts: 0, // CGNAT/sem conexão direta
    recreations: (carry && carry.recreations) || 0, // item 59: teto de recriações
    lastRecreateAt: (carry && carry.lastRecreateAt) || 0,
    quality: null, qualityTotals: null, // {level,rttMs,lossPct} + totais p/ delta
    screenFactor: 1, screenGoodStreak: 0, screenAdjustAt: 0, // tela adaptativa (L6)
    screenStatsTotals: null, // totais remote-inbound da MINHA tela p/ delta
  };
  voice.peers.set(peerId, peer);

  pc.onnegotiationneeded = async () => {
    try {
      peer.makingOffer = true;
      await pc.setLocalDescription();
      send({ event: "signal", to: peerId, type: "description", description: outgoingDescription(pc.localDescription) });
    } catch (e) { console.warn("negotiationneeded", e); }
    finally { peer.makingOffer = false; }
  };
  pc.onicecandidate = ({ candidate }) => {
    if (candidate) send({ event: "signal", to: peerId, type: "candidate", candidate });
  };
  pc.ontrack = (ev) => handleRemoteTrack(peer, ev);
  pc.oniceconnectionstatechange = () => {
    const st = pc.iceConnectionState;
    if (st === "connected" || st === "completed") {
      clearTimeout(peer.iceRestartTimer);
      peer.iceRestartAttempts = 0;
      peer.stuckSince = 0;
      peer.recreations = 0; // conectou: orçamento de recriação renova (59)
      if (peer.iceWarn) { // conectou: limpa o aviso CGNAT
        peer.iceWarn = false;
        renderChannels(); renderVoiceTiles();
      }
    } else if (st === "disconnected") {
      // pode ser soluço: espera 5s antes de avisar/reiniciar
      clearTimeout(peer.iceRestartTimer);
      peer.iceRestartTimer = setTimeout(() => {
        if (pc.iceConnectionState === "disconnected" || pc.iceConnectionState === "failed")
          onIceStuck(peer);
      }, 5000);
    } else if (st === "failed") {
      onIceStuck(peer);
    }
  };

  pc.onconnectionstatechange = () => {
    if (pc.connectionState === "connected") {
      applyAudioBitrates(peer);
      applyCameraBitrate(peer.senders.cam);
      if (peer.senders.screen) applyScreenQualityToSender(peer.senders.screen, peer);
    } else if (pc.connectionState === "failed") {
      onIceStuck(peer); // DTLS/transporte morto também entra na recuperação (59)
    }
  };
  // trilhas locais atuais: microfone p/ a sala; tela/câmera só p/
  // quem assiste (syncOutgoingVideo, pela presença dele)
  if (voice.processedTrack) peer.senders.mic = pc.addTrack(voice.processedTrack, voice.processedStream);
  syncOutgoingVideo(peer);
  applyAudioBitrates(peer);
  announceStreams(peer);
  return peer;
}

// Envio de vídeo só para quem assiste (item 30): tela só para quem
// clicou Assistir; câmera só para quem está vendo o quadro na sala
// (grade automática). Quem não assiste NÃO recebe a trilha (nem o
// áudio da tela) — só a prévia miniatura, que continua p/ a sala.
// 0 assistindo = 0 envio de vídeo. Quem clica depois entra na
// presença (watching/watching_cameras) e recebe na hora, aqui.
function syncOutgoingVideo(peer) {
  if (!peer || peer.pc.signalingState === "closed") return false;
  const viewer = userById(peer.id);
  const plan = outgoingVideoPlan({
    hasScreen: !!voice.screenStream,
    hasCamera: !!voice.camStream,
    wantsScreen: wantsMyScreen(viewer, state.clientId),
    wantsCamera: wantsMyCamera(viewer, state.clientId),
  });
  let changed = false;
  const syncSender = (key, want, track, stream, apply) => {
    const cur = peer.senders[key];
    if (want && track && track.readyState === "live") {
      if (cur && cur.track === track) return;
      if (cur) { try { peer.pc.removeTrack(cur); } catch {} }
      announceStreams(peer); // classifica antes de a trilha chegar
      peer.senders[key] = peer.pc.addTrack(track, stream);
      if (apply) apply(peer.senders[key]);
      changed = true;
    } else if (cur) {
      try { peer.pc.removeTrack(cur); } catch {}
      peer.senders[key] = null;
      changed = true;
    }
  };
  syncSender("cam", plan.camera,
    voice.camStream && voice.camStream.getVideoTracks()[0],
    voice.camStream, applyCameraBitrate);
  syncSender("screen", plan.screen,
    voice.screenStream && voice.screenStream.getVideoTracks()[0],
    voice.screenStream, (sender) => applyScreenQualityToSender(sender, peer));
  syncSender("screenAudio", plan.screen,
    voice.screenStream && voice.screenStream.getAudioTracks()[0],
    voice.screenStream, () => applyAudioBitrates(peer));
  if (!plan.screen && peer.screenFactor !== 1) {
    peer.screenFactor = 1;
    peer.screenGoodStreak = 0;
    peer.screenStatsTotals = null;
  }
  return changed;
}
function syncOutgoingVideoAll() {
  let changed = false;
  for (const peer of voice.peers.values())
    changed = syncOutgoingVideo(peer) || changed;
  return changed;
}

function closePeer(peerId) {
  const peer = voice.peers.get(peerId);
  if (!peer) return;
  clearTimeout(peer.iceRestartTimer);
  // Etapa B (25): analyser remoto também desconecta (vazava nó a
  // cada peer fechado) e speaking zera p/ o ducking soltar
  disconnectRemoteAnalyser(peer);
  for (const g of Object.values(peer.gainNodes || {})) {
    if (g) { try { g.source.disconnect(); } catch {} try { g.gain.disconnect(); } catch {} }
  }
  peer.gainNodes = { mic: null, screen: null };
  try { peer.pc.close(); } catch {}
  for (const el of [peer.audioEl, peer.screenAudioEl]) {
    if (el) { try { el.pause(); } catch {} el.srcObject = null; el.remove(); }
  }
  peer.audioEl = null; peer.screenAudioEl = null;
  voice.peers.delete(peerId);
  updateDucking();
}
function teardownAllPeers() {
  for (const id of [...voice.peers.keys()]) closePeer(id);
}

function syncVoicePeers() {
  if (!voice.channelId) return;
  const inChannel = state.users.filter(
    (u) => u.voice_channel === voice.channelId && u.id !== state.clientId);
  const ids = new Set(inChannel.map((u) => u.id));
  for (const u of inChannel) ensurePeer(u.id);
  for (const id of [...voice.peers.keys()]) if (!ids.has(id)) closePeer(id);
  // quem clicou Assistir (ou parou) entra/sai do envio agora
  syncOutgoingVideoAll();
  // presença diz que transmite, eu assisto, mas a trilha não chegou
  // aqui (voltei para a sala / cliquei agora): peço reanúncio.
  // Quem NÃO assiste não pede — e o transmissor não envia p/ ele.
  const mine = watchListsFor(state.users, state.clientId, voice.channelId,
    layout.notWatching, voice.afkMuted);
  for (const u of inChannel) {
    const peer = voice.peers.get(u.id);
    if (!peer) continue;
    const wantScreen = mine.watching.includes(u.id) ||
      layout.pendingWatch.has(u.id);
    const wantCamera = mine.watchingCameras.includes(u.id);
    if ((wantScreen && u.screen && !peer.remote.screenStream) ||
        (wantCamera && u.camera && !peer.remote.camStream))
      requestStreamsFrom(u.id);
  }
  applyScreenBitrateBudget();
}

// SEMPRE devolve uma Promise (2.18.1): quem chama faz
// handleSignal(msg).catch(...) — quando esta função era síncrona e
// devolvia undefined, cada signal lançava TypeError no chamador, o
// erro caía no tratamento global e forçava reconexão à toa.
function handleSignal(msg) {
  const from = msg.from;
  if (!from || !voice.channelId || from === state.clientId)
    return Promise.resolve();
  const sender = userById(from);
  if (!sender || sender.voice_channel !== voice.channelId)
    return Promise.resolve(); // já saiu
  const peer = ensurePeer(from);
  // Etapa B (78): fila com teto — candidato velho em rajada é
  // descartado em vez de a fila crescer p/ sempre atrás de um
  // peer travado (descrição/anúncio quase nunca caem)
  if (signalQueuePlan(peer.signalPending || 0, msg.type) === "drop")
    return Promise.resolve();
  peer.signalPending = (peer.signalPending || 0) + 1;
  // fila por peer: descrição/candidato/anúncio processados na ordem
  // em que chegaram — sem isso, candidato antes da descrição era
  // descartado e a renegociação ao voltar para a sala podia morrer
  peer.signalQueue = peer.signalQueue
    .then(() => handleSignalNow(peer, msg))
    .catch((e) => console.warn("signal", e))
    .finally(() => { peer.signalPending = Math.max(0, peer.signalPending - 1); });
  return peer.signalQueue;
}
async function handleSignalNow(peer, msg) {
  if (voice.peers.get(peer.id) !== peer) return; // peer fechado na fila
  const sender = userById(peer.id);
  if (!voice.channelId || !sender || sender.voice_channel !== voice.channelId) return;
  const from = peer.id;
  const pc = peer.pc;
  if (msg.type === "request_streams") {
    await renegotiateWithPeer(peer);
    return;
  }
  if (msg.type === "streams") {
    peer.streamKinds = {};
    if (msg.camera_stream_id) peer.streamKinds[msg.camera_stream_id] = "camera";
    if (msg.screen_stream_id) peer.streamKinds[msg.screen_stream_id] = "screen";
    peer.streamsAnnounced = true;
    reclassifyRemoteStreams(peer);
    renderVoiceTiles();
    return;
  }
  if (msg.type === "description" && msg.description) {
    const desc = msg.description;
    const collision = desc.type === "offer" &&
      (peer.makingOffer || pc.signalingState !== "stable");
    peer.ignoreOffer = !peer.polite && collision;
    if (peer.ignoreOffer) return;
    await pc.setRemoteDescription(desc);
    if (desc.type === "offer") {
      await pc.setLocalDescription();
      send({ event: "signal", to: from, type: "description", description: outgoingDescription(pc.localDescription) });
      applyAudioBitrates(peer);
    }
  } else if (msg.type === "candidate" && msg.candidate) {
    try { await pc.addIceCandidate(msg.candidate); }
    catch (e) { if (!peer.ignoreOffer) console.warn("addIceCandidate", e); }
  }
}

function handleRemoteTrack(peer, ev) {
  const stream = ev.streams[0] || new MediaStream([ev.track]);
  if (ev.track.kind === "audio") {
    const known = [peer.remote.micStream, peer.remote.screenAudioStream,
      ...(peer.remote.unknownAudio || [])].filter(Boolean);
    if (!known.some((s) => s.id === stream.id))
      (peer.remote.unknownAudio ||= []).push(stream);
  } else {
    const known = [peer.remote.camStream, peer.remote.screenStream,
      ...(peer.remote.unknownVideo || [])].filter(Boolean);
    if (!known.some((s) => s.id === stream.id))
      (peer.remote.unknownVideo ||= []).push(stream);
  }
  ev.track.onended = () => { reclassifyRemoteStreams(peer); renderVoiceTiles(); };
  ev.track.onmute = () => renderVoiceTiles();
  ev.track.onunmute = () => renderVoiceTiles();
  reclassifyRemoteStreams(peer);
  renderVoiceTiles();
}

// Reclassifica TODAS as trilhas remotas pelo anúncio de streams.
// Áudio da tela que chegava antes do anúncio era tratado como
// microfone (e depois sobrescrito): ao voltar para a sala, a tela
// ficava sem áudio ou sem quadro. Agora ele espera em unknownAudio
// e só vira microfone depois que o anúncio confirma que não é tela.
function reclassifyRemoteStreams(peer) {
  const aliveVideo = (s) => s.getVideoTracks().some((tr) => tr.readyState === "live");
  const aliveAudio = (s) => s.getAudioTracks().some((tr) => tr.readyState === "live");
  const videos = [peer.remote.camStream, peer.remote.screenStream,
    ...(peer.remote.unknownVideo || [])].filter(Boolean);
  const prevCamId = peer.remote.camStream && peer.remote.camStream.id;
  const prevScreenId = peer.remote.screenStream &&
    peer.remote.screenStream.id;
  peer.remote.camStream = null; peer.remote.screenStream = null;
  peer.remote.unknownVideo = [];
  // Etapa B (27): classificação pura c/ guarda do stream anterior
  // (replaceTrack de câmera mantém o id remoto antigo)
  const byId = new Map();
  for (const s of videos) if (!byId.has(s.id)) byId.set(s.id, s);
  const classified = classifyRemoteVideoStreams(
    [...byId.values()].map((s) => ({ id: s.id, alive: aliveVideo(s) })),
    peer.streamKinds, { camId: prevCamId, screenId: prevScreenId });
  peer.remote.camStream = byId.get(classified.camId) || null;
  peer.remote.screenStream = byId.get(classified.screenId) || null;
  peer.remote.unknownVideo = classified.unknownIds
    .map((id) => byId.get(id)).filter(Boolean);
  if (peer.remote.screenStream) layout.pendingWatch.delete(peer.id);
  if (peer.remote.camStream) layout.pendingCameraWatch.delete(peer.id);
  const audios = [peer.remote.micStream, peer.remote.screenAudioStream,
    ...(peer.remote.unknownAudio || [])].filter(Boolean);
  peer.remote.micStream = null; peer.remote.screenAudioStream = null;
  peer.remote.unknownAudio = [];
  for (const s of audios) {
    if (!aliveAudio(s)) continue;
    const kind = peer.streamKinds[s.id];
    if (kind === "screen") {
      peer.remote.screenAudioStream = s;
      attachAudio(peer, "screen", s);
    } else if (kind === "camera") {
      // câmera não manda áudio; ignora
    } else if (peer.streamsAnnounced) {
      peer.remote.micStream = s;
      attachAudio(peer, "mic", s);
      setupRemoteAnalyser(peer, s);
    } else {
      peer.remote.unknownAudio.push(s);
    }
  }
}

function attachAudio(peer, which, stream) {
  const key = which === "screen" ? "screenAudioEl" : "audioEl";
  if (!peer[key]) {
    const el = document.createElement("audio");
    el.autoplay = true;
    el.style.display = "none";
    document.body.appendChild(el);
    peer[key] = el;
  }
  if (peer[key].srcObject === stream) { applyPeerVolume(peer); return; }
  peer[key].srcObject = stream;
  applySink(peer[key]);
  setupPeerGain(peer, which, stream);
  applyPeerVolume(peer);
  tryPlayRemoteAudio(peer[key]);
}
// Etapa B (78): autoplay barrado não fica mudo p/ sempre — o
// próximo gesto (clique/tecla) tenta tocar de novo os áudios
// remotos pausados com stream.
function tryPlayRemoteAudio(el) {
  if (!el || !el.srcObject) return;
  const r = el.play();
  if (r && r.catch) r.catch(() => { el.dataset.needsPlay = "1"; });
}
function retryRemoteAudio() {
  for (const peer of voice.peers.values()) {
    for (const el of [peer.audioEl, peer.screenAudioEl]) {
      if (el && el.srcObject && el.paused) {
        delete el.dataset.needsPlay;
        tryPlayRemoteAudio(el);
      }
    }
  }
}
window.addEventListener("pointerdown", retryRemoteAudio, true);
window.addEventListener("keydown", retryRemoteAudio, true);
// Cadeia de amplificação por peer (voz e tela): fonte do stream remoto
// -> GainNode -> saída. Só amplifica quando o volume efetivo passa de
// 100% (ver peerVolumePlan); até lá o ganho fica em 0 e quem toca é o
// elemento de áudio, como sempre. O elemento continua tocando (mudo)
// também no modo amplificado: sem ele, alguns navegadores não entregam
// o áudio do stream remoto para o WebAudio.
function ensureOutputCtx() {
  if (!voice.outputCtx) {
    try { voice.outputCtx = new (window.AudioContext || window.webkitAudioContext)(); }
    catch { return null; }
  }
  if (voice.outputCtx.state === "suspended") voice.outputCtx.resume().catch(() => {});
  applySinkToContext(voice.outputCtx); // amplificado sai no fone escolhido
  return voice.outputCtx;
}
function setupPeerGain(peer, which, stream) {
  const ctx = ensureOutputCtx();
  if (!ctx) return;
  try {
    const old = peer.gainNodes[which];
    if (old) { try { old.source.disconnect(); } catch {} try { old.gain.disconnect(); } catch {} }
    const source = ctx.createMediaStreamSource(stream);
    const gain = ctx.createGain();
    gain.gain.value = 0;
    source.connect(gain);
    gain.connect(ctx.destination);
    peer.gainNodes[which] = { source, gain, streamId: stream.id };
  } catch { /* sem WebAudio: volume trava em 100%, resto igual */ }
}

// Saída efetiva: a escolhida se ela ainda existir; senão a padrão ("").
// state.effectiveSpeakerId é atualizado no devicechange/populateDevices.
function effectiveSpeakerId() {
  return state.effectiveSpeakerId === null ? (settings.speakerId || "")
    : state.effectiveSpeakerId;
}
function applySink(el) {
  if (el && typeof el.setSinkId === "function") {
    try { el.setSinkId(effectiveSpeakerId()).catch(() => {}); } catch {}
  }
}
// AudioContext.setSinkId (Chrome/Edge): sons do FST e soundboard.
// YouTube é iframe de outra origem: NÃO dá para trocar a saída dele
// daqui (sem setSinkId em iframe) — ele segue a saída padrão do sistema.
function applySinkToContext(ctx) {
  if (ctx && typeof ctx.setSinkId === "function") {
    try { ctx.setSinkId(effectiveSpeakerId()).catch(() => {}); } catch {}
  }
}
function applySpeakerEverywhere() {
  for (const peer of voice.peers.values()) { applySink(peer.audioEl); applySink(peer.screenAudioEl); }
  applySinkToContext(soundCtx);
  applySinkToContext(voice.outputCtx); // volume amplificado idem
  // voice.audioCtx é o pipeline do microfone (destino = stream p/ peers);
  // setSinkId nele não muda o que os outros ouvem, então não mexemos.
}
function userVolumeFor(peerId) {
  const u = userById(peerId);
  const key = u ? u.user_id : peerId;
  const v = settings.userVolumes[key];
  return v === undefined ? 100 : clampUserVolume(v);
}
// Volume do áudio da TRANSMISSÃO da pessoa (item 49): separado do
// volume da voz, persistido neste aparelho pelo user_id estável.
function screenVolumeFor(peerId) {
  const u = userById(peerId);
  const key = u ? u.user_id : peerId;
  const v = (settings.screenVolumes || {})[key];
  return v === undefined ? 100 : clampUserVolume(v);
}
function setScreenVolume(peerId, value) {
  const u = userById(peerId);
  settings.screenVolumes = settings.screenVolumes || {};
  settings.screenVolumes[u ? u.user_id : peerId] = clampUserVolume(value);
  saveSettingsDebounced();
  const peer = voice.peers.get(peerId);
  if (peer) applyPeerVolume(peer);
}
// Ducking (item 49): fator atual (animado) sobre tela + YouTube.
// Quem fala = outra pessoa da sala (analisador do peer); minha voz
// não abaixa o vídeo para mim. Transição suave a cada 50ms; volume
// manual é a base e nunca é reescrito pelo ducking.
let duckFactor = 1;
let duckLastSpokeAt = 0;
let duckTimer = null;
function duckSomeoneSpeaking() {
  for (const peer of voice.peers.values()) if (peer.speaking) return true;
  return false;
}
function effectiveYtVolume() {
  return Math.round(clamp(Number(settings.ytVolume) || 0, 0, 100) * duckFactor);
}
function applyDuckingToOutputs() {
  for (const peer of voice.peers.values()) applyPeerVolume(peer);
  if (yt.ready && yt.player && yt.player.setVolume) {
    try { yt.player.setVolume(effectiveYtVolume()); } catch {}
  }
}
function updateDucking() {
  const speaking = duckSomeoneSpeaking();
  if (speaking) duckLastSpokeAt = Date.now();
  const target = duckingTargetFactor({
    enabled: settings.duckingEnabled !== false,
    intensityPct: settings.duckingIntensity,
    someoneSpeaking: speaking,
    lastSpokeAt: duckLastSpokeAt, now: Date.now(),
  });
  if (target === duckFactor && !duckTimer) return;
  if (duckTimer) return; // animação em andamento já persegue o alvo
  duckTimer = setInterval(() => {
    const nowSpeaking = duckSomeoneSpeaking();
    if (nowSpeaking) duckLastSpokeAt = Date.now();
    const tgt = duckingTargetFactor({
      enabled: settings.duckingEnabled !== false,
      intensityPct: settings.duckingIntensity,
      someoneSpeaking: nowSpeaking,
      lastSpokeAt: duckLastSpokeAt, now: Date.now(),
    });
    duckFactor = duckingStepFactor(duckFactor, tgt);
    applyDuckingToOutputs();
    if (duckFactor === tgt) {
      clearInterval(duckTimer);
      duckTimer = null;
    }
  }, 50);
}
function applyPeerVolume(peer) {
  // Mutado/ensurdecido pelo dono: NENHUM ouvinte ouve essa pessoa
  // (voz e áudio da tela), mesmo se o cliente dela ignorar o mute.
  const silenced = isServerSilenced(userById(peer.id));
  const plan = peerVolumePlan(settings.outputVol, userVolumeFor(peer.id), {
    deafened: voice.deafened || voice.afkMuted, serverSilenced: silenced,
  });
  if (peer.audioEl) peer.audioEl.volume = plan.element;
  if (peer.gainNodes.mic) peer.gainNodes.mic.gain.gain.value = plan.gain;
  const screenHidden = [...layout.notWatching].some((k) => k.startsWith(peer.id + ":screen:"));
  // transmissão: volume próprio da pessoa (separado da voz) × ducking
  const screenPlan = peerVolumePlan(settings.outputVol, screenVolumeFor(peer.id), {
    deafened: voice.deafened || voice.afkMuted, serverSilenced: silenced, screenHidden,
    duckFactor,
  });
  if (peer.screenAudioEl) peer.screenAudioEl.volume = screenPlan.element;
  if (peer.gainNodes.screen) peer.gainNodes.screen.gain.gain.value = screenPlan.gain;
  if (plan.gain > 0 || screenPlan.gain > 0) ensureOutputCtx();
}
function applyAllVolumes() { for (const p of voice.peers.values()) applyPeerVolume(p); }

function disconnectRemoteAnalyser(peer) {
  if (!peer) return;
  if (peer.analyserSource) { try { peer.analyserSource.disconnect(); } catch {} peer.analyserSource = null; }
  if (peer.analyser) { try { peer.analyser.disconnect(); } catch {} peer.analyser = null; }
  // Etapa B (23): sem analisador não há "falando" — antes o ICE
  // travado desconectava e o speaking preso mantinha o ducking
  // abaixado p/ sempre
  if (peer.speaking) {
    peer.speaking = false;
    updateSpeakingUi();
    updateDucking();
  }
}
function setupRemoteAnalyser(peer, stream) {
  try {
    if (!voice.audioCtx) voice.audioCtx = new (window.AudioContext || window.webkitAudioContext)();
    const ctx = voice.audioCtx;
    if (ctx.state === "suspended") ctx.resume().catch(() => {});
    disconnectRemoteAnalyser(peer); // item 75: o antigo não vaza
    const source = ctx.createMediaStreamSource(stream);
    const analyser = ctx.createAnalyser();
    analyser.fftSize = 512;
    source.connect(analyser);
    peer.analyserSource = source;
    peer.analyser = analyser;
  } catch {}
}
let speakingTick = 0;
setInterval(() => {
  if (!voice.channelId || !voice.peers.size) return; // item 75
  speakingTick++;
  let changed = false;
  for (const peer of voice.peers.values()) {
    if (!peer.analyser) {
      // Etapa B (23): rede de segurança — sem analisador, sem speaking
      if (peer.speaking) { peer.speaking = false; changed = true; }
      continue;
    }
    // 66: mesmo buffer a cada 90ms (so realoca se o fftSize mudar)
    if (!peer.analyserData ||
        peer.analyserData.length !== peer.analyser.fftSize)
      peer.analyserData = new Uint8Array(peer.analyser.fftSize);
    // 2.20.0 (64): ensurdecido nem lê o analisador; stride 4
    let speaking = false;
    if (!voice.deafened && !voice.afkMuted &&
        !isServerSilenced(userById(peer.id))) {
      peer.analyser.getByteTimeDomainData(peer.analyserData);
      speaking = speakingRms(peer.analyserData, 4) > 0.015;
    }
    if (speaking !== peer.speaking) { peer.speaking = speaking; changed = true; }
  }
  if (changed) updateSpeakingUi();
  // 2.20.0 (64): ducking só quando muda ou 1x/s p/ hangover soltar
  if (changed || speakingTick % 11 === 0) updateDucking();
}, 90);

// Bolinha de qualidade da conexão com aquela pessoa (verde/amarelo/vermelho;
// cinza = ainda medindo). Sem peer, sem bolinha.
function qualityDotHtml(peerId) {
  const peer = voice.peers.get(peerId);
  if (!peer) return "";
  const level = peer.quality && peer.quality.level;
  return `<span class="quality-dot ${level || "unknown"}" data-qid="${escapeHtml(peerId)}" title="${escapeHtml(qualityTitle(peer.quality))}"></span>`;
}
// Um timer só, a cada 3s, só para quem está conectado comigo. Atualiza as
// bolinhas no lugar (sem redesenhar os quadros nem reiniciar vídeos).
const statsGate = createStatsGate(); // 33: um ciclo por vez
setInterval(async () => {
  if (!voice.channelId || !voice.peers.size) return;
  const statsGen = statsGate.tryBegin();
  if (!statsGen) return; // ciclo anterior ainda medindo
  try {
  // cliquei Assistir e a trilha não veio: repete o pedido (com freio)
  for (const id of layout.pendingWatch) {
    const peer = voice.peers.get(id);
    if (peer && !peer.remote.screenStream) requestStreamsFrom(id);
  }
  for (const peer of [...voice.peers.values()]) {
    try {
      const report = await peer.pc.getStats();
      const reports = [...report.values()];
      const { rttMs, lossPct, totals } = summarizeStats(reports, peer.qualityTotals);
      if (totals) peer.qualityTotals = totals;
      peer.quality = { level: classifyQuality(rttMs, lossPct), rttMs, lossPct };
      // tela adaptativa (L6 + item 35): mede a direção certa — a
      // perda que o ESPECTADOR relata do que recebe de mim
      // (remote-inbound da minha tela), não a perda do que eu recebo
      // dele (inbound, que é a bolinha de qualidade acima). Só para
      // quem está assistindo MINHA tela, um ajuste a cada 6s.
      if (voice.screenStream && peer.senders.screen &&
          Date.now() - peer.screenAdjustAt >= 6000) {
        const viewer = userById(peer.id);
        const watchingMe = wantsMyScreen(viewer, state.clientId);
        if (watchingMe) {
          const screenTrack = voice.screenStream.getVideoTracks()[0];
          const out = summarizeOutboundVideoLoss(
            reports, peer.screenStatsTotals, screenTrack && screenTrack.id);
          if (out.totals) peer.screenStatsTotals = out.totals;
          const level = classifyQuality(rttMs, out.lossPct);
          const next = nextScreenFactor(peer.screenFactor, level, peer.screenGoodStreak);
          peer.screenGoodStreak = next.goodStreak;
          if (next.factor !== peer.screenFactor) {
            peer.screenFactor = next.factor;
            peer.screenAdjustAt = Date.now();
            applyScreenQualityToSender(peer.senders.screen, peer);
            updateScreenBitrateNote();
          }
        } else if (peer.screenFactor !== 1) {
          peer.screenFactor = 1;
          peer.screenGoodStreak = 0;
          applyScreenQualityToSender(peer.senders.screen, peer);
        }
      }
    } catch { /* peer fechando: tenta de novo no próximo ciclo */ }
  }
  if (!statsGate.isCurrent(statsGen)) return; // ciclo cancelado
  document.querySelectorAll("[data-qid]").forEach((el) => {
    const peer = voice.peers.get(el.dataset.qid);
    if (!peer) return;
    el.className = "quality-dot " + ((peer.quality && peer.quality.level) || "unknown");
    el.title = qualityTitle(peer.quality);
  });
  } finally {
    statsGate.end(statsGen);
  }
}, 3000);

// Sinaliza ao servidor quais telas estou assistindo (contador AO VIVO).
// Quem para de assistir sai da contagem; o servidor valida sala/transmissão.
let lastWatchSent = "";
function syncWatchState() {
  if (!voice.channelId) { lastWatchSent = ""; return; }
  const { watching, watchingCameras } = watchListsFor(
    state.users, state.clientId, voice.channelId,
    layout.notWatching, voice.afkMuted);
  const key = watching.join(",") + "|" + watchingCameras.join(",");
  if (key === lastWatchSent) return;
  if (send({ event: "watch_state", watching, watching_cameras: watchingCameras }))
    lastWatchSent = key;
}

function updateSpeakingUi() {
  // uma varredura só (antes três) e só mexe na classe quando muda —
  // isto roda a cada início/fim de fala de cada pessoa
  document.querySelectorAll(
    "[data-occupant], [data-member], .tile[data-peer]").forEach((el) => {
    const id = el.dataset.occupant || el.dataset.member || el.dataset.peer;
    const speaking = (id === state.clientId || id === "me")
      ? voice.speaking
      : !!(voice.peers.get(id) && voice.peers.get(id).speaking);
    if (el.classList.contains("speaking") !== speaking)
      el.classList.toggle("speaking", speaking);
  });
}

// --- câmera / tela ------------------------------------------------------------
async function toggleCamera() {
  if (!voice.channelId) { toast("Entre num canal de voz primeiro."); return; }
  if (voice.camStream) { stopCamera(true); return; }
  if (voice.camOpening) return; // clique duplo não abre duas câmeras
  if (voice.afkMuted) { toast("💤 No AFK a câmera fica desligada — volte para outra sala.", 5000); return; }
  if (state.myTimeout && state.myTimeout.until_ms > Date.now()) {
    toast("⏳ Você está de castigo — a câmera volta quando o prazo acabar.", 5000); return;
  }
  const channelId = voice.channelId;
  const gen = voice.joinGen;
  const camGen = voice.camGen;
  voice.camOpening = true;
  let stream;
  try {
    const video = { width: { ideal: 1280 }, height: { ideal: 720 }, frameRate: { ideal: 30 } };
    if (settings.cameraId) video.deviceId = { ideal: settings.cameraId };
    stream = await navigator.mediaDevices.getUserMedia({ video, audio: false });
  } catch (e) {
    toast("Não consegui abrir a câmera (" + e.name + "). Verifique a permissão do navegador.", 6000);
    return;
  } finally {
    voice.camOpening = false;
  }
  if (voice.channelId !== channelId || voice.joinGen !== gen ||
      voice.camGen !== camGen ||
      voice.afkMuted || voice.camStream ||
      (state.myTimeout && state.myTimeout.until_ms > Date.now())) {
    stream.getTracks().forEach((t) => t.stop()); // saiu/AFK/castigo no meio: não ressuscita
    return;
  }
  voice.camStream = stream;
  watchCameraTrackEnded(stream); // sumiu: desliga e avisa (74)
  // só recebe quem está vendo o quadro na sala: a presença nova faz
  // cada um sinalizar watching_cameras e o envio entra na hora
  syncOutgoingVideoAll();
  announceStreamsToAll();
  sendVoiceState(); updateVoiceButtons(); renderVoiceTiles();
}
async function replaceCameraTrack() {
  if (!voice.camStream || voice.camReplacing) return false;
  const channelId = voice.channelId;
  const gen = voice.joinGen;
  const camGen = voice.camGen;
  const replacingStream = voice.camStream;
  voice.camReplacing = true;
  let stream;
  try {
    const video = { width: { ideal: 1280 }, height: { ideal: 720 }, frameRate: { ideal: 30 } };
    if (settings.cameraId) video.deviceId = { ideal: settings.cameraId };
    stream = await navigator.mediaDevices.getUserMedia({ video, audio: false });
  } catch { return false; }
  finally { voice.camReplacing = false; }
  if (voice.camStream !== replacingStream || voice.channelId !== channelId ||
      voice.joinGen !== gen || voice.camGen !== camGen || voice.afkMuted ||
      (state.myTimeout && state.myTimeout.until_ms > Date.now())) {
    stream.getTracks().forEach((t) => t.stop());
    return false;
  }
  const old = voice.camStream;
  voice.camStream = stream;
  watchCameraTrackEnded(stream);
  const track = stream.getVideoTracks()[0];
  for (const peer of voice.peers.values()) {
    if (peer.senders.cam) {
      // erro num peer não deixa os outros com a trilha velha (40)
      try { await peer.senders.cam.replaceTrack(track); }
      catch {
        try {
          peer.pc.removeTrack(peer.senders.cam);
          // Etapa B (27): só quem renegocia (addTrack) recebe o
          // anúncio do stream novo — replaceTrack mantém o stream
          // remoto antigo e anunciar id novo sumia com o quadro
          announceStreams(peer);
          peer.senders.cam = peer.pc.addTrack(track, stream);
        } catch { peer.senders.cam = null; }
      }
      applyCameraBitrate(peer.senders.cam);
    }
  }
  if (voice.camStream !== stream || voice.channelId !== channelId) {
    // saiu/castigo no meio da troca: quem desligou já parou as
    // trilhas; não anuncia nem ressuscita nada
    if (old) old.getTracks().forEach((t) => t.stop());
    return false;
  }
  syncOutgoingVideoAll(); // quem assiste e ainda não tinha sender entra (anuncia lá)
  if (old) old.getTracks().forEach((t) => t.stop());
  // Etapa B (27): sem announceStreamsToAll aqui — quem já assistia
  // via replaceTrack continua no stream remoto antigo, classificado
  renderVoiceTiles();
  return true;
}
function stopCamera(notify) {
  voice.camGen++; // abertura/troca em voo não ressuscita a câmera
  if (!voice.camStream) return;
  for (const peer of voice.peers.values()) {
    if (peer.senders.cam) { try { peer.pc.removeTrack(peer.senders.cam); } catch {} peer.senders.cam = null; }
  }
  voice.camStream.getTracks().forEach((t) => t.stop());
  voice.camStream = null;
  if (notify) { announceStreamsToAll(); sendVoiceState(); }
  updateVoiceButtons(); renderVoiceTiles();
}

async function toggleScreen() {
  if (!voice.channelId) { toast("Entre num canal de voz primeiro."); return; }
  if (voice.screenStream) { stopScreen(true); return; }
  if (voice.screenOpening) return; // clique duplo não abre dois seletores
  if (voice.afkMuted) { toast("💤 No AFK a tela fica desligada — volte para outra sala.", 5000); return; }
  if (state.myTimeout && state.myTimeout.until_ms > Date.now()) {
    toast("⏳ Você está de castigo — a tela volta quando o prazo acabar.", 5000); return;
  }
  if (!voice.channelId.startsWith("call:") &&
      !iCanInChannel(channelById(voice.channelId), "screen")) {
    toast("🖥️ Você não tem permissão de compartilhar tela nesta sala.", 6000);
    return;
  }
  if (!navigator.mediaDevices || !navigator.mediaDevices.getDisplayMedia) {
    toast("📱 Neste aparelho/navegador não dá para compartilhar a tela (o Safari do iPhone não oferece isso). Você ainda pode assistir à tela dos outros e usar câmera/voz.", 8000);
    return;
  }
  const preset = SCREEN_PRESETS[$("screen-quality").value] || SCREEN_PRESETS["720p30"];
  const wantAudio = $("screen-audio").checked;
  const channelId = voice.channelId;
  const gen = voice.joinGen;
  const screenGen = voice.screenGen;
  voice.screenOpening = true;
  let stream;
  try {
    stream = await navigator.mediaDevices.getDisplayMedia({
      video: {
        width: { ideal: preset.width, max: preset.width },
        height: { ideal: preset.height, max: preset.height },
        frameRate: { ideal: preset.fps, max: preset.fps },
      },
      audio: wantAudio
        ? { echoCancellation: false, noiseSuppression: false, autoGainControl: false,
            ...(settings.screenAudioStereo ? { channelCount: { ideal: 2 } } : {}) }
        : false,
    });
  } catch (e) {
    if (e.name !== "NotAllowedError") toast("Não consegui compartilhar a tela (" + e.name + ").", 6000);
    return;
  } finally {
    voice.screenOpening = false;
  }
  if (voice.channelId !== channelId || voice.joinGen !== gen ||
      voice.screenGen !== screenGen ||
      voice.afkMuted || voice.screenStream ||
      (state.myTimeout && state.myTimeout.until_ms > Date.now())) {
    stream.getTracks().forEach((t) => t.stop()); // saiu/AFK/castigo no meio: não ressuscita
    return;
  }
  voice.screenStream = stream;
  const vtrack = voice.screenStream.getVideoTracks()[0];
  vtrack.contentHint = preset.fps >= 60 ? "motion" : "detail";
  vtrack.onended = () => stopScreen(true); // parou pelo botão do navegador
  // vídeo/áudio da tela só para quem clicar Assistir; a sala vê a
  // prévia miniatura enquanto isso (0 assistindo = 0 envio)
  syncOutgoingVideoAll();
  announceStreamsToAll();
  sendVoiceState(); updateVoiceButtons(); renderVoiceTiles();
  startPreviewLoop();
  voice.screenBitrateApplied = null;
  applyScreenBitrateBudget();
  toast(`Transmitindo tela em ${$("screen-quality").value.replace("p", "p · ")}fps. Só recebe o vídeo quem clicar Assistir (a sala vê a prévia); cada espectador consome seu upload. ` +
    screenBarHint(), 9000);
  const echoWarning = screenEchoWarning(
    voice.screenStream.getAudioTracks().length > 0);
  // depois do toast de início (9s, com a dica da barrinha)
  if (echoWarning) setTimeout(() => toast(echoWarning, 9000), 9500);
}
function stopScreen(notify) {
  voice.screenGen++; // abertura em voo não ressuscita a tela
  stopPreviewLoop();
  if (!voice.screenStream) return;
  for (const peer of voice.peers.values()) {
    for (const key of ["screen", "screenAudio"]) {
      if (peer.senders[key]) { try { peer.pc.removeTrack(peer.senders[key]); } catch {} peer.senders[key] = null; }
    }
  }
  voice.screenStream.getTracks().forEach((t) => t.stop());
  voice.screenStream = null;
  voice.screenBitrateApplied = null;
  if (notify) { announceStreamsToAll(); sendVoiceState(); }
  updateVoiceButtons(); renderVoiceTiles();
}

function applyScreenQualityToSender(sender, peer) {
  if (!sender) return;
  const preset = screenPreset();
  try {
    const params = sender.getParameters();
    if (!params.encodings || !params.encodings.length) params.encodings = [{}];
    // nunca acima do preset; com muita gente assistindo, divide o teto;
    // e quem está com conexão fraca recebe menos só ele (L6)
    params.encodings[0].maxBitrate = cappedBitrateBps(screenBitrateForPeer(
      effectiveScreenBitrate(), peer ? peer.screenFactor : 1),
      currentRoomBitrateCapBps());
    params.encodings[0].maxFramerate = preset.fps;
    params.degradationPreference = preset.fps >= 60 ? "maintain-framerate" : "maintain-resolution";
    sender.setParameters(params).catch(() => {});
  } catch {}
}
async function onScreenQualityChange() {
  // 2.18.0 (item 41): valor invalido nao vira "alterada" sem alterar
  settings.screenQuality = normalizeScreenQuality($("screen-quality").value);
  $("screen-quality").value = settings.screenQuality;
  saveSettings();
  if (!voice.screenStream) return;
  const preset = SCREEN_PRESETS[settings.screenQuality];
  const track = voice.screenStream.getVideoTracks()[0];
  let applied = true;
  try {
    await track.applyConstraints({
      width: { ideal: preset.width, max: preset.width },
      height: { ideal: preset.height, max: preset.height },
      frameRate: { ideal: preset.fps, max: preset.fps },
    });
  } catch { applied = false; }
  if (!voice.screenStream ||
      voice.screenStream.getVideoTracks()[0] !== track) return; // parou no meio
  voice.screenBitrateApplied = null; // preset novo: recalcula o teto
  applyScreenBitrateBudget();
  // Etapa B (28): bitrate/fps do encoder sobem já; a resolução é a
  // que a captura entrega de verdade (applyConstraints acima da
  // captura original não inventa pixel) — toast honesto
  track.contentHint = preset.fps >= 60 ? "motion" : "detail";
  for (const peer of voice.peers.values())
    if (peer.senders.screen)
      applyScreenQualityToSender(peer.senders.screen, peer);
  renderVoiceTiles(); // selo de qualidade reduzida acompanha o preset
  const eff = screenQualityEffective(preset,
    track.getSettings ? track.getSettings() : null);
  if (applied && eff.known && eff.ok)
    toast("Qualidade da tela alterada para " +
      settings.screenQuality + " (" + eff.label + ").");
  else if (applied && eff.known)
    toast("Qualidade pedida: " + settings.screenQuality +
      ", mas esta captura entrega " + eff.label +
      " (limite da tela/captura atual). Bitrate/fps já valem; " +
      "p/ subir a resolução, pare e compartilhe de novo.", 8000);
  else
    toast(applied
      ? "Qualidade da tela alterada para " + settings.screenQuality + "."
      : "Não consegui aplicar " + settings.screenQuality +
        " nesta transmissão — vale na próxima vez que compartilhar.");
}

// --- palco (quadros) ------------------------------------------------------------
// Cada quadro tem chave estável por transmissão (pessoa + tipo + id do stream).
// Focar nunca esconde os outros (viram faixa embaixo) e chave velha é limpa,
// então sair de uma "live" nunca impede abrir de novo.
// Item 4: Assistir/Parar troca a "forma" do quadro e o elemento é
// RECRIADO — o botão focado pelo teclado sumia e o foco caía no
// body. Captura (quadro + controle) antes da reconciliação e
// restaura no controle equivalente do quadro novo: Assistir vira
// Parar (ou o cancelar do pendente), Parar vira Assistir.
function captureTileFocus(grid) {
  const ae = document.activeElement;
  if (!ae || !grid.contains(ae)) return null;
  const tile = ae.closest && ae.closest(".tile");
  if (!tile) return null;
  const control = ae.hasAttribute("data-watch") ? "watch"
    : ae.hasAttribute("data-cancel-watch") ? "cancel"
    : ae.hasAttribute("data-unwatch") ? "unwatch"
    : ae.hasAttribute("data-stop-live") ? "stop"
    : ae.classList.contains("tile-focus-btn") ? "focus"
    : ae.classList.contains("tname") ? "name"
    : ae.hasAttribute("data-tile-menu") ? "menu" : "focus";
  return { el: ae, key: tile.dataset.key, control,
    index: [...grid.querySelectorAll(".tile")].indexOf(tile) };
}
function restoreTileFocus(grid, cap) {
  if (!cap) return;
  const ae = document.activeElement;
  if (ae && ae !== document.body && document.contains(ae)) return;
  const tiles = [...grid.querySelectorAll(".tile")];
  const tile = tiles.find((t) => t.dataset.key === cap.key) ||
    tiles[focusNeighborIndex(cap.index, tiles.length)];
  const selectors = {
    watch: "[data-unwatch], [data-cancel-watch], [data-watch], .tile-focus-btn",
    cancel: "[data-watch], [data-unwatch], .tile-focus-btn",
    unwatch: "[data-watch], [data-cancel-watch], .tile-focus-btn",
    stop: ".tile-focus-btn",
    focus: ".tile-focus-btn",
    name: ".tname, .tile-focus-btn",
    menu: "[data-tile-menu], .tile-focus-btn",
  };
  const target = (tile && tile.querySelector(selectors[cap.control])) ||
    $("vc-mic");
  if (target && elementVisibleForFocus(target))
    target.focus({ preventScroll: true });
}
function renderVoiceTiles() {
  const grid = $("voice-grid");
  if (!voice.channelId) { grid.replaceChildren(); return; }
  const tileFocusCap = captureTileFocus(grid); // item 4
  const occupants = state.users.filter((u) => u.voice_channel === voice.channelId);
  {
    const room = channelById(voice.channelId);
    const count = new Set(occupants.map((u) => u.user_id || u.id)).size;
    const parts = [];
    if (count || (room && room.user_limit))
      parts.push(`${voiceOccupancyLabel(count, room && room.user_limit)} na voz`);
    if (room && room.bitrate_kbps) parts.push(`🎚️ até ${room.bitrate_kbps} kbps`);
    $("voice-count").textContent = parts.join(" · ");
  }

  const tiles = [];
  tiles.push({ peerId: "me", name: state.name + " (você)", rawName: state.name,
    muted: voice.muted || voice.deafened || voice.serverMuted || voice.serverDeafened || voice.afkMuted || voice.speakBlocked,
    deafened: voice.deafened || voice.serverDeafened || voice.afkMuted,
    serverMuted: voice.serverMuted || voice.serverDeafened,
    serverDeafened: voice.serverDeafened,
    speakBlocked: voice.speakBlocked,
    afkMuted: voice.afkMuted,
    avatar: state.profile && state.profile.avatar, isOwner: state.isOwner,
    cam: voice.camStream, screen: voice.screenStream, isMe: true });
  for (const u of occupants) {
    if (u.id === state.clientId) continue;
    const peer = voice.peers.get(u.id);
    tiles.push({
      peerId: u.id, name: u.name, rawName: u.name, avatar: u.avatar, isOwner: u.is_owner,
      muted: u.muted || u.deafened || u.server_muted || u.server_deafened || u.afk_muted || u.speak_blocked,
      deafened: u.deafened || u.server_deafened || u.afk_muted,
      serverMuted: !!(u.server_muted || u.server_deafened),
      serverDeafened: !!u.server_deafened,
      speakBlocked: !!u.speak_blocked,
      afkMuted: !!u.afk_muted,
      cam: peer ? peer.remote.camStream : null,
      screen: peer ? peer.remote.screenStream : null,
      presenceScreen: !!u.screen, presenceCamera: !!u.camera,
      unknown: peer && peer.remote.unknownVideo && peer.remote.unknownVideo[0],
      iceWarn: !!(peer && peer.iceWarn),
    });
  }

  // monta a lista de quadros (tela e câmera são quadros separados)
  const cards = [];
  for (const t of tiles) {
    let hasVideo = false;
    const addVideo = (stream, kind, badge, label) => {
      cards.push({ ...t, stream, kind, badge, label,
        key: `${t.peerId}:${kind}:${stream.id}` });
      hasVideo = true;
    };
    if (t.screen) addVideo(t.screen, "screen", "🖥️ TELA", "transmissão de tela");
    else if (!t.isMe && t.presenceScreen) {
      // transmitindo segundo a presença, trilha ainda não chegou
      // (voltei para a sala / entrei com a live rolando): quadro com
      // prévia + Assistir nasce já, sem depender da trilha
      cards.push({ ...t, stream: null, kind: "screen", badge: "🖥️ TELA",
        label: "transmissão de tela", key: `${t.peerId}:screen:pending` });
      hasVideo = true;
      if (!layout.pendingWatch.has(t.peerId))
        layout.notWatching.add(`${t.peerId}:screen:pending`);
    }
    if (t.cam) addVideo(t.cam, "cam", "📹 CÂMERA", "câmera");
    else if (!t.isMe && t.presenceCamera &&
        (layout.pendingCameraWatch.has(t.peerId) ||
         [...layout.notWatching].some((k) => k.startsWith(t.peerId + ":cam:")))) {
      // parei de assistir à câmera (a trilha nem é enviada p/ mim):
      // quadro com Assistir p/ voltar, sem depender da trilha
      cards.push({ ...t, stream: null, kind: "cam", badge: "📹 CÂMERA",
        label: "câmera", key: `${t.peerId}:cam:pending` });
      hasVideo = true;
      if (!layout.pendingCameraWatch.has(t.peerId)) {
        for (const k of [...layout.notWatching])
          if (k.startsWith(t.peerId + ":cam:")) layout.notWatching.delete(k);
        layout.notWatching.add(`${t.peerId}:cam:pending`);
      }
    }
    if (!hasVideo && t.unknown) addVideo(t.unknown, "cam", "📹", "câmera");
    if (!hasVideo) cards.push({ ...t, stream: null, kind: "avatar", key: `${t.peerId}:avatar` });
  }

  // Live nova NÃO abre sozinha: entra como quadro com botão Assistir,
  // e só abre (com áudio) se a pessoa clicar. Câmera continua automática.
  for (const c of cards) {
    if (c.kind === "screen" && !c.isMe && c.stream && !layout.seenScreens.has(c.key)) {
      layout.seenScreens.add(c.key);
      if (!layout.pendingWatch.has(c.peerId)) layout.notWatching.add(c.key);
      else layout.focusedKey = c.key; // cliquei Assistir: abre focado ao chegar
      const peer = voice.peers.get(c.peerId);
      if (peer) applyPeerVolume(peer); // áudio da tela fica mudo até assistir
    }
  }
  // limpa estado velho: foco/“não assistir” de transmissão que já acabou
  const liveKeys = new Set(cards.map((c) => c.key));
  for (const k of [...layout.seenScreens]) if (!liveKeys.has(k)) layout.seenScreens.delete(k);
  if (layout.focusedKey && layout.focusedKey !== "yt" && !liveKeys.has(layout.focusedKey))
    layout.focusedKey = null;
  for (const k of [...layout.notWatching]) if (!liveKeys.has(k)) layout.notWatching.delete(k);
  for (const id of [...layout.pendingWatch])
    if (!cards.some((c) => c.peerId === id && c.kind === "screen"))
      layout.pendingWatch.delete(id);
  for (const id of [...layout.pendingCameraWatch])
    if (!cards.some((c) => c.peerId === id && c.kind === "cam"))
      layout.pendingCameraWatch.delete(id);

  // Reconciliação: reaproveita o elemento de cada quadro pela chave —
  // o <video> NÃO é recriado nem tem o srcObject trocado quando o
  // stream é o mesmo, então presença/mudo/contador não piscam a live.
  // Só recria quando a "forma" muda (avatar <-> vídeo <-> não-assistindo).
  const existing = new Map();
  for (const el of [...grid.children]) {
    if (el.dataset && el.dataset.key) existing.set(el.dataset.key, el);
    else if (!el.classList.contains("voice-alone-hint")) el.remove();
  }
  const ordered = [];
  for (const c of cards) {
    const shape = c.kind === "screen"
      ? screenCardShape({ isMe: c.isMe, presenceScreen: c.presenceScreen,
          hasStream: !!c.stream, notWatching: layout.notWatching.has(c.key),
          pending: layout.pendingWatch.has(c.peerId) })
      : c.kind === "cam" && !c.stream && !c.isMe
        ? (layout.pendingCameraWatch.has(c.peerId) ? "pending" : "not")
      : c.stream && !c.isMe && layout.notWatching.has(c.key)
        ? "not" : c.stream ? "video" : "avatar";
    const shapeKey = `${shape}:${c.kind}:${c.isMe ? 1 : 0}`;
    let el = existing.get(c.key);
    if (el && el.dataset.shape !== shapeKey) { el.remove(); el = null; }
    if (!el) el = createTileEl(c, shape, shapeKey);
    existing.delete(c.key);
    updateTileEl(el, c, shape);
    ordered.push(el);
  }
  for (const el of existing.values()) el.remove(); // quadros que acabaram
  ordered.forEach((el, i) => {
    if (grid.children[i] !== el) grid.insertBefore(el, grid.children[i] || null);
  });
  // item 24: sozinho na voz ganha uma pista (não é um quadro)
  {
    let hint = grid.querySelector(".voice-alone-hint");
    const alone = occupants.length <= 1;
    if (alone && !hint) {
      hint = document.createElement("div");
      hint.className = "voice-alone-hint";
      grid.appendChild(hint);
    }
    if (hint) {
      const room = channelById(voice.channelId);
      const afk = isAfkRoom(room, state.server.afk_channel_id);
      const text = afk
        ? "💤 Você está na sala AFK: ninguém ouve e você não ouve ninguém. Entre numa sala de voz para conversar."
        : "🎙️ Você está sozinho(a) aqui por enquanto. Quem entrar na sala aparece neste palco.";
      if (hint.textContent !== text) hint.textContent = text;
      hint.classList.toggle("hidden", !alone);
      if (alone && grid.lastElementChild !== hint) grid.appendChild(hint);
    }
  }
  const focusedTile = !!layout.focusedKey && layout.focusedKey !== "yt";
  grid.classList.toggle("focused", focusedTile);
  grid.classList.toggle("focused-solo", focusedTile && cards.length === 1);
  wireRovingList(grid, ".tile");
  updateLayout();
  restoreTileFocus(grid, tileFocusCap); // item 4: depois do layout
  updateSpeakingUi();
}

// Item 5: menu da pessoa do quadro — volumes, diagnóstico e tela
// cheia saíram da pílula e moram aqui (.tile-menu).
function openTileMenu(tileEl, x, y) {
  if (!tileEl) return;
  const peerId = tileEl.dataset.peer;
  const kind = tileEl.dataset.kind;
  const isMe = peerId === "me";
  const shape = String(tileEl.dataset.shape || "").split(":")[0];
  const hasVideo = shape === "video";
  const u = isMe ? null : userById(peerId);
  const name = isMe ? state.name : (u ? u.name : "");
  if (!name) return;
  const items = [];
  if (!isMe) {
    items.push({ slider: {
      label: "🎙️ Volume da voz", value: userVolumeFor(peerId),
      onInput: (v) => {
        const fresh = userById(peerId);
        settings.userVolumes[fresh ? fresh.user_id : peerId] = v;
        saveSettingsDebounced();
        const peer = voice.peers.get(peerId);
        if (peer) applyPeerVolume(peer);
      },
    } });
    if (kind === "screen")
      items.push({ slider: {
        label: "🖥️ Volume da transmissão", value: screenVolumeFor(peerId),
        onInput: (v) => setScreenVolume(peerId, v),
      } });
    items.push({ label: "🩺 Por que não ouço essa pessoa?",
                 fn: () => { const f = userById(peerId); if (f) openVoiceDiag(f); } });
  }
  if (hasVideo) {
    const inFs = document.fullscreenElement === tileEl;
    items.push({
      label: inFs ? "⛶ Sair da tela cheia" : "⛶ Tela cheia",
      title: inFs
        ? "Voltar ao tamanho normal (clicar no quadro também volta)"
        : "Expandir o quadro — abrir este menu de novo volta ao normal",
      // correção 2.12.0 preservada: tela cheia ALTERNA
      fn: () => toggleFullscreen(tileEl),
    });
  }
  if (!isMe) {
    items.push({ sep: true });
    items.push({ label: "👤 Ver perfil", fn: () => openProfileCard(name) });
    items.push({ label: "💬 Mensagem direta", fn: () => selectDm(name) });
    items.push(mutePersonMenuItem(name));
  } else {
    if (items.length) items.push({ sep: true });
    items.push({ label: "⚙️ Configurações", fn: () => openSettings() });
  }
  openContextMenu(x, y,
    `<div class="ctx-head" title="${escapeHtml(name)}">${nameHtml(name, isMe ? state.isOwner : !!(u && u.is_owner))}${isMe ? " (você)" : ""}</div>
     <div class="ctx-sub">${kind === "screen" ? "Transmissão de tela" : kind === "cam" ? "Câmera" : "Na voz"}</div>`,
    items,
    { className: "tile-menu", preferAbove: true, focusFirst: true,
      rebuild: (rx, ry) => {
        const fresh = document.querySelector(
          `.tile[data-key="${CSS.escape(tileEl.dataset.key)}"]`);
        if (fresh) openTileMenu(fresh, rx, ry);
        else closeContextMenu();
      } });
}

// Cria o quadro uma única vez (listeners idem); updates são no lugar.
function createTileEl(c, shape, shapeKey) {
  const el = document.createElement("div");
  el.dataset.key = c.key;
  el.dataset.peer = c.peerId;
  el.dataset.kind = c.kind;
  el.dataset.shape = shapeKey;
  const badgeHtml = c.kind === "screen"
    ? `<span class="live-badge" title="Transmissão de tela ao vivo">AO VIVO <span class="viewers" title="Espectadores"></span></span>
       <span class="bitrate-note hidden"></span>`
    : shape === "video" ? `<span class="tile-badge">${escapeHtml(c.badge)}</span>` : "";
  // item 5: pílula só nome + parar (quando há) + ⋯ — volumes,
  // diagnóstico e tela cheia moram no menu da pessoa (.tile-menu)
  const foot = `<div class="tile-foot"><button type="button" class="tname" tabindex="-1" aria-haspopup="menu" aria-label="Opções de ${escapeHtml(c.name)}"></button>${
    shape === "video" && !c.isMe
      ? `<button class="watch-btn" tabindex="-1" data-unwatch title="Parar de assistir (só para você; dá para reabrir)" aria-label="Parar de assistir ${escapeHtml(c.name)}">${icon("stop", "ic-inline")} Parar</button>` : ""
  }${
    shape === "video" && c.isMe && c.kind === "screen"
      ? `<button class="watch-btn stop-live" tabindex="-1" data-stop-live title="Encerrar sua transmissão de tela para todo mundo" aria-label="Parar transmissão">${icon("stop", "ic-inline")} Parar</button>` : ""
  }<button class="tile-more-btn tile-menu-btn" tabindex="-1" data-tile-menu aria-label="Opções de ${escapeHtml(c.name)}" aria-haspopup="menu">⋯</button></div>`;
  const iceHtml = `<div class="ice-warn hidden"></div>`;
  if (shape === "not" || shape === "pending") {
    el.innerHTML = `${badgeHtml}<img class="tile-preview hidden" alt="Prévia da transmissão" decoding="async" referrerpolicy="no-referrer">
      <span class="tile-avatar-slot"></span>
      <div class="not-watching-label"></div>
      ${shape === "pending"
        ? `<button class="watch-again" tabindex="-1" data-cancel-watch title="Cancelar: voltar para a prévia sem assistir">⏳ Conectando à transmissão… (clique para cancelar)</button>`
        : `<button class="watch-again" tabindex="-1" data-watch>▶ Assistir ${c.kind === "screen" ? "transmissão" : "câmera"}</button>`}
      ${iceHtml}${foot}`;
  } else if (shape === "video") {
    el.innerHTML = `<video autoplay playsinline muted></video>${badgeHtml}${iceHtml}${foot}`;
  } else {
    el.innerHTML = `<span class="tile-avatar-slot"></span>${iceHtml}${foot}`;
  }
  el.tabIndex = -1;
  el.setAttribute("role", "group");
  // pós-2.28.0 (39): grupo já nasce rotulado (não só no update)
  el.setAttribute("aria-label",
    `${c.name}${c.kind === "screen" ? " — transmissão de tela" : c.kind === "cam" ? " — câmera" : " — na voz"}`);
  // Auditoria pós-2.32.0 (18): o grupo não é mais o controle —
  // focar no centro é um botão de verdade sobre o quadro (mesma
  // área do clique), com aria-pressed do estado focado. Nome/
  // Assistir/Parar/⋯ seguem botões próprios acima dele (CSS).
  const focusBtn = document.createElement("button");
  focusBtn.type = "button";
  focusBtn.className = "tile-focus-btn";
  focusBtn.tabIndex = -1;
  focusBtn.setAttribute("aria-pressed", "false");
  focusBtn.setAttribute("aria-label", "Focar " + c.name + " no centro");
  el.prepend(focusBtn);
  el.addEventListener("click", (e) => {
    if (e.target.closest("input,button:not(.tile-focus-btn),.tname"))
      return;
    if (el.classList.contains("not-watching")) {
      // (18) botão de focar sem assistir leva ao Assistir/cancelar,
      // não é um botão morto
      if (e.target.closest(".tile-focus-btn"))
        el.querySelector("[data-watch],[data-cancel-watch]")?.focus();
      return;
    }
    // expandido em tela cheia: clicar no quadro volta ao normal
    if (document.fullscreenElement === el) { toggleFullscreen(el); return; }
    setFocused(layout.focusedKey === el.dataset.key ? null : el.dataset.key);
  });
  const watchBtn = el.querySelector("[data-watch]");
  if (watchBtn) watchBtn.addEventListener("click", () => {
    layout.notWatching.delete(el.dataset.key);
    const peer = voice.peers.get(el.dataset.peer);
    if (peer) applyPeerVolume(peer); // áudio da tela volta junto
    if (el.dataset.kind === "cam") {
      // volto a ver o quadro: sinalizo watching_cameras e o
      // transmissor passa a me enviar a câmera na hora
      for (const k of [...layout.notWatching])
        if (k.startsWith(el.dataset.peer + ":cam:")) layout.notWatching.delete(k);
      if (!peer || !peer.remote.camStream) {
        layout.pendingCameraWatch.add(el.dataset.peer);
        requestStreamsFrom(el.dataset.peer, true);
      }
      syncWatchState();
      renderVoiceTiles();
      return;
    }
    if (!peer || !peer.remote.screenStream) {
      // trilha ainda não chegou: fico pendente, conto como
      // espectador e peço reanúncio/renegociação ao transmissor
      layout.pendingWatch.add(el.dataset.peer);
      requestStreamsFrom(el.dataset.peer, true);
      syncWatchState();
      renderVoiceTiles();
      return;
    }
    syncWatchState();                // volto a contar como espectador
    setFocused(el.dataset.key);      // reabre já focado no centro
  });
  const cancelWatchBtn = el.querySelector("[data-cancel-watch]");
  if (cancelWatchBtn) cancelWatchBtn.addEventListener("click", () => {
    // desfaz o Assistir pendente: volta p/ prévia e sai da contagem
    layout.pendingWatch.delete(el.dataset.peer);
    layout.pendingCameraWatch.delete(el.dataset.peer);
    layout.notWatching.add(el.dataset.key);
    const peer = voice.peers.get(el.dataset.peer);
    if (peer) applyPeerVolume(peer);
    syncWatchState();
    renderVoiceTiles();
  });
  const unwatchBtn = el.querySelector("[data-unwatch]");
  if (unwatchBtn) unwatchBtn.addEventListener("click", () => {
    if (el.dataset.kind === "screen") layout.pendingWatch.delete(el.dataset.peer);
    if (el.dataset.kind === "cam") layout.pendingCameraWatch.delete(el.dataset.peer);
    layout.notWatching.add(el.dataset.key);
    if (layout.focusedKey === el.dataset.key) layout.focusedKey = null;
    const peer = voice.peers.get(el.dataset.peer);
    if (peer) applyPeerVolume(peer);
    syncWatchState(); // saio da contagem de espectadores
    updateLayout();
    renderVoiceTiles();
  });
  const stopBtn = el.querySelector("[data-stop-live]");
  if (stopBtn) stopBtn.addEventListener("click", () => stopScreen(true));
  const openMenuFrom = (anchor) => {
    const r = anchor.getBoundingClientRect();
    openTileMenu(el, r.right, r.top);
  };
  const moreBtn = el.querySelector("[data-tile-menu]");
  if (moreBtn) moreBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    openMenuFrom(moreBtn);
  });
  const tnameEl = el.querySelector(".tname");
  if (tnameEl) {
    tnameEl.addEventListener("click", (e) => {
      e.stopPropagation();
      openMenuFrom(tnameEl);
    });
  }
  return el;
}

function updateTileEl(el, c, shape) {
  const spot = layout.focusedKey === c.key;
  el.className = "tile" + (shape === "not" || shape === "pending" ? " not-watching" : "") + (spot ? " spot" : "");
  el.title = shape === "not" || shape === "pending" ? ""
    : spot ? "Clique para voltar à grade" : "Clique para focar no centro";
  el.setAttribute("aria-label",
    `${c.name}${c.kind === "screen" ? " — transmissão de tela" : c.kind === "cam" ? " — câmera" : " — na voz"}` +
    (voiceStateLabel(c) ? ". " + voiceStateLabel(c) : ""));
  // (18) ação e estado moram no botão de focar (pós-2.29.0 item 23:
  // já focado anuncia voltar, não "foca no centro" de novo)
  const focusBtn = el.querySelector(".tile-focus-btn");
  if (focusBtn) {
    focusBtn.setAttribute("aria-pressed", spot ? "true" : "false");
    focusBtn.setAttribute("aria-label",
      shape === "not" || shape === "pending"
        ? c.name + " — transmissão. Use o botão Assistir para ver."
        : spot ? "Voltar à grade (" + c.name + " focado no centro)"
        : "Focar " + c.name + " no centro");
  }
  // vídeo: só troca srcObject se o stream mudou de verdade
  const video = el.querySelector("video");
  if (video) video.setAttribute("aria-label",
    `Vídeo de ${c.name} — ${c.kind === "screen" ? "transmissão de tela" : "câmera"}`);
  if (video && c.stream) {
    if (video.srcObject !== c.stream) video.srcObject = c.stream;
    if (video.paused) video.play().catch(() => {});
  }
  // avatar: só redesenha se nome/foto mudaram
  const slot = el.querySelector(".tile-avatar-slot");
  if (slot) {
    const sig = (c.rawName || c.name) + "|" + (c.avatar || "");
    if (slot.dataset.sig !== sig) {
      slot.dataset.sig = sig;
      slot.innerHTML = avatarHtml(c.rawName || c.name, "tile-avatar", c.avatar);
    }
  }
  const label = el.querySelector(".not-watching-label");
  if (label) {
    const text = shape === "pending"
      ? `${c.name} está transmitindo (${c.label}) — conectando…`
      : `${c.name} está transmitindo (${c.label}) — quer assistir? Só abre se você clicar.`;
    if (label.textContent !== text) label.textContent = text;
  }
  // prévia ao vivo (miniatura) enquanto não assisto; sem prévia, avatar
  const previewImg = el.querySelector(".tile-preview");
  if (previewImg) {
    const preview = layout.previews[c.peerId];
    const fresh = preview && Date.now() - preview.at < PREVIEW_TTL_MS;
    if (preview && !fresh) delete layout.previews[c.peerId]; // (11)
    previewImg.alt = "Prévia da transmissão de " + c.name;
    const previewUrl = safeMediaUrl(preview && preview.image, "image");
    if (fresh && previewUrl && previewImg.src !== previewUrl)
      previewImg.src = previewUrl;
    if (!fresh && previewImg.getAttribute("src"))
      previewImg.removeAttribute("src"); // não retém quadro velho
    previewImg.classList.toggle("hidden", !fresh);
    if (slot) slot.classList.toggle("hidden", !!fresh);
    // (11) selo AO VIVO do quadro não-assistido acompanha a
    // miniatura: prévia vencida/sem prévia, selo some (o botão
    // Assistir e o rótulo continuam dizendo que está transmitindo)
    const liveBadge = el.querySelector(".live-badge");
    if (liveBadge) liveBadge.classList.toggle("hidden", !fresh);
  }
  const viewers = el.querySelector(".live-badge .viewers");
  if (viewers) viewers.innerHTML =
    `${icon("eye", "ic-inline")} ${countWatchers(state.users, c.isMe ? state.clientId : c.peerId)}`;
  const note = el.querySelector(".bitrate-note");
  if (note) {
    const text = c.isMe ? screenBitrateNoteText() : "";
    if (note.textContent !== text) note.textContent = text;
    note.classList.toggle("hidden", !text);
  }
  const ice = el.querySelector(".ice-warn");
  if (ice) {
    const show = !!c.iceWarn && !c.isMe;
    ice.classList.toggle("hidden", !show);
    if (show) {
      const text = iceWarnText(c.name);
      if (ice.textContent !== text) ice.textContent = text;
    }
  }
  // rodapé (nome/mudo/qualidade): só troca se algo mudou — o slider de
  // volume ao lado não é recriado, então arrastar não é interrompido
  const tname = el.querySelector(".tname");
  if (tname) {
    const peer = voice.peers.get(c.peerId);
    const qLevel = peer && peer.quality ? peer.quality.level : "";
    const tileRole = roleForName(c.rawName || c.name);
    const sig = [c.name, c.isOwner ? 1 : 0, c.muted ? 1 : 0, c.deafened ? 1 : 0,
      c.serverMuted ? 1 : 0, c.serverDeafened ? 1 : 0, c.afkMuted ? 1 : 0,
      c.speakBlocked ? 1 : 0, qLevel,
      tileRole ? tileRole.id + tileRole.color + tileRole.name : ""].join("|");
    if (tname.dataset.sig !== sig) {
      tname.dataset.sig = sig;
      tname.title = c.name;
      // Auditoria (28): estado de voz no nome acessível do quadro
      tname.setAttribute("aria-label", "Opções de " + c.name +
        (voiceStateLabel(c) ? " — " + voiceStateLabel(c) : ""));
      tname.innerHTML =
        `${c.isMe ? "" : qualityDotHtml(c.peerId) + " "}${nameHtml(c.rawName || c.name, c.isOwner)}${c.isMe ? " (você)" : ""}` +
        `${c.muted ? ` <span title="${c.afkMuted ? "Mutado no AFK (ninguém ouve)" : c.speakBlocked ? "Sem permissão de falar nesta sala (ninguém ouve)" : c.serverMuted ? "Mutado pelo dono (ninguém ouve)" : "Microfone mutado"}">${ICON_MIC_OFF}</span>` : ""}` +
        `${c.speakBlocked ? ` <span class="server-muted-tag" title="Sem permissão de falar nesta sala: ninguém ouve essa pessoa aqui">sem falar</span>` : ""}` +
        `${c.deafened ? ` <span title="${c.afkMuted ? "Mutado no AFK (não ouve ninguém)" : c.serverDeafened ? "Ensurdecido pelo dono" : "Ensurdecido (headset mutado)"}">${ICON_HEADSET_OFF}</span>` : ""}` +
        `${c.serverMuted ? ` <span class="server-muted-tag" title="Mutado pelo dono: ninguém ouve essa pessoa">${icon("crown", "ic-inline")}</span>` : ""}`;
    }
  }
}

// --- apertar para falar (tecla OU botão do mouse) ------------------------------
// O atalho salvo (settings.pttCode) é o e.code do teclado ("KeyV", "F9"...)
// ou "Mouse2"/"Mouse3"/"Mouse4"/"Mouse5" (nome estilo Discord). Atalhos
// antigos só de teclado continuam valendo sem migração nenhuma.
// event.button: 0 esquerdo (NUNCA vira PTT), 1 meio = Mouse 3, 2 direito =
// Mouse 2, 3 lateral voltar = Mouse 4, 4 lateral avançar = Mouse 5.
const PTT_MOUSE_BY_BUTTON = { 1: "Mouse3", 2: "Mouse2", 3: "Mouse4", 4: "Mouse5" };
const PTT_BUTTON_BY_CODE = { Mouse2: 2, Mouse3: 1, Mouse4: 3, Mouse5: 4 };
const PTT_MOUSE_LABEL = { Mouse2: "Mouse 2 (direito)", Mouse3: "Mouse 3 (meio)", Mouse4: "Mouse 4 (lateral)", Mouse5: "Mouse 5 (lateral)" };
// bit de cada botão em event.buttons (para detectar soltar fora da janela)
const PTT_BUTTONS_BIT = { 1: 4, 2: 2, 3: 8, 4: 16 };
function pttMouseButton() {
  return Object.prototype.hasOwnProperty.call(PTT_BUTTON_BY_CODE, settings.pttCode)
    ? PTT_BUTTON_BY_CODE[settings.pttCode] : null;
}
function isTypingTarget(e) {
  const t = e.target;
  return t && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.tagName === "SELECT" || t.isContentEditable);
}
function pttPress() {
  voice.pttDown = true;
  clearTimeout(voice.pttReleaseTimer);
  voice.pttOpen = true;
  updateMicGate();
}
function pttRelease() {
  if (!voice.pttDown) return;
  voice.pttDown = false;
  clearTimeout(voice.pttReleaseTimer);
  // ATRASO ao soltar: o microfone continua aberto por pttDelayMs
  voice.pttReleaseTimer = setTimeout(() => {
    if (!voice.pttDown) { voice.pttOpen = false; updateMicGate(); }
  }, settings.pttDelayMs);
}
window.addEventListener("keydown", (e) => {
  if (settings.mode !== "ptt" || pttMouseButton() !== null) return;
  if (e.code !== settings.pttCode || e.repeat) return;
  if (isTypingTarget(e) || capturingShortcut) return;
  e.preventDefault();
  pttPress();
});
// Atalhos de mutar/ensurdecer (tecla): não disparam digitando no chat,
// nem repetindo com a tecla segurada.
window.addEventListener("keydown", (e) => {
  // tecla que não é atalho sai antes de qualquer varredura do DOM
  if (e.code !== settings.muteCode && e.code !== settings.deafenCode)
    return;
  if (capturingShortcut || e.repeat || isTypingTarget(e)) return;
  const isMouseCode = (code) =>
    Object.prototype.hasOwnProperty.call(PTT_BUTTON_BY_CODE, code);
  if (settings.muteCode && !isMouseCode(settings.muteCode) && e.code === settings.muteCode) {
    e.preventDefault();
    toggleMute();
  } else if (settings.deafenCode && !isMouseCode(settings.deafenCode) && e.code === settings.deafenCode) {
    e.preventDefault();
    setDeafened(!voice.deafened);
  }
});
window.addEventListener("keyup", (e) => {
  if (settings.mode !== "ptt" || pttMouseButton() !== null) return;
  if (e.code !== settings.pttCode) return;
  pttRelease();
});
// Mouse: mousedown abre, mouseup fecha (com o atraso). preventDefault nos
// botões laterais/meio/direito para o navegador não voltar/avançar de página,
// abrir autoscroll ou menu de contexto enquanto o botão é o PTT.
window.addEventListener("mousedown", (e) => {
  if (capturingShortcut) return; // a captura (abaixo) trata esse clique
  const code = PTT_MOUSE_BY_BUTTON[e.button];
  if (!code) return; // botão esquerdo e afins: clique normal, nunca atalho
  if (code === settings.muteCode) {
    e.preventDefault();
    toggleMute();
    return;
  }
  if (code === settings.deafenCode) {
    e.preventDefault();
    setDeafened(!voice.deafened);
    return;
  }
  if (settings.mode !== "ptt") return;
  const btn = pttMouseButton();
  if (btn === null || e.button !== btn) return;
  e.preventDefault();
  pttPress();
}, true);
window.addEventListener("mouseup", (e) => {
  if (settings.mode !== "ptt") return;
  const btn = pttMouseButton();
  if (btn === null || e.button !== btn) return;
  e.preventDefault();
  pttRelease();
}, true);
// voltar/avançar do navegador dispara no auxclick em alguns navegadores;
// o menu de contexto do botão direito dispara depois do mouseup. Os dois
// são suprimidos durante a captura, por 1s após capturar um botão do mouse
// (o clique da captura ainda está terminando) e enquanto o botão for o PTT.
let pttSuppressNavUntil = 0;
window.addEventListener("auxclick", (e) => {
  const code = PTT_MOUSE_BY_BUTTON[e.button];
  if (capturingShortcut || Date.now() < pttSuppressNavUntil ||
      code === settings.muteCode || code === settings.deafenCode ||
      (settings.mode === "ptt" && e.button === pttMouseButton())) {
    e.preventDefault();
  }
}, true);
window.addEventListener("contextmenu", (e) => {
  // pós-2.31.1 (10): Mouse 2 de atalho só suprime o menu NA voz
  // (onde segurar o botão é falar/mutar) e fora de campo de texto
  // (colar/corretor). Fora da voz o menu de contexto — do app e
  // do navegador — volta ao normal em vez de sumir sem aviso.
  const mouse2Shortcut = settings.muteCode === "Mouse2" ||
    settings.deafenCode === "Mouse2" ||
    (settings.mode === "ptt" && pttMouseButton() === 2);
  if (capturingShortcut || Date.now() < pttSuppressNavUntil ||
      (mouse2Shortcut && voice.channelId && !isTypingTarget(e))) {
    e.preventDefault();
    // Auditoria (39): preventDefault sozinho não bastava — o menu
    // PRÓPRIO do app (canal/DM) abria mesmo com o Mouse 2 de PTT,
    // porque o handler da lista recebia o evento do mesmo jeito.
    e.stopPropagation();
  }
}, true);
// soltou o botão fora da janela: o mouseup não chega, mas o próximo
// mousemove mostra o botão já solto em e.buttons — fecha para não travar
window.addEventListener("mousemove", (e) => {
  if (!voice.pttDown || settings.mode !== "ptt") return;
  const btn = pttMouseButton();
  if (btn === null) return;
  if (!(e.buttons & PTT_BUTTONS_BIT[btn])) pttRelease();
});

// Atalhos globais do aplicativo de PC (desktop/): funcionam com o jogo em
// foco porque quem escuta a tecla é o app (Tauri), que injeta estes
// CustomEvents aqui. PTT abre/fecha com o mesmo atraso ao soltar do
// atalho local (pttPress/pttRelease); mutar/ensurdecer alternam.
const handleGlobalShortcut = createGlobalShortcutHandler({
  isPttMode: () => settings.mode === "ptt" && !capturingShortcut,
  pttPress, pttRelease,
  toggleMute: () => toggleMute(),
  toggleDeafen: () => setDeafened(!voice.deafened),
});
syncGlobalShortcuts();
for (const nome of ["fst-global-ptt", "fst-global-mute", "fst-global-deafen", "fst-global-shortcut"])
  window.addEventListener(nome, (e) => handleGlobalShortcut(nome, e.detail));

window.addEventListener("blur", () => {
  // perdeu o foco com a tecla/botão apertado: fecha após o atraso
  pttRelease();
});

// ---------------------------------------------------------------------------
// YouTube juntos — estado autoritativo no servidor, volume individual
// ---------------------------------------------------------------------------
const yt = {
  player: null, ready: false, apiLoading: false,
  server: null,          // último yt_state recebido
  currentVideoId: null,
  applyingUntil: 0,      // janela anti-eco da sincronização
  appliedPlaying: null,  // tocando/pausado que a sincronização aplicou
  lastPos: null, lastCheckAt: 0,
  pendingSeek: null,     // seek feito dentro da janela: envia ao vencer
  appliedSeekTarget: null, appliedSeekVideoId: null, appliedSeekAt: 0,
  lastEndedKey: null,    // último item já reportado como terminado
  embedSkipTimer: null, embedSkipKey: null, // pulo automático (embed bloqueado)
  actionLocked: false, actionLockTimer: null, // skip/remove sem clique duplo
  // frente C (61/62): autoplay bloqueado, API com prazo/retry, submit
  appliedAt: 0,          // quando apliquei o estado "tocando" atual
  playedKey: null,       // item que já tocou de verdade neste aparelho
  apiAttempts: 0, apiTimer: null, apiRetryTimer: null, apiFailed: false,
  playerReadyTimer: null, playerGen: 0, // Etapa B (76): geração do player
  lastSubmitUrl: "", lastSubmitAt: 0, pendingSubmit: null,
};

function createYtPlayer() {
  if (yt.player || !(window.YT && window.YT.Player)) return;
  const hasCurrent = !!(yt.server && yt.server.current);
  if (hasCurrent && !ytShouldLoadPlayer(layout.ytWatching, true)) return;
  if (!hasCurrent && !layout.ytPanelOpen) return;
  // o destroy() do player apaga o elemento: garante um alvo novo
  let target = $("yt-player");
  if (!target) {
    target = document.createElement("div");
    target.id = "yt-player";
    $("yt-player-wrap").prepend(target);
  }
  const gen = ++yt.playerGen; // Etapa B (76)
  clearTimeout(yt.playerReadyTimer);
  yt.playerReadyTimer = setTimeout(() => {
    // API carregou mas o player nunca ficou pronto (iframe bloqueado):
    // aviso com tentar de novo em vez de quadro morto (62)
    if (yt.player && !yt.ready) {
      destroyLocalYtPlayer();
      showYtApiError("O player do YouTube não respondeu (pode ser " +
        "bloqueio do navegador/extensão). A fila continua para os outros.");
    }
  }, YT_API_TIMEOUT_MS);
  yt.player = new YT.Player("yt-player", {
    width: "100%", height: "100%",
    playerVars: { autoplay: 0, rel: 0, modestbranding: 1, playsinline: 1 },
    events: {
      onReady: () => {
        // Etapa B (76): onReady de player já destruído/recriado não
        // marca o novo como pronto nem aplica estado no morto
        if (gen !== yt.playerGen || !yt.player) return;
        // Pós-2.26.0 (17): iframe sem title é um buraco p/ leitor
        // de tela; a API cria o elemento, então o título entra aqui
        try {
          const frame = yt.player.getIframe && yt.player.getIframe();
          if (frame && !frame.title)
            frame.title = "Player do YouTube juntos";
        } catch {}
        clearTimeout(yt.playerReadyTimer);
        yt.ready = true;
        hideYtApiError();
        yt.player.setVolume(effectiveYtVolume());
        if (yt.server) applyYtState(yt.server, true);
      },
      onStateChange: (e) => {
        if (gen !== yt.playerGen) return;
        onYtPlayerState(e);
      },
      onError: (e) => {
        if (gen !== yt.playerGen) return;
        // 101/150 = dono bloqueou incorporação; 100 = removido/
        // privado (item 37): avisa e pula sozinho em ~2,5s, só se
        // ainda for o item atual (dedup/anti-eco em scheduleYtEmbedSkip)
        if (ytErrorShouldSkip(e.data)) {
          toast(e.data === 100
            ? "⚠️ Este vídeo do YouTube não está disponível (removido ou privado) — pulando para o próximo…"
            : "⚠️ Este vídeo não permite reprodução incorporada (bloqueio do dono do vídeo) — pulando para o próximo…", 6000);
          scheduleYtEmbedSkip();
        } else {
          // erro que não pula sozinho (62): caminho de volta na tela,
          // não só um toast que some e deixa o player morto
          toast("Erro no player do YouTube (código " + e.data + ").", 5000);
          showYtApiError("O player do YouTube deu erro (código " +
            e.data + ") neste aparelho. Para os outros continua.");
        }
      },
    },
  });
}
// Pulo automático do vídeo com embed bloqueado (item 37): espera
// ~2,5s (tempo de ler o aviso), confere se ainda é o MESMO item,
// respeita a janela anti-eco e o dedup do yt_ended normal — se
// outra pessoa já pulou ou o item trocou, não manda nada.
function scheduleYtEmbedSkip() {
  const current = yt.server && yt.server.current;
  if (!current) return;
  const key = current.id || current.video_id;
  if (yt.embedSkipKey === key && yt.embedSkipTimer) return; // já agendado
  clearTimeout(yt.embedSkipTimer);
  yt.embedSkipKey = key;
  const attempt = () => {
    yt.embedSkipTimer = null;
    const cur = yt.server && yt.server.current;
    if (!cur || (cur.id || cur.video_id) !== key) return; // já trocou
    if (Date.now() < yt.applyingUntil) {
      // ainda na janela anti-eco da sincronização: tenta ao vencer
      yt.embedSkipTimer = setTimeout(attempt,
        Math.max(100, yt.applyingUntil - Date.now() + 100));
      return;
    }
    if (!ytEndedShouldReport({
      now: Date.now(), applyingUntil: yt.applyingUntil,
      key, lastKey: yt.lastEndedKey, hasPlayer: !!(yt.player && yt.ready),
    })) return;
    yt.lastEndedKey = key;
    const payload = { event: "yt_ended", video_id: cur.video_id };
    if (cur.id) payload.item_id = cur.id;
    send(payload);
  };
  yt.embedSkipTimer = setTimeout(attempt, 2500);
}
// Item 62: aviso de falha do player/API com tentar de novo. Só
// aparece para quem está assistindo (fechado só p/ mim não pipoca).
function showYtApiError(text) {
  yt.apiFailed = true;
  hideYtTapPlay();
  const box = $("yt-api-error");
  if (!box) return;
  if (text) $("yt-api-error-text").textContent = text;
  const show = layout.ytWatching &&
    !!(yt.server && yt.server.current || layout.ytPanelOpen);
  box.classList.toggle("hidden", !show);
}
function hideYtApiError() {
  yt.apiFailed = false;
  const box = $("yt-api-error");
  if (box) box.classList.add("hidden");
}
function showYtTapPlay() {
  const btn = $("yt-tap-play");
  let ps = -1;
  try { ps = yt.player && yt.player.getPlayerState ? yt.player.getPlayerState() : -1; } catch {}
  if (btn && !yt.apiFailed && ytOverlayShouldShow({
      hasCurrent: !!(yt.server && yt.server.current),
      watching: layout.ytWatching,
      serverPlaying: !!(yt.server && yt.server.playing),
      playerState: ps }))
    btn.classList.remove("hidden");
  else if (btn) btn.classList.add("hidden");
}
// 2.19.3: botão ⏸/▶ do cabeçalho sempre reflete o estado do servidor
function renderYtPlayPause() {
  const btn = $("yt-playpause");
  if (!btn) return;
  const has = !!(yt.server && yt.server.current);
  const playing = !!(has && yt.server.playing);
  // pós-2.31.1 (30): chamada a cada segundo pelo relógio de
  // sincronização — sem mudança de estado, não reescreve o DOM
  // (textContent/data-tip/aria-label) à toa
  const sig = (has ? "1" : "0") + (playing ? "1" : "0");
  if (btn.dataset.ytSig === sig) return;
  btn.dataset.ytSig = sig;
  btn.classList.toggle("hidden", !has);
  btn.textContent = playing ? "⏸" : "▶";
  const label = playing ? "Pausar para todos" : "Tocar para todos";
  setTip(btn, label); // data-tip sem title junto (item 12/13)
}
// 2.19.3: alterna para todos — funciona mesmo com o overlay de
// autoplay bloqueado na tela (antes todo clique virava "retomar" e
// não havia como pausar). Posição: a do player se houver, senão a
// esperada do servidor.
function toggleYtPlayPause() {
  if (!yt.server || !yt.server.current) return;
  const plan = ytTogglePlan({ hasCurrent: true,
    serverPlaying: !!yt.server.playing });
  let pos = ytExpectedPosition(yt.server);
  try {
    if (yt.ready && yt.player && yt.player.getCurrentTime)
      pos = yt.player.getCurrentTime();
  } catch {}
  if (plan === "pause") {
    hideYtTapPlay();
    if (sendYtControl("pause", pos)) {
      try { if (yt.player) yt.player.pauseVideo(); } catch {}
    }
  } else if (plan === "play") {
    if (sendYtControl("play", pos)) resumeYtSynced();
  }
  renderYtPlayPause();
}
function hideYtTapPlay() {
  const btn = $("yt-tap-play");
  if (btn) btn.classList.add("hidden");
}
// Item 61: retoma sincronizado (posição do servidor) e tenta tocar.
// Com gesto (clique no aviso) o navegador libera; sem gesto, a
// tentativa pode falhar de novo e o aviso continua — nunca finge.
function resumeYtSynced() {
  if (!yt.ready || !yt.player || !yt.server || !yt.server.current) return;
  const expected = ytExpectedPosition(yt.server);
  yt.applyingUntil = Date.now() + 1500;
  yt.appliedPlaying = !!yt.server.playing;
  yt.appliedAt = Date.now();
  try {
    const pos = yt.player.getCurrentTime ? yt.player.getCurrentTime() : 0;
    if (Math.abs(pos - expected) > 1.5) {
      yt.appliedSeekTarget = expected;
      yt.appliedSeekVideoId = yt.server.current.video_id;
      yt.appliedSeekAt = Date.now();
      yt.player.seekTo(expected, true);
    }
    if (yt.server.playing) yt.player.playVideo();
  } catch {}
}
// Item 62: API do player com prazo, erro e retry limitado. Script
// bloqueado (extensão/rede) não trava em silêncio: tenta de novo com
// espera crescente e, esgotado, mostra o aviso com botão manual.
// manual=true (clique em tentar de novo/abrir/enviar) zera as
// tentativas; yt_state repetido NÃO reinicia a contagem (sem loop).
function loadYtApi(manual = false) {
  if (window.YT && window.YT.Player) {
    clearTimeout(yt.apiTimer); clearTimeout(yt.apiRetryTimer);
    yt.apiLoading = false; yt.apiAttempts = 0; hideYtApiError();
    createYtPlayer();
    return;
  }
  const plan = ytApiLoadPlan({ loaded: false, loading: yt.apiLoading,
    attempts: yt.apiAttempts, manual });
  if (plan === "wait") return;
  if (plan === "giveup") {
    showYtApiError("Não consegui carregar o player do YouTube " +
      "(rede ou bloqueio do navegador/extensão). A fila continua " +
      "para os outros — tente de novo quando a conexão voltar.");
    return;
  }
  if (manual) { yt.apiAttempts = 0; hideYtApiError(); }
  clearTimeout(yt.apiRetryTimer);
  yt.apiLoading = true;
  yt.apiAttempts++;
  const attempt = yt.apiAttempts;
  const fail = () => {
    if (!yt.apiLoading || attempt !== yt.apiAttempts) return;
    yt.apiLoading = false;
    clearTimeout(yt.apiTimer);
    if (attempt < YT_API_MAX_ATTEMPTS) {
      yt.apiRetryTimer = setTimeout(() => loadYtApi(),
        ytApiRetryDelayMs(attempt));
    } else {
      showYtApiError("Não consegui carregar o player do YouTube " +
        "(rede ou bloqueio do navegador/extensão). A fila continua " +
        "para os outros — tente de novo quando a conexão voltar.");
    }
  };
  clearTimeout(yt.apiTimer);
  yt.apiTimer = setTimeout(fail, YT_API_TIMEOUT_MS);
  // Etapa B (76): retry não acumula <script> da API no head — o
  // anterior (que falhou/pendurou) sai antes de entrar o novo
  document.querySelectorAll('script[data-fst-yt-api]')
    .forEach((el) => el.remove());
  const tag = document.createElement("script");
  tag.src = "https://www.youtube.com/iframe_api";
  tag.dataset.fstYtApi = "1";
  tag.onerror = fail;
  document.head.appendChild(tag);
  window.onYouTubeIframeAPIReady = () => {
    clearTimeout(yt.apiTimer);
    yt.apiLoading = false;
    yt.apiAttempts = 0;
    hideYtApiError();
    createYtPlayer();
  };
}
// Fecha o YouTube DE VERDADE neste aparelho: destrói o iframe do
// player (rede/CPU/áudio param aqui), sem mandar nada ao servidor —
// para os outros continua tocando sincronizado. Reabrir recria o
// player já no tempo/estado atual (applyYtState no onReady).
function destroyLocalYtPlayer() {
  yt.playerGen++; // Etapa B (76): callbacks do player velho morrem
  yt.applyingUntil = Date.now() + 1500; // eventos do destroy não são do usuário
  yt.pendingSeek = null;
  clearTimeout(yt.playerReadyTimer);
  hideYtTapPlay();
  const apiBox = $("yt-api-error");
  if (apiBox) apiBox.classList.add("hidden");
  if (yt.player) {
    try { yt.player.stopVideo(); } catch {}
    try { yt.player.destroy(); } catch {}
  }
  yt.player = null;
  yt.ready = false;
  yt.currentVideoId = null;
  yt.lastPos = null;
  // qualquer iframe que tenha sobrado sai do DOM junto
  const wrap = $("yt-player-wrap");
  if (wrap) wrap.querySelectorAll("iframe").forEach((f) => f.remove());
  let target = $("yt-player");
  if (!target && wrap) {
    target = document.createElement("div");
    target.id = "yt-player";
    wrap.prepend(target);
  }
}

function ytExpectedPosition(s) {
  if (!s || !s.current) return 0;
  if (!s.playing) return s.position_secs;
  const serverNow = Date.now() + state.serverOffsetMs;
  return Math.max(0, s.position_secs + (serverNow - s.server_time_ms) / 1000);
}

function applyYtState(s, force, fromServer = false) {
  if (fromServer) {
    unlockYtActions(false); // estado novo libera; foco é do render
    yt.pendingSubmit = null; // servidor refletiu o envio (62)
  }
  const prevVideoId = yt.currentVideoId;
  yt.server = s;
  document.body.classList.toggle("yt-playing", !!(s.current && s.playing));
  renderYtQueue();
  if (!s.current) {
    clearTimeout(yt.embedSkipTimer);
    yt.embedSkipTimer = null; yt.embedSkipKey = null;
    yt.currentVideoId = null;
    yt.pendingSeek = null;
    yt.lastEndedKey = null;
    yt.playedKey = null;
    hideYtTapPlay(); hideYtApiError(); renderYtPlayPause();
    layout.ytWatching = true; // próximo vídeo aparece de novo
    if (layout.focusedKey === "yt") layout.focusedKey = null;
    $("yt-empty").classList.remove("hidden");
    $("yt-now").textContent = "";
    if (yt.player) destroyLocalYtPlayer();
    updateLayout();
    return;
  }
  $("yt-empty").classList.add("hidden");
  const isNewVideo = s.current.video_id !== prevVideoId;
  if (isNewVideo) { yt.pendingSeek = null; yt.playedKey = null; }
  if (!s.playing) hideYtTapPlay(); // pausado p/ todos: sem aviso (61)
  renderYtPlayPause();
  const itemKey = s.current.id || s.current.video_id;
  if (itemKey !== yt.lastEndedKey) yt.lastEndedKey = null;
  layout.ytPanelOpen = true;
  if (isNewVideo && layout.ytWatching && !voice.channelId) {
    layout.chatOpen = false; // YouTube ocupa o centro; chat no botão 💬
    layout.membersOpen = false;
  }
  updateLayout();
  $("yt-now").textContent =
    `${ytItemLabel(s.current) ? ytItemLabel(s.current) + " · " : ""}colocado por ${s.current.added_by}${s.playing ? "" : " · pausado"}`;
  $("yt-now").title = $("yt-now").textContent;
  if (!ytShouldLoadPlayer(layout.ytWatching, true)) {
    // fechado só para mim: nenhum iframe vivo consumindo aqui;
    // o estado do servidor fica guardado p/ reabrir sincronizado
    if (yt.player) destroyLocalYtPlayer();
    return;
  }
  loadYtApi();
  if (!yt.ready) { yt.currentVideoId = s.current.video_id; return; }

  const expected = ytExpectedPosition(s);
  yt.applyingUntil = Date.now() + 1500; // janela anti-eco
  yt.appliedPlaying = !!s.playing;
  if (s.playing) yt.appliedAt = Date.now(); // graça do autoplay (61)
  try {
    if (s.current.video_id !== yt.currentVideoId || force && yt.player.getVideoData?.().video_id !== s.current.video_id) {
      yt.currentVideoId = s.current.video_id;
      yt.appliedSeekTarget = expected;
      yt.appliedSeekVideoId = s.current.video_id;
      yt.appliedSeekAt = Date.now();
      yt.player.loadVideoById({ videoId: s.current.video_id, startSeconds: expected });
      if (!s.playing) {
        const videoId = s.current.video_id;
        setTimeout(() => {
          // só pausa se ainda é o mesmo vídeo e continua pausado no
          // servidor (senão pausava o vídeo novo/errado)
          if (yt.player && yt.currentVideoId === videoId &&
              yt.server && yt.server.current &&
              yt.server.current.video_id === videoId && !yt.server.playing) {
            try { yt.player.pauseVideo(); } catch {}
          }
        }, 600);
      }
    } else {
      const pos = yt.player.getCurrentTime ? yt.player.getCurrentTime() : 0;
      if (Math.abs(pos - expected) > 1.5) {
        yt.appliedSeekTarget = expected;
        yt.appliedSeekVideoId = s.current.video_id;
        yt.appliedSeekAt = Date.now();
        yt.player.seekTo(expected, true);
      }
      const ps = yt.player.getPlayerState ? yt.player.getPlayerState() : -1;
      if (s.playing && ps !== YT.PlayerState.PLAYING && ps !== YT.PlayerState.BUFFERING)
        yt.player.playVideo();
      if (!s.playing && ps === YT.PlayerState.PLAYING) yt.player.pauseVideo();
    }
    yt.player.setVolume(effectiveYtVolume());
  } catch (e) { console.warn("yt apply", e); }
  yt.lastPos = null; // reseta a detecção de seek manual
}

// Manda o controle e já atualiza o estado local otimisticamente:
// pause/play rápido antes do eco do servidor não se perde, porque o
// próximo clique compara com o estado que EU acabei de mandar.
function sendYtControl(action, positionSecs, playing) {
  const payload = { event: "yt_control", action, position_secs: positionSecs };
  if (action === "seek") payload.playing = !!playing;
  if (!send(payload)) return false;
  yt.pendingSeek = null; // posição já foi junto
  if (yt.server) {
    yt.server.playing = action === "play" ? true
      : action === "pause" ? false : !!playing;
    yt.server.position_secs = positionSecs;
    yt.server.server_time_ms = Date.now() + state.serverOffsetMs;
  }
  yt.appliedPlaying = yt.server ? !!yt.server.playing : yt.appliedPlaying;
  yt.applyingUntil = Date.now() + 1500;
  renderYtPlayPause();
  return true;
}
// Item 11: remover da fila derrubava o foco duas vezes — a trava
// desabilita o botão focado (foco cai no body na hora) e o estado
// novo reconstrói a fila sem o item. Guarda a posição antes e
// devolve p/ o vizinho (ou p/ o campo do link, se a fila esvaziou)
// quando destravar/redesenhar, só se o foco continua no body.
let ytQueueFocusCap = null; // {index, id}
function captureYtQueueFocus() {
  const ae = document.activeElement;
  if (!ae || !ae.hasAttribute || !ae.hasAttribute("data-yt-remove"))
    return;
  const btns = [...document.querySelectorAll("[data-yt-remove]")];
  ytQueueFocusCap = { index: btns.indexOf(ae), id: ae.dataset.ytRemove };
}
function restoreYtQueueFocus() {
  if (!ytQueueFocusCap) return;
  const cap = ytQueueFocusCap;
  ytQueueFocusCap = null;
  const ae = document.activeElement;
  if (ae && ae !== document.body && document.contains(ae)) return;
  const btns = [...document.querySelectorAll(
    "[data-yt-remove]:not([disabled])")];
  const same = btns.find((b) => b.dataset.ytRemove === cap.id);
  // fila vazia/escondida (layout focado): campo do link, senão o
  // botão de focar o YouTube no cabeçalho — sempre um destino
  const target = [same,
    btns[focusNeighborIndex(cap.index, btns.length)],
    $("yt-url"), $("yt-enqueue"), $("yt-focus")]
    .find((el) => el && elementVisibleForFocus(el));
  if (target) target.focus({ preventScroll: true });
}
// Skip/remover: trava até o próximo yt_state (clique duplo não pula
// dois vídeos nem remove dois itens). Rede de segurança de 6s p/
// não travar para sempre se o estado não vier.
function lockYtActions() {
  captureYtQueueFocus(); // item 11: antes de desabilitar o focado
  if (yt.actionLocked) return false;
  yt.actionLocked = true;
  for (const id of ["yt-skip", "yt-stop"]) { const b = $(id); if (b) b.disabled = true; }
  document.querySelectorAll("[data-yt-remove]").forEach((b) => { b.disabled = true; });
  clearTimeout(yt.actionLockTimer);
  yt.actionLockTimer = setTimeout(unlockYtActions, 6000);
  return true;
}
function unlockYtActions(restoreFocus = true) {
  yt.actionLocked = false;
  clearTimeout(yt.actionLockTimer);
  yt.actionLockTimer = null;
  for (const id of ["yt-skip", "yt-stop"]) { const b = $(id); if (b) b.disabled = false; }
  document.querySelectorAll("[data-yt-remove]").forEach((b) => { b.disabled = false; });
  // item 11: destravou sem redesenho (prazo de 6s/sem conexão) —
  // o foco volta p/ o mesmo ✕. No yt_state quem devolve é o
  // renderYtQueue logo depois (a fila velha ainda está na tela
  // aqui; restaurar agora focaria o botão que vai sumir).
  if (restoreFocus) restoreYtQueueFocus();
}

function onYtPlayerState(e) {
  if (!yt.server || !yt.server.current) return;
  const S = YT.PlayerState;
  if (e.data === S.ENDED) {
    const current = yt.server.current;
    const key = current.id || current.video_id;
    if (!ytEndedShouldReport({
      now: Date.now(), applyingUntil: yt.applyingUntil,
      key, lastKey: yt.lastEndedKey, hasPlayer: !!(yt.player && yt.ready),
    })) return;
    yt.lastEndedKey = key;
    const payload = { event: "yt_ended", video_id: current.video_id };
    if (current.id) payload.item_id = current.id;
    send(payload);
    return;
  }
  // eco da sincronização é ignorado; clique rápido no sentido
  // contrário dentro da janela é a pessoa e vale (último comando)
  // 2.19.3: tocando/buffering esconde o overlay SEMPRE, mesmo se o
  // evento for eco da sincronização (antes o eco retornava antes e o
  // overlay ficava sobre o vídeo tocando, interceptando o clique)
  if (e.data === S.PLAYING || e.data === S.BUFFERING) {
    yt.playedKey = yt.server.current.id || yt.server.current.video_id;
    hideYtTapPlay();
  }
  if (ytStateEventIsEcho(e.data, yt.appliedPlaying, yt.applyingUntil, Date.now())) return;
  if (e.data === S.PLAYING) {
    yt.playedKey = yt.server.current.id || yt.server.current.video_id;
    hideYtTapPlay(); // tocou: aviso some (61)
    updateYtTitle();
    if (!yt.server.playing)
      sendYtControl("play", yt.player.getCurrentTime());
  } else if (e.data === S.PAUSED) {
    if (yt.server.playing) {
      const key = yt.server.current.id || yt.server.current.video_id;
      const plan = ytPausedEventPlan({ serverPlaying: true,
        playedCurrent: yt.playedKey === key,
        msSinceApply: Date.now() - yt.appliedAt });
      if (plan === "autoplay-blocked") {
        // autoplay bloqueado (61): não pausa p/ todos; tenta de novo
        // sincronizado e mostra o clique-para-tocar
        resumeYtSynced();
        showYtTapPlay();
      } else {
        sendYtControl("pause", yt.player.getCurrentTime());
      }
    }
  }
}
function updateYtTitle() {
  try {
    const data = yt.player.getVideoData();
    if (data && data.title && yt.server && yt.server.current)
      $("yt-now").textContent = `${data.title} · colocado por ${yt.server.current.added_by}`;
  } catch {}
}

// Detecção de seek manual (arrastar a barra) + correção de deriva
setInterval(() => {
  if (!yt.ready || !yt.server || !yt.server.current || !yt.player.getCurrentTime) return;
  const now = Date.now();
  let pos;
  try { pos = yt.player.getCurrentTime(); } catch { return; }
  const ps = yt.player.getPlayerState ? yt.player.getPlayerState() : -1;
  const playingLocally = ps === YT.PlayerState.PLAYING ||
    (ps === YT.PlayerState.BUFFERING && yt.server.playing);
  const inWindow = now < yt.applyingUntil;

  // Item 61: servidor tocando e player local parado (autoplay
  // bloqueado após recarregar/reconectar) não fica pausado para
  // sempre atrasando a posição: tenta retomar sincronizado e, passada
  // a graça, mostra o aviso clicável. Embed bloqueado pulando
  // sozinho (37) não ganha aviso por cima.
  if (!yt.embedSkipTimer) {
    const plan = ytAutoplayPlan({ hasCurrent: true,
      watching: layout.ytWatching, serverPlaying: !!yt.server.playing,
      playerState: ps, msSinceApply: now - yt.appliedAt });
    if (plan.action === "retry-play") {
      if (plan.showNotice) showYtTapPlay();
      if (!inWindow) resumeYtSynced();
    } else if (!yt.server.playing || ps === YT.PlayerState.PLAYING ||
        ps === YT.PlayerState.BUFFERING) {
      hideYtTapPlay();
    }
    renderYtPlayPause();
  }

  if (yt.lastPos !== null) {
    const dt = (now - yt.lastCheckAt) / 1000;
    const expectedLocal = yt.lastPos + (playingLocally ? dt : 0);
    if (Math.abs(pos - expectedLocal) > 2.5) {
      // salto de posição: ou é o seek que a sincronização aplicou
      // (pos perto do alvo aplicado) ou a pessoa arrastou a barra
      const appliedHere = yt.appliedSeekVideoId === yt.server.current.video_id &&
        yt.appliedSeekTarget !== null && now - yt.appliedSeekAt < 2500 &&
        Math.abs(pos - (yt.appliedSeekTarget + (playingLocally ? 1.5 : 0))) <= 4;
      if (!appliedHere) {
        if (inWindow) {
          // dentro da janela anti-eco: guarda e envia ao vencer,
          // em vez de engolir e a deriva desfazer o seek
          yt.pendingSeek = {
            position: pos, playing: playingLocally,
            videoId: yt.server.current.video_id,
          };
          yt.lastPos = pos; yt.lastCheckAt = now;
          return;
        }
        sendYtControl("seek", pos, playingLocally);
        yt.lastPos = pos; yt.lastCheckAt = now;
        return;
      }
    }
  }
  yt.lastPos = pos; yt.lastCheckAt = now;
  if (inWindow) return;

  // janela venceu com seek guardado: vale o arrasto da pessoa
  if (yt.pendingSeek) {
    const pending = yt.pendingSeek;
    yt.pendingSeek = null;
    if (pending.videoId === yt.server.current.video_id &&
        Math.abs(pos - ytExpectedPosition(yt.server)) > 2.5) {
      sendYtControl("seek", pos, playingLocally);
      yt.lastPos = pos; yt.lastCheckAt = now;
      return;
    }
  }

  // deriva em relação ao servidor (relógio dele manda)
  if (yt.server.playing && playingLocally) {
    const expected = ytExpectedPosition(yt.server);
    if (Math.abs(pos - expected) > 2.5) {
      yt.applyingUntil = now + 1500;
      yt.appliedSeekTarget = expected;
      yt.appliedSeekVideoId = yt.server.current.video_id;
      yt.appliedSeekAt = now;
      try { yt.player.seekTo(expected, true); } catch {}
      yt.lastPos = null;
    }
  }
}, 1000);

function renderYtQueue() {
  const wrap = $("yt-queue");
  const queue = yt.server ? yt.server.queue || [] : [];
  captureYtQueueFocus(); // item 11: remoção de outra pessoa também
    if (!queue.length) {
      setInnerHtmlIfChanged(wrap,
        `<div class="empty-state compact panel-empty-state">
        <b class="empty-state-title">Fila vazia</b>
        <p class="empty-state-text">Cole um link acima e aperte + Fila para enfileirar o próximo vídeo.</p>
      </div>`);
      restoreYtQueueFocus(); // fila esvaziou: campo do link
      return;
    }
  if (!setInnerHtmlIfChanged(wrap, queue.map((item, i) => `
    <div class="queue-item">
      <img src="https://i.ytimg.com/vi/${escapeHtml(item.video_id)}/mqdefault.jpg" alt="" width="64" height="36" loading="lazy" decoding="async" referrerpolicy="no-referrer" data-img-remove="1">
      <div class="q-info"><b title="${escapeHtml(ytItemLabel(item))}">${i + 1}. ${escapeHtml(ytItemLabel(item))}</b>
      <small title="por ${escapeHtml(item.added_by)}">por ${escapeHtml(item.added_by)}</small></div>
      <button data-yt-remove="${escapeHtml(item.id)}" title="Remover da fila" aria-label="Remover da fila: ${escapeHtml(ytItemLabel(item) || "vídeo")}" ${yt.actionLocked ? "disabled" : ""}>✕</button>
    </div>`).join(""))) {
    restoreYtQueueFocus(); // fila igual: mesmo ✕, se a trava derrubou
    return;
  }
  wrap.querySelectorAll("[data-yt-remove]").forEach((btn) =>
    btn.addEventListener("click", () => {
      if (!lockYtActions()) return;
      if (!send({ event: "yt_remove", item_id: btn.dataset.ytRemove }))
        unlockYtActions();
    }));
  restoreYtQueueFocus(); // item 11: vizinho do removido
}

function ytSubmit(kind) {
  const url = $("yt-url").value.trim();
  const plan = ytSubmitPlan({ url, authed: state.authed,
    connected: !!(state.ws && state.ws.readyState === WebSocket.OPEN),
    now: Date.now(), lastUrl: yt.lastSubmitUrl, lastAt: yt.lastSubmitAt });
  if (!plan.ok) {
    // item 62: link NÃO se perde — campo só limpa após enviar
    if (plan.reason === "empty") toast("Cole um link do YouTube primeiro.");
    else if (plan.reason === "not-authed")
      toast("Você ainda não entrou — o link ficou no campo.");
    else if (plan.reason === "offline")
      toast("Sem conexão com o servidor — o link ficou no campo. " +
        "Envie de novo quando reconectar.", 6000);
    else if (plan.reason === "duplicate")
      toast("Esse link já foi enviado agora há pouco — clique duplo ignorado.");
    return;
  }
  if (!send({ event: kind === "now" ? "yt_play_now" : "yt_enqueue", url })) {
    toast("Sem conexão com o servidor — o link ficou no campo. " +
      "Envie de novo quando reconectar.", 6000);
    return;
  }
  yt.lastSubmitUrl = url;
  yt.lastSubmitAt = Date.now();
  yt.pendingSubmit = { url, at: yt.lastSubmitAt };
  $("yt-url").value = ""; // só agora: enviou de verdade (62)
  layout.ytPanelOpen = true;
  layout.ytWatching = true;
  layout.focusedKey = "yt";
  updateLayout();
  loadYtApi(true); // gesto da pessoa: API pode tentar de novo (62)
}

// ---------------------------------------------------------------------------
// Configurações (modal)
// ---------------------------------------------------------------------------
let capturingShortcut = null; // "ptt" | "mute" | "deafen" | null
const SHORTCUTS = {
  ptt:    { codeKey: "pttCode",    labelKey: "pttLabel",    btnId: "set-ptt-key",    name: "apertar para falar" },
  mute:   { codeKey: "muteCode",   labelKey: "muteLabel",   btnId: "set-mute-key",   name: "mutar/desmutar" },
  deafen: { codeKey: "deafenCode", labelKey: "deafenLabel", btnId: "set-deafen-key", name: "ensurdecer/desensurdecer" },
};
function refreshShortcutButtons() {
  for (const [kind, meta] of Object.entries(SHORTCUTS)) {
    const btn = $(meta.btnId);
    if (!btn) continue;
    btn.classList.remove("capturing");
    btn.textContent = shortcutButtonLabel(kind, settings[meta.labelKey]);
  }
}
function startShortcutCapture(kind) {
  capturingShortcut = kind;
  const btn = $(SHORTCUTS[kind].btnId);
  btn.textContent = shortcutCaptureLabel(kind);
  btn.classList.add("capturing");
  btn.blur();
}
function finishShortcutCapture() {
  capturingShortcut = null;
  refreshShortcutButtons();
}
// Salva o atalho se não repetir outro; em conflito avisa e NÃO salva.
function assignShortcut(kind, code, label) {
  const others = {};
  for (const [k, meta] of Object.entries(SHORTCUTS)) {
    if (k !== kind) others[meta.name] = settings[meta.codeKey];
  }
  const conflict = shortcutConflict(code, others);
  if (conflict) {
    toast(`Esse atalho já está em uso para "${conflict}". Escolha outro — não salvei nada.`, 6000);
    return false;
  }
  settings[SHORTCUTS[kind].codeKey] = code;
  settings[SHORTCUTS[kind].labelKey] = label;
  saveSettings();
  syncGlobalShortcuts();
  return true;
}
let testMicStream = null, testCamStream = null, testMeterTimer = null;
let micTest = null; // teste de microfone com retorno (loopback local)
let micTestStarting = false, micTestGen = 0;
let testCamStarting = false, testCamGen = 0;

// Headset no meio da chamada: atualiza as listas e reaplica o
// dispositivo escolhido sem sair da sala. Se o em uso sumiu, cai
// para o padrão; se o escolhido voltou, volta para ele.
let deviceChangeTimer = null;
let deviceChangeRunning = false, deviceChangeQueued = false;
let deviceLabelsKnown = false; // algum rótulo já visível (permissão dada)
let deviceLabelsDenied = false; // negou: não insiste a cada aba (39)
let deviceLabelsRequesting = null;
// Item 39: nomes dos dispositivos só com permissão — pedida apenas
// ao entrar na aba Voz e vídeo ou ao testar mic/câmera. Abrir as
// configurações/trocar tema enumera sem permissão (sem LED/prompt).
async function ensureDeviceLabels() {
  if (deviceLabelsRequesting) return deviceLabelsRequesting;
  deviceLabelsRequesting = (async () => {
    await populateDevices(true);
    const plan = deviceLabelsPlan(
      { labelsKnown: deviceLabelsKnown, denied: deviceLabelsDenied });
    if (plan !== "request") return;
    if (!$("settings-modal") || $("settings-modal").classList.contains("hidden")) return; // fechou no meio
    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) return;
    // pós-2.31.1 (14): rótulos pedem SÓ o microfone — pedir
    // câmera junto acendia o LED/prompt de vídeo de quem só
    // abriu a aba de dispositivos. Nome da câmera aparece
    // quando ela for testada/ligada de verdade.
    try {
      const tmp = await navigator.mediaDevices
        .getUserMedia({ audio: true });
      tmp.getTracks().forEach((t) => t.stop());
    } catch { deviceLabelsDenied = true; return; }
    await populateDevices(true); // agora com nomes
  })();
  try { return await deviceLabelsRequesting; }
  finally { deviceLabelsRequesting = null; }
}
async function onDeviceChange() {
  // devicechange repetido/rajada: serializa e roda no máx. +1 vez
  if (deviceChangeRunning) { deviceChangeQueued = true; return; }
  deviceChangeRunning = true;
  try {
    let devices = [];
    try { devices = await navigator.mediaDevices.enumerateDevices(); }
    catch { return; }
    const idsOf = (kind) => devices
      .filter((d) => d.kind === kind).map((d) => d.deviceId);
    const settingsOpen = !!$("settings-modal") &&
      !$("settings-modal").classList.contains("hidden");
    await populateDevices(settingsOpen); // mantém seleção não salva da tela
    // saída de áudio: escolhida voltou/sumiu => reaplica em tudo
    // (saída não captura nada; cair p/ padrão aqui é o comportamento)
    applySpeakerEverywhere();
    if (!voice.channelId) return;
    // microfone (74): sumiu = desliga e avisa, NÃO abre o padrão;
    // escolhido voltou com outro em uso = troca p/ o escolhido
    if (voice.micRawStream) {
      const track = voice.micRawStream.getAudioTracks()[0];
      const currentId = track && track.getSettings
        ? track.getSettings().deviceId : "";
      const plan = deviceGonePlan({ currentId, chosenId: settings.micId,
        deviceIds: idsOf("audioinput") });
      if (plan === "turn-off") handleMicLost();
      else if (plan === "switch-chosen" && await reacquireMicAndReplace())
        toast("🎧 Seu microfone escolhido voltou — troquei para ele sem sair da sala.", 5000);
    } else if (voice.micLost && !voice.micLostNotified && settings.micId &&
        idsOf("audioinput").includes(settings.micId)) {
      // voltou, mas quem religa é a pessoa (74): só avisa, uma vez
      voice.micLostNotified = true;
      toast("🎧 Seu microfone escolhido voltou — clique no microfone para religar.", 6000);
    }
    // câmera (74): mesma regra
    if (voice.camStream) {
      const track = voice.camStream.getVideoTracks()[0];
      const currentId = track && track.getSettings
        ? track.getSettings().deviceId : "";
      const plan = deviceGonePlan({ currentId, chosenId: settings.cameraId,
        deviceIds: idsOf("videoinput") });
      if (plan === "turn-off") handleCameraLost();
      else if (plan === "switch-chosen" && await replaceCameraTrack())
        toast("📹 Sua câmera escolhida voltou — troquei para ela sem sair da sala.", 5000);
    }
  } finally {
    deviceChangeRunning = false;
    if (deviceChangeQueued) {
      deviceChangeQueued = false;
      onDeviceChange().catch(() => {});
    }
  }
}
if (navigator.mediaDevices && navigator.mediaDevices.addEventListener) {
  navigator.mediaDevices.addEventListener("devicechange", () => {
    clearTimeout(deviceChangeTimer); // plug/unplug dispara rajada
    deviceChangeTimer = setTimeout(() => onDeviceChange().catch(() => {}), 350);
  });
}

// Enumera SEM pedir permissão (39): rótulos podem vir vazios e o
// aparelho escolhido pode não aparecer — deviceOptionsPlan preserva
// a escolha como opção, p/ salvar outra coisa não apagá-la.
// Auditoria pós-2.32.0 (36): chamadas concorrentes (abrir
// configurações + rótulos + devicechange) resolviam fora de ordem
// e a resposta velha sobrescrevia seleção/status mais novos.
// Serializa: cada uma enumera na sua vez, a última a pedir é a
// última a aplicar, com a lista mais fresca.
let populateDevicesChain = Promise.resolve();
function populateDevices(keepDomSelection = false) {
  const run = () => populateDevicesNow(keepDomSelection);
  const result = populateDevicesChain.then(run, run);
  populateDevicesChain = result.catch(() => {});
  return result;
}
async function populateDevicesNow(keepDomSelection = false) {
  // (36) seleção que a pessoa trocar DURANTE a enumeração vence a
  // salva — a resposta assíncrona não volta o campo p/ trás
  const selectionAtStart = {};
  for (const id of ["set-mic-id", "set-speaker-id", "set-camera-id"])
    selectionAtStart[id] = $(id) ? $(id).value : null;
  let devices = [];
  try { devices = await navigator.mediaDevices.enumerateDevices(); } catch {}
  if (devices.some((d) => d.label)) deviceLabelsKnown = true;
  const fill = (selectId, kind, current, fallbackLabel) => {
    const sel = $(selectId);
    if (!sel) // configurações ainda no template (pós-2.23.0 item 15)
      return devices.filter((d) => d.kind === kind && d.deviceId);
    const userChanged = selectionAtStart[selectId] !== null &&
      sel.value !== selectionAtStart[selectId];
    const wanted = (keepDomSelection || userChanged) && sel.value
      ? sel.value : (current || "");
    const options = deviceOptionsPlan(devices, kind, wanted, fallbackLabel);
    sel.innerHTML = options.map((o) =>
      `<option value="${escapeHtml(o.value)}">${escapeHtml(o.label)}</option>`
    ).join("");
    sel.value = wanted;
    if (sel.value !== wanted) sel.value = "";
    return devices.filter((d) => d.kind === kind && d.deviceId);
  };
  fill("set-mic-id", "audioinput", settings.micId, "Microfone padrão");
  const outputs = fill("set-speaker-id", "audiooutput", settings.speakerId, "Saída padrão");
  fill("set-camera-id", "videoinput", settings.cameraId, "Câmera padrão");
  // saída escolhida sumiu? usa a padrão até ela voltar (sem apagar a escolha)
  if (settings.speakerId && outputs.length &&
      !outputs.some((d) => d.deviceId === settings.speakerId))
    state.effectiveSpeakerId = "";
  else if (settings.speakerId) state.effectiveSpeakerId = settings.speakerId;
  else state.effectiveSpeakerId = "";
  const sinkSupported = typeof HTMLMediaElement !== "undefined" &&
    typeof HTMLMediaElement.prototype.setSinkId === "function";
  $("speaker-unsupported")?.classList.toggle("hidden", sinkSupported);
  if ($("set-speaker-id")) $("set-speaker-id").disabled = !sinkSupported;
}

// Configuracoes organizadas igual ao Discord: menu lateral de
// categorias a esquerda, conteudo a direita. Monta uma vez a partir
// dos <h4> existentes, sem mexer nos campos nem nos ids.
let settingsNavPronta = false;
let preencherSobreGen = 0; // (36) resposta velha não sobrescreve
async function preencherSobre() {
  const gen = ++preencherSobreGen;
  const appEl = document.getElementById("about-app-version");
  const srvEl = document.getElementById("about-server-version");
  if (appEl) {
    try {
      const v = window.__TAURI__ && window.__TAURI__.app
        ? await window.__TAURI__.app.getVersion() : null;
      if (gen !== preencherSobreGen) return;
      appEl.textContent = v ? "v" + v : "navegador (sem aplicativo)";
    } catch {
      if (gen === preencherSobreGen)
        appEl.textContent = "não consegui ler";
    }
  }
  if (srvEl) {
    try {
      const { data: j } = await fetchJsonComPrazo(
        "/api/health", { cache: "no-store" }, "health");
      if (gen !== preencherSobreGen) return;
      srvEl.textContent = j.version ? "v" + j.version : "desconhecida";
    } catch {
      if (gen === preencherSobreGen)
        srvEl.textContent = "não consegui ler";
    }
  }
}


// Pílula "Mais opções abaixo" (2.9.1): aparece enquanto a área de
// conteúdo tiver coisa escondida embaixo e some ao chegar no fim.
// Clicar desce quase uma tela. Usada nas Configurações e no admin.
function attachScrollHint(scroller, host) {
  if (!scroller || !host) return () => {};
  if (host._scrollHintUpdate) return host._scrollHintUpdate;
  host.classList.add("scroll-host");
  const hint = document.createElement("button");
  hint.type = "button";
  hint.className = "scroll-more-hint";
  hint.setAttribute("aria-label", "Rolar para ver mais opções");
  hint.innerHTML = '<span class="chev" aria-hidden="true">⌄</span> Mais opções abaixo';
  host.appendChild(hint);
  let queued = false;
  const update = () => {
    queued = false;
    const rest = scroller.scrollHeight - scroller.clientHeight - scroller.scrollTop;
    // 2.20.0 (57): display:none real (lista do celular) também
    // tira do Tab/leitor; foco nunca fica no hint invisível
    const plan = scrollHintPlan({
      rest,
      displayNone: getComputedStyle(hint).display === "none",
      focused: document.activeElement === hint,
    });
    host.classList.toggle("has-more", plan.visible);
    hint.tabIndex = plan.tabIndex;
    hint.setAttribute("aria-hidden", plan.ariaHidden ? "true" : "false");
    if (plan.moveFocus) {
      const target = scroller.querySelector(
        "button, [href], input, select, textarea, [tabindex='0']");
      if (target) target.focus();
      else if (scroller.tabIndex >= 0) scroller.focus();
      else hint.blur();
    }
  };
  const queue = () => { if (!queued) { queued = true; requestAnimationFrame(update); } };
  hint.addEventListener("click", () => {
    const reduce = document.body.classList.contains("reduce-motion") ||
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    scroller.scrollBy({ top: Math.max(240, scroller.clientHeight * 0.75),
      behavior: reduce ? "auto" : "smooth" });
  });
  scroller.addEventListener("scroll", queue, { passive: true });
  window.addEventListener("resize", queue);
  if (window.ResizeObserver) {
    const ro = new ResizeObserver(queue);
    ro.observe(scroller);
    [...scroller.children].forEach((el) => ro.observe(el));
  }
  // pos-2.22.0 (13): sem MutationObserver na subarvore — o
  // ResizeObserver acima ja avisa quando o conteudo muda de altura
  queue();
  host._scrollHintUpdate = queue;
  return queue;
}
let updateSettingsScrollHint = () => {};
let updateAdminScrollHint = () => {};

// Configurações no celular (2.10.0 item 11): lista em tela cheia ->
// página da opção com voltar, igual Discord. No desktop nada muda:
// menu lateral + conteúdo, aplicar-na-hora e interruptores intactos.
// A página aberta é só estado de exibição — os campos são os mesmos,
// então voltar não perde nada digitado nem desfaz o que aplicou.
let settingsMobilePage = null; // rótulo da página aberta no celular
function syncSettingsMobile() {
  const modal = $("settings-modal");
  if (!modal) return;
  const view = settingsMobileView(isMobileWidth() ? 760 : 761,
    !!settingsMobilePage);
  modal.classList.toggle("settings-mobile-list", view === "list");
  modal.classList.toggle("settings-mobile-page", view === "page");
  const back = $("settings-back");
  if (back) back.classList.toggle("hidden", view !== "page");
  const title = $("settings-title");
  if (title) title.textContent = view === "page" && settingsMobilePage
    ? settingsMobilePage : "Configurações";
  requestAnimationFrame(() => updateSettingsScrollHint());
}
function resetSettingsMobilePage() {
  settingsMobilePage = null;
  syncSettingsMobile();
  refreshSettingsMobileProfile();
}
function settingsMobileBack() {
  settingsMobilePage = null;
  syncSettingsMobile();
  const active = document.querySelector(".settings-nav-item.active");
  if (active && isMobileWidth()) active.focus();
}
// Cabeçalho da lista no celular: avatar + apelido + estado (prévia).
function refreshSettingsMobileProfile() {
  const box = $("settings-mobile-profile");
  if (!box) return;
  const prof = state.profile || {};
  const name = state.name || settings.nick || "Convidado";
  const status = voice.channelId
    ? "● Na voz" + ($("vs-channel").textContent ? " — " + $("vs-channel").textContent : "")
    : "● " + statusLabel(prof.status || "online");
  const statusClass = voice.channelId ? "online"
    : (prof.status || "online");
  box.innerHTML =
    `<span class="settings-mobile-avatar">${safeMediaUrl(prof.avatar, "image")
      ? `<img src="${escapeHtml(safeMediaUrl(prof.avatar, "image"))}" alt="" decoding="async" loading="lazy" referrerpolicy="no-referrer" data-avatar-initial="${escapeHtml(avatarInitial(name))}">`
      : escapeHtml(avatarInitial(name))}</span>
     <span class="settings-mobile-who"><b>${escapeHtml(name)}</b><small class="status-${escapeHtml(statusClass)}">${escapeHtml(status)}</small></span>`;
}

function montarNavConfiguracoes() {
  if (settingsNavPronta) return;
  const scroll = document.querySelector("#settings-modal .settings-scroll");
  if (!scroll) return; // 2.18.0 (44): sem marcar pronta, tenta na proxima
  if (scroll.querySelector(":scope > .settings-layout")) {
    settingsNavPronta = true; // ja montada (ex.: montagem anterior)
    return;
  }
  const originalChildren = [...scroll.children];
  try {
    montarNavConfiguracoesInner(scroll);
    settingsNavPronta = true; // so depois de montar de verdade (44)
  } catch (e) {
    // falhou no meio: devolve os campos p/ a lista simples (usavel)
    // e a proxima abertura tenta montar de novo, sem recarregar
    try { scroll.replaceChildren(...originalChildren); } catch {}
    reportClientError("montar a navegação das Configurações", e);
  }
}
function montarNavConfiguracoesInner(scroll) {
  const categorias = [
    ["Meu perfil", ["Meu perfil"], "user", "apelido, foto, bio, atividade"],
    ["Aparência", ["Tema"], "palette", "tema, fonte e densidade"],
    ["Voz e vídeo", ["Dispositivos", "Processamento de voz", "Modo de entrada", "Qualidade de voz", "Tela compartilhada"], "vol", "microfone, câmera, atalho"],
    ["Sons", ["Sons"], "bell", "sons do app e ducking"],
    ["Soundboard", ["Soundboard"], "sliders", "ouvir e volume dos sons"],
    ["Atalhos", ["Atalhos"], "keyboard", "mutar e ensurdecer"],
    ["Dono do servidor", ["👑 Dono do servidor"], "crown", "senha de dono e banidos"],
    ["Outros", ["Outros"], "gear", "notificações e presença"],
    ["Sobre", [], "info", "versão do FST"],
  ];
  const secoes = new Map();
  let atual = null;
  [...scroll.children].forEach((el) => {
    if (el.tagName === "H4") { atual = el.textContent.trim(); secoes.set(atual, []); }
    if (atual) secoes.get(atual).push(el);
  });
  const layout = document.createElement("div");
  layout.className = "settings-layout";
  const nav = document.createElement("nav");
  nav.className = "settings-nav";
  nav.setAttribute("role", "tablist"); // Etapa A (68)
  nav.setAttribute("aria-label", "Seções das configurações");
  const conteudo = document.createElement("div");
  conteudo.className = "settings-content";
  const paineis = [];
  const perfilMobile = document.createElement("div");
  perfilMobile.id = "settings-mobile-profile";
  perfilMobile.className = "settings-mobile-profile";
  // Auditoria pós-2.32.0 (18): perfil FORA da tablist (era filho
  // com role=presentation: texto sumia do leitor e a tablist tinha
  // filho que não é aba). Entra como irmão, antes da lista — o
  // layout.append abaixo monta perfil → nav → conteúdo.
  categorias.forEach(([rotulo, titulos, icone, resumo], i) => {
    const painel = document.createElement("section");
    painel.className = "settings-pane" + (i === 0 ? "" : " hidden");
    painel.id = "settings-pane-" + i;
    painel.tabIndex = 0;
    painel.setAttribute("role", "tabpanel"); // Etapa A (68)
    painel.setAttribute("aria-labelledby", "settings-tab-" + i);
    const titulo = document.createElement("h3");
    titulo.className = "settings-pane-title";
    titulo.textContent = rotulo;
    painel.appendChild(titulo);
    titulos.forEach((t2) => (secoes.get(t2) || []).forEach((el) => painel.appendChild(el)));
    // aba de uma seção só: o <h4> repetiria o título da aba (2.9.1)
    if (titulos.length === 1) {
      const h4 = painel.querySelector(":scope > h4");
      if (h4) h4.classList.add("hidden");
    }
    if (rotulo.includes("Sobre")) {
      const div = document.createElement("div");
      div.innerHTML = `
        <div style="text-align:center;padding:10px 0 18px">
          <img src="logo.png" alt="FST" id="about-server-logo" style="width:96px;height:96px;border-radius:50%">
          <div style="font-size:22px;font-weight:800;margin-top:10px" id="about-server-name">FST</div>
          <div class="set-sub" id="about-server-subtitle">Fracos e sem talento — Discord caseiro</div>
        </div>
        <p class="set-label">Versão do aplicativo: <b id="about-app-version">…</b></p>
        <p class="set-label">Versão do servidor: <b id="about-server-version">…</b></p>
        <p class="set-sub">O aplicativo se atualiza sozinho ao abrir e a cada
        30 minutos. As novidades de cada versão ficam nas releases do GitHub.</p>
        <div class="set-test">
          <button class="btn-small" id="about-check-update">Verificar atualização</button>
          <a class="btn-small" style="text-decoration:none" target="_blank" rel="noopener"
             href="https://github.com/rafaelfelippepc-star/fst-discord/releases">Ver versões no GitHub</a>
        </div>
        <p class="set-sub" id="about-update-status"></p>`;
      painel.appendChild(div);
      const checkBtn = div.querySelector("#about-check-update");
      checkBtn.addEventListener("click", async () => {
        if (checkBtn.disabled) return; // já verificando: não empilha janela
        const st = div.querySelector("#about-update-status");
        const inv = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
        if (!inv) { st.textContent = "Você está no navegador: a página já é sempre a mais nova do servidor."; return; }
        checkBtn.disabled = true;
        st.textContent = "Verificando…";
        try {
          // o comando só responde quando a verificação/diálogo termina;
          // false = já havia uma aberta (clique repetido é ignorado)
          const started = await inv("verificar_atualizacao_agora");
          st.textContent = started === false
            ? "Já tem uma verificação aberta — feche o aviso para verificar de novo." : "";
        } catch (e) { st.textContent = "Não consegui verificar agora: " + e; }
        finally { checkBtn.disabled = false; }
      });
    }
    conteudo.appendChild(painel);
    paineis.push(painel);
    if (rotulo.includes("Sobre")) applyServerIdentity();
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "settings-nav-item" + (i === 0 ? " active" : "");
    btn.dataset.settingsTab = rotulo;
    btn.id = "settings-tab-" + i;
    btn.tabIndex = i === 0 ? 0 : -1;
    btn.setAttribute("role", "tab"); // Etapa A (68)
    btn.setAttribute("aria-controls", "settings-pane-" + i);
    btn.setAttribute("aria-selected", i === 0 ? "true" : "false");
    // desktop mostra só o rótulo; a lista do celular mostra ícone,
    // resumo e setinha (prévia item 11) — CSS decide
    btn.innerHTML = `<span class="settings-nav-icon">${icon(icone || "gear")}</span>` +
      `<span class="settings-nav-label">${escapeHtml(rotulo)}` +
      `<small class="settings-nav-sub">${escapeHtml(resumo || "")}</small></span>` +
      `<span class="settings-nav-chev">${icon("chevR", "ic-inline")}</span>`;
    btn.addEventListener("click", () => {
      paineis.forEach((x) => x.classList.add("hidden"));
      painel.classList.remove("hidden");
      nav.querySelectorAll(".settings-nav-item").forEach((x) => {
        x.classList.remove("active");
        x.setAttribute("aria-selected", "false");
      });
      btn.classList.add("active");
      btn.setAttribute("aria-selected", "true");
      syncTablist(nav, ".settings-nav-item");
      conteudo.scrollTop = 0;
      settingsMobilePage = rotulo; // celular: lista -> página
      syncSettingsMobile();
      requestAnimationFrame(() => updateSettingsScrollHint());
      if (rotulo.includes("Dono")) requestOwnerAdmin(); // banidos/registro frescos
      if (rotulo.includes("Sobre")) preencherSobre();
      // item 39: permissão/nomes de dispositivo só nesta aba
      if (settingsTabNeedsDevices(rotulo))
        ensureDeviceLabels().catch(() => {});
    });
    nav.appendChild(btn);
  });
  layout.append(perfilMobile, nav, conteudo);
  scroll.replaceChildren(layout);
  // 2.20.0 (54): setas andam; no celular só movem o foco na lista
  // (Enter abre a página), no desktop ativam a aba.
  wireTablist(nav, ".settings-nav-item", (tab) => {
    if (!isMobileWidth()) tab.click();
  });
  updateSettingsScrollHint = attachScrollHint(conteudo, layout);
}

async function openSettings() {
  if (!ensureLazyModal("settings")) return; // pós-2.23.0 (15)
  closeDrawerForOverlay("modal"); // engrenagem dentro da gaveta (item 1)
  montarNavConfiguracoes();
  resetSettingsMobilePage(); // celular: abre na lista (item 11)
  // item 39: abrir NÃO pede câmera/microfone (nem espera permissão
  // p/ mostrar a tela); nomes de dispositivo só na aba Voz e vídeo
  // ou ao testar. A enumeração sem permissão roda depois de abrir.
  $("set-input-vol").value = settings.inputVol;
  $("set-input-vol-label").textContent = settings.inputVol + "%";
  $("set-output-vol").value = settings.outputVol;
  $("set-output-vol-label").textContent = settings.outputVol + "%";
  $("set-echo").checked = settings.echo;
  $("set-noise").checked = settings.noise;
  $("set-noise-strong").checked = !!settings.noiseStrong;
  $("set-agc").checked = settings.agc;
  $("set-game-presence").checked = !!settings.gamePresence;
  $("set-game-extra").value = settings.gameExtra || "";
  refreshPushStatus();
  $("set-mode-vad").checked = settings.mode === "vad";
  $("set-mode-ptt").checked = settings.mode === "ptt";
  $("set-vad").value = settings.vadSensitivity;
  $("set-vad-label").textContent = settings.vadSensitivity + "%";
  refreshShortcutButtons();
  $("set-sounds").checked = settings.soundsEnabled;
  $("set-ducking").checked = settings.duckingEnabled;
  $("set-ducking-intensity").value = settings.duckingIntensity;
  $("set-ducking-intensity-label").textContent = settings.duckingIntensity + "%";
  $("set-sounds-vol").value = settings.soundsVolume;
  $("set-sounds-vol-label").textContent = settings.soundsVolume + "%";
  $("set-ptt-delay").value = settings.pttDelayMs;
  $("set-ptt-delay-label").textContent = settings.pttDelayMs + " ms";
  $("set-screen-quality").value = normalizeScreenQuality(settings.screenQuality);
  $("set-nick").value = state.name || settings.nick;
  $("set-notif").checked = settings.notifications;
  const prof = state.profile || { status: "online", activity: "" };
  $("set-status").value = prof.status || "online";
  $("set-activity").value = prof.activity || "";
  $("set-bio").value = prof.bio || "";
  refreshAvatarPreview();
  refreshBannerPreview();
  $("set-screen-preview").checked = settings.screenPreview !== false;
  $("set-font-size").value = clamp(Number(settings.fontSize) || 15, 12, 20);
  $("set-font-size-label").textContent = $("set-font-size").value + "px";
  $("set-density").value = settings.density === "compacta" ? "compacta" : "confortavel";
  $("set-reduce-motion").checked = !!settings.reduceMotion;
  $("set-voice-bitrate").value = String(settings.voiceBitrateKbps);
  $("set-voice-stereo").checked = settings.voiceStereo;
  $("set-screen-stereo").checked = settings.screenAudioStereo;
  $("set-screen-audio-bitrate").value = String(settings.screenAudioBitrateKbps);
  $("set-soundboard").checked = settings.soundboardEnabled;
  $("set-soundboard-vol").value = settings.soundboardVolume;
  $("set-soundboard-vol-label").textContent = settings.soundboardVolume + "%";
  $("set-dono-senha").value = "";
  $("set-pin-current").value = "";
  $("set-pin-new").value = "";
  updatePinSettingsUi();
  updateOwnerSettingsUi();
  if (state.isOwner) requestOwnerAdmin();
  updateSettingsModeRows();
  renderThemePicker();
  refreshSettingsMobileProfile();
  syncSettingsMobile();
  syncRangeValueTexts(); // auditoria (33): valuetext dos sliders
  $("settings-modal").classList.remove("hidden"); // abre primeiro (39)
  populateDevices().catch(() => {}); // sem permissão: não acende nada
}
function updateSettingsModeRows() {
  const ptt = $("set-mode-ptt").checked;
  $("set-ptt-row").classList.toggle("hidden", !ptt);
  $("set-vad-row").classList.toggle("hidden", ptt);
}
function closeSettings() {
  // Item 2: fechar (✕/Esc/fora) com "Outros jogos" ainda focado não
  // disparou o change — grava aqui em vez de reverter em silêncio
  // na próxima abertura. Só com o modal aberto: campo de modal já
  // fechado/instanciado tarde não ressuscita valor velho.
  const modal = $("settings-modal");
  const extra = $("set-game-extra");
  if (modal && !modal.classList.contains("hidden") && extra) {
    const value = cutText(extra.value, 600);
    if (value !== (settings.gameExtra || "")) {
      settings.gameExtra = value;
      saveSettings();
      syncGamePresenceToApp();
      toast("🎮 Outros jogos salvos.");
    }
  }
  modal?.classList.add("hidden");
  stopTestStreams();
  capturingShortcut = null;
  refreshShortcutButtons();
}
function stopMicTest() {
  micTestGen++; // abertura em andamento é invalidada
  if (!micTest) return;
  const test = micTest;
  micTest = null;
  clearInterval(test.timer);
  try { test.source.disconnect(); } catch {}
  if (test.analyser) { try { test.analyser.disconnect(); } catch {} }
  destroyRnnoiseNode(test.denoiseNode);
  try { test.gain.disconnect(); } catch {}
  if (test.audioEl) { test.audioEl.pause(); test.audioEl.srcObject = null; }
  if (test.stream) test.stream.getTracks().forEach((tr) => tr.stop());
  if (testMicStream === test.stream) testMicStream = null;
  if (test.ownCtx) test.ctx.close().catch(() => {});
  const btn = $("set-test-mic");
  if (btn) btn.textContent = "🎙️ Testar microfone (ouvir minha voz)";
  const fill = $("mic-meter-fill");
  if (fill) fill.style.width = "0%";
  const status = $("mic-test-status");
  if (status) status.textContent = "Teste parado. O teste toca sua voz de volta no alto-falante escolhido, com o processamento atual (eco/ruído/AGC) — só para você, sem enviar para ninguém. 🎧 Use fone: sem fone, o microfone ouve a caixa de som e dá eco/apito.";
}
// Teste de microfone com retorno: captura o mic escolhido na tela (mesmo
// sem salvar) com o processamento atual e toca de volta no alto-falante
// escolhido, com medidor ao vivo. Stream separado: não derruba a
// chamada em andamento; se o navegador recusar o segundo acesso ao mic
// durante a chamada, avisa e não testa.
async function toggleMicTest() {
  if (micTest) { stopMicTest(); return; }
  if (micTestStarting) return; // clique duplo não abre dois testes
  micTestStarting = true;
  const gen = ++micTestGen;
  try {
    await startMicTest(gen);
  } finally {
    micTestStarting = false;
  }
}
async function startMicTest(gen) {
  if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
    toast("Este navegador/contexto não permite microfone. Use localhost ou HTTPS.", 7000);
    return;
  }
  const strongOn = $("set-noise-strong").checked && !settings.voiceStereo;
  const audio = {
    echoCancellation: $("set-echo").checked,
    noiseSuppression: $("set-noise").checked && !strongOn,
    autoGainControl: $("set-agc").checked,
  };
  if (settings.voiceStereo) audio.channelCount = { ideal: 2 };
  const micId = $("set-mic-id").value;
  if (micId) audio.deviceId = { ideal: micId };
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({ audio, video: false });
  } catch (e) {
    toast(voice.channelId
      ? "Não consegui abrir um segundo acesso ao microfone durante a chamada (" + e.name + ") — teste fora da sala de voz para não atrapalhar a chamada."
      : "Sem acesso ao microfone (" + e.name + "). Libere o microfone nas permissões do navegador.", 7000);
    return;
  }
  if (gen !== micTestGen) { // fechou as configurações no meio
    stream.getTracks().forEach((t) => t.stop());
    return;
  }
  const ownCtx = !voice.audioCtx;
  let ctx = voice.audioCtx;
  if (!ctx) {
    try { ctx = new (window.AudioContext || window.webkitAudioContext)({ sampleRate: 48000 }); }
    catch { ctx = new (window.AudioContext || window.webkitAudioContext)(); }
  }
  if (ctx.state === "suspended") ctx.resume().catch(() => {});
  const source = ctx.createMediaStreamSource(stream);
  const analyser = ctx.createAnalyser();
  analyser.fftSize = 512;
  const gain = ctx.createGain();
  gain.gain.value = Number($("set-input-vol").value || 100) / 100;
  const dest = ctx.createMediaStreamDestination();
  source.connect(gain);
  gain.connect(analyser);
  gain.connect(dest);
  if (strongOn) {
    const noiseOn = $("set-noise").checked;
    insertRnnoise(ctx, source, gain,
      () => !!(micTest && micTest.source === source),
      0, () => reapplyCommonNoiseSuppression(
        stream.getAudioTracks()[0], noiseOn));
  }
  const audioEl = new Audio();
  audioEl.srcObject = dest.stream;
  audioEl.volume = clamp(Number($("set-output-vol").value || 100) / 100, 0, 1);
  micTest = { stream, ctx, ownCtx, source, gain, analyser, audioEl, timer: null };
  testMicStream = stream; // stopTestStreams também enxerga
  const testTrack = stream.getAudioTracks()[0];
  if (testTrack) testTrack.onended = () => { // mic de teste sumiu (74)
    if (micTest && micTest.stream === stream) {
      stopMicTest();
      toast("🎙️ O microfone de teste sumiu — teste encerrado.", 6000);
    }
  };
  populateDevices(true).catch(() => {}); // permissão dada: nomes aparecem (39)
  const speakerId = $("set-speaker-id").value;
  if (typeof audioEl.setSinkId === "function") {
    try { await audioEl.setSinkId(speakerId || ""); } catch {}
  }
  try { await audioEl.play(); } catch {}
  if (gen !== micTestGen) { // fechou no meio: stopMicTest já limpou
    if (micTest && micTest.stream === stream) stopMicTest();
    return;
  }
  const meterData = new Uint8Array(analyser.fftSize); // 2.20.0 (64)
  const timer = setInterval(() => {
    analyser.getByteTimeDomainData(meterData);
    const fill = $("mic-meter-fill");
    if (fill) fill.style.width =
      clamp(speakingRms(meterData, 4) * 400, 0, 100) + "%";
  }, 60);
  micTest.timer = timer;
  $("set-test-mic").textContent = "⏹ Parar teste de microfone";
  $("mic-test-status").textContent =
    "🔴 Testando: fale e ouça sua voz de volta (só você ouve; nada é enviado para a sala). 🎧 Use fone para não dar eco/apito. Clique em Parar, feche as configurações ou troque de dispositivo para encerrar.";
}
function stopTestStreams() {
  testCamGen++; // abertura da câmera de teste em andamento é invalidada
  stopMicTest();
  if (testMicStream) { testMicStream.getTracks().forEach((t) => t.stop()); testMicStream = null; }
  if (testCamStream) { testCamStream.getTracks().forEach((t) => t.stop()); testCamStream = null; }
  clearInterval(testMeterTimer); testMeterTimer = null;
  if ($("cam-preview")) {
    $("cam-preview").style.display = "none";
    $("cam-preview").srcObject = null;
  }
  if ($("mic-meter-fill")) $("mic-meter-fill").style.width = "0%";
}

let settingsAppliedTimer = null;
function showSettingsApplied() {
  let pill = $("settings-applied");
  if (!pill) return;
  // 2.17.0 (item 30): a pílula mora no layout sempre (visibility,
  // não display) — aparecer não empurra título/✕ nem estoura o
  // cabeçalho no celular
  pill.classList.remove("hidden");
  pill.classList.add("show");
  announce("Configuração aplicada."); // 2.20.0 (56)
  pill.setAttribute("aria-hidden", "false");
  clearTimeout(settingsAppliedTimer);
  settingsAppliedTimer = setTimeout(() => {
    pill.classList.remove("show");
    pill.setAttribute("aria-hidden", "true");
  }, 1600);
}
// pós-2.23.0 (37): slider aplica DURANTE o arrasto (antes só o
// rótulo mudava e o efeito vinha ao soltar, no change). Aplicação
// leve por campo + salvar adiado; o change final continua rodando
// o aplicar completo de sempre.
function applySliderLive(id, rawValue) {
  const value = Number(rawValue);
  if (!Number.isFinite(value)) return false;
  switch (id) {
    case "set-font-size":
      settings.fontSize = clamp(value || 15, 12, 20); applyA11y(); break;
    case "set-input-vol":
      settings.inputVol = value;
      if (voice.inputGain) voice.inputGain.gain.value = value / 100;
      break;
    case "set-output-vol":
      settings.outputVol = value; applyAllVolumes(); break;
    case "set-vad":
      settings.vadSensitivity = value; break; // limiar lê ao vivo
    case "set-ptt-delay":
      settings.pttDelayMs = value; break;
    case "set-sounds-vol":
      settings.soundsVolume = value; break;
    case "set-ducking-intensity":
      settings.duckingIntensity = Math.min(90, Math.max(0, value));
      updateDucking(); break;
    case "set-soundboard-vol":
      settings.soundboardVolume = value; break;
    default:
      return false;
  }
  saveSettingsDebounced();
  return true;
}
async function saveAndApplySettings(opts = {}) {
  // Troca de apelido (item 29): avisa o que fica no apelido velho
  // ANTES de salvar qualquer coisa; cancelar mantém o apelido (o
  // resto das configurações ainda salva) e restaura o campo.
  const instant = opts.instant === true; // mudou, valeu (sem fechar)
  const nickTyped = instant ? state.name : $("set-nick").value.trim();
  let nickChangeOk = true;
  const nickWarning = !instant && state.name
    ? nickChangeWarning(state.name, nickTyped) : "";
  if (nickWarning && !await askConfirm(nickWarning + "\n\nTrocar mesmo assim?", { neutral: true, okLabel: "Trocar mesmo assim" })) {
    nickChangeOk = false;
    $("set-nick").value = state.name;
  }
  const prev = { ...settings };
  // seletor ainda sem opções (enumeração em voo, item 39) não apaga
  // a escolha salva: sem opção nenhuma, mantém o valor anterior
  const selectOrPrev = (id, prevValue) => {
    const sel = $(id);
    return sel && sel.options.length ? sel.value : prevValue;
  };
  settings.micId = selectOrPrev("set-mic-id", prev.micId);
  settings.speakerId = selectOrPrev("set-speaker-id", prev.speakerId);
  settings.cameraId = selectOrPrev("set-camera-id", prev.cameraId);
  settings.inputVol = Number($("set-input-vol").value);
  settings.outputVol = Number($("set-output-vol").value);
  settings.echo = $("set-echo").checked;
  settings.noise = $("set-noise").checked;
  settings.noiseStrong = $("set-noise-strong").checked;
  settings.agc = $("set-agc").checked;
  settings.gamePresence = $("set-game-presence").checked;
  // Etapa B (26): texto livre meio digitado não publica no instant
  // de OUTRO campo. Item 2: o change do próprio campo (sair dele)
  // publica — era o campo que sumia em silêncio ao fechar.
  settings.gameExtra = instant && opts.fromId !== "set-game-extra"
    ? prev.gameExtra
    : cutText($("set-game-extra").value, 600);
  settings.mode = $("set-mode-ptt").checked ? "ptt" : "vad";
  settings.vadSensitivity = Number($("set-vad").value);
  settings.pttDelayMs = Number($("set-ptt-delay").value);
  settings.screenQuality = normalizeScreenQuality($("set-screen-quality").value); // 2.18.0 (41)
  settings.notifications = $("set-notif").checked;
  settings.soundsEnabled = $("set-sounds").checked;
  settings.duckingEnabled = $("set-ducking").checked;
  settings.duckingIntensity =
    Math.min(90, Math.max(0, Number($("set-ducking-intensity").value) || 0));
  settings.soundsVolume = Number($("set-sounds-vol").value);
  duckLastSpokeAt = 0;
  updateDucking(); // ligar/desligar/intensidade valem na hora
  settings.voiceBitrateKbps = Number($("set-voice-bitrate").value) || 64;
  settings.voiceStereo = $("set-voice-stereo").checked;
  settings.screenAudioStereo = $("set-screen-stereo").checked;
  settings.screenAudioBitrateKbps = Number($("set-screen-audio-bitrate").value) || 192;
  settings.soundboardEnabled = $("set-soundboard").checked;
  settings.soundboardVolume = Number($("set-soundboard-vol").value);
  settings.screenPreview = $("set-screen-preview").checked;
  settings.fontSize = clamp(Number($("set-font-size").value) || 15, 12, 20);
  settings.density = $("set-density").value === "compacta" ? "compacta" : "confortavel";
  settings.reduceMotion = $("set-reduce-motion").checked;
  // perfil (status/atividade) mora no servidor, pelo apelido.
  // Etapa B (26): mexer num interruptor (instant) não publica
  // bio/atividade meio digitadas — só o botão Salvar publica texto
  // livre; o status só vai se foi ELE que mudou.
  if (!state.profile) state.profile = { avatar: null, status: "online", activity: "" };
  const newStatus = instant && opts.fromId !== "set-status"
    ? (state.profile.status || "online") : $("set-status").value;
  const newActivity = instant
    ? (state.profile.activity || "")
    : cutText($("set-activity").value.trim(), 60);
  const newBio = instant
    ? (state.profile.bio || "")
    : cutText($("set-bio").value.trim(), 300);
  if (state.profile.status !== newStatus || state.profile.activity !== newActivity ||
      (state.profile.bio || "") !== newBio) {
    state.profile.status = newStatus;
    state.profile.activity = newActivity;
    state.profile.bio = newBio;
    state.profiles[state.name.toLowerCase()] = state.profile;
    send({ event: "profile_update", status: newStatus, activity: newActivity, bio: newBio });
    updateMyPanel();
  }
  $("screen-quality").value = settings.screenQuality;
  saveSettings();
  // Etapa B (28): qualidade trocada nas configurações também vale
  // p/ a transmissão em andamento (antes só o seletor do palco)
  if (prev.screenQuality !== settings.screenQuality && voice.screenStream)
    onScreenQualityChange().catch(() => {});
  applyA11y();
  if (prev.screenPreview !== settings.screenPreview) {
    sendVoiceState();
    if (settings.screenPreview && voice.screenStream) startPreviewLoop();
    else stopPreviewLoop();
  }

  // aplica de verdade, sem reconectar quando possível
  if (voice.inputGain) voice.inputGain.gain.value = settings.inputVol / 100;
  applyAllVolumes();
  applyAllAudioBitrates(); // bitrate novo sem reconectar
  state.effectiveSpeakerId = settings.speakerId || "";
  applySpeakerEverywhere(); // peers + sons do FST + soundboard
  // saída escolhida que não existe mais cai p/ padrão sem apagar a
  // escolha (enumeração sem permissão, item 39/74)
  populateDevices(true).then(() => applySpeakerEverywhere()).catch(() => {});

  const micChanged = prev.micId !== settings.micId ||
    prev.echo !== settings.echo || prev.noise !== settings.noise || prev.agc !== settings.agc ||
    prev.noiseStrong !== settings.noiseStrong ||
    prev.voiceStereo !== settings.voiceStereo;
  syncGamePresenceToApp();
  if (micChanged && voice.channelId) {
    if (prev.micId === settings.micId && voice.micRawStream) {
      // só processamento: reaplica constraints na trilha atual
      const track = voice.micRawStream.getAudioTracks()[0];
      try {
        await track.applyConstraints({
          echoCancellation: settings.echo,
          noiseSuppression: settings.noise && !(settings.noiseStrong && !settings.voiceStereo),
          autoGainControl: settings.agc,
        });
        if (prev.noiseStrong !== settings.noiseStrong) {
          // pipeline novo com/sem o nó RNNoise (stream novo, sem corte)
          await reacquireMicAndReplace();
        }
      } catch {
        await reacquireMicAndReplace();
      }
    } else {
      await reacquireMicAndReplace();
    }
  }
  if (prev.cameraId !== settings.cameraId && voice.camStream &&
      voice.channelId) {
    // troca pedida pela pessoa; sair no meio é barrado no toggleCamera
    stopCamera(false);
    await toggleCamera();
  }
  if (settings.mode === "vad") { voice.pttOpen = false; voice.pttDown = false; }
  updateMicGate();

  const newNick = nickChangeOk ? nickTyped : state.name;
  if (instant) {
    showSettingsApplied();
    return;
  }
  closeSettings();
  toast(nickChangeOk
    ? "Configurações salvas e aplicadas."
    : `Configurações salvas. Apelido mantido: ${state.name}.`);
  if (newNick && newNick !== state.name) {
    // item 63: apelido novo só grava após o welcome dele confirmar
    // (se ele tiver código/banimento, o salvo continua o antigo)
    pendingLogin = { nick: newNick, at: Date.now() };
    state.name = newNick;
    state.pinCode = savedPinFor(savedPins, newNick); // (3) não o do velho
    ensureOwnerState(newNick);
    // silêncio pendente era do apelido velho; o novo começa limpo
    // até o welcome trazer os silêncios dele
    state.pendingNotifyPrefs = null;
    state.notifyPrefs = normalizeNotifyPrefs(null);
    const backToVoice = voice.channelId;
    if (voice.channelId) leaveVoice(false);
    state.wantVoiceChannel = backToVoice;
    if (state.ws) try { state.ws.close(); } catch {}
    setTimeout(connect, 300);
  }
}

async function reacquireMicAndReplace() {
  // item 40: trava de geração/canal — sair da sala (ou outra troca
  // assumir) durante o getUserMedia não ressuscita captura fora da
  // voz (LED aceso); a trilha órfã para na hora.
  const captured = { gen: ++voice.micSwitchGen, channelId: voice.channelId };
  const joinGen = voice.joinGen;
  const stillValid = () => asyncCaptureStillValid(captured, {
    gen: voice.micSwitchGen, channelId: voice.channelId,
    authed: !state.entryBlocked, // queda/reconexão mantém a sala local
  }) && voice.joinGen === joinGen && !!voice.channelId;
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia(micConstraints());
  } catch (e) {
    if (stillValid())
      toast("Não consegui trocar o microfone (" + e.name + ").", 6000);
    return false;
  }
  if (!stillValid()) {
    stream.getTracks().forEach((t) => t.stop()); // órfã: ninguém usa
    return false;
  }
  const oldTrack = voice.processedTrack;
  setupMicPipeline(stream);
  voice.micLost = false;
  const newTrack = voice.processedTrack;
  // erro num peer não deixa os outros com a trilha velha: trata por
  // peer (replaceTrack -> remove+add -> sender nulo) e varre de novo
  // quem nasceu/recriou durante a troca (59)
  let failures = 0;
  for (let sweep = 0; sweep < 2; sweep++) {
    for (const peer of [...voice.peers.values()]) {
      if (voice.peers.get(peer.id) !== peer) continue;
      if (peer.senders.mic && peer.senders.mic.track === newTrack) continue;
      try {
        if (peer.senders.mic) await peer.senders.mic.replaceTrack(newTrack);
        else if (newTrack)
          peer.senders.mic = peer.pc.addTrack(newTrack, voice.processedStream);
      } catch {
        try {
          if (peer.senders.mic) peer.pc.removeTrack(peer.senders.mic);
          peer.senders.mic = newTrack
            ? peer.pc.addTrack(newTrack, voice.processedStream) : null;
        } catch { peer.senders.mic = null; failures++; }
      }
      applyAudioBitrates(peer);
    }
    if (!stillValid()) break;
  }
  if (oldTrack && oldTrack !== newTrack) oldTrack.stop();
  if (!stillValid()) {
    // saiu no meio da troca já com pipeline novo: leaveVoice já
    // desmontou; se sobrou captura fora da voz, para aqui
    if (!voice.channelId && voice.micRawStream === stream)
      teardownMicPipeline();
    return false;
  }
  if (failures)
    toast("Microfone trocado, mas " + failures + " conexão(ões) não aceitaram a trilha nova — sair e entrar na voz resolve.", 7000);
  updateMicGate(); updateVoiceButtons();
  return true;
}

// ---------------------------------------------------------------------------
// Criar canal
// ---------------------------------------------------------------------------
let newChannelCategoryId = "";
let pendingChannelCreateName = null;
function openChannelModal(kind, categoryId = "") {
  closeDrawerForOverlay("modal");
  newChannelCategoryId = categoryId || "";
  $("new-channel-type").value = kind;
  $("new-channel-name").value = "";
  $("new-channel-name").placeholder = kind === "voice" ? "Nome do canal de voz" : "nome-do-canal";
  $("channel-modal").classList.remove("hidden");
  $("new-channel-name").focus();
}

// ---------------------------------------------------------------------------
// Entrada / inicialização
// ---------------------------------------------------------------------------
// Item 63: o que foi digitado na entrada (apelido/senha/código/dono)
// só grava neste aparelho depois do welcome confirmar. Errar a senha
// ou o apelido não sobrescreve o que estava salvo e funcionando.
let pendingLogin = null; // {nick, senha?, pin?, donoSenha?}
let enterConfirming = false;
let pendingOwnerLogin = null; // senha de dono aguardando owner_ok (63)
async function enter() {
  const nick = $("nick-input").value.trim();
  if (!nick) { toast("Escolha um apelido para entrar."); return; }
  // Etapa B (78): Enter duplo/clique repetido enquanto a primeira
  // tentativa aguarda o welcome não sobrescreve o pendingLogin
  // (apelido/senha/código de tentativas diferentes se misturavam)
  if (enterConfirming) return; // modal de troca de apelido aberto
  if (!enterAttemptAllowed(pendingLogin, Date.now())) return;
  // Apelido diferente do salvo neste aparelho = pessoa nova (item
  // 29): confirma antes de trocar a identidade guardada aqui.
  const enterWarning = nickChangeWarning(settings.nick, nick);
  enterConfirming = !!enterWarning;
  try {
  if (enterWarning &&
      !await askConfirm(enterWarning + "\n\nEntrar com o apelido novo mesmo assim?", { neutral: true, okLabel: "Entrar mesmo assim" }))
    return;
  } finally { enterConfirming = false; }
  if (enterWarning) {
    state.pendingNotifyPrefs = null;
    state.notifyPrefs = normalizeNotifyPrefs(null);
  }
  const wasBlocked = state.entryBlocked;
  state.entryBlocked = false; // tentativa manual nova
  state.name = nick;
  ensureOwnerState(nick); // rascunho/leitura são deste apelido (64)
  pendingLogin = { nick, at: Date.now() };
  if (state.senhaRequired) {
    state.senha = $("senha-input").value;
    pendingLogin.senha = state.senha; // grava só após o welcome (63)
  }
  // Pós-2.26.0 (3): sem edição manual do campo, vale o código
  // lembrado DESTE apelido — o pré-preenchido era do apelido salvo
  // e não pode ir para um apelido diferente. Editado (inclusive
  // apagado) vale o campo, gravado só após o welcome (63).
  if (pinInputEdited) {
    state.pinCode = $("pin-input").value;
    pendingLoginPin = state.pinCode;
    pendingLogin.pin = state.pinCode;
  } else {
    state.pinCode = savedPinFor(savedPins, nick);
    pendingLoginPin = null;
  }
  const dono = $("dono-input").value;
  if (dono) {
    state.donoSenha = dono;
    pendingLogin.donoSenha = dono; // grava só se entrar como dono (63)
  }
  $("login-error").classList.add("hidden");
  if (settings.notifications && "Notification" in window &&
      Notification.permission === "default") {
    // 16: nunca bloqueia nem lanca (Safari antigo sem Promise);
    // a entrada segue na linha seguinte de qualquer jeito
    void requestNotificationPermissionSafe(window.Notification);
  }
  if (!state.ws || state.ws.readyState > WebSocket.OPEN) connect();
  else if (state.ws.readyState === WebSocket.OPEN)
    sendHello(wasBlocked); // sem duplicar; após recusa, tenta de novo
}

// ---------------------------------------------------------------------------
// Chamada direta pela DM (pacote 2.3.0)
// ---------------------------------------------------------------------------
const dmCall = {
  id: null, peer: "", phase: null, // "ringing-out" | "ringing-in" | "accepting" | "active"
  room: null, ringTimer: null, wantCamera: false, phaseTimer: null,
  clientId: null, // Etapa B (10): nonce da minha tentativa de ligar
};
// Tentativas canceladas antes de saber o call_id: o ringing delas,
// quando chegar, cancela SÓ aquela chamada (por client_call_id).
const dmCallCancelledClientIds = [];
function callAvatarHtml(nick) {
  const prof = state.profiles[nick.toLowerCase()] || {};
  return safeMediaUrl(prof.avatar, "image")
    ? `<img src="${escapeHtml(safeMediaUrl(prof.avatar, "image"))}" alt="" decoding="async" referrerpolicy="no-referrer" data-avatar-initial="${escapeHtml(avatarInitial(nick))}">`
    : escapeHtml(avatarInitial(nick));
}
function showCallModal(title, subtitle, incoming) {
  closeDrawerForOverlay("call");
  // regras pendentes esperam a chamada acabar (item 3): a tela de
  // aceite não fica sobre a chamada; resetDmCall mostra de novo
  if (state.rulesPending) $("rules-modal").classList.add("hidden");
  $("call-avatar").innerHTML = callAvatarHtml(dmCall.peer || "?");
  const wasOpen = !$("call-modal").classList.contains("hidden");
  const titleChanged = $("call-title").textContent !== title;
  $("call-title").textContent = title;
  $("call-subtitle").textContent = subtitle;
  $("call-accept").classList.toggle("hidden", !incoming);
  $("call-accept-cam").classList.toggle("hidden", !incoming);
  $("call-hangup").textContent = incoming ? "Recusar" : "Desligar";
  $("call-modal").classList.remove("hidden");
  // 2.20.0 (13): fase nova com modal já aberto anuncia sem roubar foco
  if (wasOpen && titleChanged) announce(title + ". " + subtitle, true);
}
function hideCallModal() {
  $("call-modal").classList.add("hidden");
  if (dmCall.ringTimer) { clearInterval(dmCall.ringTimer); dmCall.ringTimer = null; }
}
function startRingSound() {
  stopRingSound();
  playSound("ring", { force: true });
  dmCall.ringTimer = setInterval(() => playSound("ring", { force: true }), 2400);
}
function stopRingSound() {
  if (dmCall.ringTimer) { clearInterval(dmCall.ringTimer); dmCall.ringTimer = null; }
}
function clearDmCallPhaseTimer() {
  if (dmCall.phaseTimer) clearTimeout(dmCall.phaseTimer);
  dmCall.phaseTimer = null;
}
function resetDmCall() {
  clearDmCallPhaseTimer();
  dmCall.id = null; dmCall.peer = ""; dmCall.phase = null;
  dmCall.clientId = null;
  dmCall.room = null; dmCall.wantCamera = false;
  stopRingSound();
  hideCallModal();
  // 2.15.0 (item 3): chamada acabou com regras pendentes, a tela
  // de aceite adiada aparece agora (fora da voz)
  if (state.rulesPending && !voice.channelId) maybeShowRules();
}
// 2.15.0 (item 5): timeout local por fase — se a resposta do
// servidor não vier (recusa engolida, queda no meio, chamada que
// expirou sem aviso), a fase encerra com aviso em vez de ficar
// presa em "Ligando…"/"Conectando…" p/ sempre. O servidor tem o
// timeout de 30s dele; este é a rede de segurança do cliente.
function armDmCallTimeout(phase, ms) {
  clearDmCallPhaseTimer();
  const callId = dmCall.id;
  dmCall.phaseTimer = setTimeout(() => {
    dmCall.phaseTimer = null;
    if (dmCall.phase !== phase) return; // fase já mudou
    if (callId && dmCall.id !== callId) return; // outra chamada
    const peer = dmCall.peer;
    if (dmCall.id) {
      const event = phase === "ringing-in" ? "dm_call_decline"
        : phase === "ringing-out" ? "dm_call_cancel" : "dm_call_end";
      send({ event, call_id: dmCall.id });
    } else if (phase === "ringing-out") {
      // Etapa B (10): cancela pelo nonce já (servidor acha a
      // chamada) e guarda o nonce p/ o ringing tardio não ser
      // adotado por uma religada
      if (dmCall.clientId) {
        dmCallCancelledClientIds.push(dmCall.clientId);
        while (dmCallCancelledClientIds.length > 10)
          dmCallCancelledClientIds.shift();
        send({ event: "dm_call_cancel",
          client_call_id: dmCall.clientId });
      } else dmCallCancelPending = true; // servidor/cliente antigo
    }
    resetDmCall();
    toast("📞 " + (phase === "ringing-in"
      ? `A chamada de ${peer || "alguém"} expirou.`
      : phase === "accepting"
        ? "Não deu para entrar na chamada (sem resposta do servidor). Tente de novo."
        : `${peer || "A pessoa"} não atendeu.`), 7000);
  }, ms);
}
// Tempo até a chamada expirar pelo relógio do servidor (+ folga p/
// o aviso dele chegar primeiro); sem expires_ms, o padrão de 35s.
function dmCallExpiryMs(msg) {
  const expires = Number(msg && msg.expires_ms) || 0;
  if (!expires) return 35000;
  const remaining = expires - (Date.now() + (state.serverOffsetMs || 0));
  return Math.min(45000, Math.max(5000, remaining + 5000));
}
let dmCallCancelPending = false; // desliguei antes de saber o call_id (reserva)
function startDmCall(nick) {
  if (!nick) return;
  if (dmCall.phase) { toast("📞 Você já está numa chamada."); return; }
  if (state.rulesPending) { maybeShowRules(); return; }
  const clientId = newClientMsgId(); // Etapa B (10)
  if (!send({ event: "dm_call", to: nick, client_call_id: clientId })) {
    toast("Sem conexão com o servidor para ligar.");
    return;
  }
  // NÃO limpa cancelamentos anteriores: ringing velho continua
  // sendo da tentativa velha, mesmo religando já (10)
  dmCall.clientId = clientId;
  dmCall.peer = nick;
  dmCall.phase = "ringing-out"; // fase barra o segundo clique já
  armDmCallTimeout("ringing-out", 35000);
  showCallModal(`Ligando para ${nick}…`, "Aguardando atender (30 segundos).", false);
}
function acceptDmCall(withCamera) {
  if (!dmCall.id || dmCall.phase !== "ringing-in") return;
  dmCall.wantCamera = !!withCamera;
  dmCall.phase = "accepting"; // clique duplo não aceita duas vezes
  if (!send({ event: "dm_call_accept", call_id: dmCall.id })) {
    dmCall.phase = "ringing-in";
    armDmCallTimeout("ringing-in", 35000);
    toast("Sem conexão com o servidor para atender.");
    return;
  }
  armDmCallTimeout("accepting", 15000);
  showCallModal(`Conectando com ${dmCall.peer}…`, "Entrando na chamada.", false);
  stopRingSound();
}
function hangupDmCall() {
  if (!dmCall.phase) { resetDmCall(); return; }
  if (!dmCall.id) {
    // Etapa B (10): sem call_id ainda, cancela pelo nonce já e
    // guarda o nonce — religar não mistura com esta tentativa
    if (dmCall.phase === "ringing-out" && dmCall.clientId) {
      dmCallCancelledClientIds.push(dmCall.clientId);
      while (dmCallCancelledClientIds.length > 10)
        dmCallCancelledClientIds.shift();
      send({ event: "dm_call_cancel", client_call_id: dmCall.clientId });
    } else if (dmCall.phase === "ringing-out") dmCallCancelPending = true;
    resetDmCall();
    return;
  }
  const event = dmCall.phase === "ringing-in" ? "dm_call_decline"
    : dmCall.phase === "ringing-out" ? "dm_call_cancel" : "dm_call_end";
  send({ event, call_id: dmCall.id });
  if (dmCall.phase === "active" && voice.channelId === dmCall.room) leaveVoice(true);
  resetDmCall();
}
function handleDmCallEvent(msg) {
  switch (msg.event) {
    case "dm_call_ringing": {
      // Etapa B (10): correlaciona pelo client_call_id
      const plan = dmCallRingingPlan(msg, dmCall,
        dmCallCancelledClientIds);
      if (plan === "cancel") {
        const i = dmCallCancelledClientIds.indexOf(msg.client_call_id);
        if (i >= 0) dmCallCancelledClientIds.splice(i, 1);
        send({ event: "dm_call_cancel", call_id: msg.call_id });
        return;
      }
      if (plan !== "accept") {
        // reserva p/ servidor antigo sem eco do nonce
        if (!msg.client_call_id && dmCallCancelPending &&
            dmCall.phase !== "ringing-out") {
          dmCallCancelPending = false;
          send({ event: "dm_call_cancel", call_id: msg.call_id });
        }
        return; // velho/duplicado/de outra tentativa
      }
      dmCallCancelPending = false;
      dmCall.id = msg.call_id;
      if (msg.to) dmCall.peer = msg.to;
      armDmCallTimeout("ringing-out", dmCallExpiryMs(msg));
      showCallModal(`Ligando para ${dmCall.peer}…`,
        voice.channelId ? "Você sai da sala atual se a pessoa atender." : "Aguardando atender (30 segundos).",
        false);
      break;
    }
    case "dm_call_incoming": {
      if (dmCall.phase) {
        if (dmCall.id === msg.call_id) return; // reenvio da mesma chamada
        send({ event: "dm_call_decline", call_id: msg.call_id }); // ocupado
        return;
      }
      dmCall.id = msg.call_id;
      dmCall.peer = msg.from || "";
      dmCall.phase = "ringing-in";
      armDmCallTimeout("ringing-in", dmCallExpiryMs(msg));
      // pessoa silenciada: chamada aparece sem tocar/avisar na
      // bandeja (não recusa sozinho — atender continua sendo escolha)
      const callerMuted = isUserMuted(state.notifyPrefs, dmCall.peer);
      showCallModal(`${dmCall.peer} está te ligando`,
        (callerMuted ? "🔕 Pessoa silenciada para você (sem toque). " : "") +
        (voice.channelId
          ? "Você está numa sala de voz: atender move você para a chamada (sua sala continua lá)."
          : "Chamada de voz só de vocês dois."),
        true);
      if (!callerMuted) {
        startRingSound();
        notifyTray("📞 Chamada no FST", `${dmCall.peer} está te ligando.`);
      }
      break;
    }
    case "dm_call_accepted": {
      if (dmCall.phase !== "ringing-out" && dmCall.phase !== "accepting") return;
      if (!dmCall.id || msg.call_id !== dmCall.id) return; // outra chamada
      stopRingSound();
      clearDmCallPhaseTimer();
      dmCall.room = msg.room;
      dmCall.peer = msg.peer || dmCall.peer;
      dmCall.phase = "active";
      hideCallModal();
      toast(`📞 Em chamada com ${dmCall.peer}. Desligar: botão 📞 na barra da voz ou sair da sala.`, 6000);
      const wantCam = dmCall.wantCamera;
      const room = msg.room;
      joinVoice(room).then(async (entered) => {
        if (dmCall.phase !== "active" || dmCall.room !== room) return;
        if (!entered || voice.channelId !== room) {
          // 2.15.0 (item 5): aceita mas não entrou na sala (sem
          // microfone/contexto, queda no meio) — encerra a chamada
          // dos dois lados em vez de ficar "ativa" órfã
          if (dmCall.id) send({ event: "dm_call_end", call_id: dmCall.id });
          resetDmCall();
          toast("📞 Não deu para entrar na chamada. Tente de novo.", 7000);
          return;
        }
        $("vs-channel").textContent = `Chamada com ${dmCall.peer}`;
        $("vs-channel").title = $("vs-channel").textContent;
        $("voice-channel-name").textContent = `Chamada com ${dmCall.peer}`;
        $("voice-channel-name").title = $("voice-channel-name").textContent;
        if (wantCam && !voice.camStream) await toggleCamera().catch(() => {});
      }).catch(() => {});
      break;
    }
    case "dm_call_ended": {
      if (!dmCall.id || msg.call_id !== dmCall.id) return; // não é a minha atual
      const wasActive = dmCall.phase === "active";
      const room = dmCall.room;
      const peer = dmCall.peer;
      stopRingSound();
      if (wasActive && voice.channelId && voice.channelId === room) leaveVoice(true); // avisa voice_leave
      playSound("callEnd", { force: true });
      const labels = {
        "recusada": `${peer} recusou a chamada.`,
        "cancelada": "Chamada cancelada.",
        "sem resposta": `${peer} não atendeu.`,
        "desconectou": `${peer} desconectou — chamada encerrada.`,
        "encerrada": "Chamada encerrada.",
      };
      toast("📞 " + (labels[msg.reason] || "Chamada encerrada."));
      resetDmCall();
      break;
    }
  }
}

// ---------------------------------------------------------------------------
// Presença de jogo: a página manda a preferência para o app de PC, que
// detecta os processos e devolve eventos fst-game-presence. No
// navegador, invoke não existe e nada acontece.
// ---------------------------------------------------------------------------
function syncGamePresenceToApp() {
  try {
    const invoke = window.__TAURI__ && window.__TAURI__.core && window.__TAURI__.core.invoke;
    if (typeof invoke !== "function") return;
    const r = invoke("set_game_presence", {
      enabled: !!settings.gamePresence,
      extra: parseExtraGames(settings.gameExtra),
    });
    if (r && r.catch) r.catch(() => {});
  } catch { /* app antigo sem o comando: segue sem presença de jogo */ }
}
window.addEventListener("fst-game-presence", (e) => {
  const game = (e.detail && e.detail.game) || "";
  if (state.authed) send({ event: "game_presence", game });
});

// ---------------------------------------------------------------------------
// Push no celular (Web Push): inscrição deste aparelho
// ---------------------------------------------------------------------------
// Item 41: "ativado" só depois que o servidor confirma (push_status)
// para este apelido+endpoint — inscrição no navegador sozinha pode
// ser falso positivo (ativou sem conexão, inscrição rodou, trocou de
// apelido). Sem confirmação, o estado mostra isso e a inscrição é
// reenviada ao entrar (welcome) e quando o service worker avisa que
// ela rodou (pushsubscriptionchange).
const PUSH_CONFIRMED_KEY = "fst-push-confirmed-v1";
let pendingPush = null; // {action, endpoint, timer}
let pushSyncAttemptedFor = ""; // endpoint já reenviado nesta sessão
let pushVapidHealFor = ""; // chave p/ qual já tentei refazer (item 26)
function pushConfirmedMarker() {
  try {
    return normalizePushConfirmed(
      JSON.parse(fstStorage.getItem(PUSH_CONFIRMED_KEY) || "null"));
  } catch { return null; }
}
function setPushConfirmedMarker(nick, endpoint) {
  try {
    if (nick && endpoint)
      fstStorage.setItem(PUSH_CONFIRMED_KEY,
        JSON.stringify({ nick, endpoint }));
    else fstStorage.removeItem(PUSH_CONFIRMED_KEY);
  } catch {}
}
function pushSupported() {
  return "serviceWorker" in navigator && "PushManager" in window && "Notification" in window;
}
// Etapa B (22): serviceWorker.ready sem prazo pendurava o push p/
// sempre onde não há service worker ativo (app de PC/WebView,
// registro falhou). Com prazo, vira erro tratável.
function serviceWorkerReady(timeoutMs = 8000) {
  return Promise.race([
    navigator.serviceWorker.ready,
    new Promise((_, reject) => setTimeout(
      () => reject(new Error("sw-timeout")), timeoutMs)),
  ]);
}
async function currentPushSubscription() {
  if (!pushSupported()) return null;
  const reg = await serviceWorkerReady();
  return reg.pushManager.getSubscription();
}
function pushSubscriptionPayload(sub) {
  const json = sub.toJSON();
  return {
    event: "push_subscribe",
    // 2.17.0 (item 26): servidor confere a chave — inscrição de
    // chave antiga (backup restaurado) não é confirmada como ativa
    vapid_public_key: state.vapidPublicKey || "",
    endpoint: sub.endpoint,
    p256dh: (json.keys && json.keys.p256dh) || arrayBufferToBase64Url(sub.getKey("p256dh")),
    auth: (json.keys && json.keys.auth) || arrayBufferToBase64Url(sub.getKey("auth")),
  };
}
// Manda a inscrição e espera a confirmação; devolve false se nem saiu
// (sem conexão). O toast de sucesso é do push_status, não daqui.
function sendPushSubscribe(sub, announce) {
  if (!send(pushSubscriptionPayload(sub))) return false;
  clearTimeout(pendingPush && pendingPush.timer);
  pendingPush = { action: "subscribe", endpoint: sub.endpoint, timer: null };
  pendingPush.timer = setTimeout(() => {
    if (!pendingPush || pendingPush.endpoint !== sub.endpoint) return;
    pendingPush = null;
    pushSyncAttemptedFor = ""; // (7) sem confirmação: pode tentar de novo
    toast("🔔 O servidor não confirmou as notificações — elas NÃO estão ativadas ainda. Confira a conexão e toque em Ativar de novo.", 8000);
    refreshPushStatus();
  }, 10000);
  if (announce) toast("🔔 Ativando notificações neste aparelho…");
  refreshPushStatus();
  return true;
}
// 2.17.0 (item 26): inscrição criada com outra chave VAPID (ex.:
// backup restaurado sem a chave privada → servidor gerou outra)
// nunca recebe push, mas era reusada e confirmada. Detecta e refaz.
function pushSubKeyState(sub) {
  const key = sub && sub.options && sub.options.applicationServerKey;
  return pushKeyState(key, state.vapidPublicKey);
}
async function freshPushSubscription(reg) {
  let sub = await reg.pushManager.getSubscription();
  if (sub && pushSubKeyState(sub) === "mismatch") {
    try { await sub.unsubscribe(); } catch {}
    setPushConfirmedMarker(null, null);
    sub = null;
  }
  if (!sub) {
    sub = await reg.pushManager.subscribe({
      userVisibleOnly: true,
      applicationServerKey: urlBase64ToUint8Array(state.vapidPublicKey),
    });
  }
  return sub;
}
let pushStatusGen = 0; // (36) status velho não sobrescreve o novo
async function refreshPushStatus() {
  const el = $("push-status");
  if (!el) return;
  const gen = ++pushStatusGen;
  if (!pushSupported()) {
    el.textContent = "Este navegador/aparelho não suporta notificações push. No iPhone, instale o FST na tela inicial e ative por lá; no Android, use o Chrome.";
    return;
  }
  try {
    const sub = await currentPushSubscription();
    if (gen !== pushStatusGen) return; // (36) outra leitura venceu
    if (sub && pushSubKeyState(sub) === "mismatch") {
      el.textContent = "⚠️ A inscrição deste aparelho é de uma chave antiga do servidor (ex.: backup restaurado) e NÃO recebe notificações. Toque em Ativar para refazer a inscrição.";
      return;
    }
    const plan = pushStatusPlan({
      supported: true,
      hasSubscription: !!sub,
      confirmed: !!sub && pushConfirmedMatches(
        pushConfirmedMarker(), state.name, sub.endpoint),
      pending: !!pendingPush,
    });
    el.textContent = {
      on: "✅ Notificações ativadas neste aparelho (confirmado pelo servidor). Menção, DM e chamada chegam com o FST fechado (com o servidor ligado).",
      pending: "⏳ Aguardando o servidor confirmar as notificações deste aparelho…",
      unconfirmed: "⚠️ Este aparelho tem uma inscrição, mas o servidor ainda não confirmou — as notificações podem NÃO chegar. Toque em Ativar (com o FST conectado) para confirmar.",
      off: "Notificações ainda não ativadas neste aparelho.",
    }[plan] || "Não consegui verificar as notificações deste aparelho.";
  } catch {
    if (gen === pushStatusGen)
      el.textContent = "Não consegui verificar as notificações deste aparelho.";
  }
}
// Ao entrar (welcome): inscrição existente sem confirmação para este
// apelido é reenviada uma vez — cura ativação sem conexão, rotação
// com o app fechado e troca de apelido no mesmo aparelho.
let pushSyncInFlight = false;
async function syncPushSubscription() {
  if (!pushSupported() || !state.authed || pendingPush ||
      pushSyncInFlight) return;
  pushSyncInFlight = true;
  try {
    let sub = await currentPushSubscription();
    if (!sub) return;
    // 2.17.0 (item 26): chave trocou — refaz a inscrição sozinho
    // (permissão já concedida) em vez de confirmar a velha
    if (pushSubKeyState(sub) === "mismatch") {
      if (Notification.permission !== "granted") {
        setPushConfirmedMarker(null, null);
        refreshPushStatus();
        return;
      }
      const reg = await serviceWorkerReady();
      sub = await freshPushSubscription(reg);
      toast("🔔 A chave de notificações do servidor mudou (ex.: backup restaurado) — inscrição deste aparelho refeita.", 8000);
    }
    if (pushConfirmedMatches(pushConfirmedMarker(), state.name, sub.endpoint))
      return;
    const attemptKey = state.name.toLowerCase() + "\n" + sub.endpoint +
      "\n" + (state.vapidPublicKey || "");
    if (pushSyncAttemptedFor === attemptKey) return;
    // Auditoria pós-2.32.0 (7): o socket pode cair entre o welcome
    // e o envio (a busca da inscrição é assíncrona) — reconfere a
    // conexão e só marca a tentativa DEPOIS que ela saiu de verdade.
    // Tentativa que nem saiu não bloqueia a cura no próximo welcome.
    if (!state.authed) return;
    if (sendPushSubscribe(sub, false))
      pushSyncAttemptedFor = attemptKey;
  } catch { /* sem push neste aparelho: segue */ }
  finally { pushSyncInFlight = false; }
}
async function enablePush() {
  if (!pushSupported()) {
    toast("Este aparelho/navegador não suporta push. No iPhone: instale na tela inicial primeiro.", 7000);
    return;
  }
  if (!state.authed) {
    toast("Entre no FST primeiro — sem conexão o servidor não confirma e a notificação não ativa de verdade.", 7000);
    refreshPushStatus();
    return;
  }
  if (!state.vapidPublicKey) {
    toast("Servidor ainda não mandou a chave de push — entre no FST e tente de novo.", 6000);
    return;
  }
  try {
    const permission =
      await requestNotificationPermissionSafe(window.Notification);
    if (permission !== "granted") {
      toast("Permissão de notificação negada pelo aparelho.", 6000);
      refreshPushStatus();
      return;
    }
    const reg = await serviceWorkerReady();
    // 2.17.0 (item 26): inscrição de chave antiga é refeita, não reusada
    const sub = await freshPushSubscription(reg);
    if (!sendPushSubscribe(sub, true)) {
      toast("🔔 Sem conexão com o servidor — as notificações NÃO foram ativadas. Reconecte e toque em Ativar de novo.", 8000);
      refreshPushStatus();
    }
  } catch (e) {
    toast(e && e.message === "sw-timeout"
      ? "🔔 As notificações push não estão disponíveis neste app/navegador (sem service worker). No celular, abra pelo navegador ou instale na tela inicial."
      : "Não consegui ativar o push (" + e.name + "). No iPhone, precisa estar instalado na tela inicial.", 8000);
    refreshPushStatus();
  }
}
async function disablePush() {
  try {
    const sub = await currentPushSubscription();
    let serverOk = true;
    if (sub) {
      serverOk = send({ event: "push_unsubscribe", endpoint: sub.endpoint });
      if (serverOk) {
        clearTimeout(pendingPush && pendingPush.timer);
        pendingPush = { action: "unsubscribe", endpoint: sub.endpoint,
                        timer: null };
        pendingPush.timer = setTimeout(() => {
          if (pendingPush && pendingPush.action === "unsubscribe")
            pendingPush = null;
          refreshPushStatus();
        }, 10000);
      }
      await sub.unsubscribe();
    }
    setPushConfirmedMarker(null, null);
    toast(serverOk
      ? "🔕 Desativando notificações neste aparelho…"
      : "🔕 Desativado neste aparelho. O servidor não foi avisado (sem conexão); a inscrição velha é removida quando um push falhar nela.", 7000);
  } catch {
    toast("Não consegui desativar neste aparelho.", 5000);
  }
  refreshPushStatus();
}
// Item 70: tocar na notificação abre a conversa. Com o FST aberto, o
// service worker manda postMessage; fechado, ele abre já com
// ?canal=/?dm= na URL e o destino é aplicado depois do welcome.
let pendingPushDest = null;
function applyPushDest(dest) {
  if (!dest) return;
  if (!state.authed) { pendingPushDest = dest; return; }
  pendingPushDest = null;
  if (dest.kind === "dm") {
    if (dest.nick.toLowerCase() !== state.name.toLowerCase())
      selectDm(dest.nick);
    return;
  }
  const chan = channelById(dest.channelId);
  if (!chan) return; // canal sumiu/sem acesso: fica onde está
  if (chan.type === "voice") selectVoiceChat(chan.id);
  else selectTextChannel(chan.id);
}
// pos-2.22.0 (15): rajada de resize vira um trabalho por frame
function onResizeCoalesced(fn) {
  let queued = false;
  window.addEventListener("resize", () => {
    if (queued) return;
    queued = true;
    requestAnimationFrame(() => { queued = false; fn(); });
  });
}
// pós-2.23.0 (15): modais grandes (configurações/admin) só são
// instanciados do <template> inerte na primeira abertura — antes
// os ~186 nós e toda a fiação custavam no carregamento inicial
// mesmo para quem nunca abre. A fiação roda uma vez, ao instanciar.
let settingsModalWired = false;
let adminModalWired = false;
function ensureLazyModal(kind) {
  const modalId = kind === "admin" ? "admin-modal" : "settings-modal";
  const existing = $(modalId);
  if (existing) return existing;
  const tpl = $(kind === "admin" ? "tpl-admin-modal" : "tpl-settings-modal");
  if (!tpl || !tpl.content) return null;
  tpl.replaceWith(tpl.content.cloneNode(true));
  const modal = $(modalId);
  if (!modal) return null;
  observeModalEl(modal); // foco/trava de Tab igual aos demais
  if (kind === "admin") {
    if (!adminModalWired) { adminModalWired = true; wireAdminModal(); }
    updateAdminVisibility(); // abas dono/moderador já no estado certo
  } else if (!settingsModalWired) {
    settingsModalWired = true;
    wireSettingsModal();
  }
  return modal;
}
function wireSettingsModal() {
  for (const id of ["set-avatar-input", "set-banner-input"]) {
    const el = $(id);
    if (el) el.accept = AVATAR_ACCEPT;
  }
  $("set-soundboard-vol").addEventListener("input", (e) =>
    $("set-soundboard-vol-label").textContent = e.target.value + "%");
  // perfil / dono nas configurações
  $("set-avatar-btn").addEventListener("click", () => $("set-avatar-input").click());
  $("set-avatar-input").addEventListener("change", (e) => {
    if (e.target.files[0]) uploadAvatarFile(e.target.files[0]);
    e.target.value = "";
  });
  $("set-avatar-clear").addEventListener("click", () => {
    avatarUploadGate.invalidate(); // 2.20.0 (60)
    send({ event: "profile_update", avatar_clear: true });
    if (state.profile) state.profile.avatar = null;
    updateMyPanel(); refreshAvatarPreview(); renderMembers(); renderChannels();
  });
  $("set-banner-btn").addEventListener("click", () => $("set-banner-input").click());
  $("set-banner-input").addEventListener("change", (e) => {
    if (e.target.files[0]) uploadBannerFile(e.target.files[0]);
    e.target.value = "";
  });
  $("set-banner-clear").addEventListener("click", () => {
    bannerUploadGate.invalidate(); // 2.20.0 (60)
    send({ event: "profile_update", banner_clear: true });
    if (state.profile) state.profile.banner = null;
    if (state.profiles[state.name.toLowerCase()])
      state.profiles[state.name.toLowerCase()].banner = null;
    refreshBannerPreview();
  });
  $("set-font-size").addEventListener("input", (e) =>
    $("set-font-size-label").textContent = e.target.value + "px");
  $("set-owner-login").addEventListener("click", () => {
    const senha = $("set-dono-senha").value;
    if (!senha) { toast("Digite a senha de dono."); return; }
    // item 63 (irmão): só grava após o owner_ok confirmar — senha
    // errada aqui não sobrescreve a que estava salva na aba
    if (!send({ event: "owner_login", senha })) {
      toast("Você ainda não entrou. Aguarde a conexão.");
      return;
    }
    pendingOwnerLogin = senha;
  });
  $("set-dono-senha").addEventListener("keydown", (e) => {
    if (e.key === "Enter") $("set-owner-login").click();
  });
  $("btn-open-admin").addEventListener("click", openAdmin);
  $("set-pin-save").addEventListener("click", () => submitPinUpdate(false));
  $("set-pin-remove").addEventListener("click", async () => {
    if (await askConfirm("Remover seu código pessoal? Seu apelido volta a entrar sem código."))
      submitPinUpdate(true);
  });
  $("owner-pin-reset").addEventListener("click", async () => {
    const nick = $("owner-pin-nick").value.trim();
    if (!nick) { toast("Digite o apelido para remover o código."); return; }
    if (await resetPinAsOwner(nick))
      clearFieldAfterConfirm("reset_pin", "owner-pin-nick");
  });
  $("settings-back")?.addEventListener("click", settingsMobileBack);
  $("btn-push-enable").addEventListener("click", enablePush);
  $("btn-push-disable").addEventListener("click", disablePush);
  $("btn-push-test").addEventListener("click", () => {
    if (!send({ event: "push_test" })) toast("Entre no FST para enviar o teste.");
    else toast("🔔 Enviando teste…");
  });
  $("settings-save").addEventListener("click", () =>
    saveAndApplySettings().catch((e) =>
      reportClientError("aplicar configurações", e)));
  $("settings-close-x")?.addEventListener("click", closeSettings);
  // 2.9.0: configurações aplicam na hora (sem botão salvar); apelido
  // e campos de texto livre só no botão, p/ não trocar no meio.
  $("settings-modal").addEventListener("input", (e) => {
    // pós-2.23.0 (37): slider vale no arrasto, não só ao soltar
    if (e.target && e.target.type === "range")
      applySliderLive(e.target.id, e.target.value);
  });
  $("settings-modal").addEventListener("change", (e) => {
    const id = e.target && e.target.id;
    // pós-2.21.2 (22): senha/código/arquivo têm fluxo próprio
    if (!settingsInstantApply(id)) return;
    // 2.17.0 (item 27): falhou no meio, avisa — sem "Aplicado ✓"
    saveAndApplySettings({ instant: true, fromId: id }).catch((e) =>
      reportClientError("aplicar configurações", e));
  });
  $("set-mode-vad").addEventListener("change", updateSettingsModeRows);
  $("set-mode-ptt").addEventListener("change", updateSettingsModeRows);
  $("set-input-vol").addEventListener("input", (e) =>
    $("set-input-vol-label").textContent = e.target.value + "%");
  $("set-output-vol").addEventListener("input", (e) =>
    $("set-output-vol-label").textContent = e.target.value + "%");
  $("set-vad").addEventListener("input", (e) =>
    $("set-vad-label").textContent = e.target.value + "%");
  $("set-ptt-delay").addEventListener("input", (e) =>
    $("set-ptt-delay-label").textContent = e.target.value + " ms");
  for (const kind of Object.keys(SHORTCUTS)) {
    $(SHORTCUTS[kind].btnId).addEventListener("click", () => startShortcutCapture(kind));
  }
  window.addEventListener("keydown", (e) => {
    if (!capturingShortcut) return;
    e.preventDefault();
    e.stopPropagation();
    const kind = capturingShortcut;
    if (e.code === "Escape" && !e.ctrlKey && !e.altKey && !e.shiftKey &&
        !e.metaKey) { finishShortcutCapture(); return; }
    if ((e.code === "Delete" || e.code === "Backspace") && kind !== "ptt" &&
        !e.ctrlKey && !e.altKey && !e.shiftKey && !e.metaKey) {
      settings[SHORTCUTS[kind].codeKey] = "";
      settings[SHORTCUTS[kind].labelKey] = "";
      saveSettings();
      syncGlobalShortcuts();
      finishShortcutCapture();
      return;
    }
    // Item 73: modificador sozinho/combo/tecla que não vale fora do
    // app é recusado explicando, e a captura CONTINUA esperando uma
    // tecla válida — nada é salvo que morra no global em silêncio.
    const plan = shortcutCapturePlan({ kind, code: e.code, key: e.key,
      ctrlKey: e.ctrlKey, altKey: e.altKey, shiftKey: e.shiftKey,
      metaKey: e.metaKey });
    if (!plan.ok) {
      toast("⚠️ " + plan.message, 7000);
      const btn = $(SHORTCUTS[kind].btnId);
      btn.textContent = kind === "ptt"
        ? "Não vale fora do app — aperte uma tecla só ou botão do mouse (Esc cancela)…"
        : "Não vale fora do app — aperte uma tecla só do teclado (Esc cancela)…";
      btn.classList.add("capturing");
      return;
    }
    assignShortcut(kind, plan.code, plan.label);
    finishShortcutCapture();
  }, true);
  // captura de botão do mouse: meio (Mouse 3) e laterais (Mouse 4/5), e o
  // direito (Mouse 2). O esquerdo (0) é recusado: é o clique normal da tela.
  window.addEventListener("mousedown", (e) => {
    if (!capturingShortcut) return;
    if (e.button === 0) return; // clique normal: continua esperando
    const code = PTT_MOUSE_BY_BUTTON[e.button];
    if (!code) return;
    e.preventDefault();
    e.stopPropagation();
    // Item 73: mouse global só no PTT; mutar/ensurdecer no mouse
    // morreria fora do app — recusa explicando e segue capturando.
    const mousePlan = shortcutMouseCapturePlan(capturingShortcut);
    if (!mousePlan.ok) {
      toast("⚠️ " + mousePlan.message, 7000);
      const btn = $(SHORTCUTS[capturingShortcut].btnId);
      btn.textContent = "Mouse só no apertar-para-falar — aperte " +
        "uma tecla (Esc cancela)…";
      btn.classList.add("capturing");
      pttSuppressNavUntil = Date.now() + 1000;
      return;
    }
    assignShortcut(capturingShortcut, code, PTT_MOUSE_LABEL[code]);
    pttSuppressNavUntil = Date.now() + 1000;
    finishShortcutCapture();
  }, true);
  $("set-sounds-vol").addEventListener("input", (e) =>
    $("set-sounds-vol-label").textContent = e.target.value + "%");
  $("set-ducking-intensity").addEventListener("input", (e) =>
    $("set-ducking-intensity-label").textContent = e.target.value + "%");
  $("set-test-sound").addEventListener("click", () =>
    playSound("join", { force: true, test: true, volume: Number($("set-sounds-vol").value) }));

  $("set-test-mic").addEventListener("click", () => toggleMicTest());
  // trocar dispositivo/processamento encerra o teste (ele usava os antigos)
  for (const id of ["set-mic-id", "set-speaker-id", "set-echo", "set-noise", "set-noise-strong",
                    "set-agc", "set-input-vol", "set-output-vol"]) {
    $(id).addEventListener("change", () => { if (micTest) stopMicTest(); });
  }
  $("set-test-cam").addEventListener("click", async () => {
    if (testCamStarting) return; // clique duplo não abre duas câmeras
    testCamStarting = true;
    const gen = ++testCamGen;
    try {
      const video = {};
      if ($("set-camera-id").value) video.deviceId = { ideal: $("set-camera-id").value };
      const stream = await navigator.mediaDevices.getUserMedia({ video, audio: false });
      if (gen !== testCamGen) { // fechou as configurações no meio
        stream.getTracks().forEach((t) => t.stop());
        return;
      }
      if (testCamStream) testCamStream.getTracks().forEach((t) => t.stop());
      testCamStream = stream;
      const testTrack = stream.getVideoTracks()[0];
      if (testTrack) testTrack.onended = () => { // câmera de teste sumiu (74)
        if (testCamStream === stream) {
          stopTestStreams();
          toast("📹 A câmera de teste sumiu — teste encerrado.", 6000);
        }
      };
      populateDevices(true).catch(() => {}); // nomes com permissão (39)
      const el = $("cam-preview");
      el.srcObject = testCamStream;
      el.style.display = "block";
    } catch (e) {
      toast("Sem acesso à câmera (" + e.name + ").", 6000);
    } finally {
      testCamStarting = false;
    }
  });

}
function wireAdminModal() {
  const iconInput = $("admin-server-icon-input");
  if (iconInput) iconInput.accept = AVATAR_ACCEPT;
  $("admin-rules-save").addEventListener("click", () => {
    const enabled = $("admin-rules-enabled").checked;
    const text = $("admin-rules-text").value.trim();
    if (enabled && !text) { toast("Escreva as regras antes de ligar."); return; }
    if (ownerAction("set_rules", {
      enabled, text, ask_again: $("admin-rules-ask-again").checked,
    })) clearFieldAfterConfirm("set_rules", "admin-rules-ask-again");
  });
  $("admin-close").addEventListener("click", closeAdmin);
  $("admin-refresh").addEventListener("click", requestAdminSnapshot);
  document.querySelectorAll("[data-admin-tab]").forEach((btn) =>
    btn.addEventListener("click", () => setAdminTab(btn.dataset.adminTab)));
  wireTablist(document.querySelector(".admin-nav"), "[data-admin-tab]",
    (tab) => setAdminTab(tab.dataset.adminTab)); // 2.20.0 (54)
  document.querySelector(".admin-nav")?.addEventListener("scroll",
    updateAdminTabsHint, { passive: true });
  onResizeCoalesced(updateAdminTabsHint);
  $("admin-people-search").addEventListener("input", () => {
    if (state.admin) renderAdminPeople(state.admin);
  });
  $("admin-log-search").addEventListener("input", () => {
    if (state.admin) renderAdminLog(state.admin);
  });
  $("admin-create-channel").addEventListener("click", () => {
    const name = $("admin-new-channel-name").value.trim();
    if (!name) { toast("Dê um nome ao canal."); return; }
    if (ownerAction("create_channel", { name, type: $("admin-new-channel-type").value }))
      clearFieldAfterConfirm("create_channel", "admin-new-channel-name");
  });
  $("admin-new-channel-name").addEventListener("keydown", (e) => {
    if (e.key === "Enter") $("admin-create-channel").click();
  });
  $("admin-announce-send").addEventListener("click", () => {
    const message = $("admin-announce-text").value.trim();
    if (!message) { toast("Escreva o aviso primeiro."); return; }
    if (ownerAction("announce", { message }))
      clearFieldAfterConfirm("announce", "admin-announce-text");
  });
  $("admin-announce-text").addEventListener("keydown", (e) => {
    if (e.key === "Enter") $("admin-announce-send").click();
  });
  $("admin-server-password-save").addEventListener("click", () =>
    submitAdminPassword("server", false));
  $("admin-server-password-remove").addEventListener("click", () =>
    submitAdminPassword("server", true));
  $("admin-owner-password-save").addEventListener("click", () =>
    submitAdminPassword("owner", false));
  $("admin-backup").addEventListener("click", () =>
    ownerAction("backup_token"));
  $("admin-invite-create").addEventListener("click", createInviteFromForm);
  $("admin-invite-copy").addEventListener("click", async () => {
    const input = $("admin-invite-code");
    if (!input.value) return;
    try {
      await navigator.clipboard.writeText(input.value);
      toast("📋 Código copiado! Mande para a pessoa colar no campo de senha da entrada.");
    } catch {
      input.select();
      try { document.execCommand("copy"); toast("📋 Código copiado!"); }
      catch { toast("Selecione o código e copie com Ctrl+C."); }
    }
  });
  $("admin-create-role").addEventListener("click", () => {
    const name = $("admin-new-role-name").value.trim();
    if (!name) { toast("Dê um nome ao cargo."); return; }
    const position = Math.floor(Number($("admin-new-role-position").value));
    if (!Number.isFinite(position) || position < -1000 || position > 1000) {
      toast("🪜 A posição do cargo vai de −1000 a 1000 (maior = mais alto).");
      return;
    }
    if (ownerAction("create_role", {
      name, color: $("admin-new-role-color").value, position,
      permissions: collectPerms('[data-new-role-perm="0"]'),
    })) {
      clearFieldAfterConfirm("create_role", "admin-new-role-name");
      clearFieldAfterConfirm("create_role", "admin-new-role-position", "0");
    }
  });
  $("admin-new-role-name").addEventListener("keydown", (e) => {
    if (e.key === "Enter") $("admin-create-role").click();
  });
  $("admin-automod-save").addEventListener("click", () => {
    ownerAction("set_automod", {
      words: $("admin-automod-words").value.split("\n").map((s) => s.trim()).filter(Boolean),
      action_mode: $("admin-automod-action").value,
      block_links_no_role: $("admin-automod-block-links").checked,
      flood_count: Math.floor(Number($("admin-automod-flood-count").value) || 8),
      flood_window_secs: Math.floor(Number($("admin-automod-flood-window").value) || 5),
      flood_pause_secs: Math.floor(Number($("admin-automod-flood-pause").value) || 30),
    });
  });
  $("admin-uploads-quota-save").addEventListener("click", () => {
    const gb = Number($("admin-uploads-quota-gb").value) || 0;
    if (gb <= 0) { toast("Informe a cota em GB (ex.: 2)."); return; }
    ownerAction("set_uploads_quota", { quota_bytes: Math.round(gb * 1073741824) });
  });
  $("admin-uploads-cleanup").addEventListener("click", async () => {
    const up = state.admin && state.admin.uploads;
    const preview = up
      ? `Prévia: ${up.orphan_files || 0} órfão(s) conhecidos (${formatBytes(up.orphan_bytes || 0)}), mais arquivos soltos sem registro que a varredura achar.`
      : "A varredura acha os órfãos na hora.";
    if (await askConfirm(`Limpar arquivos órfãos da pasta uploads?\n${preview}\nArquivo referenciado por mensagem/perfil/servidor NUNCA é apagado. Não tem desfazer.`))
      ownerAction("cleanup_orphans", { confirm: true });
  });
  $("admin-server-identity-save").addEventListener("click", () => {
    const name = $("admin-server-name").value.trim();
    if (!name) { toast("Dê um nome ao servidor."); return; }
    ownerAction("set_server_identity", {
      name, subtitle: $("admin-server-subtitle").value.trim(),
    });
  });
  $("admin-server-icon-btn").addEventListener("click", () =>
    $("admin-server-icon-input").click());
  $("admin-server-icon-input").addEventListener("change", (e) => {
    if (e.target.files[0]) uploadServerIconFile(e.target.files[0]);
    e.target.value = "";
  });
  $("admin-server-icon-clear").addEventListener("click", async () => {
    if (await askConfirm("Voltar para a logo padrão do FST?")) ownerAction("clear_server_icon");
  });
  $("admin-welcome-message").addEventListener("input", updateWelcomePreview);
  $("admin-welcome-save").addEventListener("click", () => {
    const message = $("admin-welcome-message").value.trim();
    if (!message) { toast("Escreva a mensagem de boas-vindas (use {nome})."); return; }
    ownerAction("set_welcome", {
      enabled: $("admin-welcome-enabled").checked,
      message,
      channel_id: $("admin-welcome-channel").value,
    });
  });
  $("admin-link-preview-save").addEventListener("click", () => {
    ownerAction("set_link_preview", {
      enabled: $("admin-link-preview-enabled").checked,
    });
  });
  $("admin-afk-save").addEventListener("click", () => {
    const minutes = Math.floor(Number($("admin-afk-minutes").value) || 0);
    if (minutes < 1 || minutes > 1440) {
      toast("Tempo do AFK precisa ser de 1 a 1440 minutos (60 = 1 hora).");
      return;
    }
    ownerAction("set_afk", {
      enabled: $("admin-afk-enabled").checked,
      minutes,
      channel_id: $("admin-afk-channel").value,
    });
  });
}

function init() {
  // pós-2.23.0 (15): settings/admin ficam no <template> inerte
  // até a primeira abertura (ensureLazyModal)
  // 2.17.0 (item 28): storage barrado não mata mais o app, mas a
  // pessoa precisa saber que nada fica salvo neste aparelho
  if (storageBlocked)
    setTimeout(() => toast("⚠️ Este navegador está bloqueando o armazenamento local: o FST funciona, mas apelido, senha e configurações NÃO ficam salvos neste aparelho. Libere cookies/dados do site para lembrar.", 12000), 600);
  // Item 71: página (re)carregou fora de voz — avisa o app de PC já,
  // para um "em voz" velho não adiar a atualização para sempre.
  notifyAppVoiceState(false);
  window.addEventListener("pagehide", () => notifyAppVoiceState(false));
  window.addEventListener("pageshow", () =>
    notifyAppVoiceState(!!voice.channelId));
  watchTooltips(); // item 12
  syncRangeValueTexts(); // auditoria (33)
  watchModals(); // item 14: foco inicial/retorno + trava de Tab
  syncDrawerA11y(); // 2.18.0 (35): gaveta nasce fechada fora do Tab
  {
    const login = $("nick-modal");
    if (login && !login.classList.contains("hidden") &&
        !login.contains(document.activeElement))
      focusModalInitial(login);
  }
  // item 13: anel de foco da caixa e do CSS (#input-box:focus-within)
  // item 10 (desktop): controles do palco aparecem no hover/foco/
  // toque e a faixa reservada acompanha; somem ao sair
  {
    const wrap = $("stage-wrap"), controls = $("stage-controls");
    if (wrap && controls) {
      const show = () => {
        if (!stageControlsVisible) {
          stageControlsVisible = true;
          syncStageControlsReserve();
        }
      };
      const hide = () => {
        if (controls.contains(document.activeElement)) return;
        const menu = document.querySelector(".stage-more-menu");
        if (menu && !menu.classList.contains("hidden")) return;
        if (stageControlsVisible) {
          stageControlsVisible = false;
          syncStageControlsReserve();
        }
      };
      wrap.addEventListener("pointerenter", show);
      wrap.addEventListener("pointermove", show);
      wrap.addEventListener("pointerleave", hide);
      wrap.addEventListener("focusin", show);
      wrap.addEventListener("focusout", () => setTimeout(hide, 0));
      wrap.addEventListener("touchstart", show, { passive: true });
    }
  }
  // itens 6/9/10: girar/redimensionar fecha ou reposiciona flutuantes
  onResizeCoalesced(() => {
    safeInsetsCache = null; // orientação nova, safe-area nova
    composerOneLinePx = 0; composerLastKey = "";
    closeStageMoreMenu();
    const menu = $("context-menu");
    if (menu && !menu.classList.contains("hidden") &&
        menu.dataset.anchorX !== undefined)
      positionFloating(menu, Number(menu.dataset.anchorX),
        Number(menu.dataset.anchorY),
        { preferAbove: menu.classList.contains("tile-menu") });
    const emoji = $("emoji-panel");
    if (emoji && !emoji.classList.contains("hidden") &&
        emoji.dataset.anchorX !== undefined)
      positionFloating(emoji, Number(emoji.dataset.anchorX),
        Number(emoji.dataset.anchorY),
        { alignRight: true, preferAbove: true });
    syncStageControlsReserve();
  });
  // Item 73 (legado): atalho salvo que não vale fora do app é avisado
  // uma vez, com o caminho de correção — não morre em silêncio.
  {
    const problems = [];
    for (const [kind, meta] of Object.entries(SHORTCUTS)) {
      const problem = savedShortcutProblem(kind, settings[meta.codeKey]);
      if (problem) problems.push(`${meta.name}: ${problem}`);
    }
    if (problems.length)
      setTimeout(() => toast("⚠️ Atalho(s) que não funcionam fora do " +
        "aplicativo — " + problems.join("; ") +
        ". Troque em Configurações → Voz e vídeo.", 9000), 800);
  }
  $("screen-quality").value = normalizeScreenQuality(settings.screenQuality);
  $("yt-volume").value = settings.ytVolume;
  $("nick-input").value = settings.nick || "";
  if (state.senha) $("senha-input").value = state.senha;
  if (state.pinCode) {
    $("pin-input").value = state.pinCode;
    $("pin-input").classList.remove("hidden");
        $("pin-label")?.classList.remove("hidden");
  }

  // form de verdade: Enter em qualquer campo e o botão Entrar
  // passam pelo mesmo submit (gerenciador de senha reconhece)
  $("login-form")?.addEventListener("submit", (e) => {
    e.preventDefault();
    enter();
  });
  $("pin-input").addEventListener("input", () => { pinInputEdited = true; });
  // (3) trocar o apelido digitado troca o código pré-preenchido
  // pelo lembrado daquele apelido (ou limpa) — nunca o do anterior
  $("nick-input").addEventListener("input", (e) => {
    pinInputEdited = false;
    const saved = savedPinFor(savedPins, e.target.value.trim());
    $("pin-input").value = saved;
    if (saved) {
      $("pin-input").classList.remove("hidden");
      $("pin-label")?.classList.remove("hidden");
    }
  });
  // Auditoria (39): Enter no campo da senha de dono não entrava

  $("send-btn").addEventListener("click", sendChat);
  // anexos: botão, Ctrl+V e arrastar-e-soltar
  $("attach-input").accept = UPLOAD_ACCEPT; // 57: igual a validacao
  for (const id of ["set-avatar-input", "set-banner-input",
      "admin-server-icon-input"]) {
    const el = $(id);
    if (el) el.accept = AVATAR_ACCEPT;
  }
  $("attach-btn").addEventListener("click", () => {
    // pós-2.28.0 (11): clique no anexar sem permissão explica
    if ($("attach-btn").getAttribute("aria-disabled") === "true") {
      toast("📎 Sem permissão para anexar arquivos neste canal.");
      return;
    }
    $("attach-input").click();
  });
  $("attach-input").addEventListener("change", (e) => {
    sendFiles(e.target.files);
    e.target.value = "";
  });
  document.addEventListener("paste", (e) => {
    const files = [...(e.clipboardData ? e.clipboardData.files : [])];
    if (!files.length || !state.authed) return;
    // foco em modal ou outro campo: o colar é dele, não vira anexo
    const ae = document.activeElement;
    const modalOpen = [...document.querySelectorAll(".modal-backdrop")]
      .some((el) => !el.classList.contains("hidden"));
    if (modalOpen) return;
    if (ae && ae !== $("msg-input") &&
        (ae.tagName === "INPUT" || ae.tagName === "TEXTAREA" ||
         ae.tagName === "SELECT" || ae.isContentEditable)) return;
    e.preventDefault();
    // Etapa B (77): colar imagem+texto não perde o texto — ele
    // entra no compositor (no cursor) e o arquivo vai como anexo
    const pastedText = e.clipboardData
      ? e.clipboardData.getData("text") : "";
    if (pastedText) {
      const input = $("msg-input");
      if (input) {
        insertAtCursor(input, pastedText);
        saveDraft(); resizeComposer(); onTypingInput();
        updateAutocomplete();
      }
    }
    sendFiles(files);
  });
  // 59: soltar arquivo vale na area da conversa inteira (#main:
  // cabecalho, palco e chat), nao so no painel do chat; sidebar de
  // canais fica fora (soltar num canal nao desvia o destino) e com
  // modal aberto nada entra por tras dele. Sem navegar nunca.
  const dropZone = $("main");
  let dragDepth = 0;
  const modalOpenNow = () => !!topOpenModal() ||
    !$("lightbox").classList.contains("hidden") ||
    !$("msg-sheet-wrap").classList.contains("hidden");
  const dropInsideChat = (e) =>
    !!(e.target && e.target.closest && e.target.closest("#main"));
  dropZone.addEventListener("dragenter", (e) => {
    if (fileDropPlan(e.dataTransfer ? [...e.dataTransfer.types] : [],
        true, modalOpenNow()) !== "allow-chat") return;
    e.preventDefault();
    dragDepth++;
    $("drop-hint").classList.remove("hidden");
  });
  dropZone.addEventListener("dragleave", () => {
    dragDepth = Math.max(0, dragDepth - 1);
    if (!dragDepth) $("drop-hint").classList.add("hidden");
  });
  dropZone.addEventListener("dragover", (e) => {
    if (fileDropPlan(e.dataTransfer ? [...e.dataTransfer.types] : [],
        true, modalOpenNow()) === "allow-chat") e.preventDefault();
  });
  dropZone.addEventListener("drop", (e) => {
    dragDepth = 0;
    $("drop-hint").classList.add("hidden");
    if (fileDropPlan(e.dataTransfer ? [...e.dataTransfer.types] : [],
        true, modalOpenNow()) !== "allow-chat") return;
    e.preventDefault();
    if (e.dataTransfer) sendFiles(e.dataTransfer.files);
  });
  // item 38: soltar arquivo fora da conversa (sidebar/modal) não
  // pode navegar a página e derrubar a call. Bloqueio no documento
  // inteiro só p/ arquivo: texto arrastado p/ campo e arrastar de
  // canais do dono seguem como sempre.
  document.addEventListener("dragover", (e) => {
    const plan = fileDropPlan(
      e.dataTransfer ? [...e.dataTransfer.types] : [],
      dropInsideChat(e), modalOpenNow());
    if (plan === "ignore") return;
    e.preventDefault(); // sem isto o navegador abre o arquivo
    if (e.dataTransfer)
      e.dataTransfer.dropEffect = plan === "allow-chat" ? "copy" : "none";
  });
  document.addEventListener("drop", (e) => {
    const plan = fileDropPlan(
      e.dataTransfer ? [...e.dataTransfer.types] : [],
      dropInsideChat(e), modalOpenNow());
    dragDepth = 0;
    $("drop-hint").classList.add("hidden");
    if (plan === "block") e.preventDefault(); // fora: nada acontece
  });
  document.addEventListener("dragleave", (e) => {
    if (!e.relatedTarget) { // saiu da janela: dica não fica presa
      dragDepth = 0;
      $("drop-hint").classList.add("hidden");
    }
  });
  // emoji: inserir no campo
  $("emoji-btn").addEventListener("click", (e) => {
    const panel = $("emoji-panel");
    if (!panel.classList.contains("hidden")) { closeEmojiPanel(); return; }
    openEmojiPanel(e.clientX, e.clientY, (emoji) => insertAtCursor($("msg-input"), emoji));
  });
  $("lightbox").addEventListener("click", (e) => {
    if (e.target === $("lightbox") || e.target.closest("#lightbox-close"))
      closeLightbox();
  });
  // Etapa B (29): baixar anexo no app de PC — o clique cru no link
  // download pode não fazer nada visível no WebView; busca o arquivo
  // e dispara o download do blob com aviso. No navegador, o link
  // normal já funciona e não é interceptado.
  // Pós-2.30.1 (12): prazo por INATIVIDADE (60s sem nenhum
  // pedaço), não absoluto de 120s — anexo grande por túnel lento
  // baixando de verdade não é cortado no meio; progresso no
  // toast. Anexo de outra origem abre direto (fetch morreria no
  // CORS). Mesma origem mantém credentials same-origin (cookie
  // de sessão do anexo vai junto, igual ao link normal).
  const downloadsInFlight = new Set();
  const baixarAnexoAppPc = async (href, name) => {
    const controller = new AbortController();
    let idleTimer = null;
    const armIdle = () => {
      clearTimeout(idleTimer);
      idleTimer = setTimeout(() => {
        try { controller.abort(); } catch {}
      }, 60000);
    };
    armIdle();
    try {
      const r = await fetch(href, {
        credentials: "same-origin", signal: controller.signal,
      });
      if (!r.ok) throw new Error("HTTP " + r.status);
      const total = Number(r.headers.get("content-length")) || 0;
      let blob;
      if (r.body && r.body.getReader) {
        const reader = r.body.getReader();
        const chunks = [];
        let received = 0;
        let lastProgressAt = 0;
        let announcedMilestone = 0; // (8) marco já falado
        for (;;) {
          const { done, value } = await reader.read();
          if (done) break;
          armIdle(); // chegou pedaço: o prazo de inatividade renova
          chunks.push(value);
          received += value.byteLength;
          const now = Date.now();
          if (now - lastProgressAt >= 500) {
            lastProgressAt = now;
            // visual a cada 500ms; live só nos marcos 25/50/75%
            const milestone = downloadMilestone(
              received, total, announcedMilestone);
            if (milestone) announcedMilestone = milestone;
            updateDownloadToast(name,
              downloadProgressText(name, received, total), milestone);
          }
        }
        blob = new Blob(chunks, {
          type: r.headers.get("content-type") || "",
        });
      } else {
        blob = await r.blob(); // WebView sem stream: como antes
      }
      return blob;
    } finally {
      clearTimeout(idleTimer);
    }
  };
  document.addEventListener("click", (e) => {
    const a = e.target.closest && e.target.closest("a.att-card[download]");
    if (!a || !window.__TAURI__) return;
    e.preventDefault();
    const name = a.getAttribute("download") || "anexo";
    const plan = attachmentDownloadPlan(a.href, location.origin);
    if (plan === "invalid") {
      toast("Não consegui baixar " + name + " (link inválido).", 6000);
      return;
    }
    if (plan === "direct") {
      // outra origem: sem fetch/CORS e sem vazar cookie — abre
      // direto; nunca navega a janela do FST p/ fora (derrubaria
      // a chamada)
      const opened = window.open(a.href, "_blank", "noopener");
      if (!opened) {
        const link = document.createElement("a");
        link.href = a.href;
        link.target = "_blank";
        link.rel = "noopener noreferrer";
        document.body.appendChild(link);
        link.click();
        link.remove();
      }
      toast("⬇️ Abrindo " + name + " fora do FST (anexo de outro site)…");
      return;
    }
    if (downloadsInFlight.has(a.href)) {
      toast("⬇️ " + name + " já está baixando…");
      return;
    }
    downloadsInFlight.add(a.href);
    updateDownloadToast(name, "⬇️ Baixando " + name + "…");
    baixarAnexoAppPc(a.href, name).then((blob) => {
      const url = URL.createObjectURL(blob);
      const link = document.createElement("a");
      link.href = url;
      link.download = name;
      document.body.appendChild(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(url), 4000);
      finishDownloadToast(name,
        "⬇️ " + name + " baixado — confira a pasta Downloads.");
    }).catch(() => finishDownloadToast(name,
      "Não consegui baixar " + name +
      ". Confira a conexão e tente de novo.", 6000))
      .finally(() => downloadsInFlight.delete(a.href));
  });
  document.addEventListener("click", (e) => {
    if (!e.target.closest("#emoji-panel, #emoji-btn, [data-react-more]")) closeEmojiPanel();
    if (!e.target.closest("#context-menu, [data-member], [data-occupant], [data-chan-menu], [data-tile-menu], .tile .tname"))
      closeContextMenu();
    // soundboard é painel flutuante: clicar fora dele (e fora do botão
    // que abre) fecha, igual ao Discord
    if (!e.target.closest("#soundboard-panel, #vc-soundboard"))
      setSoundboardOpen(false);
    if (layout.membersMobileOpen &&
        !e.target.closest("#member-list, #btn-members, #context-menu, #profile-modal")) {
      layout.membersMobileOpen = false;
      updateLayout();
    }
  });
  // soundboard: grade monta só na 1ª abertura (pós-2.29.0 item 25)
  // 2.9.3: a altura real da barra de controles (ela quebra em 2-3
  // linhas em janela estreita/celular) vira --stage-controls-h; o CSS
  // usa esse valor para reservar o rodapé do palco e para o painel do
  // soundboard flutuar acima da barra, sem cobrir nem ser coberto.
  const stageControlsEl = $("stage-controls");
  const syncStageControlsHeight = () => syncStageControlsReserve();
  if (window.ResizeObserver) new ResizeObserver(syncStageControlsHeight).observe(stageControlsEl);
  onResizeCoalesced(syncStageControlsHeight);
  syncStageControlsHeight();
  function setSoundboardOpen(open) {
    // 2.15.0 (item 9): soundboard abrindo fecha os outros
    // transitórios (menu ⋯/emoji/menu) — um de cada vez
    if (open) {
      closeStageMoreMenu();
      closeEmojiPanel({ restoreFocus: false });
      closeContextMenu({ restoreFocus: false });
    }
    if (open) renderSoundboard(); // (25) lazy, uma vez (grade igual não reconstrói)
    $("soundboard-panel").classList.toggle("hidden", !open);
    $("vc-soundboard").setAttribute("aria-expanded", open ? "true" : "false");
    syncStageControlsReserve();
    if (!open) restoreSoundboardFocus(); // item 11: ✕ clique/teclado
  }
  $("vc-soundboard").addEventListener("click", () =>
    setSoundboardOpen($("soundboard-panel").classList.contains("hidden")));
  $("sb-close").addEventListener("click", () => setSoundboardOpen(false));
  // regras: aceitar libera a conversa (registrado no servidor)
  $("rules-accept").addEventListener("click", () => {
    if (!send({ event: "rules_accept" }))
      toast("Você ainda não entrou. Aguarde a conexão.");
  });
  $("profile-modal").addEventListener("click", (e) => {
    if (e.target === $("profile-modal")) $("profile-modal").classList.add("hidden");
  });
  $("my-avatar").addEventListener("click", () => {
    if (state.name) openProfileCard(state.name);
  });
  // painel do admin
  $("btn-admin").addEventListener("click", openAdmin);
  $("admin-banner-close").addEventListener("click", () =>
    $("admin-banner").classList.add("hidden"));
  // caixa multilinha (2.7.0): Enter envia, Shift+Enter quebra linha,
  // colar multilinha preserva, IME não envia no Enter da composição
  $("msg-input").addEventListener("keydown", (e) => {
    if (e.isComposing || e.keyCode === 229) return;
    if (autocompleteKeydown(e)) return;
    const action = composerKeyAction(e.key, e.shiftKey, e.isComposing);
    if (action === "send") { e.preventDefault(); sendChat(); }
    else if (action === "escape" && replyingTo) {
      e.stopPropagation(); clearReply(true);
    }
    // "newline" (Shift+Enter): quebra padrão do textarea
  });
  $("msg-input").addEventListener("input", () => {
    saveDraft(); // rascunho persistido + ✏️ na lista, a cada tecla
    resizeComposer();
    onTypingInput();
    updateAutocomplete();
  });
  $("msg-input").addEventListener("paste", (e) => {
    const text = e.clipboardData ? e.clipboardData.getData("text") : "";
    if (!text) return;
    // item 69: colar acima do limite avisa na hora; o texto entra
    // inteiro (sem maxlength cortando em silêncio) e o contador mostra
    setTimeout(() => {
      const st = composerCharState($("msg-input").value);
      if (st.over)
        toast(`Texto colado com ${st.count} caracteres — o limite por mensagem é ${MESSAGE_MAX_CHARS}. Nada foi cortado: envie em partes.`, 7000);
    }, 0);
  });
  $("msg-input").addEventListener("click", updateAutocomplete);
  $("msg-input").addEventListener("blur", () => setTimeout(closeAutocomplete, 150));
  $("reply-cancel").addEventListener("click", () => { clearReply(true); $("msg-input").focus(); });
  restoreDraft(); // rascunho guardado do destino inicial
  // rolagem: chegar ao fim limpa o botão de novas mensagens
  let windowRevealAt = 0;
  let messagesScrollQueued = false;
  $("messages").addEventListener("scroll", () => {
    if (messagesScrollQueued) return; // coalesce: 1x por frame
    messagesScrollQueued = true;
    requestAnimationFrame(() => {
    messagesScrollQueued = false;
    const wrap = $("messages");
    if (isNearBottom(wrap)) {
      // 31: fim do DOM mas nao da conversa: desce a janela
      if (messageWindow.start + messageWindow.shown <
            currentMessageList().length &&
          Date.now() - windowRevealAt > 250) {
        windowRevealAt = Date.now();
        revealNewerMessages();
      } else clearNewMessages();
    } else if (wrap.scrollTop < 80 && messageWindow.start > 0 &&
        Date.now() - windowRevealAt > 250) {
      windowRevealAt = Date.now();
      revealOlderMessages(); // 31: historico ao rolar p/ cima
    }
    });
  }, { passive: true });
  $("new-messages-btn").addEventListener("click", () => {
    // 31: se a janela nao encosta no fim, salta p/ o fim dela
    if (messageWindow.start + messageWindow.shown <
        currentMessageList().length) {
      jumpWindowToEnd();
      return;
    }
    const wrap = $("messages");
    const reduce = document.body.classList.contains("reduce-motion");
    wrap.scrollTo({ top: wrap.scrollHeight,
                    behavior: reduce ? "auto" : "smooth" });
    clearNewMessages();
  });
  const flushLocalState = () => {
    saveDraft(); flushDrafts(); flushSettingsSave();
  };
  window.addEventListener("beforeunload", flushLocalState);
  // pós-2.27.0: no celular a aba morre em segundo plano sem
  // beforeunload — ocultar a página já grava rascunho/configuração
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) flushLocalState();
  });
  window.addEventListener("pagehide", flushLocalState);
  // pós-2.23.0 (38): rede caiu/voltou — avisa na hora e, ao
  // voltar, reconecta já em vez de esperar o backoff inteiro
  window.addEventListener("offline", () => {
    stopReconnectCountdown();
    setConnStatus(false, "● sem internet — aguardando a rede voltar…");
    if (state.ws && state.ws.readyState !== WebSocket.CLOSED) {
      try { state.ws.close(); } catch {} // onclose agenda a volta
    }
  });
  window.addEventListener("online", () => reconnectNow());
  // (8) voltar p/ a aba/janela: o setTimeout da reconexão fica
  // estrangulado em segundo plano (até ~1 min) — ao voltar,
  // reconecta na hora se estiver desconectado
  document.addEventListener("visibilitychange", () => {
    if (!document.hidden) reconnectNow();
  });
  window.addEventListener("focus", () => reconnectNow());
  window.addEventListener("pageshow", () => reconnectNow());
  $("btn-mentions").addEventListener("click", () => {
    const panel = $("mentions-panel");
    const opening = panel.classList.contains("hidden");
    closeHeadPanels();
    if (opening) {
      closeDrawerForOverlay("head-panel");
      renderMentionsPanel();
      panel.classList.remove("hidden");
      $("btn-mentions").setAttribute("aria-expanded", "true");
      if (!state.mentionsItems) requestMentionsWithRetry();
      else send({ event: "request_mentions" });
    }
  });
  $("btn-pins").addEventListener("click", () => {
    const panel = $("pins-panel");
    const opening = panel.classList.contains("hidden");
    closeHeadPanels();
    if (opening) {
      closeDrawerForOverlay("head-panel");
      renderPinsPanel(); panel.classList.remove("hidden");
      $("btn-pins").setAttribute("aria-expanded", "true");
    }
  });
  $("search-input").addEventListener("input", () => {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(renderSearchPanel, 150);
  });
  $("search-input").addEventListener("focus", () => renderSearchPanel(true));
  $("search-input").addEventListener("keydown", (e) => {
    if (e.key === "Escape") {
      e.stopPropagation(); // 2.20.0 (12): não reabre foco no global
      if (mobileSearchOpen) setMobileSearchOpen(false);
      else closeHeadPanels();
      e.target.blur();
    }
  });
  document.addEventListener("click", (e) => {
    if (!e.target.closest("#pins-panel, #btn-pins, #search-panel, #search-input, #mentions-panel, #btn-mentions, #btn-search-mobile, #btn-search-back"))
      closeHeadPanels();
  });
  // busca do celular (item 4): lupa expande, voltar recolhe
  $("btn-search-mobile")?.addEventListener("click", () =>
    setMobileSearchOpen(!mobileSearchOpen));
  $("btn-search-back")?.addEventListener("click", () =>
    setMobileSearchOpen(false));

  const micToggle = () => toggleMute();
  const deafenToggle = () => setDeafened(!voice.deafened);
  $("btn-mic").addEventListener("click", micToggle);
  $("vc-mic").addEventListener("click", micToggle);
  $("btn-deafen").addEventListener("click", deafenToggle);
  $("vc-deafen").addEventListener("click", deafenToggle);
  $("vc-cam").addEventListener("click", toggleCamera);
  $("vs-cam").addEventListener("click", toggleCamera);
  $("btn-voice-chat").addEventListener("click", () => {
    if (voice.channelId) selectVoiceChat(voice.channelId);
  });
  $("vc-screen").addEventListener("click", toggleScreen);
  $("vs-screen").addEventListener("click", toggleScreen);
  $("vc-leave").addEventListener("click", () => leaveVoice(true));
  $("vs-leave").addEventListener("click", () => leaveVoice(true));
  $("screen-quality").addEventListener("change", onScreenQualityChange);

  $("btn-settings").addEventListener("click", openSettings);
  $("btn-dm-call").addEventListener("click", () => startDmCall(state.dmCurrent));
  $("call-accept").addEventListener("click", () => acceptDmCall(false));
  $("call-accept-cam").addEventListener("click", () => acceptDmCall(true));
  $("call-hangup").addEventListener("click", hangupDmCall);
  $("vc-settings").addEventListener("click", () => {
    closeStageMoreMenu();
    openSettings();
  });
  $("new-channel-save").addEventListener("click", () => {
    const name = $("new-channel-name").value.trim();
    if (!name) { toast("Dê um nome ao canal."); return; }
    if (!send({ event: "create_channel", name, type: $("new-channel-type").value,
           category_id: newChannelCategoryId })) {
      toast("Sem conexão — o canal não foi criado. Tente de novo ao reconectar.");
      return; // modal e nome ficam (item 79)
    }
    pendingChannelCreateName = name; // fecha quando o servidor confirmar
  });
  $("new-channel-cancel").addEventListener("click", () =>
    $("channel-modal").classList.add("hidden"));

  // palco / chat / membros
  $("btn-chat").addEventListener("click", () => setChatOpen(!layout.chatOpen));
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    const el = e.target.closest?.(
      ".channel[tabindex],.member[tabindex],[data-occupant][tabindex]," +
      "[data-cat-head][tabindex],.clickable-profile[tabindex]," +
      "#my-avatar[tabindex]," + // pós-2.21.2 (21)
      "[data-spoiler][tabindex],.reply-quote[tabindex]," +
      ".panel-item[tabindex]");
    if (el && e.target === el) { e.preventDefault(); el.click(); }
  });
  // item 14: mensagens — uma na ordem de Tab (roving), setas andam,
  // Enter/Espaço abre a folha de ações, ações entram no Tab só com
  // a mensagem focada
  {
    const wrap = $("messages");
    if (wrap) {
      wrap.addEventListener("focusin", (e) => {
        const msg = e.target.closest && e.target.closest(".msg");
        if (msg) syncMessageRovingTabindex(msg); // 32: uma parada so
      });
      wrap.addEventListener("keydown", (e) => {
        const msg = e.target.closest && e.target.closest(".msg");
        if (!msg) return;
        if (e.target.matches("input, textarea, select")) return;
        if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
          const chain = [msg, ...msg.querySelectorAll(
            "button, a[href], [tabindex]")]
            .filter((el) => el === msg || isVisibleFocusable(el));
          const at = chain.indexOf(document.activeElement);
          if (at < 0) return;
          e.preventDefault();
          const next = chain[at + (e.key === "ArrowRight" ? 1 : -1)];
          if (next) next.focus();
          return;
        }
        if (!["ArrowDown", "ArrowUp", "Home", "End", "Enter", " "]
            .includes(e.key)) return;
        if ((e.key === "Enter" || e.key === " ") && e.target !== msg)
          return;
        const msgs = [...wrap.querySelectorAll(".msg")];
        const idx = msgs.indexOf(msg);
        if (e.key === "ArrowDown" || e.key === "ArrowUp") {
          e.preventDefault();
          const dir = e.key === "ArrowDown" ? 1 : -1;
          // 31/32: na borda da janela, revela o proximo bloco e
          // o foco anda para a mensagem vizinha de verdade
          if (dir < 0 && idx === 0 && messageWindow.start > 0) {
            const id = msg.dataset.messageId;
            if (revealOlderMessages()) {
              const all = [...wrap.querySelectorAll(".msg")];
              const cur = all.findIndex((el) => el.dataset.messageId === id);
              const target = all[Math.max(0, cur - 1)];
              if (target) { syncMessageRovingTabindex(target); target.focus(); }
            }
            return;
          }
          if (dir > 0 && idx === msgs.length - 1 &&
              messageWindow.start + messageWindow.shown <
                currentMessageList().length) {
            const id = msg.dataset.messageId;
            if (revealNewerMessages()) {
              const all = [...wrap.querySelectorAll(".msg")];
              const cur = all.findIndex((el) => el.dataset.messageId === id);
              const target = all[Math.min(all.length - 1, cur + 1)];
              if (target) { syncMessageRovingTabindex(target); target.focus(); }
            }
            return;
          }
          const next = msgs[clamp(idx + dir, 0, msgs.length - 1)];
          if (next) { syncMessageRovingTabindex(next); next.focus(); }
        } else if (e.key === "Home") {
          e.preventDefault();
          if (msgs[0]) { syncMessageRovingTabindex(msgs[0]); msgs[0].focus(); }
        } else if (e.key === "End") {
          e.preventDefault();
          const last = msgs[msgs.length - 1];
          if (last) { syncMessageRovingTabindex(last); last.focus(); }
        } else if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          const dots = msg.querySelector("[data-msg-dots]");
          if (dots) dots.click();
        }
      });
    }
  }
  $("btn-drawer")?.addEventListener("click", () => {
    if (document.body.classList.contains("drawer-open")) closeDrawer();
    else openDrawer();
  });
  $("drawer-veil")?.addEventListener("click", closeDrawer);
  $("channel-list").addEventListener("click", (e) => {
    if (e.target.closest("[data-text-channel],[data-voice-channel],[data-dm]"))
      closeDrawer();
  });
  const closeMembersOverlay = () => {
    if (!layout.membersMobileOpen) return;
    layout.membersMobileOpen = false;
    updateLayout();
    $("btn-members").focus();
  };
  $("members-close")?.addEventListener("click", closeMembersOverlay);
  $("members-veil")?.addEventListener("click", closeMembersOverlay);
  $("btn-members").addEventListener("click", () => {
    if (isMembersOverlayWidth()) {
      // item 9: sobreposto em qualquer largura estreita
      layout.membersMobileOpen = !layout.membersMobileOpen;
      if (layout.membersMobileOpen) {
        closeDrawer();
        // 2.15.0 (item 9): membros abrindo fecha soundboard/menu/
        // emoji — nada fica preso atrás do véu, inclicável
        closeTransientPanels();
      }
    } else {
      layout.membersOpen = !layout.membersOpen;
    }
    updateLayout();
  });
  // abas Palco | Chat do celular (item 2)
  $("seg-palco")?.addEventListener("click", () => setMobileStageChat("stage"));
  $("seg-chat")?.addEventListener("click", () => setMobileStageChat("chat"));
  wireTablist($("mobile-stage-chat-seg"), "[role='tab']", (tab) =>
    setMobileStageChat(tab.id === "seg-chat" ? "chat" : "stage"));
  // folha de ações da mensagem (item 8): tocar fora fecha
  $("msg-sheet-scrim")?.addEventListener("click", closeMsgSheet);
  $("msg-sheet-wrap")?.addEventListener("keydown", (e) => {
    if (e.key !== "Tab") return;
    const focusables = [...$("msg-sheet").querySelectorAll("button")];
    if (!focusables.length) return;
    const first = focusables[0], last = focusables[focusables.length - 1];
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault(); last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault(); first.focus();
    }
  });
  // configurações no celular: voltar da página para a lista (item 11)
  // girar/redimensionar: palco/chat, busca e configurações acompanham
  // a largura sem perder voz/YouTube/estado (só exibição muda)
  onResizeCoalesced(() => {
    // item 9 + pós-2.23.0 (37): a lupa só existe até 900px (CSS);
    // entre 901–1100 o estado "busca aberta" ficava dessincronizado
    // (aria-expanded preso, voltar invisível). Passou de 900, fecha
    // sem roubar o foco p/ o botão escondido e sem perder o texto.
    if (innerWidth > 900 && mobileSearchOpen)
      setMobileSearchOpen(false, { focusBack: false });
    if (!isMembersOverlayWidth()) layout.membersMobileOpen = false;
    updateLayout();
    syncDrawerA11y(); // 2.18.0 (35): girar/redimensionar reavalia a gaveta
    syncSettingsMobile();
  });
  $("btn-unfocus").addEventListener("click", () => setFocused(null));
  $("diag-close").addEventListener("click", closeVoiceDiag);
  $("diag-refresh").addEventListener("click", renderVoiceDiag);
  $("diag-modal").addEventListener("click", (e) => {
    if (e.target === $("diag-modal")) closeVoiceDiag();
  });
  window.addEventListener("keydown", (e) => {
    if (e.key !== "Escape" || capturingShortcut) return;
    // 2.20.0 (12): Esc age só na camada visual do topo. Chamada/
    // regras/login consomem o Esc — nunca fecha o que está atrás,
    // nunca desliga chamada nem dispensa aceite obrigatório.
    const layer = topOpenLayer();
    if (layer) {
      e.preventDefault();
      if (escapeLayerPlan(layer.kind) === "consume") return;
      switch (layer.kind) {
        case "ask-modal":
          if (activeAskCancel) activeAskCancel();
          else $("ask-cancel").click();
          return;
        case "confirm-modal":
          // (1) antes caía no default e só escondia: a Promise
          // nunca resolvia e a fila (apagar/banir/parar) morria
          // até recarregar quando o foco saía do modal
          if (activeConfirmCancel) activeConfirmCancel();
          else $("confirm-cancel").click();
          return;
        case "msg-sheet-wrap": closeMsgSheet(); return;
        case "diag-modal": closeVoiceDiag(); return;
        case "profile-modal":
          $("profile-modal").classList.add("hidden"); return;
        case "admin-modal": closeAdmin(); return;
        case "settings-modal":
          if (isMobileWidth() && settingsMobilePage)
            settingsMobileBack();
          else closeSettings();
          return;
        case "soundboard-panel": {
          const inside = layer.el.contains(document.activeElement);
          setSoundboardOpen(false);
          if (inside) $("vc-soundboard")?.focus();
          return;
        }
        case "lightbox": closeLightbox(); return;
        case "emoji-panel": closeEmojiPanel(); return;
        case "stage-more-menu":
          closeStageMoreMenu(); $("vc-more")?.focus(); return;
        case "context-menu": closeContextMenu(); return;
        case "pins-panel": case "search-panel": case "mentions-panel": {
          const inside = layer.el.contains(document.activeElement) ||
            document.activeElement === $("search-input");
          closeHeadPanels();
          if (inside) {
            const back = layer.kind === "pins-panel" ? $("btn-pins")
              : layer.kind === "mentions-panel" ? $("btn-mentions")
              : $("search-input");
            back?.focus();
          }
          return;
        }
        case "drawer": closeDrawer(); return;
        case "members-overlay":
          layout.membersMobileOpen = false; updateLayout();
          $("btn-members")?.focus();
          return;
        case "autocomplete-box": closeAutocomplete(); return;
        default:
          if (layer.modal) layer.el.classList.add("hidden");
          else layer.el.classList.add("hidden");
          return;
      }
    }
    if (mobileSearchOpen) { setMobileSearchOpen(false); return; }
    // sem camada por cima, Esc cancela edição e depois a resposta
    if (openEditor && openEditor.cancel) { openEditor.cancel(); return; }
    if (replyingTo) { clearReply(true); return; }
    if (layout.focusedKey) setFocused(null);
  });
  // YouTube: botão sempre (re)abre e foca; ✕ oculta só para mim
  const openYt = () => {
    layout.ytPanelOpen = true;
    layout.ytWatching = true;
    layout.focusedKey = "yt";
    if (isStageChatAlternateWidth()) layout.chatOpen = false; // aba Palco
    closeDrawer();
    updateLayout();
    loadYtApi(true); // gesto: recria o player/API se falhou (62)
    if (yt.server) applyYtState(yt.server, true); // já sincronizado
  };
  $("btn-yt").addEventListener("click", openYt);
  $("btn-yt-bar").addEventListener("click", openYt);
  $("yt-watch-again").addEventListener("click", openYt);
  $("yt-focus").addEventListener("click", () =>
    setFocused(layout.focusedKey === "yt" ? null : "yt"));
  // clicar no cabeçalho do YouTube (título/área livre) foca direto,
  // mesmo com transmissão ativa ou quadro focado; focado, volta à
  // grade. Botões, volume e campo mantêm a ação própria, e o clique
  // no player continua pausando/retomando p/ todos (overlay).
  $("yt-head").addEventListener("click", (e) => {
    if (e.target.closest("button, input, label, a, select")) return;
    setFocused(layout.focusedKey === "yt" ? null : "yt");
  });
  $("yt-fs").addEventListener("click", () => toggleFullscreen($("yt-player-wrap")));
  $("yt-close").addEventListener("click", () => {
    // fechar = encerrar o player NESTE aparelho (iframe destruído:
    // sem rede/CPU/áudio aqui). Não pausa nem para para os outros —
    // isso é o ⏹ (parar para todos) e o pause do próprio player.
    destroyLocalYtPlayer();
    if (yt.server && yt.server.current) {
      layout.ytWatching = false; // fechado só para mim; placeholder reabre
      if (layout.focusedKey === "yt") layout.focusedKey = null;
      toast("YouTube fechado só para você — player encerrado neste aparelho, sem consumir rede/CPU. Para os outros continua tocando. Use “Assistir YouTube” para reabrir sincronizado.", 6000);
    } else {
      layout.ytPanelOpen = false;
      if (layout.focusedKey === "yt") layout.focusedKey = null;
      if (!voice.channelId) { layout.chatOpen = true; layout.membersOpen = true; }
    }
    updateLayout();
  });
  $("yt-play-now").addEventListener("click", () => ytSubmit("now"));
  $("yt-enqueue").addEventListener("click", () => ytSubmit("queue"));
  $("yt-url").addEventListener("keydown", (e) => { if (e.key === "Enter") ytSubmit("now"); });
  $("yt-skip").addEventListener("click", () => {
    if (!lockYtActions()) return;
    // item_id: clique duplo/atrasado não pula o próximo (62)
    const cur = yt.server && yt.server.current;
    const payload = { event: "yt_skip" };
    if (cur && cur.id) payload.item_id = cur.id;
    if (!send(payload)) unlockYtActions();
  });
  // item 61: clique é o gesto que libera o autoplay; retoma na
  // posição do servidor e o aviso some quando tocar (PLAYING)
  $("yt-playpause").addEventListener("click", toggleYtPlayPause);
  // espaço alterna p/ todos quando o YouTube está aberto e o foco
  // não está em nada com ação local própria (pós-2.21.2 (2): campo,
  // botão/link e focáveis como mensagem/membro/quadro já usam o
  // espaço — antes fazia a ação local E pausava o vídeo junto)
  document.addEventListener("keydown", (e) => {
    if (e.code !== "Space" || e.repeat) return; // só espaço interessa
    const t = e.target;
    const localAction = !!(t && (t.isContentEditable ||
      (t.closest && t.closest(SPACE_LOCAL_ACTION_SELECTOR))));
    if (!ytSpaceShouldToggle({
      code: e.code, repeat: e.repeat, ctrlKey: e.ctrlKey,
      metaKey: e.metaKey, altKey: e.altKey,
      hasCurrent: !!(yt.server && yt.server.current),
      watching: !!layout.ytWatching, localAction,
      layerOpen: !!topOpenLayer(), // (13) modal/diálogo aberto
      shortcutSpace: settings.muteCode === "Space" ||
        settings.deafenCode === "Space" ||
        (settings.mode === "ptt" && settings.pttCode === "Space"),
    })) return;
    e.preventDefault();
    toggleYtPlayPause();
  });
  $("yt-tap-play").addEventListener("click", () => {
    // 2.19.3: se o vídeo já está tocando aqui, o clique no overlay
    // PAUSA para todos (era o bug: todo clique retomava)
    let ps = -1;
    try { ps = yt.player && yt.player.getPlayerState ? yt.player.getPlayerState() : -1; } catch {}
    if (ps === 1 || ps === 3) { toggleYtPlayPause(); return; }
    resumeYtSynced();
    setTimeout(() => {
      try {
        if (yt.player && yt.player.getPlayerState &&
            yt.player.getPlayerState() === YT.PlayerState.PLAYING)
          hideYtTapPlay();
      } catch {}
    }, 600);
  });
  // item 62: tentar de novo carrega API/player do zero, sincronizado
  $("yt-api-retry").addEventListener("click", () => {
    hideYtApiError();
    if (yt.player) destroyLocalYtPlayer(); // player morto recria do zero
    loadYtApi(true);
    if (yt.server) applyYtState(yt.server, true);
  });
  $("yt-stop").addEventListener("click", async () => {
    if (yt.actionLocked) return;
    // confirmação só com fila ou vídeo de outra pessoa (item 37 —
    // ver ytStopNeedsConfirm): parar o próprio vídeo sem fila vai direto
    if (ytStopNeedsConfirm(yt.server && yt.server.current,
        yt.server && yt.server.queue, state.name) &&
        !await askConfirm("Parar o vídeo e limpar a fila para todo mundo?")) return;
    if (yt.actionLocked) return; // outra ação entrou enquanto confirmava
    if (!lockYtActions()) return;
    if (!send({ event: "yt_stop" })) unlockYtActions();
  });
  const onYtVolume = (e) => {
    settings.ytVolume = Number(e.target.value);
    saveSettingsDebounced();
    $("yt-volume").value = settings.ytVolume;
    if (yt.ready && yt.player.setVolume) yt.player.setVolume(effectiveYtVolume());
    // volume do YouTube é SÓ local: nunca é enviado ao servidor
  };
  $("yt-volume").addEventListener("input", onYtVolume);

  updateVoiceButtons();
  updateLayout();
  // pós-2.27.0: teclado do celular — o app encolhe pela altura que
  // o teclado cobre (visualViewport), então a caixa de mensagem e
  // os modais nunca ficam atrás dele (iPhone/Android)
  if (window.visualViewport) {
    const vv = window.visualViewport;
    let kbRaf = 0;
    const syncKeyboard = () => {
      cancelAnimationFrame(kbRaf);
      kbRaf = requestAnimationFrame(() => {
        const inset = keyboardInsetPx(window.innerHeight,
          vv.height, vv.offsetTop, vv.scale); // (8) pinch ≠ teclado
        document.documentElement.style.setProperty(
          "--kb-inset", inset + "px");
        const wasOpen = document.body.classList.contains("kb-open");
        document.body.classList.toggle("kb-open", inset > 0);
        if (inset > 0 && !wasOpen && isNearBottom($("messages")))
          scrollMessages();
      });
    };
    vv.addEventListener("resize", syncKeyboard);
    vv.addEventListener("scroll", syncKeyboard);
  }
  // pós-2.27.0: config e WebSocket em paralelo (antes o socket só
  // abria depois do /api/config responder — túnel lento somava os
  // dois tempos). O hello automático continua esperando a config,
  // que diz se precisa de senha.
  connect();
  loadConfig().then(() => {
    if (settings.nick && (!state.senhaRequired || state.senha)) {
      // já tem apelido salvo: entra direto (o modal some no welcome)
      state.name = settings.nick;
      if (state.ws && state.ws.readyState === WebSocket.OPEN)
        sendHello();
      else if (!state.ws || state.ws.readyState > WebSocket.OPEN)
        connect(); // socket caiu durante a config: reconecta já
    }
  });
}

// PWA instalável: service worker mínimo, sem cache de página (web/sw.js).
// No aplicativo de PC não registra (ele já é o app); sem contexto seguro
// (HTTP fora de localhost) o navegador nem permite.
if ("serviceWorker" in navigator) {
  navigator.serviceWorker.addEventListener("message", (e) => {
    const data = e.data || {};
    if (data.type === "fst-open-dest") {
      // pós-2.31.1 (12): confirma o recebimento p/ o SW saber
      // que esta janela é o app (anexo/página offline da mesma
      // origem não respondem e ele abre a conversa de verdade).
      // Auditoria pós-2.32.0 (35): ack ANTES de aplicar o destino —
      // aplicar pode demorar (render/voz) e o ack atrasado fazia o
      // SW abrir uma segunda janela duplicada.
      try {
        if (e.ports && e.ports[0])
          e.ports[0].postMessage({ type: "fst-open-dest-ack" });
      } catch { /* porta fechada: SW abre janela nova */ }
      applyPushDest(parsePushDest(data.url));
    } else if (data.type === "fst-push-rotated") {
      // item 41: inscrição rodou — reenvia a nova p/ o servidor
      pushSyncAttemptedFor = "";
      syncPushSubscription();
    }
  });
  // item 70: abriu pelo toque na notificação (?canal=/?dm=)
  try {
    const dest = parsePushDest(location.pathname + location.search);
    if (dest) {
      pendingPushDest = dest;
      history.replaceState(null, "", location.pathname);
    }
  } catch { /* URL estranha: segue sem destino */ }
}
if ("serviceWorker" in navigator && window.isSecureContext &&
    !(window.__TAURI__ && window.__TAURI__.core)) {
  // pós-2.29.0 (24): registra já (app.js é defer — DOM pronto),
  // sem esperar o window.load (imagens lentas adiavam o SW/push);
  // updateViaCache none: checagem de worker novo nunca vem do cache
  navigator.serviceWorker.register("/sw.js", { updateViaCache: "none" })
    .then((reg) => {
      reg.update().catch(() => {}); // worker novo entra sem prender o velho
    }).catch(() => { /* sem PWA: o FST funciona igual no navegador */ });
}

function hideBootSplash() {
  const el = $("boot-splash");
  if (el) el.remove();
}
document.addEventListener("DOMContentLoaded", () => {
  // 2.17.0 (item 27): init que lança mostra o problema na tela de
  // entrada em vez de deixar uma página morta sem explicação
  try { init(); }
  catch (e) {
    reportClientError("abrir o FST", e);
    try {
      const el = $("login-error");
      if (el) {
        el.textContent = "Algo falhou ao abrir o FST. Recarregue a página; se repetir, avise o dono do servidor.";
        el.classList.remove("hidden");
      }
    } catch {}
  } finally { hideBootSplash(); }
});
