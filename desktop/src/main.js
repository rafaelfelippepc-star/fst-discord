"use strict";
// Telas locais do FST desktop: na janela principal, uma tela propria
// de carregando (logo + procurando/conectando) enquanto busca o
// servidor — a configuracao so aparece se a busca falhar de verdade
// ou se o usuario clicar em Configuracoes. Na janela "config"
// (bandeja, pedido explicito) a configuracao abre direto. Fala com o
// Rust por comandos Tauri (get_config / save_config / connect). Sem
// bundler: usa o shim minimo window.__TAURI__ injetado pelo Rust
// (withGlobalTauri desligado).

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
  try {
    return window.__TAURI__.window.getCurrentWindow().label === "main";
  } catch {
    return false;
  }
}
function mostrarCarregando() {
  $("tela-carregando").hidden = false;
  $("tela-config").hidden = true;
}
function mostrarConfig() {
  $("tela-carregando").hidden = true;
  $("tela-config").hidden = false;
  // Voltar so faz sentido na principal (na "config" nao ha procura).
  $("btn-voltar-carregando").hidden = !janelaPrincipal();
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
function setStatus(texto, erro) {
  const el = $("status");
  el.textContent = texto || "";
  el.className = erro ? "erro" : "ok";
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
function ligarTelas() {
  $("btn-abrir-config").addEventListener("click", mostrarConfig);
  $("btn-voltar-carregando").addEventListener("click", mostrarCarregando);
  if (janelaPrincipal()) mostrarCarregando();
  else mostrarConfig();
}
ligarTelas();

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
    btn.textContent = capturando
      ? "aperte a tecla… (Esc cancela)"
      : (valor || "nenhum");
    btn.classList.toggle("capturing", capturando);
    btn.setAttribute("aria-pressed", capturando ? "true" : "false");
    const rotulo = ROTULOS_ATALHO[btn.dataset.field] || "Atalho";
    btn.setAttribute("aria-label", capturando
      ? rotulo + ": aperte a tecla agora, ou Esc para cancelar."
      : rotulo + ": " + (valor || "nenhum") +
        ". Clique para trocar o atalho.");
  });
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

function imagemCarrega(url, ms, largura, altura) {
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
    // Dimensao EXATA (item 11): logo.png de outro servico
    // qualquer carregava e provava "FST no ar" sem ser o FST.
    img.onload = () => fim(!largura ||
      (img.naturalWidth === largura && img.naturalHeight === altura));
    img.onerror = () => fim(false);
    img.src = url;
  });
}

async function servidorResponde(link) {
  // IDENTIDADE (pos-2.28.0 item 4) — limite honesto: health e
  // icones sao PUBLICOS e copiaveis; nenhuma combinacao deles
  // prova criptograficamente que o outro lado e o servidor do
  // Rafael (um subdominio de tunel morto reusado por terceiro
  // pode servir copias exatas). O que esta prova faz e exigir
  // TODOS os sinais consistentes ao mesmo tempo — health exato
  // quando legivel E os cinco icones com dimensao exata — em vez
  // de aceitar o primeiro sinal fraco que aparecer. A protecao
  // contra promover origem errada em silencio esta em quem chama:
  // link so vira servidor salvo sozinho se veio publicado no
  // repositorio (tentarLinkAutomatico); link velho salvo sem
  // publicacao atual pede clique manual, e endereco digitado e
  // escolha explicita do usuario. Senha digitada numa pagina
  // falsa continua sendo o risco residual de qualquer tunel
  // reusado que copie tudo E ainda esteja publicado como atual.
  // Prazo TOTAL da prova (item 6): resposta que goteja nao trava
  // a tela — cada camada recebe so o tempo que resta, e a leitura
  // do corpo tambem esta dentro do prazo (fetchTextoComTimeout
  // so desliga o timer depois de ler o corpo inteiro).
  const prazo = Date.now() + 12000;
  const resta = () => Math.max(0, prazo - Date.now());
  const health = link.replace(/\/+$/, "") + "/api/health";
  try {
    const corpo = await fetchTextoComTimeout(health, Math.min(5000, resta()));
    // Corpo legivel tem que ser o health EXATO do FST (27/11):
    // 200 vazio ou de outro servico nao prova nada. E health
    // legivel certo NAO basta mais sozinho (item 4): segue p/
    // conferir os icones tambem — antes, copiar so o health
    // (com CORS liberado) passava sem nenhum icone.
    if (corpo.replace(/\s+/g, "") !== '{"status":"ok"}') return false;
  } catch (e) {
    // Resposta LEGIVEL de erro (HTTP nao-2xx ou corpo gigante)
    // e prova contra: o health do FST e 200 com corpo minimo.
    // Antes caia nas provas opacas e um servico qualquer com os
    // icones copiados passava mesmo com health quebrado.
    if (e && /^HTTP \d+$/.test(e.message || "")) return false;
    if (e && e.message === "resposta grande demais") return false;
    // Sem CORS (caso atual) ou rede fora: ilegivel, segue para
    // as provas opacas abaixo, dentro do mesmo prazo.
    if (!resta()) return false;
  }
  try {
    await fetchComTimeout(health, { mode: "no-cors" },
      Math.min(4000, resta()));
  } catch {
    return false;
  }
  if (!resta()) return false;
  // Prova opaca (item 11 + 4): os CINCO icones que o FST serve,
  // dimensoes exatas, todos ao mesmo tempo dentro do prazo. Um
  // servico qualquer com logo.png nao passa; copia completa dos
  // assets publicos ainda passa (limite acima, documentado).
  const base = link.replace(/\/+$/, "");
  const provas = [
    ["/logo.png", 256], ["/icon-192.png", 192], ["/icon-512.png", 512],
    ["/icon-maskable-512.png", 512], ["/apple-touch-icon.png", 180],
  ];
  const resultados = await Promise.all(provas.map(([caminho, tamanho]) =>
    imagemCarrega(base + caminho + "?t=" + Date.now(),
      resta(), tamanho, tamanho)));
  return resultados.every(Boolean);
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

async function tentarLinkAutomatico(geracao, tentativa) {
  if (geracao !== buscaLinkGeracao) return;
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
  if (link) {
    if (!enderecoEditadoManual) $("server-url").value = link;
    if (await servidorResponde(link)) {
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
  if (await servidorResponde(url)) {
    if (enderecoEditadoManual) { reprovaFixoAtiva = false; return; }
    try {
      await invoke("connect", { url });
      reprovaFixoAtiva = false;
      return;
    } catch { /* segue reprova */ }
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
    // Item 27: apagou o campo = volta p/ o automatico na hora,
    // sem esperar o backoff (que pode ser de minutos) nem ficar
    // morto se a busca/reprova tinha pausado pelo manual.
    if (!enderecoEditadoManual && config &&
        window.__TAURI__.window.getCurrentWindow().label === "main") {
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
    // Item 28: salvar SO o endereco trocava o servidor salvo sem
    // navegar/provar — a janela seguia no antigo e a proxima
    // abertura ia p/ um endereco nunca conferido. Endereco novo
    // pelo Salvar faz o mesmo caminho do Salvar e conectar.
    const urlNova = camposMexidos.has("server_url") ? urlDoCampo() : "";
    if (urlNova && urlNova !== (config.server_url || "")) {
      await conectarManual();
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
  }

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
    // Esc/Backspace/Delete (item 23, igual a pagina do FST): SO
    // sem modificador eles cancelam/apagam. Com Ctrl/Alt/Shift/
    // Win sao atalho de verdade (Ctrl+Escape, Shift+Delete) e
    // caem no acceleratorFromEvent abaixo — antes cancelavam/
    // apagavam e o combo nunca existia (o mapa de teclas dele
    // era codigo morto p/ essas tres).
    const semModificador = !e.ctrlKey && !e.altKey && !e.shiftKey &&
      !e.metaKey;
    if (e.key === "Escape" && semModificador) {
      capturingField = null;
      renderShortcuts();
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
      Delete: "Delete", Backspace: "Backspace", Escape: "Escape",
      NumLock: "NumLock", PrintScreen: "PrintScreen",
      NumpadAdd: "NumpadAdd", NumpadSubtract: "NumpadSubtract",
      NumpadMultiply: "NumpadMultiply", NumpadDivide: "NumpadDivide",
      NumpadDecimal: "NumpadDecimal", NumpadEnter: "NumpadEnter",
      NumpadEqual: "NumpadEqual",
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
