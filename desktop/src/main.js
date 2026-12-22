"use strict";
// Tela de configuração do FST desktop. Fala com o Rust por comandos Tauri
// (get_config / save_config / connect). Sem bundler: usa o global
// window.__TAURI__ (withGlobalTauri no tauri.conf.json).

const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);

let config = null;
let capturingField = null;
// Atalhos que o usuário realmente mexeu NESTA janela desde que ela
// abriu (ou desde o último salvar). Só esses vão no save_config: os
// demais podem ter sido sincronizados pela página do FST depois que a
// janela abriu, e salvar aqui não pode reverter o que ela sincronizou
// (o Rust mescla sobre a configuração atual; campo ausente = mantém).
const atalhosMexidos = new Set();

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

// Só os campos que esta janela edita: endereço/comportamento sempre
// (a página não sincroniza esses), atalhos só os mexidos aqui.
// Presença de jogo e atalhos não mexidos nem são enviados — o Rust
// mantém o que está valendo (sincronizado pela página).
function readForm() {
  let url = $("server-url").value.trim();
  if (url && !/^https?:\/\//i.test(url)) url = "http://" + url;
  const parcial = {
    server_url: url,
    autostart: $("autostart").checked,
    autostart_minimized: $("autostart-minimized").checked,
    minimize_to_tray: $("minimize-to-tray").checked,
    update_defer_voice: $("update-defer-voice").checked,
  };
  for (const campo of atalhosMexidos) parcial[campo] = config[campo] || "";
  return parcial;
}

async function save() {
  const parcial = readForm();
  // save_config devolve "" se tudo valeu, ou um aviso legível se algum
  // atalho global falhou (tecla ocupada) — nesse caso a configuração FOI
  // salva e os demais atalhos valem; o aviso é mostrado, sem travar o
  // "Salvar e conectar". Erro de verdade (não conseguiu salvar) rejeita.
  const aviso = await invoke("save_config", { config: parcial });
  atalhosMexidos.clear();
  // Relê o que ficou valendo (inclui o que a página sincronizou por
  // trás) p/ a janela mostrar o estado real, não o de quando abriu.
  try {
    config = await invoke("get_config");
  } catch {
    config = { ...config, ...parcial };
  }
  $("server-url").value = config.server_url || "";
  $("autostart").checked = !!config.autostart;
  $("autostart-minimized").checked = config.autostart_minimized !== false;
  $("minimize-to-tray").checked = config.minimize_to_tray !== false;
  $("update-defer-voice").checked = config.update_defer_voice !== false;
  renderShortcuts();
  return aviso || "";
}

// Link automatico: quem hospeda publica o link atual do tunel no
// repositorio (link-atual.txt, gravado pelo INICIAR-COM-LINK.bat a cada
// ligacao). Se o endereco salvo for um link de tunel (que muda sempre)
// ou estiver vazio, o app busca o atual e conecta sozinho. Endereco
// local (localhost) ou fixo nao e mexido.
const LINK_ATUAL_URL =
  "https://raw.githubusercontent.com/rafaelfelippepc-star/fst-discord/main/link-atual.txt";

async function detectarLinkAtual() {
  try {
    // com prazo (72): fetch pendurado não trava a busca para sempre
    const r = await fetchComTimeout(
      LINK_ATUAL_URL + "?t=" + Date.now(), {}, 10000);
    if (!r.ok) return null;
    const texto = (await r.text()).trim();
    // Etapa D (11): link publicado pode ser trycloudflare ou ngrok
    return (/^https:\/\/[a-z]+(-[a-z]+){2,}\.trycloudflare\.com$/.test(texto) ||
      /^https:\/\/[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$/.test(texto))
      ? texto : null;
  } catch {
    return null;
  }
}

function usaLinkDeTunel(url) {
  // Etapa D (11): ngrok salvo tambem e tunel que muda/morre — sem
  // isto o app navegava direto p/ o ngrok morto e nunca procurava
  // o link atual publicado.
  return !url || /trycloudflare\.com|ngrok(-free)?\.(app|io)/.test(url);
}

// Valida se o servidor do link está mesmo no ar ANTES de navegar (senão a
// janela cai na página de erro do túnel e para de procurar). Sem CORS no
// servidor, um fetch comum é bloqueado pelo navegador mesmo com o
// servidor ligado, e um fetch "no-cors" resolve com resposta opaca até
// para o erro 530 do Cloudflare (túnel morto) — nenhum dos dois sozinho
// distingue "ligado" de "morto". Por isso, em camadas:
//   1. fetch em /api/health: se o servidor um dia tiver CORS, a resposta
//      é legível e r.ok decide (definitivo);
//   2. rejeitou (CORS ou rede): fetch "no-cors" — se rejeitar também, é
//      falha de rede de verdade (DNS/conexão), servidor fora do ar;
//   3. resolveu opaco (algo respondeu HTTP, pode ser o 530): prova final
//      carregando /logo.png como imagem — só carrega se quem respondeu
//      for o servidor FST de verdade; a página de erro do túnel é HTML
//      e dispara onerror.
async function fetchComTimeout(url, opcoes, ms) {
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), ms);
  try {
    return await fetch(url, { ...opcoes, signal: ctrl.signal, cache: "no-store" });
  } finally {
    clearTimeout(timer);
  }
}

function imagemCarrega(url, ms) {
  return new Promise((resolve) => {
    const img = new Image();
    const timer = setTimeout(() => { img.src = ""; resolve(false); }, ms);
    img.onload = () => { clearTimeout(timer); resolve(true); };
    img.onerror = () => { clearTimeout(timer); resolve(false); };
    img.src = url;
  });
}

async function servidorResponde(link) {
  const health = link.replace(/\/+$/, "") + "/api/health";
  try {
    const r = await fetchComTimeout(health, {}, 5000);
    return r.ok; // servidor com CORS: resposta legível decide
  } catch {
    // Sem CORS (caso atual) ou rede fora: segue para as provas abaixo.
  }
  try {
    await fetchComTimeout(health, { mode: "no-cors" }, 5000);
  } catch {
    return false; // nem o túnel respondeu: ainda não ligou
  }
  // Resposta opaca: confirma que é o FST mesmo, não o erro do túnel.
  return imagemCarrega(
    link.replace(/\/+$/, "") + "/logo.png?t=" + Date.now(), 5000);
}

// Busca insistente do link (só na janela main): se o servidor ainda não
// ligou, repete a cada ~20s até conectar, sem precisar fechar/abrir o
// app. Para ao conectar ou quando o usuário conecta um endereço manual.
// Se ele digitar um endereço manual, o campo não é sobrescrito nem a
// conexão automática atropela: o status avisa que o servidor subiu e ele
// decide (apagar o campo volta a conectar sozinho na próxima tentativa).
const BUSCA_LINK_INTERVALO_MS = 20000;
// Leveza L7: depois de ~5 min procurando sem achar, espaça para 60s
// (app parado acordando menos; conectar continua automático).
function buscaLinkIntervalo(tentativa) {
  return tentativa > 15 ? 60000 : BUSCA_LINK_INTERVALO_MS;
}
let buscaLinkGeracao = 0; // incrementa p/ cancelar a busca em andamento
let buscaLinkTimer = null;
let buscaLinkAtiva = false; // busca automática rodando nesta janela (72)
let enderecoEditadoManual = false;

function pararBuscaLink() {
  buscaLinkAtiva = false;
  buscaLinkGeracao++;
  if (buscaLinkTimer) {
    clearTimeout(buscaLinkTimer);
    buscaLinkTimer = null;
  }
}

// Item 72: conectar manual que falha NÃO mata a busca automática.
// Retoma no ritmo normal da busca (20s, depois 60s) — sem loop
// agressivo e sem atropelar o endereço manual digitado (a busca
// avisa que o servidor ligou e só conecta sozinha se o campo for
// apagado, como já era).
function retomarBuscaLink(motivo) {
  const geracao = buscaLinkGeracao;
  buscaLinkAtiva = true;
  setStatus(motivo + " Retomei a busca automática do link: conecto " +
    "sozinho quando o servidor ligar (apague o campo para isso) ou " +
    "corrija o endereço e clique em Salvar e conectar.", true);
  buscaLinkTimer = setTimeout(
    () => tentarLinkAutomatico(geracao, 1), buscaLinkIntervalo(1));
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
    // Sem link novo publicado (GitHub fora?): o salvo pode estar no ar.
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
        config.server_url = link;
        try {
          // Só o endereço: salvar a configuração inteira daqui
          // reverteria atalhos/presença sincronizados pela página.
          await invoke("save_config", { config: { server_url: link } });
          await invoke("connect", { url: link });
          return; // navegou: esta tela sai de cena
        } catch (e) {
          setStatus("Achei o servidor, mas não consegui conectar: " + e +
            " Tentando de novo em breve…", true);
          // Retoma a busca (a geração mudou no pararBuscaLink acima).
          buscaLinkAtiva = true;
          const novaGeracao = buscaLinkGeracao;
          buscaLinkTimer = setTimeout(
            () => tentarLinkAutomatico(novaGeracao, tentativa + 1),
            buscaLinkIntervalo(tentativa));
          return;
        }
      }
    } else if (geracao === buscaLinkGeracao) {
      setStatus("Procurando o servidor… tentativa " + tentativa +
        ": link publicado, mas o servidor ainda não respondeu. " +
        "Nova busca em 20s.");
    }
  } else if (geracao === buscaLinkGeracao) {
    setStatus("Procurando o servidor… tentativa " + tentativa +
      ": ele ainda não ligou ou o link não foi publicado. " +
      "Nova busca em breve — pode deixar aberto.");
  }
  if (geracao !== buscaLinkGeracao) return;
  buscaLinkTimer = setTimeout(
    () => tentarLinkAutomatico(geracao, tentativa + 1),
    buscaLinkIntervalo(tentativa));
}

async function init() {
  try {
    config = await invoke("get_config");
  } catch (e) {
    // sem configuração não há busca nem botões: tenta de novo em 20s
    // em vez de ficar morto nesta tela (72, irmão)
    setStatus("Não consegui ler a configuração: " + e +
      " Tentando de novo em 20s…", true);
    setTimeout(init, BUSCA_LINK_INTERVALO_MS);
    return;
  }
  $("server-url").value = config.server_url || "";
  $("autostart").checked = !!config.autostart;
  $("autostart-minimized").checked = config.autostart_minimized !== false;
  $("minimize-to-tray").checked = config.minimize_to_tray !== false;
  $("update-defer-voice").checked = config.update_defer_voice !== false;
  renderShortcuts();
  // Botões ligados ANTES da busca do link: durante a procura o usuário
  // já pode digitar um endereço manual e conectar (isso para a busca).
  ligarBotoes();
  if (usaLinkDeTunel(config.server_url)) {
    const rotulo = window.__TAURI__.window.getCurrentWindow().label;
    if (rotulo === "main") {
      tentarLinkAutomatico(buscaLinkGeracao, 1);
    } else {
      // Janela de configurações: só preenche o link atual, sem conectar
      // nem ficar procurando (como antes).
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

function ligarBotoes() {
  // Voltou p/ esta janela: mostra os atalhos que estão valendo agora
  // (a página pode ter sincronizado outros enquanto ela estava atrás),
  // sem atropelar campo que o usuário mexeu aqui e ainda não salvou
  // nem captura em andamento.
  window.addEventListener("focus", async () => {
    if (!config || capturingField) return;
    try {
      const atual = await invoke("get_config");
      for (const campo of ["ptt_shortcut", "ptt_mouse", "mute_shortcut",
                           "deafen_shortcut"]) {
        if (!atalhosMexidos.has(campo)) config[campo] = atual[campo];
      }
      renderShortcuts();
    } catch { /* mantém o que está na tela */ }
  });

  $("server-url").addEventListener("input", (e) => {
    enderecoEditadoManual = e.target.value.trim() !== "";
  });

  $("btn-update").addEventListener("click", async () => {
    const btn = $("btn-update");
    if (btn.disabled) return; // já verificando: não empilha janela/diálogo
    btn.disabled = true;
    setStatus("Verificando atualização…");
    try {
      // só resolve quando a verificação/diálogo termina; false = já
      // havia uma aberta (bandeja/Sobre) e este clique foi ignorado
      const started = await invoke("verificar_atualizacao_agora");
      setStatus(started === false
        ? "Já tem uma verificação aberta — feche o aviso para verificar de novo."
        : "Verificação concluída.");
    } catch (e) { setStatus(String(e), true); }
    finally { btn.disabled = false; }
  });

  // Trava de clique duplo: Salvar e Conectar compartilham a mesma
  // trava (os dois salvam) — enquanto um está em andamento, os dois
  // botões ficam desabilitados e cliques repetidos são ignorados,
  // para não salvar/conectar duas vezes.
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
    // Endereço manual: pausa a busca automática enquanto tenta — mas
    // se falhar, a busca RETOMA (72); antes ela morria aqui e o app
    // nunca mais conectava sozinho.
    const buscaEstavaAtiva = buscaLinkAtiva;
    pararBuscaLink();
    try {
      const aviso = await save();
      if (!config.server_url) throw "Digite o endereço do servidor.";
      setStatus((aviso ? aviso + " " : "") +
        "Conferindo se o servidor responde em " + config.server_url + " …",
        !!aviso);
      // Endereço morto não navega: cair na página de erro do túnel
      // matava esta tela (e a busca junto). Só navega p/ FST no ar.
      // Só https é conferido: http (localhost/rede local) a partir
      // desta tela seria bloqueado como conteúdo misto e daria falso
      // negativo — esse segue navegando como sempre.
      if (config.server_url.startsWith("https://") &&
          !(await servidorResponde(config.server_url)))
        throw "O servidor não respondeu nesse endereço. Confira se " +
          "ele está ligado e se o endereço está certo.";
      setStatus((aviso ? aviso + " " : "") +
        "Conectando em " + config.server_url + " …", !!aviso);
      await invoke("connect", { url: config.server_url });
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
    // Captura do botão do mouse global (campo ptt_mouse).
    btn.addEventListener("mousedown", (e) => {
      if (capturingField !== btn.dataset.field || e.button === 0) return;
      e.preventDefault();
      if (btn.dataset.field === "ptt_mouse") {
        const nome = { 1: "Mouse3", 2: "Mouse2", 3: "Mouse4", 4: "Mouse5" }[e.button];
        if (!nome) return;
        config.ptt_mouse = nome;
        atalhosMexidos.add("ptt_mouse");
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
      atalhosMexidos.add(capturingField);
      capturingField = null;
      renderShortcuts();
      setStatus("Atalho apagado. Clique em Salvar para valer.");
      return;
    }
    if (capturingField === "ptt_mouse") return; // espera o clique do mouse
    const acelerador = acceleratorFromEvent(e);
    if (!acelerador) return; // só modificador apertado: espera a tecla
    config[capturingField] = acelerador;
    atalhosMexidos.add(capturingField);
    capturingField = null;
    renderShortcuts();
    setStatus("Atalho definido: " + acelerador + ". Clique em Salvar para valer.");
  }, true);
}

// Converte o keydown no formato acelerador do Tauri ("F9", "Ctrl+Shift+M").
// Devolve null se só um modificador foi apertado.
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
