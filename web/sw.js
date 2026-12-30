/* FST — service worker mínimo (PWA instalável no celular).
 *
 * Regra de ouro: NÃO guardar a página nem os assets em cache. Depois de
 * atualizar o servidor, todo mundo precisa receber a página nova — um
 * cache aqui prenderia a versão velha (era o item 9 da auditoria).
 * Por isso este worker só:
 *   1. deixa o navegador considerar o FST instalável;
 *   2. apaga caches de versões antigas ao ativar;
 *   3. busca tudo na rede (API/WebSocket/uploads nunca passam por cache);
 *   4. se a navegação falhar (servidor desligado ou link do túnel velho),
 *      mostra uma tela simples que procura o link atual publicado no
 *      repositório (o mesmo link-atual.txt que o app de PC usa) e, se
 *      houver um link novo diferente, redireciona para ele.
 */
const LINK_ATUAL_URL =
  "https://raw.githubusercontent.com/rafaelfelippepc-star/fst-discord/main/link-atual.txt";

// Item 37 (irmão): fetch do worker também tem prazo — túnel que
// congela não deixa a navegação em branco para sempre.
// 2.16.0 (item 13): o prazo vale só até os CABEÇALHOS chegarem.
// Antes o timer continuava armado durante o corpo e cortava o
// download de um anexo de 10 MB por túnel lento aos 30s (e a
// abertura lenta caía na tela de "fora do ar" aos 15s). Chegou a
// resposta, o corpo baixa no ritmo da conexão, sem corte. A
// reconstrução também preserva mode/redirect/referrer/credentials
// do pedido original (antes virava tudo same-origin/follow).
function fetchComPrazo(req, ms) {
  const controller = new AbortController();
  const timer = ms > 0 ? setTimeout(() => {
    try { controller.abort(); } catch {}
  }, ms) : null;
  // monta de url+cabeçalhos (fetch(req,{signal}) com mode navigate
  // pode lançar em alguns navegadores); Range de /uploads/ vai junto.
  // mode "navigate" não pode ser reconstruído: omite (vira cors
  // same-origin, que é o que a navegação p/ a própria origem faz).
  const init = {
    method: req.method,
    headers: req.headers,
    credentials: req.credentials || "same-origin",
    cache: req.cache,
    // navegação: segue redirect (manual devolveria opaqueredirect
    // e a página cairia no offline sem o servidor estar fora)
    redirect: req.mode === "navigate" ? "follow" : (req.redirect || "follow"),
    referrer: req.referrer || undefined,
    referrerPolicy: req.referrerPolicy || undefined,
    integrity: req.integrity || undefined,
    signal: controller.signal,
  };
  if (req.mode && req.mode !== "navigate") init.mode = req.mode;
  return fetch(req.url, init).then(
    (resp) => { if (timer) clearTimeout(timer); return resp; },
    (err) => { if (timer) clearTimeout(timer); throw err; },
  );
}

self.addEventListener("install", () => {
  self.skipWaiting();
});

self.addEventListener("activate", (event) => {
  event.waitUntil((async () => {
    try {
      const keys = await caches.keys();
      await Promise.all(keys
        .filter((k) => k.startsWith("fst-"))
        .map((k) => caches.delete(k)));
    } catch { /* sem Cache Storage: segue */ }
    // pós-2.29.0 (24): navigation preload — a navegação começa em
    // paralelo com a subida do worker (offline responde mais cedo)
    try {
      if (self.registration.navigationPreload)
        await self.registration.navigationPreload.enable();
    } catch { /* sem preload: fetch normal */ }
    await self.clients.claim();
  })());
});

function offlinePage() {
  const html = `<!DOCTYPE html>
<html lang="pt-BR"><head><meta charset="UTF-8">
<meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover">
<meta name="theme-color" content="#000000">
<title>FST — servidor indisponível</title>
<style>
  body{background:#000;color:#eee;font-family:system-ui,sans-serif;
       display:flex;min-height:100vh;min-height:100dvh;margin:0;
       align-items:center;justify-content:center;box-sizing:border-box;
       padding:env(safe-area-inset-top,0px) env(safe-area-inset-right,0px)
         env(safe-area-inset-bottom,0px) env(safe-area-inset-left,0px)}
  main{text-align:center;padding:24px;max-width:340px}
  .logo{width:96px;height:96px;border-radius:50%;background:#fff;color:#000;
       display:flex;align-items:center;justify-content:center;
       font-size:44px;font-weight:800;margin:0 auto}
  button{background:#fff;color:#000;border:0;border-radius:8px;
         padding:12px 20px;min-height:48px;font-size:16px;
         font-weight:700;cursor:pointer}
  p{color:#bbb;line-height:1.5}
</style></head><body><main>
<div class="logo" role="img" aria-label="FST">F</div>
<h1>FST fora do ar</h1>
<p id="msg" role="status" aria-live="polite">O servidor não respondeu neste endereço. Procurando o link atual…</p>
<button id="retry" type="button">Tentar de novo</button>
<script>
  var LINK_ATUAL_URL = ${JSON.stringify(LINK_ATUAL_URL)};
  function procurar() {
    var msg = document.getElementById("msg");
    msg.textContent = "Procurando o link atual do servidor…";
    var ctrl = ("AbortController" in window) ? new AbortController() : null;
    if (ctrl) setTimeout(function () { try { ctrl.abort(); } catch (e) {} }, 10000);
    fetch(LINK_ATUAL_URL + "?t=" + Date.now(),
      { cache: "no-store", signal: ctrl ? ctrl.signal : undefined })
      .then(function (r) { return r.ok ? r.text() : ""; })
      .then(function (texto) {
        var link = (texto || "").trim();
        if (/^https:\\/\\/[a-z0-9-]+(\\.[a-z0-9-]+)*\\.(trycloudflare\\.com|ngrok-free\\.app|ngrok\\.app|ngrok\\.io|pinggy\\.link|lhr\\.life)\\/?$/i.test(link) &&
            link.replace(/\\/$/, "") !== location.origin) {
          msg.textContent = "Achei o link novo. Abrindo…";
          location.replace(link);
          return;
        }
        msg.textContent = "Não achei um link novo. O servidor pode estar desligado — " +
          "peça para ligarem o FST e tente de novo.";
      })
      .catch(function () {
        msg.textContent = "Sem internet ou servidor desligado. Tente de novo daqui a pouco.";
      });
  }
  document.getElementById("retry").addEventListener("click", function () {
    location.reload();
  });
  procurar();
<\/script>
</main></body></html>`;
  return new Response(html, {
    status: 503,
    headers: { "Content-Type": "text/html; charset=utf-8", "Cache-Control": "no-store", "X-Content-Type-Options": "nosniff" },
  });
}

self.addEventListener("fetch", (event) => {
  const req = event.request;
  if (req.method !== "GET") return; // upload etc.: direto, sem worker
  const url = new URL(req.url);
  if (url.origin !== self.location.origin) return; // YouTube/GitHub: direto
  // API, uploads e o próprio worker: rede pura, nunca cache.
  // Anexo (download/vídeo): prazo longo só p/ os cabeçalhos; o
  // corpo de 10 MB por túnel lento não é cortado (item 13).
  if (url.pathname.startsWith("/uploads/")) {
    event.respondWith(fetchComPrazo(req, 120000));
    return;
  }
  if (url.pathname.startsWith("/api/") ||
      url.pathname === "/ws" || url.pathname === "/sw.js") {
    event.respondWith(fetchComPrazo(req, 30000));
    return;
  }
  if (req.mode === "navigate") {
    event.respondWith((async () => {
      try {
        // pós-2.29.0 (24): offline não espera 45s — 12s até os
        // cabeçalhos (preload quando houver) e cai na tela que
        // procura o link atual; túnel lento-mas-vivo acima disso
        // mostra essa tela com "Tentar de novo" em vez de branco.
        // Pós-2.30.1 (11): teto TOTAL único de 12s — antes o
        // preload estourava 12s e o fetch de reserva ganhava
        // outros 12s (~24s de tela em branco). O fetch só entra
        // com o tempo que sobrou do mesmo prazo.
        const deadline = Date.now() + 12000;
        let resp = null;
        if (event.preloadResponse) {
          let timer = null;
          try {
            resp = await Promise.race([
              event.preloadResponse,
              new Promise((_, reject) => {
                timer = setTimeout(
                  () => reject(new Error("prazo")),
                  Math.max(0, deadline - Date.now()));
              }),
            ]);
          } catch { resp = null; } finally { clearTimeout(timer); }
        }
        // Auditoria pós-2.32.0 (34): preload que responde 5xx
        // (túnel morto no instante do preload, servidor voltando
        // logo depois) também tenta o fetch de reserva com o tempo
        // que sobrou do teto — antes caía direto na tela offline.
        if (!resp || (!resp.ok && resp.status >= 500)) {
          if (resp && resp.body) {
            try { resp.body.cancel(); } catch { /* corpo do 5xx */ }
          }
          const remaining = deadline - Date.now();
          if (remaining <= 0) {
            if (!resp) return offlinePage();
          } else {
            try {
              const reserva = await fetchComPrazo(req, remaining);
              if (reserva) resp = reserva;
            } catch {
              if (!resp) return offlinePage();
              // reserva falhou e o preload era 5xx: offline abaixo
            }
          }
        }
        // Túnel morto costuma responder 5xx (ex.: 530 do Cloudflare):
        // trata como fora do ar em vez de mostrar a página de erro
        // dele. Etapa B (74): 404/401/403 é o servidor RESPONDENDO —
        // mostra a página dele, não "fora do ar" p/ sempre.
        if (!resp.ok && resp.status >= 500) return offlinePage();
        return resp;
      } catch {
        return offlinePage();
      }
    })());
    return;
  }
  // Assets estaticos (app.js, style.css, logo/avatar, icones,
  // manifest, wasm): pos-2.22.0 (41) o worker NAO intercepta — sem
  // respondWith o navegador busca direto (no-cache + ETag do
  // servidor revalidam igual), sem o custo do worker por GET.
});

// Pós-2.23.0 (36): URL do push só vale se for da própria origem —
// payload fora do padrão não abre site externo ao tocar.
function safePushUrl(raw) {
  try {
    const url = new URL(String(raw || "/"), self.location.origin);
    if (url.origin !== self.location.origin) return "/";
    return url.pathname + url.search + url.hash;
  } catch { return "/"; }
}

// Notificação push (menção/DM/chamada com o app fechado): o servidor
// manda o payload cifrado; aqui só mostra e, ao tocar, foca/abre o FST.
self.addEventListener("push", (event) => {
  let data = {};
  try { data = event.data ? event.data.json() : {}; } catch { /* payload estranho */ }
  const title = data.title || "FST";
  // pós-2.29.0 (24): silent/ações só se o servidor pedir, com
  // sanitização (máx. 2 ações, textos curtos, ids conhecidos) —
  // payload estranho não inventa botão nem silencia à força.
  const silent = data.silent === true;
  const actions = Array.isArray(data.actions)
    ? data.actions
        .filter((a) => a && ["open", "dismiss"].includes(a.action) &&
          typeof a.title === "string" && a.title.trim())
        .slice(0, 2)
        .map((a) => ({ action: a.action,
          title: a.title.trim().slice(0, 32) }))
    : [];
  const options = {
    body: data.body || "Você tem novidade no FST.",
    icon: "/icon-192.png",
    // 2.35.0 (24): sem badge colorido — o Android mascara o badge
    // como monocromatico e o icone colorido virava borrao; sem o
    // campo ele usa o padrao. Badge proprio exige icone novo
    // monocromatico + entrada na lista embutida do servidor.
    tag: data.tag || "fst",
    renotify: !silent,
    silent,
    timestamp: Date.now(),
    data: { url: safePushUrl(data.url) },
  };
  if (actions.length) options.actions = actions;
  event.waitUntil(self.registration.showNotification(title, options));
});

// pós-2.31.1 (12): janela da mesma origem nem sempre é o app —
// anexo/upload aberto em aba (/uploads/...) ou a página "fora do
// ar" (servida em /) recebiam o foco e a conversa nunca abria.
// Só a casca do app ("/" ou "/index.html") é candidata, e ela
// precisa CONFIRMAR o recebimento (ack por MessageChannel):
// sem ack em 1s, tenta a próxima e, no fim, abre janela nova.
function isAppWindowClient(client) {
  try {
    const u = new URL(client.url);
    return u.origin === self.location.origin &&
      (u.pathname === "/" || u.pathname === "/index.html");
  } catch { return false; }
}
function postOpenDestAndWaitAck(client, url) {
  // Auditoria pós-2.32.0 (35): o ack pode chegar DEPOIS do prazo
  // (página ocupada) — o estado fica observável p/ quem chamou
  // conferir de novo antes de abrir janela nova e duplicar o app.
  const state = { acked: false };
  state.promise = new Promise((resolve) => {
    let done = false;
    const finish = (ok) => { if (!done) { done = true; resolve(ok); } };
    try {
      const channel = new MessageChannel();
      channel.port1.onmessage = (e) => {
        if (e.data && e.data.type === "fst-open-dest-ack")
          state.acked = true;
        finish(state.acked);
      };
      setTimeout(() => finish(false), 1500);
      client.postMessage({ type: "fst-open-dest", url },
        [channel.port2]);
    } catch { finish(false); }
  });
  return state;
}

self.addEventListener("notificationclick", (event) => {
  event.notification.close();
  if (event.action === "dismiss") return; // (24) só dispensa
  const url = safePushUrl(
    event.notification.data && event.notification.data.url);
  event.waitUntil((async () => {
    const windows = await self.clients.matchAll({ type: "window", includeUncontrolled: true });
    // (12) só janelas do app; visível/focada primeiro
    const appWindows = windows
      .filter((c) => "focus" in c && isAppWindowClient(c))
      .sort((a, b) =>
        ((b.visibilityState === "visible") - (a.visibilityState === "visible")) ||
        ((b.focused === true) - (a.focused === true)));
    const ackStates = [];
    for (const client of appWindows) {
      try {
        // Etapa B (74): focus() pode rejeitar (janela sem permissão/
        // fechando) — tenta a próxima e, no fim, abre uma nova em
        // vez de o toque na notificação não fazer nada
        await client.focus();
      } catch { continue; }
      // item 70: aberto só focava — agora navega para a conversa.
      // (12) sem ack (página offline/versão antiga sem listener),
      // não conta como entregue: segue p/ próxima/abrir nova
      const ack = postOpenDestAndWaitAck(client, url);
      ackStates.push(ack);
      if (await ack.promise) return;
    }
    // (35) janela focada com ack atrasado: última conferência com
    // graça curta antes de abrir outra — ack tardio = já entregue,
    // nada de janela duplicada. Sem janela focada, abre já.
    if (ackStates.length) {
      await new Promise((resolve) => setTimeout(resolve, 1000));
      if (ackStates.some((a) => a.acked)) return;
    }
    // fechado (ou nenhuma janela do app confirmou): abre no destino
    if (self.clients.openWindow) {
      try { await self.clients.openWindow(url); } catch { /* sem janela */ }
    }
  })());
});

// Item 41: o navegador pode trocar a inscrição de push sozinho
// (rotação). Reinscreve com as mesmas opções e avisa as janelas
// abertas p/ reenviarem ao servidor; com o app fechado, a próxima
// abertura sincroniza (syncPushSubscription no cliente).
self.addEventListener("pushsubscriptionchange", (event) => {
  event.waitUntil((async () => {
    try {
      const options = event.oldSubscription && event.oldSubscription.options;
      const sub = event.newSubscription ||
        (options
          ? await self.registration.pushManager.subscribe(options)
          : null);
      const windows = await self.clients.matchAll({
        type: "window", includeUncontrolled: true,
      });
      for (const client of windows) {
        try {
          client.postMessage({
            type: "fst-push-rotated",
            endpoint: sub ? sub.endpoint : "",
          });
        } catch { /* janela fechando */ }
      }
    } catch { /* sem reinscrição agora: cliente sincroniza ao abrir */ }
  })());
});
