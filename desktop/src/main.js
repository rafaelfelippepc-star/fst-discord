"use strict";
// Telas locais do FST desktop: na janela principal, uma tela propria
// de carregando (logo + procurando/conectando) enquanto busca o
// servidor — a configuracao so aparece se a busca falhar de verdade
// ou se o usuario clicar em Configuracoes. Na janela "config"
// (bandeja, pedido explicito) a configuracao abre direto. Fala com o
// Rust por comandos Tauri (get_config / save_config / connect). Sem
// bundler: usa o shim minimo window.__TAURI__ injetado pelo Rust
// (withGlobalTauri desligado).

// Frente C item 24: shim/ponte ausente nao mata o script
// na primeira linha (tela estatica, sem busca de rede e
// sem mensagem). invoke rejeita com erro legivel, a tela
// mostra o problema com botao de recarregar e a busca de
// rede do link ainda roda p/ preencher o endereco.
const ponteTauriOk = !!(window.__TAURI__ && window.__TAURI__.core &&
  typeof window.__TAURI__.core.invoke === "function");
const invoke = ponteTauriOk
  ? window.__TAURI__.core.invoke
  : () => Promise.reject(new Error(
      "ponte do aplicativo indisponivel (shim nao carregou)"));
const $ = (id) => document.getElementById(id);
function rotuloJanela() {
  try {
    return window.__TAURI__.window.getCurrentWindow().label;
  } catch {
    return null;
  }
}

let config = null;
let capturingField = null;
// Suspensao dos atalhos globais (pos-2.35.2 item 6): motivos
// ativos ("captura" / "endereco"); suspenso enquanto houver
// algum. Fila serializa os invoke p/ um true/false rapido nao
// chegar fora de ordem no Rust. Contrato com o Rust (auditoria
// pos-2.37.0 itens 12/21): o vigia dele restaura sozinho em
// 180s sem renovacao, e um pedido que estoura o rate limit
// espera ate 3s e devolve erro MAS a transicao pendente ainda
// pode aplicar depois — por isso aqui a suspensao ativa renova
// a cada 60s (heartbeat unico, coalescido na mesma fila) e,
// num erro de prazo, o estado desejado ATUAL e reenviado como
// pedido novo (que substitui o pendente no Rust): transicao
// velha nunca aplica depois do erro sem o pedido novo mandar
// restaurar/suspender conforme os motivos de agora.
const SUSPENSAO_RENOVAR_MS = 60000;
const SUSPENSAO_INVOKE_TIMEOUT_MS = 5000;
const SUSPENSAO_RESTAURAR_COALESCE_MS = 120;
const motivosSuspensao = new Set();
// true/false = confirmado pelo Rust; null = divergente (erro
// de prazo: nao sei se a transicao aplicou) — proxima chamada
// sempre reenvia o estado desejado.
let suspensaoAplicada = false;
let suspensaoFila = Promise.resolve();
let suspensaoAcordarCoalesce = null;
let suspensaoRenovarTimer = null;
let suspensaoUltimoInvokeEm = 0;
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
  atualizarTituloSujo();
}
// Alteracao nao salva marcada no titulo com "• " (item 24):
// fechar as configuracoes com edicao pendente descartava em
// silencio. O Rust confere o titulo ao fechar e confirma antes
// de descartar; salvar limpa a marca (save() chama de novo).
let telaLocalUsada = false;
// Alteracao pendente nesta janela (item 3/20): conectar
// automatico nao navega por cima dela descartando em silencio,
// e o titulo sujo e o contrato com o Rust p/ confirmar antes
// de fechar as Configuracoes.
function temAlteracoesPendentes({ excetoEndereco = false } = {}) {
  if (atalhosMexidos.size > 0) return true;
  for (const campo of camposMexidos.keys()) {
    if (!excetoEndereco || campo !== "server_url") return true;
  }
  return false;
}
function atualizarTituloSujo() {
  const sujo = temAlteracoesPendentes();
  const base = janelaPrincipal()
    ? "FST" : "FST — Configurações do aplicativo";
  // Marcador invisivel de uso no fim do titulo (item 6): o
  // retry da bandeja nao reesconde a janela do autostart se a
  // pessoa ja interagiu com a tela local.
  document.title = (sujo ? "• " : "") + base +
    (telaLocalUsada ? "\u200b" : "");
}
// Primeira interacao de verdade com a tela local marca uso.
// Item 33 (frente B): scroll/roda/toque tambem sao uso —
// lendo e rolando sem clicar nao pode reesconder a janela.
for (const evento of ["pointerdown", "keydown", "wheel",
    "touchstart", "scroll"]) {
  window.addEventListener(evento, () => {
    if (!telaLocalUsada) {
      telaLocalUsada = true;
      atualizarTituloSujo();
    }
  }, { capture: true });
}

// --- Tela de carregando x configuracao ---------------------------
// A configuracao nasce escondida no HTML (sem flash dela na janela
// principal). So aparece: (a) na janela "config" da bandeja, que e
// pedido explicito; (b) clique em Configuracoes na tela de
// carregando; (c) falha de verdade apos a busca inicial (ver
// revelarConfigSeBuscaFalhou). A busca continua rodando atras da
// configuracao revelada — conectar navega p/ o servidor do mesmo
// jeito, e "Voltar" retorna p/ a tela de procura.
const BUSCA_TENTATIVAS_ATE_CONFIG = 4;
let falhaJaRevelouConfig = false;

function janelaPrincipal() {
  return rotuloJanela() === "main";
}
function mostrarCarregando({ foco = true } = {}) {
  // Trocar de tela no meio da captura encerra a captura (e
  // restaura os atalhos): campo escondido nao pode seguir
  // sequestrando o teclado na tela de procura (item 13/6).
  if (capturingField) encerrarCaptura({ foco: false });
  $("tela-carregando").hidden = false;
  $("tela-config").hidden = true;
  // Foco no unico controle da tela (item 13): sem isto o foco
  // caia no body ao esconder o botao clicado e o teclado/leitor
  // de tela perdia onde estava. Na carga inicial foco=false:
  // abrir o app nao rouba o foco p/ o botao. So move se o foco
  // estava na tela que sumiu (ou em lugar nenhum).
  const ativo = document.activeElement;
  if (foco && (!ativo || ativo === document.body ||
      $("tela-config").contains(ativo))) {
    $("btn-abrir-config").focus();
  }
}
function mostrarConfig({ foco = true } = {}) {
  $("tela-carregando").hidden = true;
  $("tela-config").hidden = false;
  // Voltar so faz sentido na principal (na "config" nao ha procura).
  $("btn-voltar-carregando").hidden = !janelaPrincipal();
  // Foco no titulo (item 13): anuncia a tela nova sem focar o
  // campo de endereco (focar ele suspende os atalhos globais,
  // item 6 — so quando a pessoa clica no campo de verdade) e
  // sem deixar o foco no botao escondido da tela de procura.
  // Config ja aberta com a pessoa editando: nao rouba o foco.
  const ativo = document.activeElement;
  if (foco && (!ativo || ativo === document.body ||
      $("tela-carregando").contains(ativo))) {
    $("titulo-config").focus();
  }
}
// Falha de verdade: depois de algumas tentativas sem servidor (ou
// erro repetido), mostra a configuracao p/ conferir o endereco —
// uma vez so. Se o usuario voltar p/ a tela de procura, a escolha
// dele vale e a falha nao reabre a configuracao sozinha.
function revelarConfigSeBuscaFalhou(tentativa) {
  if (!janelaPrincipal() || falhaJaRevelouConfig ||
      tentativa < BUSCA_TENTATIVAS_ATE_CONFIG) return false;
  falhaJaRevelouConfig = true;
  if (!$("tela-config").hidden) return false; // ja estava aberta
  mostrarConfig();
  return true;
}
// Titulo curto da tela de carregando a partir da mensagem completa
// (que vai p/ o detalhe e p/ o #status da configuracao).
function tituloCarregando(texto, erro) {
  if (/Conectando|encontrado/.test(texto)) return "Conectando ao servidor…";
  if (/Conferindo/.test(texto)) return "Conferindo o servidor…";
  if (/servidor salvo/.test(texto)) return "Procurando o servidor salvo…";
  if (/configuração/.test(texto)) return "Carregando…";
  return erro ? "Ainda procurando o servidor…" : "Procurando o servidor…";
}
// Ultimo erro ja rolado p/ vista (sem os numeros: "tentativa 5"
// e "tentativa 6" sao o mesmo erro repetido da busca).
let ultimoStatusErroRolado = "";
// rolar=true: sucesso que a pessoa precisa ver (item 27:
// atalho definido/apagado na captura) rola p/ vista igual ao
// erro. Sem rolar, status de sucesso da busca automatica nao
// arranca a pagina de quem esta lendo/editando.
function setStatus(texto, erro, { rolar = false } = {}) {
  const el = $("status");
  el.textContent = texto || "";
  el.className = erro ? "erro" : "ok";
  // Erro fora da vista nao avisa ninguem (item 13): o #status
  // fica no fim da configuracao e erro de captura/salvar podia
  // nascer abaixo da dobra. Rola p/ vista uma vez por erro
  // distinto, sem arrancar a pagina de quem esta editando um
  // campo nem a cada repeticao da busca automatica. O
  // aria-live do #status anuncia p/ leitor de tela.
  if (texto && (erro || rolar) && !$("tela-config").hidden) {
    const chave = (erro ? "erro:" : "ok:") +
      texto.replace(/\d+/g, "#");
    const ativo = document.activeElement;
    const editando = ativo &&
      /^(INPUT|TEXTAREA|SELECT)$/.test(ativo.tagName);
    // Erro repetido da busca rola uma vez; sucesso de captura
    // (rolar) rola sempre — foi acao da pessoa agora.
    if ((rolar || chave !== ultimoStatusErroRolado) && !editando) {
      ultimoStatusErroRolado = chave;
      el.scrollIntoView({ block: "nearest" });
    }
  } else if (!erro && !rolar) {
    ultimoStatusErroRolado = "";
  }
  // Espelha na tela de carregando: e ela que esta visivel enquanto
  // procura/conecta, entao o estado tem que aparecer nela.
  const detalhe = $("carregando-detalhe");
  if (detalhe && texto) {
    detalhe.textContent = texto;
    detalhe.className = erro ? "erro" : "";
    $("carregando-estado").textContent = tituloCarregando(texto, erro);
  }
}
// Troca de tela ligada ja na carga do script (nao espera o init nem
// o get_config): Configuracoes funciona mesmo se ler a config
// falhar, e a janela "config" nao pisca a tela de carregando.
// Versao do app nas telas locais (pos-2.36.0 item 23): sem
// isto, conferir se atualizou/recuperou uma versao velha
// exigia abrir o Sobre da pagina do servidor (que nem sempre
// esta no ar). Fonte: getVersion do shim (versao do
// tauri.conf compilado; a permissao na capability e da outra
// frente). Auditoria pos-2.37.0 item 5: falhar NAO some em
// silencio — o rotulo diz honestamente que nao identificou
// (em vez de campo vazio parecendo que nao ha versao), o erro
// vai p/ o console e ha uma unica nova tentativa (falha
// transitoria de IPC nao condena o rotulo da sessao).
let versaoAppTentativas = 0;
async function preencherVersaoApp() {
  versaoAppTentativas++;
  const rotulos = ["versao-carregando", "versao-config"]
    .map((id) => $(id)).filter(Boolean);
  try {
    if (!window.__TAURI__ || !window.__TAURI__.app) {
      throw new Error("ponte do aplicativo indisponivel");
    }
    const versao = await window.__TAURI__.app.getVersion();
    if (!/^\d+\.\d+\.\d+/.test(String(versao || ""))) {
      throw new Error("versão vazia ou inválida: " + versao);
    }
    for (const el of rotulos) {
      el.textContent = "Versão " + versao;
      el.removeAttribute("title");
    }
    // Item 3 (2.38.0): sinal de vida da tela local — o Rust grava
    // "tela local inicializou (janela X, versao Y)" no log uma vez
    // por janela; o smoke confere essa linha (main.js morto ou
    // rotulo nao preenchido nao gera a linha). Falha aqui nao
    // quebra a tela: o rotulo ja esta preenchido.
    try { await invoke("get_config", { versaoTela: versao }); }
    catch (e) { console.warn("FST: sinal da tela local falhou", e); }
  } catch (e) {
    console.warn("FST: não consegui ler a versão do aplicativo", e);
    for (const el of rotulos) {
      el.textContent = "Versão não identificada";
      el.title = "Não consegui ler a versão do aplicativo nesta abertura.";
    }
    if (versaoAppTentativas < 2) {
      setTimeout(preencherVersaoApp, 3000);
    }
  }
}
function ligarTelas() {
  preencherVersaoApp();
  if (!ponteTauriOk) {
    // Mensagem visivel + recuperacao (item 24): recarregar
    // a tela, e a busca de rede preenche o link atual se o
    // servidor estiver no ar (conectar exige a ponte).
    mostrarConfig({ foco: false });
    const detalhe = $("carregando-detalhe");
    if (detalhe) {
      detalhe.textContent = "A ponte interna do aplicativo não " +
        "carregou: não consigo ler a configuração nem conectar " +
        "sozinho. Recarregue a tela ou feche e abra o FST.";
    }
    setStatus("A ponte interna do aplicativo não carregou " +
      "(shim ausente): configurações e conexão automática " +
      "estão indisponíveis nesta abertura. Recarregue a tela " +
      "ou feche e abra o FST de novo.", true);
    const btn = document.createElement("button");
    btn.type = "button";
    btn.textContent = "Recarregar a tela";
    btn.addEventListener("click", () => location.reload());
    $("tela-config").appendChild(btn);
    detectarLinkAtual().then((link) => {
      if (link && !$("server-url").value) {
        $("server-url").value = link;
        setStatus("Achei o link atual do servidor e preenchi " +
          "acima, mas sem a ponte interna não consigo conectar " +
          "por aqui. Recarregue a tela ou reabra o FST.", true);
      }
    }).catch(() => {});
  }
  $("btn-abrir-config").addEventListener("click", () => mostrarConfig());
  $("btn-voltar-carregando").addEventListener("click",
    () => mostrarCarregando());
  if (janelaPrincipal()) mostrarCarregando({ foco: false });
  else mostrarConfig({ foco: false });
}
ligarTelas();
// 2.40.0 item 26: erro inesperado da tela local aparece no
// status (com o detalhe), nunca tela morta em silencio.
window.addEventListener("error", (e) => {
  setStatus("Erro inesperado na tela do aplicativo: " +
    (e.message || e.error || "desconhecido") +
    ". Se continuar, feche e abra o FST.", true);
});
window.addEventListener("unhandledrejection", (e) => {
  setStatus("Erro inesperado na tela do aplicativo: " +
    (e.reason && e.reason.message || e.reason || "desconhecido") +
    ". Se continuar, feche e abra o FST.", true);
});

// Nome acessivel de cada atalho (pos-2.28.0 item 13): o texto do
// botao e so o valor ("F9"/"nenhum") e o rotulo da linha nao era
// associado — leitor de tela ouvia botoes sem dizer de que funcao.
const ROTULOS_ATALHO = {
  ptt_shortcut: "Apertar para falar (segurar)",
  ptt_mouse: "Apertar para falar (mouse, segurar)",
  mute_shortcut: "Mutar ou desmutar",
  deafen_shortcut: "Ensurdecer ou desensurdecer",
};
function renderShortcuts() {
  document.querySelectorAll(".capture").forEach((btn) => {
    const valor = config[btn.dataset.field];
    const capturando = capturingField === btn.dataset.field;
    // Item 11: captura do mouse pede o BOTAO, nao a tecla.
    const ehMouse = btn.dataset.field === "ptt_mouse";
    btn.textContent = capturando
      ? (ehMouse
          ? "aperte o botão do mouse… (Esc cancela)"
          : "aperte a tecla… (Esc cancela)")
      : (valor || "nenhum");
    btn.classList.toggle("capturing", capturando);
    const rotulo = ROTULOS_ATALHO[btn.dataset.field] || "Atalho";
    btn.setAttribute("aria-label", capturando
      ? rotulo + (ehMouse
          ? ": aperte o botão do mouse agora, ou Esc para cancelar."
          : ": aperte a tecla agora, ou Esc para cancelar.")
      : rotulo + ": " + (valor || "nenhum") +
        ". Clique para trocar o atalho.");
  });
}

// --- Suspensao dos atalhos globais (pos-2.35.2 item 6) --------
// Capturar apertando a tecla ATUAL do PTT/mutar disparava de
// verdade, e digitar essa tecla no campo de endereco tambem.
// A tela pede suspender ao comecar a captura e ao focar o
// campo de endereco, e restaurar ao terminar/cancelar/
// desfocar/salvar. Rejeicao vira aviso no status (nunca
// silencio: sem suspender, a tecla atual dispara no meio da
// captura; sem restaurar, o vigia do Rust devolve em ate
// 3 minutos ou ao fechar a janela). A captura na PAGINA do
// servidor pede suspensao pelo mesmo comando (web/app.js);
// aqui so os motivos da tela local sao contados.
function dormirSuspensao(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
// Heartbeat unico da suspensao (itens 12/21): enquanto houver
// motivo, renova o vigia de 180s do Rust a cada 60s — captura
// ou campo de endereco focado por mais de 3 minutos nao perde
// a suspensao no meio. Um timer so, calculado do ultimo invoke
// (motivo repetido nao adia a renovacao p/ sempre nem gera
// chamada nova: foco/blur em rajada coalesce na fila).
function agendarRenovacaoSuspensao() {
  if (suspensaoRenovarTimer) {
    clearTimeout(suspensaoRenovarTimer);
    suspensaoRenovarTimer = null;
  }
  if (!motivosSuspensao.size || suspensaoAplicada === false) return;
  const espera = Math.max(0,
    suspensaoUltimoInvokeEm + SUSPENSAO_RENOVAR_MS - Date.now());
  suspensaoRenovarTimer = setTimeout(() => {
    suspensaoRenovarTimer = null;
    atualizarSuspensaoAtalhos({ renovar: true });
  }, espera);
}
async function aplicarTransicaoSuspensao() {
  // Reconciliacao (item 12): erro de prazo (Rust esperou 3s no
  // rate limit, ou o invoke nao respondeu em 5s) nao prova que
  // a transicao nao aplicou — ela pode aplicar depois. Reenvia
  // o estado desejado de AGORA como pedido novo (substitui o
  // pendente no Rust), ate 2 reconciliacoes; so o erro final
  // vira aviso. Erro que nao e de prazo (atalho ocupado ao
  // restaurar) nao reconcilia: o estado ja e o desejado.
  for (let tentativa = 0; tentativa <= 2; tentativa++) {
    const quer = motivosSuspensao.size > 0;
    if (quer === suspensaoAplicada &&
        !(quer && tentativa === 0 &&
          Date.now() - suspensaoUltimoInvokeEm >=
            SUSPENSAO_RENOVAR_MS - 1000)) {
      agendarRenovacaoSuspensao();
      return;
    }
    suspensaoUltimoInvokeEm = Date.now();
    try {
      await Promise.race([
        invoke("suspender_atalhos_globais", { suspender: quer }),
        dormirSuspensao(SUSPENSAO_INVOKE_TIMEOUT_MS).then(() => {
          throw new Error("suspender/restaurar atalhos demorou " +
            "demais (sem resposta do aplicativo)");
        }),
      ]);
      suspensaoAplicada = quer;
      agendarRenovacaoSuspensao();
      return;
    } catch (e) {
      suspensaoAplicada = null; // divergente ate reconciliar
      const prazo = /demorou demais/.test(String(e && e.message || e));
      if (prazo && tentativa < 2) {
        await dormirSuspensao(400 * (tentativa + 1));
        continue;
      }
      setStatus(motivosSuspensao.size > 0
        ? "Não consegui suspender os atalhos globais: " + e +
          " A tecla/botão atual pode disparar durante a captura " +
          "ou ao digitar o endereço."
        : "Não consegui confirmar a restauração dos atalhos " +
          "globais: " + e + " Se ainda estiverem suspensos, eles " +
          "voltam sozinhos em até 3 minutos ou ao fechar esta " +
          "janela.", true);
      agendarRenovacaoSuspensao();
      return;
    }
  }
}
function atualizarSuspensaoAtalhos({ renovar = false } = {}) {
  // Suspender e imediato; restaurar coalesce por 120ms dentro
  // da fila (item 21): terminar uma captura e comecar outra (ou
  // foco/blur em rajada) nao vira par restaurar+suspender no
  // Rust. Motivo novo acorda a espera e a restauracao some.
  if (motivosSuspensao.size > 0 && suspensaoAcordarCoalesce) {
    suspensaoAcordarCoalesce();
  }
  suspensaoFila = suspensaoFila.then(async () => {
    if (!motivosSuspensao.size && suspensaoAplicada !== false &&
        !renovar) {
      await new Promise((resolve) => {
        const timer = setTimeout(resolve,
          SUSPENSAO_RESTAURAR_COALESCE_MS);
        suspensaoAcordarCoalesce = () => {
          clearTimeout(timer);
          resolve();
        };
      });
      suspensaoAcordarCoalesce = null;
    }
    await aplicarTransicaoSuspensao();
  });
  return suspensaoFila;
}
function suspenderAtalhosPor(motivo) {
  motivosSuspensao.add(motivo);
  return atualizarSuspensaoAtalhos();
}
function liberarSuspensaoAtalhos(motivo) {
  motivosSuspensao.delete(motivo);
  return atualizarSuspensaoAtalhos();
}
function botaoCaptura(campo) {
  return document.querySelector(
    '.capture[data-field="' + campo + '"]');
}
// Anuncio da captura p/ leitor de tela (item 27): o botao
// perde o foco ao capturar e so mudar o aria-label nao anuncia
// nada; a regiao viva dedicada anuncia comeco/cancelamento sem
// sobrescrever o #status (resultado) nem o detalhe da procura.
let anuncioCapturaTimer = null;
function anunciarCaptura(texto) {
  const el = $("anuncio-captura");
  if (!el) return;
  if (anuncioCapturaTimer) clearTimeout(anuncioCapturaTimer);
  el.textContent = "";
  anuncioCapturaTimer = setTimeout(() => {
    anuncioCapturaTimer = null;
    el.textContent = texto;
  }, 30);
}
function iniciarCaptura(btn) {
  capturingField = btn.dataset.field;
  renderShortcuts();
  suspenderAtalhosPor("captura");
  const rotulo = ROTULOS_ATALHO[capturingField] || "Atalho";
  anunciarCaptura("Capturando atalho de " + rotulo + ": " +
    (capturingField === "ptt_mouse"
      ? "aperte o botão do mouse agora, em qualquer lugar " +
        "desta janela, ou Esc para cancelar."
      : "aperte a tecla agora, ou Esc para cancelar."));
  // Blur durante a captura: Espaco/Enter capturados nao podem
  // reativar o botao focado. O foco volta no encerrarCaptura.
  btn.blur();
}
// Fim da captura por qualquer caminho (definido, Esc,
// apagar, salvar, trocar de tela, janela desfocou): restaura
// os atalhos e devolve o foco ao botao do campo (item 13 —
// antes o blur deixava o foco no body e o teclado se perdia).
// anunciarCancelamento so no Esc (item 27): trocar de tela/
// salvar nao anuncia cancelamento por cima do outro estado.
function encerrarCaptura({ foco = true,
    anunciarCancelamento = false } = {}) {
  const campo = capturingField;
  capturingField = null;
  renderShortcuts();
  liberarSuspensaoAtalhos("captura");
  if (campo && anunciarCancelamento) {
    const rotulo = ROTULOS_ATALHO[campo] || "Atalho";
    anunciarCaptura("Captura cancelada. Atalho de " + rotulo +
      " mantido: " + (config && config[campo] || "nenhum") + ".");
  }
  if (foco && campo) {
    const btn = botaoCaptura(campo);
    if (btn) btn.focus();
  }
}

// Host alcancavel so pela rede local/privada (pos-2.23.0 item
// 26): servidor caseiro/LAN/Tailscale nao tem certificado p/
// esse endereco, entao o esquema pelado vira http. Nome/IP
// publico vira https (senha nunca vai em HTTP puro por
// esquecimento do esquema). IP publico pelado tambem vira
// https: certificado p/ IP e raro, mas http silencioso num
// endereco publico e pior — quem serve http num IP publico
// digita "http://" explicito e a escolha fica visivel.
function hostPrivado(host) {
  if (!host) return true;
  // Ponto final nao muda o host (item 39): "servidor.local." e
  // "localhost." sao os mesmos nomes privados.
  host = host.replace(/\.+$/, "");
  if (host === "localhost" || host.endsWith(".local") ||
      host.endsWith(".ts.net")) return true; // mDNS / Tailscale
  if (host.includes(":")) { // IPv6 literal (sem colchetes)
    if (host === "::1" || host === "::") return true;
    const primeiro = parseInt(host.split(":")[0] || "0", 16);
    if ((primeiro & 0xffc0) === 0xfe80) return true; // fe80::/10 link-local
    if ((primeiro & 0xfe00) === 0xfc00) return true; // fc00::/7 unico-local
    const v4 = host.match(/::ffff:(\d+\.\d+\.\d+\.\d+)$/);
    return v4 ? hostPrivado(v4[1]) : false; // publico: https
  }
  // IPv4 em qualquer forma que o navegador aceita (item 39):
  // decimal, octal (0177.0.0.1), hex (0x7f.0.0.1, 0x7f000001) e
  // forma curta (127.1). Sem isto, loopback disfarcado virava
  // "publico" e o esquema pelado ia p/ https (ou o contrario).
  const numeroIp = (parte) => {
    if (/^0x[0-9a-f]+$/i.test(parte)) return parseInt(parte, 16);
    if (/^0[0-7]+$/.test(parte)) return parseInt(parte, 8);
    if (/^(0|[1-9]\d*)$/.test(parte)) return Number(parte);
    return null;
  };
  const partes = host.split(".");
  if (partes.length <= 4 &&
      partes.every((p) => numeroIp(p) !== null)) {
    const nums = partes.map(numeroIp);
    // Ultima parte preenche os bytes que faltam (127.1 = 127.0.0.1).
    const tetoUltima = 256 ** (5 - nums.length);
    if (nums.slice(0, -1).some((n) => n > 255) ||
        nums[nums.length - 1] >= tetoUltima) {
      return false; // nao e IPv4 valido: trata como nome publico
    }
    // Valor de 32 bits como o navegador monta: partes antes da
    // ultima ocupam os bytes altos, a ultima preenche o resto.
    let valor = nums[nums.length - 1];
    for (let i = 0; i < nums.length - 1; i++) {
      valor += nums[i] * 256 ** (3 - i);
    }
    const primeiro = Math.floor(valor / 16777216);
    const segundo = Math.floor(valor / 65536) % 256;
    return primeiro === 127 || primeiro === 10 || primeiro === 0 ||
      (primeiro === 172 && segundo >= 16 && segundo <= 31) ||
      (primeiro === 192 && segundo === 168) ||
      (primeiro === 169 && segundo === 254) ||
      (primeiro === 100 && segundo >= 64 && segundo <= 127) ||
      (primeiro === 198 && (segundo === 18 || segundo === 19));
  }
  return !host.includes("."); // nome curto da LAN (ex.: "servidor")
}
function urlDoCampo() {
  let url = $("server-url").value.trim();
  if (url && !/^https?:\/\//i.test(url)) {
    const host = url.split(/[/?#]/)[0].split("@").pop()
      .replace(/:\d+$/, "").replace(/^\[|\]$/g, "").toLowerCase();
    url = (hostPrivado(host) ? "http://" : "https://") + url;
  }
  // Caminho colado junto (item 23): quem cola o link da barra do
  // navegador traz /caminho?query#fragmento (e as vezes
  // usuario:senha@). O Rust ja salvava so a origem, mas a PROVA
  // daqui montava host/caminho/api/health e condenava servidor
  // vivo, e o status ecoava a URL com token. Reduz p/ a origem
  // ja no campo: prova, comparacao com o salvo e status veem o
  // mesmo endereco que sera salvo. Invalido volta como veio, p/
  // o Rust recusar com a mensagem dele.
  try {
    const parsed = new URL(url);
    if (parsed.protocol === "http:" || parsed.protocol === "https:") {
      return parsed.origin;
    }
  } catch { /* o Rust valida e explica */ }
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
  // Item 7: campo excluido deste save continua "mexido" — senao o
  // preencherForm abaixo sobrescrevia o endereco digitado pelo
  // salvo antigo bem no Salvar e conectar.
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
    if (opcoes && opcoes.excluirServidor && campo === "server_url") continue;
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
  atualizarTituloSujo();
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
      /^https:\/\/[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$/.test(texto) ||
      /^https:\/\/[a-z0-9-]+\.[a-z]+\.pinggy\.link$/.test(texto) ||
      /^https:\/\/[a-z0-9-]+(\.[a-z0-9-]+)?\.lhr\.life$/.test(texto))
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
      ".ngrok.io", ".pinggy.link", ".lhr.life", ".ts.net"]
      .some((sufixo) => host.endsWith(sufixo));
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
// Fetch + leitura do corpo dentro do MESMO prazo (item 36):
// desligar o timer nos headers deixava corpo gotejando fora
// do teto. processar(response) roda com o abort ainda armado.
async function comPrazoFetch(url, opcoes, ms, processar) {
  if (ms <= 0) throw new Error("prazo da prova esgotado");
  const ctrl = new AbortController();
  const timer = setTimeout(() => ctrl.abort(), ms);
  try {
    const r = await fetch(url,
      { ...opcoes, signal: ctrl.signal, cache: "no-store" });
    return await processar(r);
  } finally {
    clearTimeout(timer);
  }
}
// Corpo que nao sera lido (no-cors opaco, erro, redirect
// recusado) e cancelado na hora (item 36): sem isto a conexao
// ficava segurando o download ate o servidor/timeout fechar.
// Nao espera o cancelamento p/ nao travar a prova nele.
function cancelarCorpo(r) {
  try {
    if (r && r.body && r.body.cancel) {
      const promessa = r.body.cancel();
      if (promessa && promessa.catch) promessa.catch(() => {});
    }
  } catch { /* corpo ja fechado */ }
}
// Le texto com teto de BYTES de verdade (item 36): contar
// caracteres deixava corpo multibyte passar do teto.
async function lerTextoComTeto(r, tetoBytes) {
  if (!r.body || !r.body.getReader) {
    const texto = await r.text();
    if (new TextEncoder().encode(texto).length > tetoBytes) {
      throw new Error("resposta grande demais");
    }
    return texto;
  }
  const leitor = r.body.getReader();
  const decodificador = new TextDecoder();
  let texto = "";
  let bytes = 0;
  for (;;) {
    const { done, value } = await leitor.read();
    if (done) break;
    bytes += value.byteLength;
    if (bytes > tetoBytes) {
      try { await leitor.cancel(); } catch { /* ja fechou */ }
      throw new Error("resposta grande demais");
    }
    texto += decodificador.decode(value, { stream: true });
  }
  return texto + decodificador.decode();
}
async function fetchTextoComTimeout(url, ms) {
  // Teto de bytes (34): link-atual.txt tem ~50 bytes; corpo
  // gigante (repo/redirect adulterado) nao enche a memoria.
  return comPrazoFetch(url, {}, ms, async (r) => {
    if (!r.ok) {
      cancelarCorpo(r);
      throw new Error("HTTP " + r.status);
    }
    return lerTextoComTeto(r, 4096);
  });
}
// Origem sem CORS conhecida nesta sessao (item 21): repetir a
// tentativa legivel (que o navegador baixa e bloqueia) a cada
// prova e chamada a toa; pula direto p/ a opaca por 5 minutos.
// So marca quando a opaca provou que o servidor responde sem
// CORS; sucesso legivel limpa a marca.
const origensSemCors = new Map();
const ORIGENS_SEM_CORS_TETO = 64;
// Poda periodica (frente C item 46): vencidas saem em toda
// marcacao/consulta, nao so a chave consultada — sessao
// longa trocando de link nao acumula origem morta.
function podarOrigensSemCors() {
  const agora = Date.now();
  for (const [chave, ate] of origensSemCors) {
    if (ate <= agora) origensSemCors.delete(chave);
  }
  while (origensSemCors.size > ORIGENS_SEM_CORS_TETO) {
    origensSemCors.delete(origensSemCors.keys().next().value);
  }
}
function origemSemCorsConhecida(origem, caminho) {
  podarOrigensSemCors();
  return origensSemCors.has(origem + caminho);
}
function marcarOrigemSemCors(origem, caminho) {
  podarOrigensSemCors();
  origensSemCors.set(origem + caminho, Date.now() + 300000);
  podarOrigensSemCors();
}
// URL final da resposta legivel confere com a origem/caminho
// pedidos? (item 10) Redirect seguido pelo fetch so vale se
// pousar na MESMA origem e no mesmo caminho (mesmo host como
// a prova http do Rust, que so segue redirect mesmo-host/
// mesmo-caminho) — pousar em outra origem nao prova ESTE
// servidor e nao promove/salva/navega a origem pedida.
function urlFinalConfere(r, origem, caminho) {
  try {
    const final = new URL(r.url);
    return final.origin === origem && final.pathname === caminho;
  } catch {
    return false;
  }
}

function imagemCarrega(url, ms, largura, altura) {
  return new Promise((resolve) => {
    const img = new Image();
    // Frente C item 16: tamanho esperado declarado antes
    // de carregar (dica p/ o decodificador nao materializar
    // gigante) e dimensao natural conferida ANTES do
    // decode() explicito abaixo. No caminho legivel o IHDR
    // ja barrou gigante antes de qualquer decode; no
    // opaco (servidor antigo sem CORS) os bytes nao sao
    // legiveis — limite honesto, mitigado por prova
    // sequencial (um icone por vez) e prazo total.
    if (largura) img.width = largura;
    if (altura) img.height = altura;
    let resolvido = false;
    const fim = (ok) => {
      if (resolvido) return;
      resolvido = true;
      clearTimeout(timer);
      img.onload = img.onerror = null;
      resolve(ok);
    };
    const timer = setTimeout(() => { img.src = ""; fim(false); }, ms);
    // Dimensao EXATA (item 11): logo.png de outro servico
    // qualquer carregava e provava "FST no ar" sem ser o FST.
    // decode() completo (item 36): onload sozinho aceitava PNG
    // truncado/corrompido depois do cabecalho.
    img.onload = async () => {
      if (largura &&
          (img.naturalWidth !== largura ||
           img.naturalHeight !== altura)) {
        fim(false);
        return;
      }
      try {
        if (img.decode) await img.decode();
        fim(true);
      } catch {
        fim(false);
      }
    };
    img.onerror = () => fim(false);
    img.src = url;
  });
}

// Teto de bytes do icone legivel (item 36): o maior icone real
// tem ~63 KB; 1 MiB da folga p/ redesenho sem aceitar download
// gigante como "prova". A dimensao e conferida no cabecalho
// PNG (IHDR) ANTES de decodificar: PNG pequeno declarando
// gigapixels nao vira alocacao gigante no decode.
const TETO_ICONE_BYTES = 1024 * 1024;
async function lerBytesComTeto(r, tetoBytes) {
  if (!r.body || !r.body.getReader) {
    const buf = await r.arrayBuffer();
    if (buf.byteLength > tetoBytes) {
      throw new Error("resposta grande demais");
    }
    return new Uint8Array(buf);
  }
  const leitor = r.body.getReader();
  const pedacos = [];
  let bytes = 0;
  for (;;) {
    const { done, value } = await leitor.read();
    if (done) break;
    bytes += value.byteLength;
    if (bytes > tetoBytes) {
      try { await leitor.cancel(); } catch { /* ja fechou */ }
      throw new Error("resposta grande demais");
    }
    pedacos.push(value);
  }
  const tudo = new Uint8Array(bytes);
  let pos = 0;
  for (const pedaco of pedacos) {
    tudo.set(pedaco, pos);
    pos += pedaco.byteLength;
  }
  return tudo;
}
function pngDimensoesConfere(bytes, largura, altura) {
  // Assinatura PNG + primeiro chunk IHDR com largura/altura.
  if (bytes.length < 24) return false;
  const assinatura = [137, 80, 78, 71, 13, 10, 26, 10];
  if (!assinatura.every((b, i) => bytes[i] === b)) return false;
  if (String.fromCharCode(bytes[12], bytes[13], bytes[14],
        bytes[15]) !== "IHDR") return false;
  const vista = new DataView(bytes.buffer, bytes.byteOffset,
    bytes.byteLength);
  return vista.getUint32(16) === largura &&
    vista.getUint32(20) === altura;
}
async function decodificarPng(bytes, largura, altura, ms) {
  const blob = new Blob([bytes], { type: "image/png" });
  if (typeof createImageBitmap === "function") {
    let bitmap = null;
    try {
      bitmap = await Promise.race([
        createImageBitmap(blob),
        new Promise((_, reject) => setTimeout(
          () => reject(new Error("decode demorou demais")), ms)),
      ]);
      const ok = bitmap.width === largura &&
        bitmap.height === altura;
      if (bitmap.close) bitmap.close();
      return ok;
    } catch {
      if (bitmap && bitmap.close) bitmap.close();
      return false;
    }
  }
  const urlObjeto = URL.createObjectURL(blob);
  try {
    return await imagemCarrega(urlObjeto, ms, largura, altura);
  } finally {
    URL.revokeObjectURL(urlObjeto);
  }
}
// Prova de UM icone (itens 10/36): legivel (CORS) confere URL
// final, teto de bytes, IHDR e decode — resposta legivel
// errada e prova contra definitiva. Ilegivel (sem CORS, caso
// atual): fetch no-cors com redirect MANUAL barra qualquer
// redirect (destino opaco nao da p/ conferir mesmo-host; o
// FST serve os icones direto, sem redirect) e cancela o
// corpo; depois a imagem decodifica com dimensao exata.
// Limite honesto: no caminho opaco os bytes nao sao contaveis
// (corpo opaco nao e legivel) — o teto ali e o prazo total +
// dimensao/decode; teto de bytes de verdade no opaco exigiria
// CORS nos icones/health do servidor (outra frente/Rust).
async function iconeProva(url, ms, origem, caminho, tamanho) {
  if (ms <= 0) return false;
  const prazo = Date.now() + ms;
  const resta = () => Math.max(0, prazo - Date.now());
  if (!origemSemCorsConhecida(origem, caminho)) {
    try {
      const ok = await comPrazoFetch(url, { redirect: "follow" },
        resta(), async (r) => {
          if (!urlFinalConfere(r, origem, caminho) || !r.ok) {
            cancelarCorpo(r);
            return false;
          }
          const bytes = await lerBytesComTeto(r, TETO_ICONE_BYTES);
          if (!pngDimensoesConfere(bytes, tamanho, tamanho)) {
            return false;
          }
          return decodificarPng(bytes, tamanho, tamanho, resta());
        });
      if (ok) origensSemCors.delete(origem + caminho);
      return ok;
    } catch (e) {
      if (e && e.message === "resposta grande demais") return false;
      if (!resta()) return false;
      // CORS/rede: inconclusivo, segue p/ a prova opaca.
    }
  }
  try {
    const r = await fetchComTimeout(url,
      { mode: "no-cors", redirect: "manual" }, resta());
    cancelarCorpo(r);
    if (r.type === "opaqueredirect") return false;
    if (r.type !== "opaque" && !r.ok) return false;
  } catch {
    return false;
  }
  if (!resta()) return false;
  const ok = await imagemCarrega(url, resta(), tamanho, tamanho);
  if (ok) marcarOrigemSemCors(origem, caminho);
  return ok;
}

// Health exato com parse JSON real (item 45): objeto com
// UMA chave, status === "ok". Espaco dentro da string,
// chave extra ou tipo errado nao provam nada.
function corpoHealthOk(corpo) {
  try {
    const valor = JSON.parse(corpo);
    return !!valor && typeof valor === "object" &&
      !Array.isArray(valor) &&
      Object.keys(valor).length === 1 &&
      valor.status === "ok";
  } catch {
    return false;
  }
}

async function servidorResponde(link, { completa = true } = {}) {
  // IDENTIDADE (pos-2.28.0 item 4) — limite honesto: health e
  // icones sao PUBLICOS e copiaveis; nenhuma combinacao deles
  // prova criptograficamente que o outro lado e o servidor do
  // Rafael (um subdominio de tunel morto reusado por terceiro
  // pode servir copias exatas). O que a prova COMPLETA faz e
  // exigir TODOS os sinais consistentes ao mesmo tempo —
  // health exato quando legivel E os icones leves com dimensao
  // exata — em vez de aceitar o primeiro sinal fraco que
  // aparecer. A protecao contra promover origem errada em
  // silencio esta em quem chama: link so vira servidor salvo
  // sozinho se veio publicado no repositorio
  // (tentarLinkAutomatico); link velho salvo sem publicacao
  // atual pede clique manual, e endereco digitado e escolha
  // explicita do usuario. Senha digitada numa pagina falsa
  // continua sendo o risco residual de qualquer tunel reusado
  // que copie tudo E ainda esteja publicado como atual.
  // REDIRECT (auditoria pos-2.37.0 item 10): health/icone que
  // redireciona p/ outra origem NAO prova a origem pedida —
  // legivel confere a URL final (mesma origem/caminho, como o
  // Rust) e opaco usa redirect manual (qualquer redirect
  // barra). So a origem provada aqui e salva/navegada por quem
  // chama (snapshot do endereco, sem reler o campo depois).
  // Prova LEVE (pos-2.35.2 item 17, completa=false): health +
  // UM icone (logo) com cache-bust. E so o portao das
  // tentativas repetidas (servidor fora a noite toda baixava
  // os icones com cache-bust a cada tentativa atras de uma
  // pagina de erro do tunel que responde opaca): leve sozinha
  // NUNCA conecta nem promove origem — quem chama roda a
  // completa antes de conectar (servidorRespondeParaConectar)
  // e o conectar manual sempre usa a completa. Cache-bust so
  // onde a frescura decide: no icone-portao da leve e nos
  // icones da completa (que so roda quando a leve passou ou
  // por clique manual).
  // Prazo TOTAL da prova (item 6): resposta que goteja nao trava
  // a tela — cada camada recebe so o tempo que resta, e a leitura
  // do corpo tambem esta dentro do prazo.
  let origem;
  let hostProva;
  try {
    const parsed = new URL(link);
    if (parsed.protocol !== "http:" &&
        parsed.protocol !== "https:") return false;
    origem = parsed.origin;
    hostProva = parsed.hostname.toLowerCase();
  } catch {
    return false;
  }
  // Tunel reserva gratuito (localhost.run/Pinggy) e MUITO
  // lento (medido 30/12: logo.png de 24 KB levou 8,3 s no
  // lhr.life): prazo de 12 s condenava servidor vivo e o
  // Salvar e conectar nunca conectava. Reserva ganha 60 s.
  const tunelReserva = hostProva.endsWith(".lhr.life") ||
    hostProva.endsWith(".pinggy.link");
  const prazo = Date.now() + (tunelReserva ? 60000 : 12000);
  const resta = () => Math.max(0, prazo - Date.now());
  const health = origem + "/api/health";
  let healthLegivelOk = false;
  let healthIlegivel = false;
  if (!origemSemCorsConhecida(origem, "/api/health")) {
    try {
      const resultado = await comPrazoFetch(health,
        { redirect: "follow" }, Math.min(tunelReserva ? 15000 : 5000, resta()),
        async (r) => {
          if (!urlFinalConfere(r, origem, "/api/health") || !r.ok) {
            cancelarCorpo(r);
            return false;
          }
          const corpo = await lerTextoComTeto(r, 4096);
          // Corpo legivel tem que ser o health EXATO do FST:
          // 200 vazio ou de outro servico nao prova nada. E
          // health legivel certo NAO basta sozinho (item 4):
          // segue p/ conferir os icones tambem. Parse JSON
          // de verdade (frente C item 45): tirar espacos
          // aceitava {"status":"o k"}.
          return corpoHealthOk(corpo);
        });
      if (!resultado) return false; // legivel e errado: prova contra
      healthLegivelOk = true;
      origensSemCors.delete(origem + "/api/health");
    } catch (e) {
      if (e && e.message === "resposta grande demais") return false;
      // Sem CORS (caso atual) ou rede fora: ilegivel, segue
      // para a prova opaca abaixo, dentro do mesmo prazo.
      if (!resta()) return false;
      healthIlegivel = true;
    }
  }
  if (!healthLegivelOk) {
    // Opaco com redirect manual (item 10) + corpo cancelado
    // (item 36). Health legivel certo dispensa esta camada
    // (item 21: uma chamada a menos por prova).
    try {
      const r = await fetchComTimeout(health,
        { mode: "no-cors", redirect: "manual" },
        Math.min(tunelReserva ? 15000 : 4000, resta()));
      cancelarCorpo(r);
      if (r.type === "opaqueredirect") return false;
      if (r.type !== "opaque" && !r.ok) return false;
      if (healthIlegivel) marcarOrigemSemCors(origem, "/api/health");
    } catch {
      return false;
    }
  }
  if (!resta()) return false;
  // Icone-portao (item 17): o logo com dimensao exata e
  // cache-bust decide a prova leve e barra a completa cedo —
  // pagina de erro do tunel/servico qualquer morre aqui com
  // UM icone, nao todos.
  const logoOk = await iconeProva(
    origem + "/logo.png?t=" + Date.now(), resta(), origem,
    "/logo.png", 256);
  if (!logoOk) return false;
  if (!completa) return true;
  if (!resta()) return false;
  // Prova completa (item 11 + 4): os outros DOIS icones leves que
  // o FST serve (o logo acabou de provar acima), dimensoes
  // exatas, todos ao mesmo tempo dentro do prazo. Um servico
  // qualquer com logo.png nao passa; copia completa dos
  // assets publicos ainda passa (limite acima).
  // So os icones LEVES (192 + apple, ~26 KB): os dois 512
  // somam ~102 KB e, no tunel reserva lento, a prova
  // estourava o prazo mesmo com o servidor vivo (30/12).
  // Health exato + logo + estes dois, dimensoes exatas,
  // seguem exigindo todos os sinais consistentes.
  const provas = [
    ["/icon-192.png", 192], ["/apple-touch-icon.png", 180],
  ];
  // Sequencial, nao paralelo (frente C item 16): quatro
  // decodes opacos ao mesmo tempo multiplicavam a memoria
  // de um PNG gigante disfarcado; um por vez, dentro do
  // mesmo prazo total, e para na primeira falha.
  for (const [caminho, tamanho] of provas) {
    if (!resta()) return false;
    const ok = await iconeProva(
      origem + caminho + "?t=" + Date.now(), resta(),
      origem, caminho, tamanho);
    if (!ok) return false;
  }
  return true;
}

// Portao das tentativas repetidas (item 17): leve a cada
// tentativa; completa so quando a leve passa. Se a leve passa
// e a completa falha (algo responde, mas nao prova ser o
// FST), a completa nao repete a cada tentativa: espera
// crescente com teto (5 min dobrando ate 30 min) enquanto a
// leve seguir passando no mesmo link; leve falhando zera a
// espera (o estado do outro lado mudou). Devolve true (pode
// conectar), false (nao respondeu) ou "incompleta" (respondeu
// sem provar identidade — nao conecta, avisa diferente).
let provaCompletaFalha = { link: "", ate: 0, espera: 0 };
async function servidorRespondeParaConectar(link) {
  if (!(await servidorResponde(link, { completa: false }))) {
    provaCompletaFalha = { link: "", ate: 0, espera: 0 };
    return false;
  }
  const agora = Date.now();
  if (provaCompletaFalha.link === link && agora < provaCompletaFalha.ate) {
    return "incompleta";
  }
  if (await servidorResponde(link)) {
    provaCompletaFalha = { link: "", ate: 0, espera: 0 };
    return true;
  }
  const espera = provaCompletaFalha.link === link
    ? Math.min(provaCompletaFalha.espera * 2, 1800000)
    : 300000;
  provaCompletaFalha = { link, ate: agora + espera, espera };
  return "incompleta";
}

// Busca insistente do link (só na janela main): repete a cada ~20s
// até conectar. Para ao conectar ou quando o usuário conecta um
// endereço manual (que nunca é atropelado).
const BUSCA_LINK_INTERVALO_MS = 20000;
function buscaLinkIntervalo(tentativa) {
  // Backoff crescente com teto (34 + pos-2.35.2 item 17): 20s
  // no comeco (servidor ligando, ~3 min), depois 60s, 2min e
  // teto de 5min — deixar o app aberto a noite toda com o
  // servidor fora nao martela o GitHub/tunel a cada 20s p/
  // sempre (no teto sao ~12 provas leves por hora). Nunca
  // abandona: conecta do mesmo jeito quando o servidor
  // voltar, com demora de no maximo o teto.
  if (tentativa > 40) return 300000;
  if (tentativa > 20) return 120000;
  if (tentativa > 8) return 60000;
  return BUSCA_LINK_INTERVALO_MS;
}
let buscaLinkGeracao = 0;
let buscaLinkTimer = null;
let buscaLinkAtiva = false;
let enderecoEditadoManual = false;
// Confirmacao do link salvo (item 4) mostrada uma vez: a busca
// continua atras, mas nao reabre a configuracao a cada tentativa
// por cima de quem clicou em Voltar.
let confirmacaoLinkSalvoMostrada = false;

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

// Pendente local x servidor antigo (auditoria pos-2.37.0
// itens 3/20): conectar automatico nao navega por cima de
// alteracao nao salva nesta janela (descartaria em silencio),
// nem conecta no endereco proposto se o endereco SALVO mudou
// no meio da prova (outra janela/pagina trocou o servidor —
// pendente/prova do servidor antigo nao aplica no novo).
// Endereco digitado manual tem fluxo proprio (enderecoEditado
// Manual), por isso a guarda exclui server_url.
function pendenteImpedeAutomatico() {
  return temAlteracoesPendentes({ excetoEndereco: true });
}
const AVISO_PENDENTE_AUTOMATICO =
  "Há alterações não salvas nas Configurações: não conecto " +
  "sozinho por cima delas. Salve as configurações (ou clique " +
  "em \"Salvar e conectar\") para eu conectar.";
async function enderecoSalvoAindaVale(linkProposto) {
  let atual;
  try {
    atual = await invoke("get_config");
  } catch {
    return false; // sem conferir, automatico nao promove nada
  }
  const salvoAtual = atual.server_url || "";
  if (salvoAtual === linkProposto ||
      salvoAtual === ((config && config.server_url) || "")) {
    if (config) config.server_url = salvoAtual;
    return true;
  }
  const mexidos = {};
  for (const campo of atalhosMexidos.keys()) {
    mexidos[campo] = config && config[campo];
  }
  config = { ...atual, ...mexidos };
  preencherForm(config, { soNaoMexidos: true });
  renderShortcuts();
  atualizarTituloSujo();
  return false;
}

async function tentarLinkAutomatico(geracao, tentativa) {
  if (geracao !== buscaLinkGeracao) return;
  // 2.40.0 item 25: janela escondida (bandeja) nao consome
  // rede procurando link; retoma ao reaparecer (focus/visivel
  // reagendam pelo mesmo ciclo).
  if (document.hidden) {
    agendarBusca(geracao, tentativa);
    return;
  }
  buscaLinkAtiva = true;
  setStatus("Procurando o servidor… tentativa " + tentativa +
    ". Pode deixar aberto: conecto sozinho quando ele ligar " +
    "(ou abra Configurações para digitar um endereço manual).");
  let link = await detectarLinkAtual();
  if (geracao !== buscaLinkGeracao) return;
  // Origem do link (pos-2.28.0 item 4): publicado AGORA no
  // repositorio = canal que so quem hospeda escreve; conectar
  // sozinho segue como sempre. Ja o link SALVO de uma ligacao
  // anterior, sem publicacao atual confirmando, e o caso do
  // subdominio morto reusado: a prova de identidade e copiavel
  // (ver servidorResponde), entao ele NAO promove a origem
  // sozinho — pede o clique em "Salvar e conectar" (confirmacao
  // explicita) e continua procurando a publicacao atual atras.
  const linkPublicado = !!link;
  if (!link && config.server_url && usaLinkDeTunel(config.server_url)) {
    link = config.server_url;
  }
  if (link && linkPublicado && !enderecoEditadoManual &&
      pendenteImpedeAutomatico()) {
    setStatus(AVISO_PENDENTE_AUTOMATICO, true);
    if (geracao === buscaLinkGeracao) {
      agendarBusca(geracao, tentativa + 1);
    }
    return;
  }
  if (link) {
    if (!enderecoEditadoManual) $("server-url").value = link;
    // Prova leve nas tentativas, completa antes de conectar
    // (item 17): "incompleta" = algo responde sem provar ser
    // o FST; nao conecta nem promove, e a completa espera
    // crescer antes de repetir (servidorRespondeParaConectar).
    const prova = await servidorRespondeParaConectar(link);
    if (prova === true) {
      if (geracao !== buscaLinkGeracao) return;
      if (!linkPublicado && !enderecoEditadoManual) {
        if (!confirmacaoLinkSalvoMostrada) {
          confirmacaoLinkSalvoMostrada = true;
          mostrarConfig();
        }
        setStatus("Um servidor respondeu no link salvo da ligação " +
          "anterior (" + link + "), mas esse link não está publicado " +
          "como atual agora. Por segurança, não conecto sozinho nele: " +
          "se é o servidor de vocês mesmo, clique em \"Salvar e " +
          "conectar\"; senão, deixe aberto que conecto sozinho quando " +
          "o link atual for publicado.", true);
      } else if (enderecoEditadoManual) {
        setStatus("O servidor já ligou (" + link + "), mas você digitou " +
          "um endereço manual. Clique em \"Salvar e conectar\" para usar " +
          "o seu, ou apague o campo para eu conectar no automático.", true);
      } else if (pendenteImpedeAutomatico()) {
        // Editou durante a prova: nao descarta navegando.
        setStatus(AVISO_PENDENTE_AUTOMATICO, true);
        agendarBusca(geracao, tentativa + 1);
        return;
      } else if (!(await enderecoSalvoAindaVale(link))) {
        if (geracao !== buscaLinkGeracao) return;
        setStatus("O endereço salvo mudou enquanto eu conferia " +
          "o servidor: não conectei no endereço antigo.", true);
        if (config.server_url && !usaLinkDeTunel(config.server_url)) {
          pararBuscaLink();
          reprovarServidorFixo(1);
        } else {
          agendarBusca(geracao, tentativa + 1);
        }
        return;
      } else if (geracao !== buscaLinkGeracao) {
        return;
      } else if (enderecoEditadoManual) {
        // Digitou manual durante a conferencia: busca segue
        // atras sem atropelar o endereco da pessoa.
        setStatus("O servidor já ligou (" + link + "), mas você digitou " +
          "um endereço manual. Clique em \"Salvar e conectar\" para usar " +
          "o seu, ou apague o campo para eu conectar no automático.", true);
        agendarBusca(geracao, tentativa + 1);
        return;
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
          atualizarTituloSujo();
          return;
        } catch (e) {
          setStatus("Achei o servidor, mas não consegui conectar: " + e +
            " Tentando de novo em breve…", true);
          if (revelarConfigSeBuscaFalhou(tentativa)) {
            setStatus("Achei o servidor, mas não consegui conectar: " + e +
              " Continuo tentando sozinho; confira o endereço abaixo " +
              "se quiser.", true);
          }
          buscaLinkAtiva = true;
          agendarBusca(buscaLinkGeracao, tentativa + 1);
          return;
        }
      }
    } else if (geracao === buscaLinkGeracao) {
      if (prova === "incompleta") {
        setStatus("Algo respondeu no link (" + link + "), mas não " +
          "consegui confirmar que é o servidor FST. Por segurança " +
          "não conecto sozinho; continuo procurando e tento " +
          "confirmar de novo mais tarde.", true);
        revelarConfigSeBuscaFalhou(tentativa);
      } else {
        setStatus("Procurando o servidor… tentativa " + tentativa +
          ": link publicado, mas o servidor ainda não respondeu. " +
          "Nova busca em breve.");
        if (revelarConfigSeBuscaFalhou(tentativa)) {
          setStatus("Ainda não encontrei o servidor depois de " + tentativa +
            " tentativas (link publicado, mas ele não respondeu). " +
            "Continuo procurando sozinho e conecto quando ele ligar; " +
            "se quiser, confira o endereço abaixo.", true);
        }
      }
    }
  } else if (geracao === buscaLinkGeracao) {
    setStatus("Procurando o servidor… tentativa " + tentativa +
      ": ele ainda não ligou ou o link não foi publicado. " +
      "Nova busca em breve — pode deixar aberto.");
    if (revelarConfigSeBuscaFalhou(tentativa)) {
      setStatus("Ainda não encontrei o servidor depois de " + tentativa +
        " tentativas (ele ainda não ligou ou o link não foi " +
        "publicado). Continuo procurando sozinho e conecto quando " +
        "ele ligar; se quiser, confira o endereço abaixo.", true);
    }
  }
  if (geracao !== buscaLinkGeracao) return;
  agendarBusca(geracao, tentativa + 1);
}

let initTentativas = 0;
async function init() {
  try {
    config = await invoke("get_config");
  } catch (e) {
    // Listeners mesmo sem config (pos-2.29.0 item 27): antes
    // ligarBotoes so rodava no sucesso — get_config falhando,
    // a configuracao revelada era uma tela morta (Salvar/
    // Conectar/captura sem listener nenhum). Liga ja, com
    // config vazia de reserva; o retry preenche sem atropelar
    // o que a pessoa mexer (soNaoMexidos abaixo).
    if (!config) {
      config = { server_url: "", ptt_shortcut: "", ptt_mouse: "",
        mute_shortcut: "", deafen_shortcut: "" };
    }
    ligarBotoes();
    renderShortcuts();
    setStatus("Não consegui ler a configuração: " + e +
      " Tentando de novo em breve…", true);
    initTentativas++;
    // Erro repetido lendo a config e falha de verdade: mostra a
    // configuracao (com o erro) em vez de girar p/ sempre.
    if (initTentativas >= 3) {
      revelarConfigSeBuscaFalhou(BUSCA_TENTATIVAS_ATE_CONFIG);
    }
    setTimeout(init, buscaLinkIntervalo(initTentativas));
    return;
  }
  // Retry apos falha: nao atropela campo mexido enquanto a
  // config nao lia (item 27).
  preencherForm(config, { soNaoMexidos: botoesLigados });
  renderShortcuts();
  ligarBotoes();
  if (config.server_url && !usaLinkDeTunel(config.server_url)) {
    // Servidor fixo salvo: o Rust ja provou antes de navegar; se
    // estamos na tela local, ele nao respondeu (27). Avisa e
    // reprova com backoff ate voltar, sem trocar p/ outro servidor.
    const rotuloFixo = rotuloJanela();
    if (rotuloFixo === "main") {
      reprovarServidorFixo(1);
    }
  }
  if (usaLinkDeTunel(config.server_url)) {
    const rotulo = rotuloJanela();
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

let reprovaFixoAtiva = false;
async function reprovarServidorFixo(tentativa) {
  const url = config && config.server_url;
  if (!url || usaLinkDeTunel(url)) { reprovaFixoAtiva = false; return; }
  reprovaFixoAtiva = true;
  setStatus("O servidor salvo (" + url + ") ainda não respondeu. " +
    "Tentativa " + tentativa + ": conecto sozinho quando ele voltar, " +
    "ou corrija o endereço em Configurações.", true);
  // Servidor fixo fora do ar apos a busca inicial: configuracao
  // aparece p/ corrigir o endereco; a reprova continua atras dela.
  revelarConfigSeBuscaFalhou(tentativa);
  if (!enderecoEditadoManual && pendenteImpedeAutomatico()) {
    setStatus(AVISO_PENDENTE_AUTOMATICO, true);
    setTimeout(() => reprovarServidorFixo(tentativa + 1),
      buscaLinkIntervalo(tentativa));
    return;
  }
  // Leve nas reprovas, completa antes de reconectar (item 17).
  if ((await servidorRespondeParaConectar(url)) === true) {
    if (enderecoEditadoManual) { reprovaFixoAtiva = false; return; }
    if (pendenteImpedeAutomatico()) {
      setStatus(AVISO_PENDENTE_AUTOMATICO, true);
    } else if (!(await enderecoSalvoAindaVale(url))) {
      // Endereco salvo trocou no meio da prova: a reprova do
      // servidor antigo morre e quem manda e o endereco novo.
      reprovaFixoAtiva = false;
      setStatus("O endereço salvo mudou enquanto eu conferia " +
        "o servidor: não conectei no endereço antigo.", true);
      if (config.server_url && usaLinkDeTunel(config.server_url)) {
        tentarLinkAutomatico(buscaLinkGeracao, 1);
      } else if (config.server_url) {
        reprovarServidorFixo(1);
      }
      return;
    } else if (enderecoEditadoManual) {
      reprovaFixoAtiva = false;
      return;
    } else {
      try {
        await invoke("connect", { url });
        reprovaFixoAtiva = false;
        atualizarTituloSujo();
        return;
      } catch (e) {
        setStatus("O servidor respondeu, mas conectar falhou: " +
          e + " Tentando de novo em breve…", true);
      }
    }
  }
  // Item 27: digitou manual no meio — a reprova pausa, mas apagar
  // o campo retoma (o listener de input chama de novo); sem isto
  // ela morria e o servidor que voltasse nunca conectava.
  if (enderecoEditadoManual) { reprovaFixoAtiva = false; return; }
  setTimeout(() => reprovarServidorFixo(tentativa + 1),
    buscaLinkIntervalo(tentativa));
}

let botoesLigados = false;
function ligarBotoes() {
  if (botoesLigados) return; // retry do init não duplica listeners
  botoesLigados = true;
  // Voltou p/ esta janela: mostra o que está valendo agora, sem
  // atropelar campo mexido aqui e ainda não salvo (42).
  // Coalescido (item 21): rajada de foco (alt-tab rapido, foco
  // da janela + do campo) nao vira um get_config por evento —
  // um em voo por vez, no maximo 1/s, com uma sincronizacao
  // final se o foco voltou durante a espera/em voo.
  let syncConfigEmVoo = null;
  let syncConfigAvisou = false;
  let syncConfigPendente = false;
  let syncConfigUltimaEm = 0;
  function sincronizarConfigAoFocar() {
    if (!config || capturingField) return;
    if (syncConfigEmVoo) {
      syncConfigPendente = true;
      return;
    }
    syncConfigEmVoo = (async () => {
      try {
        for (;;) {
          const espera = Math.max(0,
            syncConfigUltimaEm + 1000 - Date.now());
          if (espera) {
            await new Promise((r) => setTimeout(r, espera));
          }
          syncConfigPendente = false;
          if (!config || capturingField) return;
          syncConfigUltimaEm = Date.now();
          const atual = await invoke("get_config");
          config = { ...atual, ...Object.fromEntries(
            [...atalhosMexidos.keys()].map((c) => [c, config[c]])) };
          preencherForm(config, { soNaoMexidos: true });
          renderShortcuts();
          atualizarTituloSujo();
          if (!syncConfigPendente) return;
        }
      } catch (e) {
        // Item 26: tela pode estar desatualizada — avisa uma
        // vez em vez de fingir que esta valendo.
        if (!syncConfigAvisou) {
          syncConfigAvisou = true;
          setStatus("Não consegui reler a configuração agora (" +
            e + "): o que está na tela pode estar desatualizado.",
            true);
        }
      } finally { syncConfigEmVoo = null; }
    })();
  }
  window.addEventListener("focus", sincronizarConfigAoFocar);

  // Campo de endereco focado suspende os atalhos globais
  // (item 6): digitar a tecla do PTT/mutar no endereco nao
  // pode disparar de verdade. Desfocar restaura (se a captura
  // nao estiver segurando a suspensao pelo motivo dela).
  $("server-url").addEventListener("focus", () =>
    suspenderAtalhosPor("endereco"));
  $("server-url").addEventListener("blur", () =>
    liberarSuspensaoAtalhos("endereco"));
  // Janela desfocou (alt-tab p/ o jogo): captura em andamento
  // cancela e os atalhos restauram na hora — captura esquecida
  // nao deixa o PTT morto no jogo (o vigia de 3 min do Rust e
  // so a rede de seguranca). Voltou com o endereco ainda
  // focado: suspende de novo.
  window.addEventListener("blur", () => {
    if (capturingField) encerrarCaptura({ foco: false });
    liberarSuspensaoAtalhos("endereco");
  });
  window.addEventListener("focus", () => {
    if (document.activeElement === $("server-url")) {
      suspenderAtalhosPor("endereco");
    }
  });

  $("server-url").addEventListener("input", (e) => {
    enderecoEditadoManual = e.target.value.trim() !== "";
    marcarMexido(camposMexidos, "server_url");
    // Item 27: apagou o campo = volta p/ o automatico na hora,
    // sem esperar o backoff (que pode ser de minutos) nem ficar
    // morto se a busca/reprova tinha pausado pelo manual.
    if (!enderecoEditadoManual && config &&
        rotuloJanela() === "main") {
      if (usaLinkDeTunel(config.server_url)) {
        pararBuscaLink();
        tentarLinkAutomatico(buscaLinkGeracao, 1);
      } else if (!reprovaFixoAtiva) {
        reprovarServidorFixo(1);
      }
    }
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
    if (capturingField) encerrarCaptura({ foco: false });
    btn.disabled = true;
    setStatus("Verificando atualização…");
    try {
      const estado = await invoke("verificar_atualizacao_agora");
      setStatus({
        "ja-aberta": "Já tem uma verificação aberta — feche o aviso para verificar de novo.",
        "rate-limit": "Verificação feita há pouco — tente de novo em alguns minutos.",
        "rate-limit-curto": "Verificação feita há pouco — tente de novo em alguns segundos.",
        "falha": "Não consegui verificar agora. Tente de novo mais tarde.",
        "aguardando-aviso": "Há uma atualização aguardando para ser oferecida de novo.",
        "baixada-aguardando": "Atualização já baixada, aguardando para instalar.",
        "adiada": "Atualização adiada — ela volta a ser oferecida depois.",
        "sem-atualizacao": "Você já está na versão mais nova.",
        "baixada-aguardando-voz": "Atualização baixada; instala ao sair da voz.",
        "instalando": "Instalando a atualização…",
      }[estado] || "Verificação concluída.");
    } catch (e) { setStatus(String(e), true); }
    finally { btn.disabled = false; }
  });

  let salvando = false;
  async function comTravaSalvar(acao) {
    // Trava e botoes desabilitados SINCRONOS, antes de qualquer
    // await (item 24): antes o salvando so ligava depois de
    // esperar a fila de suspensao, e clique duplo (ou Enter +
    // clique) nesse intervalo salvava duas vezes.
    if (salvando) return;
    salvando = true;
    $("btn-save").disabled = true;
    $("btn-connect").disabled = true;
    try {
      // Salvar encerra captura em andamento e espera a
      // restauracao dos atalhos (item 6): o save_config
      // re-registra os atalhos no Rust e nao pode correr contra
      // a suspensao. O motivo "endereco" fica se o campo segue
      // focado (Enter no endereco): continua digitando, continua
      // suspenso; clicar no botao desfoca o campo antes.
      if (capturingField) encerrarCaptura({ foco: false });
      await suspensaoFila;
      await acao();
    } finally {
      salvando = false;
      $("btn-save").disabled = false;
      $("btn-connect").disabled = false;
    }
  }

  // Apagar o endereco e Salvar (pos-2.35.2 item 24): antes
  // gravava vazio em silencio — a pagina aberta na janela
  // principal perdia os comandos (atalhos sincronizados e
  // afins so valem p/ o servidor salvo) sem ninguem avisar, e
  // nada voltava p/ a busca do link. Agora: grava vazio (foi
  // escolha explicita), AVISA, e na janela principal volta p/
  // a tela de procura/busca automatica na hora. Na janela
  // "config" nao ha como navegar a principal daqui (sem
  // comando p/ isso): o aviso diz o que para de valer e como
  // voltar (conectar de novo ou reabrir o app).
  async function apagarEnderecoSalvo() {
    const aviso = await save();
    enderecoEditadoManual = false;
    const extra = aviso ? " Mas: " + aviso : "";
    if (janelaPrincipal()) {
      reprovaFixoAtiva = false;
      mostrarCarregando();
      pararBuscaLink();
      tentarLinkAutomatico(buscaLinkGeracao, 1);
      // Depois de iniciar a busca: o status dela nao apaga o
      // aviso antes de a pessoa ler.
      setStatus("Endereço apagado e salvo vazio." + extra +
        " Voltei para a busca automática do link: conecto " +
        "sozinho quando o servidor ligar.", true);
    } else {
      setStatus("Endereço apagado e salvo vazio." + extra +
        " A página aberta na janela principal não foi fechada, " +
        "mas os comandos dela (atalhos sincronizados, presença) " +
        "param de valer até conectar de novo: digite um endereço " +
        "e clique em \"Salvar e conectar\", ou feche e abra o app " +
        "para ele buscar o link automático.", true);
    }
  }

  $("btn-save").addEventListener("click", () => comTravaSalvar(async () => {
    // Item 28: salvar SO o endereco trocava o servidor salvo sem
    // navegar/provar — a janela seguia no antigo e a proxima
    // abertura ia p/ um endereco nunca conferido. Endereco novo
    // pelo Salvar faz o mesmo caminho do Salvar e conectar.
    const urlNova = camposMexidos.has("server_url") ? urlDoCampo() : "";
    if (urlNova && urlNova !== (config.server_url || "")) {
      await conectarManual();
      return;
    }
    // Item 24: apagou um endereco que existia e salvou vazio.
    if (camposMexidos.has("server_url") && !urlNova &&
        (config.server_url || "")) {
      try {
        await apagarEnderecoSalvo();
      } catch (e) {
        setStatus(String(e), true);
      }
      return;
    }
    try {
      const aviso = await save();
      if (aviso) setStatus("Configurações salvas, mas: " + aviso, true);
      else setStatus("Configurações salvas. Atalhos globais já valendo.");
    } catch (e) {
      setStatus(String(e), true);
    }
  }));

  $("btn-connect").addEventListener("click", () =>
    comTravaSalvar(conectarManual));
  // Enter no endereco = Salvar e conectar (item 39).
  $("server-url").addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      $("btn-connect").click();
    }
  });

  async function conectarManual() {
    // Manual pausa a busca; se falhar, ela RETOMA (72). Endereço
    // morto não é salvo nem navegado (43): https provado aqui
    // (health+icones, so a origem provada), http provado no
    // Rust (connect) antes de salvar. Snapshot do endereco
    // (itens 3/10/20): editar o campo durante a prova/salvar
    // nao conecta no endereco antigo nem limpa o pendente do
    // novo — aborta e pede clique de novo no endereco atual.
    const buscaEstavaAtiva = buscaLinkAtiva;
    pararBuscaLink();
    const url = urlDoCampo();
    const contadorEndereco = camposMexidos.get("server_url") || 0;
    let aviso = "";
    let tituloLimpoProvisorio = false;
    const enderecoMudouNoMeio = () =>
      (camposMexidos.get("server_url") || 0) !== contadorEndereco ||
      urlDoCampo() !== url;
    try {
      if (!url) {
        throw "Digite o endereço do servidor — ou clique em " +
          "\"Salvar configurações\" com o campo vazio para apagar " +
          "o endereço salvo e voltar à busca automática do link.";
      }
      setStatus("Conferindo se o servidor responde em " + url + " …");
      if (url.startsWith("https://") && !(await servidorResponde(url))) {
        throw "O servidor não respondeu nesse endereço. Confira se " +
          "ele está ligado e se o endereço está certo. Nada foi salvo.";
      }
      if (enderecoMudouNoMeio()) {
        throw "O endereço foi alterado enquanto eu conferia o " +
          "servidor: não salvei nem conectei no endereço antigo. " +
          "Confira o endereço atual e clique em \"Salvar e " +
          "conectar\" de novo.";
      }
      aviso = await save({ excluirServidor: true });
      if (enderecoMudouNoMeio()) {
        throw "O endereço foi alterado enquanto eu salvava: não " +
          "conectei no endereço antigo. Confira o endereço atual " +
          "e clique em \"Salvar e conectar\" de novo.";
      }
      setStatus((aviso ? aviso + " " : "") +
        "Conectando em " + url + " …", !!aviso);
      // Titulo sujo x fechar ao conectar (item 3): o connect do
      // Rust salva o endereco e FECHA a janela de Configuracoes
      // antes de este invoke resolver — com o "• " ainda no
      // titulo (server_url ficou fora do save acima), o fechar
      // abria "descartar alteracoes?" indevidamente e, se a
      // pessoa voltasse, o titulo ficava sujo p/ sempre mesmo
      // com tudo salvo. Limpa o pendente do endereco ANTES do
      // invoke (so ele: pendente editado durante a prova segue
      // sujo e o dialogo dele e devido); se o connect falhar,
      // o catch devolve o pendente. Contrato: Rust le o titulo
      // ao fechar (config_com_alteracoes_pendentes).
      if (contadorEndereco > 0) {
        camposMexidos.delete("server_url");
        tituloLimpoProvisorio = true;
        atualizarTituloSujo();
      }
      await invoke("connect", { url });
      config.server_url = url;
      if (urlDoCampo() === url) enderecoEditadoManual = false;
      if (!enderecoMudouNoMeio()) {
        camposMexidos.delete("server_url");
      }
      atualizarTituloSujo();
      setStatus((aviso ? aviso + " " : "") +
        "Conectado em " + url + ".", !!aviso);
    } catch (e) {
      if (tituloLimpoProvisorio &&
          !camposMexidos.has("server_url") &&
          urlDoCampo() === url) {
        // Connect falhou: endereco nao foi salvo, pendente volta.
        camposMexidos.set("server_url", contadorEndereco);
      }
      atualizarTituloSujo();
      if (buscaEstavaAtiva) retomarBuscaLink(String(e));
      else setStatus(String(e), true);
    }
  }

  document.querySelectorAll(".capture").forEach((btn) => {
    btn.addEventListener("click", () => {
      // Durante o salvar nao comeca captura (item 24): ela
      // suspenderia os atalhos no meio do save_config.
      if (!salvando) iniciarCaptura(btn);
    });
  });
  // Mouse captura em qualquer lugar da janela (item 27): antes
  // so o mousedown EM CIMA do botao valia — apertar o botao
  // lateral com o cursor fora dele (o gesto natural) nao fazia
  // nada e a captura ficava esperando. Botao esquerdo nao
  // captura (e o clique de navegar/cancelar); direito/meio/
  // laterais definem o ptt_mouse ou avisam no campo de teclado.
  // O mouseup/auxclick seguinte e suprimido p/ Mouse4/5 nao
  // virarem voltar/avancar do WebView e o direito nao abrir menu.
  let suprimirMouseAte = 0;
  window.addEventListener("mousedown", (e) => {
    if (!capturingField || e.button === 0) return;
    const nome = { 1: "Mouse3", 2: "Mouse2", 3: "Mouse4",
      4: "Mouse5" }[e.button];
    if (!nome) return;
    e.preventDefault();
    suprimirMouseAte = Date.now() + 1000;
    if (capturingField === "ptt_mouse") {
      config.ptt_mouse = nome;
      marcarMexido(atalhosMexidos, "ptt_mouse");
      encerrarCaptura();
      setStatus("Botão do mouse definido: " + nome +
        ". Clique em Salvar para valer.", false, { rolar: true });
    } else {
      setStatus("Esse atalho é de teclado. Para o mouse, use o campo " +
        "\"Apertar para falar (mouse)\".", true);
    }
  }, true);
  for (const evento of ["mouseup", "auxclick", "contextmenu"]) {
    window.addEventListener(evento, (e) => {
      if (capturingField || Date.now() < suprimirMouseAte) {
        if (evento === "contextmenu" || e.button !== 0) {
          e.preventDefault();
        }
      }
    }, true);
  }

  window.addEventListener("keydown", (e) => {
    if (!capturingField) return;
    e.preventDefault();
    // Esc/Backspace/Delete (item 23, igual a pagina do FST): SO
    // sem modificador eles cancelam/apagam. Com Ctrl/Alt/Shift/
    // Win sao atalho de verdade (Ctrl+Escape, Shift+Delete) e
    // caem no acceleratorFromEvent abaixo — antes cancelavam/
    // apagavam e o combo nunca existia (o mapa de teclas dele
    // era codigo morto p/ essas tres).
    const semModificador = !e.ctrlKey && !e.altKey && !e.shiftKey &&
      !e.metaKey;
    if (e.key === "Escape" && semModificador) {
      encerrarCaptura({ anunciarCancelamento: true });
      return;
    }
    if ((e.key === "Backspace" || e.key === "Delete") &&
        semModificador) {
      // PTT de teclado precisa de tecla (igual a pagina): apagar
      // aqui deixava o apertar-para-falar sem tecla em silencio.
      // Mute/ensurdecer/mouse apagam normalmente.
      if (capturingField === "ptt_shortcut") {
        setStatus("O apertar-para-falar precisa de uma tecla: " +
          "Backspace/Delete so apaga mutar/ensurdecer/mouse. " +
          "Aperte outra tecla — ou Esc para cancelar.", true);
        return;
      }
      config[capturingField] = "";
      marcarMexido(atalhosMexidos, capturingField);
      encerrarCaptura();
      setStatus("Atalho apagado. Clique em Salvar para valer.",
        false, { rolar: true });
      return;
    }
    if (capturingField === "ptt_mouse") return;
    const acelerador = acceleratorFromEvent(e);
    if (!acelerador) {
      const motivo = motivoRecusaCaptura(e);
      if (motivo) setStatus(motivo, true);
      return;
    }
    // Item 20 (frente B): mesma tecla em outra funcao nao
    // captura — duplicado gravado deixava a segunda funcao
    // morta. Avisa e segue capturando (Esc cancela).
    const rotulos = { ptt_shortcut: "apertar para falar",
      mute_shortcut: "mutar", deafen_shortcut: "ensurdecer" };
    const normalizar = (t) => String(t || "").trim().toLowerCase()
      .split("+").map((p) => p.trim()).sort().join("+");
    for (const campo of Object.keys(rotulos)) {
      if (campo === capturingField) continue;
      if (config[campo] &&
          normalizar(config[campo]) === normalizar(acelerador)) {
        setStatus("A tecla " + acelerador + " já está em uso para " +
          rotulos[campo] + ". Aperte outra tecla — ou Esc para " +
          "cancelar.", true);
        return;
      }
    }
    config[capturingField] = acelerador;
    marcarMexido(atalhosMexidos, capturingField);
    encerrarCaptura();
    const comum = /^[A-Za-z0-9\-=\[\];',./\\`]$/.test(acelerador);
    setStatus("Atalho definido: " + acelerador +
      ". Clique em Salvar para valer." +
      (comum
        ? " Atenção: tecla comum continua digitando em qualquer " +
          "programa e a ação dispara junto, inclusive digitando " +
          "em outro programa (no chat do FST, não). Para não " +
          "disparar digitando, prefira F1–F24."
        : ""), false, { rolar: true });
  }, true);
}

// 2.40.0 itens 6/13: mesma regra da pagina e do Rust — uma
// tecla so, sem combo, sem reservada/navegacao. Devolve null
// p/ modificador sozinho e p/ tecla recusada (motivoRecusaCaptura
// explica). Enter/NumpadEnter nao sao atalho (colidiam).
const CAPTURA_RESERVADAS = new Set([
  "Space", "Enter", "NumpadEnter", "Tab", "Escape", "CapsLock",
  "NumpadEqual", "ArrowUp", "ArrowDown", "ArrowLeft",
  "ArrowRight", "Home", "End", "PageUp", "PageDown", "Insert",
  "ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight",
  "AltLeft", "AltRight", "MetaLeft", "MetaRight",
]);
function motivoRecusaCaptura(e) {
  const code = e.code || "";
  if (["ControlLeft", "ControlRight", "ShiftLeft", "ShiftRight",
       "AltLeft", "AltRight", "MetaLeft", "MetaRight"].includes(code)) {
    return null; // so modificador: segue esperando a tecla
  }
  if (e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) {
    return "Atalho do FST é uma tecla só, sem Ctrl/Alt/Shift/Win " +
      "(assim ele nunca rouba o Ctrl+V/C/X/Z/A/S dos programas). " +
      "Solte o modificador e aperte só a tecla — ou Esc cancela.";
  }
  if (CAPTURA_RESERVADAS.has(code)) {
    return "Essa tecla não pode ser atalho do FST (espaço, Enter, " +
      "Tab, setas, Caps Lock e navegação ficam de fora). Aperte " +
      "outra tecla — F1–F24 funcionam bem — ou Esc cancela.";
  }
  return "Essa tecla não é suportada como atalho do FST. Aperte " +
    "outra — letra, número, pontuação ou F1–F24 — ou Esc cancela.";
}
function acceleratorFromEvent(e) {
  const code = e.code || "";
  if (CAPTURA_RESERVADAS.has(code)) return null;
  if (e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return null;
  let tecla = null;
  if (/^Key[A-Z]$/.test(code)) tecla = code.slice(3);
  else if (/^Digit[0-9]$/.test(code)) tecla = code.slice(5);
  else if (/^F([1-9]|1[0-9]|2[0-4])$/.test(code)) tecla = code;
  else if (/^Numpad[0-9]$/.test(code)) tecla = "Num" + code.slice(6);
  else {
    const mapa = {
      Pause: "Pause", ScrollLock: "ScrollLock",
      Delete: "Delete", Backspace: "Backspace",
      NumLock: "NumLock", PrintScreen: "PrintScreen",
      NumpadAdd: "NumpadAdd", NumpadSubtract: "NumpadSubtract",
      NumpadMultiply: "NumpadMultiply", NumpadDivide: "NumpadDivide",
      NumpadDecimal: "NumpadDecimal",
      Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]",
      Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/",
      Backslash: "\\", Backquote: "`",
    };
    tecla = mapa[code] || null;
  }
  return tecla;
}

document.addEventListener("DOMContentLoaded", () => {
  init().catch((e) => {
    setStatus("Não consegui iniciar a tela do aplicativo: " + e +
      " Feche e abra o FST; se continuar, confira o log.", true);
    mostrarConfig({ foco: false });
  });
});
