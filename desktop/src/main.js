"use strict";
// Tela de configuração do FST desktop. Fala com o Rust por comandos Tauri
// (get_config / save_config / connect). Sem bundler: usa o shim minimo
// window.__TAURI__ injetado pelo Rust (withGlobalTauri desligado).

const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);

let config = null;
let capturingField = null;
// Atalhos/campos que o usuário realmente mexeu NESTA janela desde
// que ela abriu (ou desde o último salvar), com contador de edição.
// Só esses vão no save_config: os demais podem ter sido
// sincronizados pela página/outra janela depois que ela abriu, e
// salvar aqui não pode reverter o que foi sincronizado (o Rust
// mescla sobre a configuração atual; campo ausente = mantém).
// O contador protege edição feita DURANTE o save (item 42).
const atalhosMexidos = new Map();
const camposMexidos = new Map();
function marcarMexido(mapa, campo) {
  mapa.set(campo, (mapa.get(campo) || 0) + 1);
}

function setStatus(texto, erro) {
  const el = $("status");
  el.textContent = texto || "";
  el.className = erro ? "erro" : "ok";
}

function renderShortcuts() {
  document.querySelectorAll(".capture").forEach((btn) => {
    const valor = config[btn.dataset.field];
    btn.textContent = capturingField === btn.dataset.field
      ? "aperte a tecla… (Esc cancela)"
      : (valor || "nenhum");
    btn.classList.toggle("capturing", capturingField === btn.dataset.field);
  });
}

function urlDoCampo() {
  let url = $("server-url").value.trim();
  if (url && !/^https?:\/\//i.test(url)) {
    // Dominio pelado (27): publico vira https (senha nunca vai em
    // HTTP puro por esquecimento do esquema); localhost/IP
    // privado da rede local continua http, como o servidor local.
    const host = url.split(/[/?#]/)[0].split("@").pop()
      .replace(/:\d+$/, "").replace(/^\[|\]$/g, "").toLowerCase();
    const privado = host === "localhost" || host.endsWith(".local") ||
      host === "::1" || /^127\./.test(host) || /^10\./.test(host) ||
      /^192\.168\./.test(host) ||
      /^172\.(1[6-9]|2\d|3[01])\./.test(host) ||
      !host.includes(".");
    url = (privado ? "http://" : "https://") + url;
  }
  return url;
}
const CAMPOS_FORM = {
  server_url: () => urlDoCampo(),
  autostart: () => $("autostart").checked,
  autostart_minimized: () => $("autostart-minimized").checked,
  minimize_to_tray: () => $("minimize-to-tray").checked,
  update_defer_voice: () => $("update-defer-voice").checked,
};
function readForm({ excluirServidor = false } = {}) {
  const parcial = {};
  for (const campo of camposMexidos.keys()) {
    if (excluirServidor && campo === "server_url") continue;
    parcial[campo] = CAMPOS_FORM[campo]();
  }
  for (const campo of atalhosMexidos.keys()) {
    parcial[campo] = config[campo] || "";
  }
  return parcial;
}
function preencherForm(cfg, { soNaoMexidos = false } = {}) {
  const pode = (campo) => !soNaoMexidos || !camposMexidos.has(campo);
  if (pode("server_url")) $("server-url").value = cfg.server_url || "";
  if (pode("autostart")) $("autostart").checked = !!cfg.autostart;
  if (pode("autostart_minimized")) {
    $("autostart-minimized").checked = cfg.autostart_minimized !== false;
  }
  if (pode("minimize_to_tray")) {
    $("minimize-to-tray").checked = cfg.minimize_to_tray !== false;
  }
  if (pode("update_defer_voice")) {
    $("update-defer-voice").checked = cfg.update_defer_voice !== false;
  }
}

async function save(opcoes) {
  const parcial = readForm(opcoes);
  const fotoCampos = new Map(camposMexidos);
  const fotoAtalhos = new Map(atalhosMexidos);
  const fotoValores = {};
  for (const campo of Object.keys(CAMPOS_FORM)) {
    fotoValores[campo] = CAMPOS_FORM[campo]();
  }
  // save_config devolve "" se tudo valeu, ou um aviso legível se
  // algum atalho global falhou (configuração FOI salva). Erro de
  // verdade (não conseguiu salvar) rejeita.
  const aviso = await invoke("save_config", { config: parcial });
  // Só limpa o que foi salvo e NÃO foi mexido de novo durante o
  // save (42): edição feita enquanto salvava continua pendente e
  // não é sobrescrita pelo reler abaixo.
  for (const [campo, contador] of fotoCampos) {
    if (camposMexidos.get(campo) === contador &&
        CAMPOS_FORM[campo]() === fotoValores[campo]) {
      camposMexidos.delete(campo);
    }
  }
  for (const [campo, contador] of fotoAtalhos) {
    if (atalhosMexidos.get(campo) === contador) {
      atalhosMexidos.delete(campo);
    }
  }
  try {
    const atual = await invoke("get_config");
    for (const campo of atalhosMexidos.keys()) atual[campo] = config[campo];
    config = atual;
  } catch {
    config = { ...config, ...parcial };
  }
  preencherForm(config, { soNaoMexidos: true });
  renderShortcuts();
  return aviso || "";
}

// Link automatico: quem hospeda publica o link atual do tunel no
// repositorio (link-atual.txt, gravado pelo INICIAR-COM-LINK.bat a
// cada ligacao). Se o endereco salvo for um link de tunel (que muda
// sempre) ou estiver vazio, o app busca o atual e conecta sozinho.
// Endereco local (localhost) ou fixo nao e mexido.
const LINK_ATUAL_URL =
  "https://raw.githubusercontent.com/rafaelfelippepc-star/fst-discord/main/link-atual.txt";

async function detectarLinkAtual() {
  try {
    // Timeout cobre tambem o corpo (41).
    const texto = (await fetchTextoComTimeout(
      LINK_ATUAL_URL + "?t=" + Date.now(), 10000)).trim();
    return (/^https:\/\/[a-z]+(-[a-z]+){2,}\.trycloudflare\.com$/.test(texto) ||
      /^https:\/\/[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$/.test(texto))
      ? texto : null;
  } catch {
    return null;
  }
}

function usaLinkDeTunel(url) {
  // Item 11/40: tunel pelo HOST exato (sufixo), nao substring —
  // dominio proprio com "trycloudflare.com" no caminho nao e
  // sequestrado p/ a busca automatica.
  if (!url) return true;
  try {
    const host = new URL(url).hostname.toLowerCase();
    return [".trycloudflare.com", ".ngrok-free.app", ".ngrok.app",
      ".ngrok.io"].some((sufixo) => host.endsWith(sufixo));
  } catch {
    return false;
  }
}

// Valida se o servidor do link está mesmo no ar ANTES de navegar
// (senão a janela cai na página de erro do túnel e para de
// procurar). Em camadas: fetch /api/health legível decide; rejeitou
// (CORS/rede), fetch no-cors; resolveu opaco, prova final com
// /logo.png como imagem (só o FST de verdade carrega).
async function fetchComTimeout(url, opcoes, ms) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), ms);
  try {
    return await fetch(url, { ...opcoes, signal: ctrl.signal, cache: "no-store" });
  } finally {
    clearTimeout(timer);
  }
}
async function fetchTextoComTimeout(url, ms) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), ms);
  try {
    const r = await fetch(url, { signal: ctrl.signal, cache: "no-store" });
    if (!r.ok) throw new Error("HTTP " + r.status);
    // Teto de bytes (34): link-atual.txt tem ~50 bytes; corpo
    // gigante (repo/redirect adulterado) nao enche a memoria.
    const TETO = 4096;
    if (!r.body || !r.body.getReader) {
      const texto = await r.text();
      if (texto.length > TETO) throw new Error("resposta grande demais");
      return texto;
    }
    const leitor = r.body.getReader();
    const decodificador = new TextDecoder();
    let texto = "";
    for (;;) {
      const { done, value } = await leitor.read();
      if (done) break;
      texto += decodificador.decode(value, { stream: true });
      if (texto.length > TETO) {
        try { await leitor.cancel(); } catch { /* ja fechou */ }
        throw new Error("resposta grande demais");
      }
    }
    return texto + decodificador.decode();
  } finally {
    clearTimeout(timer);
  }
}

function imagemCarrega(url, ms) {
  return new Promise((resolve) => {
    const img = new Image();
    let resolvido = false;
    const fim = (ok) => {
      if (resolvido) return;
      resolvido = true;
      clearTimeout(timer);
      img.onload = img.onerror = null;
      resolve(ok);
    };
    const timer = setTimeout(() => { img.src = ""; fim(false); }, ms);
    img.onload = () => fim(true);
    img.onerror = () => fim(false);
    img.src = url;
  });
}

async function servidorResponde(link) {
  const health = link.replace(/\/+$/, "") + "/api/health";
  try {
    const r = await fetchComTimeout(health, {}, 5000);
    if (!r.ok) return false;
    // Corpo legivel tem que ser o health do FST (27): 200 de outro
    // servico na mesma porta nao prova servidor FST no ar.
    const corpo = await r.text().catch(() => "");
    if (corpo) return /"status"\s*:\s*"ok"/.test(corpo);
    return true;
  } catch {
    // Sem CORS (caso atual) ou rede fora: segue para as provas.
  }
  try {
    await fetchComTimeout(health, { mode: "no-cors" }, 5000);
  } catch {
    return false;
  }
  return imagemCarrega(
    link.replace(/\/+$/, "") + "/logo.png?t=" + Date.now(), 5000);
}

// Busca insistente do link (só na janela main): repete a cada ~20s
// até conectar. Para ao conectar ou quando o usuário conecta um
// endereço manual (que nunca é atropelado).
const BUSCA_LINK_INTERVALO_MS = 20000;
function buscaLinkIntervalo(tentativa) {
  // Backoff com teto (34): 20s no comeco (servidor ligando), depois
  // 60s, 2min e teto de 5min — deixar o app aberto a noite toda
  // nao martela o GitHub/tunel a cada 20s p/ sempre. Conecta do
  // mesmo jeito quando o servidor subir, so demora ate o teto.
  if (tentativa > 60) return 300000;
  if (tentativa > 30) return 120000;
  if (tentativa > 15) return 60000;
  return BUSCA_LINK_INTERVALO_MS;
}
let buscaLinkGeracao = 0;
let buscaLinkTimer = null;
let buscaLinkAtiva = false;
let enderecoEditadoManual = false;

function pararBuscaLink() {
  buscaLinkAtiva = false;
  buscaLinkGeracao++;
  if (buscaLinkTimer) {
    clearTimeout(buscaLinkTimer);
    buscaLinkTimer = null;
  }
}

function agendarBusca(geracao, tentativa) {
  if (buscaLinkTimer) clearTimeout(buscaLinkTimer);
  buscaLinkTimer = setTimeout(
    () => tentarLinkAutomatico(geracao, tentativa),
    buscaLinkIntervalo(tentativa - 1));
}

// Conectar manual que falha NÃO mata a busca automática (72).
function retomarBuscaLink(motivo) {
  const geracao = buscaLinkGeracao;
  buscaLinkAtiva = true;
  setStatus(motivo + " Retomei a busca automática do link: conecto " +
    "sozinho quando o servidor ligar (apague o campo para isso) ou " +
    "corrija o endereço e clique em Salvar e conectar.", true);
  agendarBusca(geracao, 2);
}

async function tentarLinkAutomatico(geracao, tentativa) {
  if (geracao !== buscaLinkGeracao) return;
  buscaLinkAtiva = true;
  setStatus("Procurando o servidor… tentativa " + tentativa +
    ". Pode deixar aberto: conecto sozinho quando ele ligar " +
    "(ou digite um endereço manual acima).");
  let link = await detectarLinkAtual();
  if (geracao !== buscaLinkGeracao) return;
  if (!link && config.server_url && usaLinkDeTunel(config.server_url)) {
    link = config.server_url;
  }
  if (link) {
    if (!enderecoEditadoManual) $("server-url").value = link;
    if (await servidorResponde(link)) {
      if (geracao !== buscaLinkGeracao) return;
      if (enderecoEditadoManual) {
        setStatus("O servidor já ligou (" + link + "), mas você digitou " +
          "um endereço manual. Clique em \"Salvar e conectar\" para usar " +
          "o seu, ou apague o campo para eu conectar no automático.", true);
      } else {
        pararBuscaLink();
        setStatus("Servidor encontrado. Conectando…");
        const geracaoConnect = buscaLinkGeracao;
        try {
          // Connect prova que responde e só então salva (43); se o
          // usuário conectar manual no meio, não atropela (41).
          if (geracaoConnect !== buscaLinkGeracao) return;
          await invoke("connect", { url: link });
          config.server_url = link;
          return;
        } catch (e) {
          setStatus("Achei o servidor, mas não consegui conectar: " + e +
            " Tentando de novo em breve…", true);
          buscaLinkAtiva = true;
          agendarBusca(buscaLinkGeracao, tentativa + 1);
          return;
        }
      }
    } else if (geracao === buscaLinkGeracao) {
      setStatus("Procurando o servidor… tentativa " + tentativa +
        ": link publicado, mas o servidor ainda não respondeu. " +
        "Nova busca em breve.");
    }
  } else if (geracao === buscaLinkGeracao) {
    setStatus("Procurando o servidor… tentativa " + tentativa +
      ": ele ainda não ligou ou o link não foi publicado. " +
      "Nova busca em breve — pode deixar aberto.");
  }
  if (geracao !== buscaLinkGeracao) return;
  agendarBusca(geracao, tentativa + 1);
}

let initTentativas = 0;
async function init() {
  try {
    config = await invoke("get_config");
  } catch (e) {
    setStatus("Não consegui ler a configuração: " + e +
      " Tentando de novo em breve…", true);
    initTentativas++;
    setTimeout(init, buscaLinkIntervalo(initTentativas));
    return;
  }
  preencherForm(config);
  renderShortcuts();
  ligarBotoes();
  if (config.server_url && !usaLinkDeTunel(config.server_url)) {
    // Servidor fixo salvo: o Rust ja provou antes de navegar; se
    // estamos na tela local, ele nao respondeu (27). Avisa e
    // reprova com backoff ate voltar, sem trocar p/ outro servidor.
    const rotuloFixo = window.__TAURI__.window.getCurrentWindow().label;
    if (rotuloFixo === "main") {
      reprovarServidorFixo(1);
    }
  }
  if (usaLinkDeTunel(config.server_url)) {
    const rotulo = window.__TAURI__.window.getCurrentWindow().label;
    if (rotulo === "main") {
      tentarLinkAutomatico(buscaLinkGeracao, 1);
    } else {
      setStatus("Procurando o link atual do servidor…");
      const link = await detectarLinkAtual();
      if (link) {
        if (!enderecoEditadoManual) $("server-url").value = link;
        setStatus("Link atual do servidor detectado e preenchido acima.");
      } else {
        setStatus("Servidor ainda não ligou ou link não publicado. " +
          "Digite o endereço manualmente ou abra de novo depois.", true);
      }
    }
  }
}

async function reprovarServidorFixo(tentativa) {
  const url = config && config.server_url;
  if (!url || usaLinkDeTunel(url)) return;
  setStatus("O servidor salvo (" + url + ") ainda não respondeu. " +
    "Tentativa " + tentativa + ": conecto sozinho quando ele voltar, " +
    "ou corrija o endereço acima.", true);
  if (await servidorResponde(url)) {
    if (enderecoEditadoManual) return;
    try {
      await invoke("connect", { url });
      return;
    } catch { /* segue reprova */ }
  }
  setTimeout(() => reprovarServidorFixo(tentativa + 1),
    buscaLinkIntervalo(tentativa));
}

let botoesLigados = false;
function ligarBotoes() {
  if (botoesLigados) return; // retry do init não duplica listeners
  botoesLigados = true;
  // Voltou p/ esta janela: mostra o que está valendo agora, sem
  // atropelar campo mexido aqui e ainda não salvo (42).
  window.addEventListener("focus", async () => {
    if (!config || capturingField) return;
    try {
      const atual = await invoke("get_config");
      for (const campo of ["ptt_shortcut", "ptt_mouse", "mute_shortcut",
                           "deafen_shortcut"]) {
        if (!atalhosMexidos.has(campo)) config[campo] = atual[campo];
      }
      config = { ...atual, ...Object.fromEntries(
        [...atalhosMexidos.keys()].map((c) => [c, config[c]])) };
      preencherForm(config, { soNaoMexidos: true });
      renderShortcuts();
    } catch { /* mantém o que está na tela */ }
  });

  $("server-url").addEventListener("input", (e) => {
    enderecoEditadoManual = e.target.value.trim() !== "";
    marcarMexido(camposMexidos, "server_url");
  });
  for (const [id, campo] of [["autostart", "autostart"],
      ["autostart-minimized", "autostart_minimized"],
      ["minimize-to-tray", "minimize_to_tray"],
      ["update-defer-voice", "update_defer_voice"]]) {
    $(id).addEventListener("change", () =>
      marcarMexido(camposMexidos, campo));
  }

  $("btn-update").addEventListener("click", async () => {
    const btn = $("btn-update");
    if (btn.disabled) return;
    btn.disabled = true;
    setStatus("Verificando atualização…");
    try {
      const started = await invoke("verificar_atualizacao_agora");
      setStatus(started === false
        ? "Já tem uma verificação aberta — feche o aviso para verificar de novo."
        : "Verificação concluída.");
    } catch (e) { setStatus(String(e), true); }
    finally { btn.disabled = false; }
  });

  let salvando = false;
  async function comTravaSalvar(acao) {
    if (salvando) return;
    salvando = true;
    $("btn-save").disabled = true;
    $("btn-connect").disabled = true;
    try {
      await acao();
    } finally {
      salvando = false;
      $("btn-save").disabled = false;
      $("btn-connect").disabled = false;
    }
  }

  $("btn-save").addEventListener("click", () => comTravaSalvar(async () => {
    try {
      const aviso = await save();
      if (aviso) setStatus("Configurações salvas, mas: " + aviso, true);
      else setStatus("Configurações salvas. Atalhos globais já valendo.");
    } catch (e) {
      setStatus(String(e), true);
    }
  }));

  $("btn-connect").addEventListener("click", () => comTravaSalvar(async () => {
    // Manual pausa a busca; se falhar, ela RETOMA (72). Endereço
    // morto não é salvo nem navegado (43): https provado aqui
    // (health+logo), http provado no Rust (connect) antes de salvar.
    const buscaEstavaAtiva = buscaLinkAtiva;
    pararBuscaLink();
    try {
      const url = urlDoCampo();
      if (!url) throw "Digite o endereço do servidor.";
      setStatus("Conferindo se o servidor responde em " + url + " …");
      if (url.startsWith("https://") && !(await servidorResponde(url))) {
        throw "O servidor não respondeu nesse endereço. Confira se " +
          "ele está ligado e se o endereço está certo. Nada foi salvo.";
      }
      const aviso = await save({ excluirServidor: true });
      setStatus((aviso ? aviso + " " : "") +
        "Conectando em " + url + " …", !!aviso);
      await invoke("connect", { url });
      config.server_url = url;
      camposMexidos.delete("server_url");
    } catch (e) {
      if (buscaEstavaAtiva) retomarBuscaLink(String(e));
      else setStatus(String(e), true);
    }
  }));

  document.querySelectorAll(".capture").forEach((btn) => {
    btn.addEventListener("click", () => {
      capturingField = btn.dataset.field;
      renderShortcuts();
      btn.blur();
    });
    btn.addEventListener("mousedown", (e) => {
      if (capturingField !== btn.dataset.field || e.button === 0) return;
      e.preventDefault();
      if (btn.dataset.field === "ptt_mouse") {
        const nome = { 1: "Mouse3", 2: "Mouse2", 3: "Mouse4", 4: "Mouse5" }[e.button];
        if (!nome) return;
        config.ptt_mouse = nome;
        marcarMexido(atalhosMexidos, "ptt_mouse");
        capturingField = null;
        renderShortcuts();
        setStatus("Botão do mouse definido: " + nome + ". Clique em Salvar para valer.");
      } else {
        setStatus("Esse atalho é de teclado. Para o mouse, use o campo " +
          "\"Apertar para falar (mouse)\".", true);
      }
    });
    btn.addEventListener("contextmenu", (e) => {
      if (capturingField === btn.dataset.field) e.preventDefault();
    });
  });

  window.addEventListener("keydown", (e) => {
    if (!capturingField) return;
    e.preventDefault();
    if (e.key === "Escape") {
      capturingField = null;
      renderShortcuts();
      return;
    }
    if (e.key === "Backspace" || e.key === "Delete") {
      config[capturingField] = "";
      marcarMexido(atalhosMexidos, capturingField);
      capturingField = null;
      renderShortcuts();
      setStatus("Atalho apagado. Clique em Salvar para valer.");
      return;
    }
    if (capturingField === "ptt_mouse") return;
    const acelerador = acceleratorFromEvent(e);
    if (!acelerador) return;
    config[capturingField] = acelerador;
    marcarMexido(atalhosMexidos, capturingField);
    capturingField = null;
    renderShortcuts();
    setStatus("Atalho definido: " + acelerador + ". Clique em Salvar para valer.");
  }, true);
}

// Converte o keydown no formato acelerador do Tauri ("F9",
// "Ctrl+Shift+M"). Devolve null se só um modificador foi apertado.
function acceleratorFromEvent(e) {
  const code = e.code || "";
  if (["ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight",
       "AltLeft", "AltRight", "MetaLeft", "MetaRight"].includes(code)) {
    return null;
  }
  let tecla = null;
  if (/^Key[A-Z]$/.test(code)) tecla = code.slice(3);
  else if (/^Digit[0-9]$/.test(code)) tecla = code.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) tecla = code;
  else if (/^Numpad[0-9]$/.test(code)) tecla = "Num" + code.slice(6);
  else {
    const mapa = {
      Space: "Space", Enter: "Enter", Tab: "Tab", CapsLock: "CapsLock",
      ArrowUp: "Up", ArrowDown: "Down", ArrowLeft: "Left", ArrowRight: "Right",
      Home: "Home", End: "End", PageUp: "PageUp", PageDown: "PageDown",
      Insert: "Insert", Pause: "Pause", ScrollLock: "ScrollLock",
      Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]",
      Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/",
      Backslash: "\\", Backquote: "`",
    };
    tecla = mapa[code] || null;
  }
  if (!tecla) return null;
  const partes = [];
  if (e.ctrlKey) partes.push("Ctrl");
  if (e.altKey) partes.push("Alt");
  if (e.shiftKey) partes.push("Shift");
  if (e.metaKey) partes.push("Super");
  partes.push(tecla);
  return partes.join("+");
}

document.addEventListener("DOMContentLoaded", init);
