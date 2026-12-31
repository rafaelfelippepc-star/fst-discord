// Auxiliar dos scripts de publicacao/preparacao (Node, ja e
// dependencia do desktop). Modos:
//   node PUBLICAR-VERSAO.mjs reparar
//   node PUBLICAR-VERSAO.mjs versao 2.19.1
//   node PUBLICAR-VERSAO.mjs validar-updater [dono/repo]
//   node PUBLICAR-VERSAO.mjs preparar-github <url-do-repo> <arquivo .pub>
//   node PUBLICAR-VERSAO.mjs validar-chave-privada <arquivo updater.key>
//   node PUBLICAR-VERSAO.mjs guardas
//   node PUBLICAR-VERSAO.mjs adicionar-publicaveis
//   node PUBLICAR-VERSAO.mjs conferir-publicacao 2.19.1
//   node PUBLICAR-VERSAO.mjs publicar 2.19.1
//   node PUBLICAR-VERSAO.mjs latest-json <versao> <instalador> <sig> <dono/repo> <saida>
//   node PUBLICAR-VERSAO.mjs conferir-release <versao> <dono/repo> <pasta>
//   node PUBLICAR-VERSAO.mjs notas-release <versao> <arquivo-saida>
//
// Auditoria pos-2.19.2 (4,5,7,49,50): placeholder/chave vazia do
// updater nao chega a publicacao; PREPARAR sempre atualiza repo e
// chave e so diz sucesso depois de conferir a gravacao; commit so
// leva arquivo da ALLOWLIST abaixo, com varredura de conteudo
// suspeito (chave privada/senha literal) antes; publicar confere
// branch, remoto EXATO (o do endpoint do updater), atraso/divergencia
// do origin (link publicado por tras nao envenena: ff/rebase seguro
// sem perder alteracao local) e a arvore do commit. RERUN da mesma
// versao retoma SO o que parou ANTES do push (commit/tag locais);
// se o push ja chegou (tag no GitHub), nao ha retomada por aqui:
// release que falhou se retoma no Actions (Re-run jobs ou
// workflow_dispatch com a tag), codigo novo pede numero maior.
// JSON e tratado com JSON.parse/stringify (o ConvertFrom-Json do
// PowerShell 5.1 recusa package-lock.json valido). Nada e gravado
// sem validar: temporario imprevisivel + fsync + rename; em falha,
// os originais sao restaurados.
import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const raiz = path.dirname(fileURLToPath(import.meta.url));
const TAURI = "desktop/src-tauri/tauri.conf.json";

// Allowlist de arquivos publicaveis (item 7). O que nao esta aqui
// NAO entra em commit de publicacao/preparacao — nem com nome
// inocente (copia da chave, backup.zip, id_rsa, .npmrc...). Arquivo
// novo legitimo = adicionar aqui de proposito, revisando o conteudo.
const PUBLICAVEIS_EXATOS = new Set([
  ".dockerignore", ".gitattributes", ".gitignore", ".nvmrc",
  ".github/workflows/publicar-app.yml", ".github/dependabot.yml",
  ".github/scripts/smoke-instalador.ps1",
  ".github/scripts/smoke-updater-e2e.ps1", "NOVIDADES.md",
  "Caddyfile", "Cargo.lock", "Cargo.toml", "Dockerfile",
  "INICIAR-COM-LINK.bat", "INICIAR.bat", "PREPARAR-GITHUB.bat",
  "PUBLICAR-ATUALIZACAO.bat", "PUBLICAR-LINK.ps1",
  "PUBLICAR-VERSAO.mjs", "PUBLICAR-VERSAO.ps1", "README.md",
  "acha-tailscale.ps1",
  "conferir-ci-local.mjs",
  "docker-compose.yml", "iniciar-com-link.sh", "iniciar.sh",
  "instalar-na-nuvem.sh", "link-atual.txt", "rust-toolchain.toml",
  "desktop/.gitignore", "desktop/COMPILAR-APP.bat", "desktop/README.md",
  "desktop/package-lock.json", "desktop/package.json",
  "desktop/src-tauri/Cargo.lock", "desktop/src-tauri/Cargo.toml",
  "desktop/src-tauri/build.rs", "desktop/src-tauri/src/main.rs",
  "desktop/src-tauri/installer-hooks.nsh",
  "desktop/src-tauri/tauri.conf.json",
  "src/main.rs",
]);
const PUBLICAVEIS_PADROES = [
  /^desktop\/src-tauri\/capabilities\/[a-z0-9-]+\.json$/,
  /^desktop\/src-tauri\/icons\/[A-Za-z0-9@._-]+\.(png|ico)$/,
  /^desktop\/src\/[A-Za-z0-9._-]+\.(html|js|css|png)$/,
  /^web\/[A-Za-z0-9._-]+\.(html|js|css|png|webmanifest|txt|wasm)$/,
  /^testes-[a-z0-9-]+\.mjs$/,
];
function publicavel(rel) {
  const r = rel.replace(/\\/g, "/");
  return PUBLICAVEIS_EXATOS.has(r) ||
    PUBLICAVEIS_PADROES.some((re) => re.test(r));
}

// Ignorados (correcao 2.20.0): arquivos locais inofensivos que vivem
// na pasta do Rafael — instrucoes dos pacotes (LEIA-ME*.txt) e o
// script de limpeza antigo. Nao publicam e nao travam a publicacao:
// as guardas pulam, o adicionar tira do indice (git rm --cached, o
// arquivo fica no disco) se um dia entraram no repo, e a conferencia
// da arvore do commit nao barra por eles.
const IGNORADOS_PADROES = [
  /^LEIA-ME[^/]*\.txt$/i,
  /^LIMPAR-LIGAR-DO-GITHUB\.bat$/i,
];
function ignorado(rel) {
  const r = rel.replace(/\\/g, "/").replace(/^"|"$/g, "");
  return IGNORADOS_PADROES.some((re) => re.test(r));
}

// Conteudo suspeito (item 7): chave privada, segredo de assinatura
// ou senha literal gravada em arquivo. Valores de exemplo do README
// e referencias a variavel nao contam.
const SENHAS_DE_EXEMPLO = new Set([
  "minhasenha", "senhadodono", "segredo", "sua-senha-forte",
  "sua-senha", "troque-esta-senha", "exemplo", "senha-de-teste-ci", "valor",
]);
// Assinatura minisign e publica: o comentario dela diz "signature
// from ..." sem conter segredo nenhum (vetor de teste em
// testes-logica.mjs). Remove SO esse comentario antes de
// procurar chave secreta; cabecalho de chave secreta de verdade
// (comentario da chave cifrada + blob, ou o base64 dele do
// Tauri) continua barrado, inclusive se vier
// junto de uma assinatura no mesmo arquivo.
function semComentarioAssinaturaMinisign(texto) {
  return texto.replace(/signature from minisign secret key/gi, "");
}
function conteudoSuspeito(rel, buf) {
  // UTF-16 (Bloco de Notas "Unicode"): cabecalho de chave com NUL
  // entre as letras escapava da varredura em latin1.
  let texto = buf.toString("latin1");
  if (buf.length >= 2 &&
      ((buf[0] === 0xff && buf[1] === 0xfe) ||
       (buf[0] === 0xfe && buf[1] === 0xff) ||
       buf.subarray(0, Math.min(buf.length, 512)).includes(0))) {
    // LE e BE (item 21): UTF-16BE decodificado como LE virava
    // ideograma e o segredo escapava. As duas leituras entram;
    // a errada e lixo sem padrao de segredo.
    texto += "\n" + buf.toString("utf16le").replace(/\0/g, "");
    const trocado = Buffer.alloc(buf.length);
    for (let i = 0; i + 1 < buf.length; i += 2) {
      trocado[i] = buf[i + 1];
      trocado[i + 1] = buf[i];
    }
    texto += "\n" + trocado.toString("utf16le").replace(/\0/g, "");
  }
  if (/-----BEGIN [A-Z ]*PRIVATE KEY-----/.test(texto)) {
    return "cabecalho de chave privada";
  }
  if (/minisign (encrypted )?secret key/i.test(
      semComentarioAssinaturaMinisign(texto))) {
    return "chave secreta minisign (assinatura do updater)";
  }
  for (const tok of texto.match(/[A-Za-z0-9+/=]{100,}/g) || []) {
    try {
      const dec = Buffer.from(tok, "base64").toString("latin1");
      if (/secret key|PRIVATE KEY/i.test(
          semComentarioAssinaturaMinisign(dec))) {
        return "blob base64 de chave secreta";
      }
    } catch { /* nao e base64 de verdade */ }
  }
  // Binario NAO pula o resto da varredura (item 41): token/senha
  // colado num .png/.ico/.wasm ia p/ o repo publico sem ninguem ver.
  // Valor lido de arquivo/variavel (smoke E2E com chave sintetica
  // gerada no job: "= Get-Content -Raw $chave") nao e segredo
  // gravado; literal de verdade barra. Idem senha vazia abaixo.
  for (const m of texto.matchAll(
      /TAURI_SIGNING_PRIVATE_KEY(?!_PASSWORD)\s*[:=]\s*["']?([^\s"']{8,})/g)) {
    const valor = m[1];
    if (/^(\$|Get-Content|\$\{\{|process\.env|os\.environ)/.test(valor)) {
      continue;
    }
    return "valor de TAURI_SIGNING_PRIVATE_KEY gravado";
  }
  for (const m of texto.matchAll(
      /TAURI_SIGNING_PRIVATE_KEY_PASSWORD\s*[:=]\s*(?:"([^"]*)"|'([^']*)'|([^\s"']+))/g)) {
    const valor = m[1] ?? m[2] ?? m[3] ?? "";
    if (valor.length < 4 || /^(\$|Get-Content|\$\{\{)/.test(valor)) continue;
    return "senha da chave de assinatura gravada";
  }
  // TURN dummy do CI (64 zeros no workflow) nao e segredo; valor
  // literal de verdade barra em QUALQUER formato (item 21: so
  // hex era barrado e segredo base64/texto passava). Expansao,
  // formato printf, regex/codigo e placeholder nao contam.
  for (const m of texto.matchAll(
      /(?:static-auth-secret\s*=\s*|(?:TURN_PASS|FST_TURN_SECRET)\s*[:=]\s*["']?)([^\s"'#,;]+)/gi)) {
    const valor = m[1].replace(/["'),;]+$/, "");
    if (valor.length < 12 || /^0+$/.test(valor)) continue;
    if (/^[\$%!{<]/.test(valor) || /[\[\]{}()|^$\\]/.test(valor)) continue;
    if (/^(seu|your|exemplo|example|placeholder|troque|segredo|valor)/i
        .test(valor)) continue;
    return "segredo do TURN gravado em arquivo";
  }
  // Blob base64 da chave PUBLICA/assinatura minisign e publico:
  // fora da varredura de tokens abaixo p/ um trecho dele com cara
  // de token (ex.: ASIA...) nao barrar a publicacao. Blob de
  // chave SECRETA nao e removido aqui sem ja ter barrado acima
  // (cabecalho/blob secreto retorna antes deste ponto).
  const textoSemPublico = texto.replace(/[A-Za-z0-9+/=]{80,}/g, (tok) => {
    try {
      const dec = Buffer.from(tok, "base64").toString("latin1");
      if (/minisign public key|signature from minisign/i.test(dec)) {
        return " ";
      }
    } catch { /* nao e base64 de verdade */ }
    return tok;
  });
  // ghp_ (classic) + gho_/ghu_/ghs_/ghr_ (OAuth/app/refresh):
  // so o ghp_ era conhecido e os outros iam p/ o repo publico.
  if (/\b(?:gh[opusr]_[A-Za-z0-9_.-]{30,}|github_pat_[A-Za-z0-9_]{30,})/.test(textoSemPublico)) {
    return "token do GitHub gravado em arquivo";
  }
  // Token de tunel da Cloudflare (pos-2.30.1 item 21): o
  // "cloudflared service install <token>" / --token usa base64
  // do JSON {"a":<conta>,"t":<tunel>,"s":<segredo>}, que comeca
  // com eyJhIjoi. So o prefixo nao basta (JWT/base64 comum
  // tambem comeca com eyJ): decodifica e exige as tres chaves
  // a/t/s como texto nao vazio. Negativos: JWT
  // (eyJhbGciOi...), eyJhIjoi curto, JSON sem "s" e base64
  // qualquer nao barram. Positivo: token de verdade, mesmo
  // solto no arquivo, sem "token=" na frente.
  for (const m of texto.matchAll(/\beyJhIjoi[A-Za-z0-9+/=_-]{60,}/g)) {
    try {
      const bruto = m[0].replace(/-/g, "+").replace(/_/g, "/");
      const dec = Buffer.from(bruto, "base64").toString("utf8");
      const obj = JSON.parse(dec);
      if (obj && typeof obj.a === "string" && obj.a &&
          typeof obj.t === "string" && obj.t &&
          typeof obj.s === "string" && obj.s) {
        return "token de tunel da Cloudflare gravado em arquivo";
      }
    } catch { /* nao decodifica p/ o JSON do tunel: nao e ele */ }
  }
  // Bearer/URL com senha/base64 quebrado (pos-2.29.0 item 28):
  // "Authorization: Bearer <token>", https://usuario:senha@host
  // e chave secreta base64 partida em linhas passavam. Sem
  // falso positivo na arvore: Bearer exige token longo com
  // cara de credencial (nao a palavra solta do metadata da
  // Oracle, "Bearer Oracle", nem placeholder <...>); URL com
  // senha ignora exemplo/placeholder conhecido; base64
  // quebrado so barra se DECODIFICAR p/ chave secreta.
  for (const m of texto.matchAll(
      /\bBearer\s+([A-Za-z0-9._~+/=-]{24,})/g)) {
    const tok = m[1];
    // So-letras NAO pula mais (item 21): token de 24+ letras
    // depois de Bearer e credencial, nao palavra comum (palavra
    // comum nao tem 24 letras coladas). Repeticao de uma letra
    // so e placeholder de documentacao.
    if (/^([A-Za-z])\1+$/.test(tok)) continue;
    if (/^(seu|your|exemplo|example|placeholder|token)/i.test(tok)) continue;
    return "token Bearer gravado em arquivo";
  }
  for (const m of texto.matchAll(
      /\b[a-z][a-z0-9+.-]*:\/\/([^/@\s"']+):([^/@\s"']+)@/gi)) {
    const usuario = m[1].toLowerCase();
    const senha = m[2].toLowerCase();
    if (["usuario", "user", "voce", "exemplo", "example"].includes(usuario) ||
        ["senha", "password", "segredo", "exemplo", "example",
         "sua-senha", "troque"].some((x) => senha.startsWith(x)) ||
        senha.includes("<") || senha.includes("$") ||
        senha.includes("{") || senha.includes("%")) {
      continue;
    }
    return "URL com senha embutida gravada em arquivo";
  }
  {
    // Linhas base64 seguidas (quebra de linha no meio da
    // chave): junta e decodifica; so barra com cara de chave
    // secreta de verdade dentro.
    const linhas = texto.split(/\r?\n/);
    let acumulado = "";
    const conferir = () => {
      if (acumulado.length < 100) return null;
      try {
        const dec = Buffer.from(acumulado, "base64").toString("latin1");
        if (/secret key|PRIVATE KEY/i.test(
            semComentarioAssinaturaMinisign(dec))) {
          return "blob base64 quebrado de chave secreta";
        }
      } catch { /* nao e base64 de verdade */ }
      return null;
    };
    for (const linha of linhas) {
      const limpa = linha.trim();
      if (/^[A-Za-z0-9+/=]{20,}$/.test(limpa)) {
        acumulado += limpa;
      } else {
        const motivo = conferir();
        if (motivo) return motivo;
        acumulado = "";
      }
    }
    const motivo = conferir();
    if (motivo) return motivo;
  }
  // Tokens conhecidos de outros servicos (pos-2.22 item 25): a
  // varredura so conhecia GitHub/minisign/senha FST; chave AWS,
  // npm, Slack, Cloudflare/ngrok gravada num arquivo publicavel
  // (ou num LEIA-ME rastreado) passava direto p/ o repo publico.
  const TOKENS = [
    // AKIA = chave permanente, ASIA = credencial temporaria STS.
    [/\b(?:AKIA|ASIA)[0-9A-Z]{16}\b/, "chave de acesso AWS"],
    // Stripe secreta/restrita ao vivo (pk_live_ e publica, nao entra).
    [/\b(?:sk|rk)_live_[A-Za-z0-9]{16,}\b/, "chave secreta do Stripe"],
    // Token de bot do Telegram: <id numerico>:<35 chars>.
    [/(?<![0-9:])(?:[0-9]{8,10}):[A-Za-z0-9_-]{35}(?![A-Za-z0-9_-])/,
     "token de bot do Telegram gravado"],
    [/\bnpm_[A-Za-z0-9]{30,}\b/, "token do npm"],
    [/\bxox[baprs]-[A-Za-z0-9-]{10,}\b/, "token do Slack"],
    [/\bsk-(?:proj-)?[A-Za-z0-9_-]{32,}\b/, "chave de API (sk-)"],
    [/\bAIza[0-9A-Za-z_-]{30,}\b/, "chave de API do Google"],
    [/\bglpat-[A-Za-z0-9_-]{20,}\b/, "token do GitLab"],
    [/\bpypi-[A-Za-z0-9_-]{30,}\b/, "token do PyPI"],
    [/(?:authtoken|api[_-]?token|cloudflare[_-]?api[_-]?token)\s*[:=]\s*["']?[A-Za-z0-9_-]{32,}/i,
     "token de servico (authtoken/api-token) gravado"],

  ];
  for (const [re, motivo] of TOKENS) {
    if (re.test(textoSemPublico)) return motivo;
  }
  // Senha literal em qualquer forma de atribuicao (bat/sh/ps1/env/
  // yaml/json): FST_SENHA=valor, 'valor', "valor", FST_SENHA: valor,
  // $env:FST_SENHA = "valor". Arquivo de teste usa senha de mentira
  // de proposito — so este padrao e pulado nele (chave/token nao).
  if (!/^testes-[a-z0-9-]+\.mjs$/.test(rel)) {
    for (const m of texto.matchAll(
      /(?:^|[\s;{,])(?:set\s+|export\s+|\$env:)?["']?FST_(?:DONO_)?SENHA["']?[ \t]*[:=][ \t]*(?:"([^"\r\n]*)"|'([^'\r\n]*)'|([^\s;"',}]+))/gm)) {
      const valor = m[1] ?? m[2] ?? m[3] ?? "";
      // So expansao DE VERDADE pula (item 11): senha literal
      // comecando com !, % ou $ ("!minhasenha", "%abc", "$abc-def"
      // num .bat) era pulada como se fosse variavel. A forma tem
      // que fechar como expansao do shell daquele arquivo:
      // .bat/.cmd: %VAR%, %VAR:~0,3%, !VAR!, %%i; .sh: $VAR,
      // ${VAR}, ${VAR:-} (default vazio); .ps1: $var, $env:VAR.
      // Default literal (${VAR:-segredo}) continua barrado.
      if (!valor || ehExpansao(valor, rel) ||
          /^[-+?=]$/.test(valor)) continue;
      if (SENHAS_DE_EXEMPLO.has(valor.toLowerCase())) continue;
      return "senha literal (FST_SENHA/FST_DONO_SENHA) gravada em arquivo";
    }
  }
  return null;
}

function ehExpansao(valor, rel) {
  const bat = /\.(bat|cmd)$/i.test(rel);
  const ps1 = /\.ps1$/i.test(rel);
  if (bat) {
    return /^%([A-Za-z_][A-Za-z0-9_]*|[0-9]|~[a-zA-Z]*[0-9])(:[^%]*)?%$/.test(valor) ||
      /^![A-Za-z_][A-Za-z0-9_]*(:[^!]*)?!$/.test(valor) ||
      /^%%[A-Za-z~]/.test(valor);
  }
  if (ps1) {
    return /^\$env:[A-Za-z_][A-Za-z0-9_]*$/i.test(valor) ||
      /^\$[A-Za-z_][A-Za-z0-9_]*$/.test(valor) ||
      /^\$\{[^}]+\}$/.test(valor);
  }
  // sh e demais (env/yaml/json): $VAR / ${VAR} / ${VAR:-} /
  // $(comando) sao expansao; % e ! sao literais aqui.
  if (/^\$[A-Za-z_][A-Za-z0-9_]*$/.test(valor)) return true;
  if (/^\$\([^)]*\)$/.test(valor)) return true;
  // ${VAR:?mensagem} (compose): o texto e a mensagem de erro,
  // nao senha; a captura pode truncar no primeiro espaco.
  if (/^\$\{[A-Za-z_][A-Za-z0-9_]*:\?/.test(valor) ||
      /^\$\{[A-Za-z_][A-Za-z0-9_]*\?/.test(valor)) return true;
  // printf 'FST_SENHA=%s' (instalador): formato, nao senha.
  if (/^%[a-zA-Z](\\[nr])?$/.test(valor)) return true;
  // Captura sem aspas corta no "}": ${VAR}, ${VAR:-} e ${VAR-}
  // chegam truncados; com default literal o texto vem junto e
  // continua barrado abaixo.
  if (/^\$\{[A-Za-z_][A-Za-z0-9_]*(:?-)?$/.test(valor)) return true;
  const chave = valor.match(/^\$\{([A-Za-z_][A-Za-z0-9_]*)(:?[-+?=])([^}]*)\}$/);
  if (chave) {
    // ${VAR:-} / ${VAR-} default vazio: expansao. Com default
    // literal, e senha gravada com roupa de expansao: barra.
    return chave[3] === "";
  }
  return /^\$\{[A-Za-z_][A-Za-z0-9_]*\}$/.test(valor);
}

// URL sem credencial p/ tela/log (pos-2.29.0 item 14):
// remote com usuario:token@ (ou ?token=) nunca ecoa segredo.
function mascararUrl(texto) {
  return String(texto ?? "")
    .replace(/([a-z][a-z0-9+.-]*:\/\/)[^/@\s]+@/gi, "$1***@")
    .replace(/([?&](?:token|access_token|password|senha|secret|key)=)[^&#\s]+/gi,
      "$1***");
}
function ler(rel) {
  const p = path.join(raiz, rel);
  if (!fs.existsSync(p)) throw new Error(`Arquivo nao encontrado: ${rel}`);
  return fs.readFileSync(p, "utf8").replace(/^\uFEFF/, "");
}
function parseJson(texto, rel) {
  try { return JSON.parse(texto); }
  catch { throw new Error(`${rel} nao e JSON valido; nada foi alterado.`); }
}
function pubkeyDe(texto) {
  const m = texto.match(/"pubkey"\s*:\s*"([^"]*)"/);
  return m ? m[1] : "";
}

// Updater (item 4): pubkey e endpoint conferidos de verdade.
// Pubkey do Tauri = base64 do arquivo minisign publico
// ("untrusted comment: minisign public key: ..." + linha "RW...").
function validarPubkey(pubkey) {
  const v = (pubkey || "").trim();
  if (!v) throw new Error("Chave publica do updater VAZIA no tauri.conf.json. Rode o PREPARAR-GITHUB.bat.");
  if (v.includes("__")) {
    throw new Error("Chave publica do updater ainda e placeholder (__CHAVE_PUBLICA__). Rode o PREPARAR-GITHUB.bat.");
  }
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(v) || v.length < 80) {
    throw new Error("Chave publica do updater em formato invalido (nao e o base64 da chave minisign). Rode o PREPARAR-GITHUB.bat.");
  }
  let dec = "";
  try { dec = Buffer.from(v, "base64").toString("utf8"); } catch { /* abaixo */ }
  if (!/minisign public key/.test(dec) ||
      !/^RW[A-Za-z0-9+/=]{40,}$/m.test(dec)) {
    throw new Error("Chave publica do updater nao decodifica como chave minisign publica. Rode o PREPARAR-GITHUB.bat.");
  }
  return v;
}
function validarEndpoint(endpoint) {
  const v = (endpoint || "").trim();
  if (!v || v.includes("__")) {
    throw new Error("Endereco de atualizacao (endpoint) vazio ou placeholder no tauri.conf.json. Rode o PREPARAR-GITHUB.bat.");
  }
  const m = /^https:\/\/github\.com\/([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+)\/releases\/latest\/download\/latest\.json$/.exec(v);
  if (!m) {
    throw new Error(`Endereco de atualizacao em formato invalido: ${mascararUrl(v)} (esperado https://github.com/dono/repo/releases/latest/download/latest.json). Rode o PREPARAR-GITHUB.bat.`);
  }
  return { dono: m[1], repo: m[2] };
}
// Estrutura minima do tauri.conf (item 50): reparo nao aceita conf
// mutilado sem bundle/updater/identidade.
function validarEstruturaTauri(j) {
  const erro = (msg) => {
    throw new Error(`tauri.conf.json mutilado: ${msg}. Restaure o arquivo do repositorio (a chave do updater esta nele; nao apague).`);
  };
  if (!j || typeof j !== "object") erro("nao e um objeto JSON");
  if (!j.productName || typeof j.productName !== "string") erro("sem productName");
  if (!/^[a-z0-9]+(\.[a-z0-9-]+)+$/i.test(j.identifier || "")) erro("identifier invalido");
  if (!/^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/.test(j.version || "")) erro("version invalida");
  if (!j.build || typeof j.build.frontendDist !== "string" || !j.build.frontendDist) {
    erro("sem build.frontendDist");
  }
  if (!j.app || typeof j.app !== "object") erro("sem app");
  if (j.app.windows !== undefined && !Array.isArray(j.app.windows)) {
    erro("app.windows nao e lista");
  }
  if (!j.bundle || j.bundle.active !== true ||
      !Array.isArray(j.bundle.targets) || !j.bundle.targets.length ||
      !j.bundle.targets.every((t) => typeof t === "string")) {
    erro("sem bundle.targets");
  }
  const up = j.plugins && j.plugins.updater;
  if (!up || typeof up.pubkey !== "string" ||
      !Array.isArray(up.endpoints) || !up.endpoints.length ||
      !up.endpoints.every((e) => typeof e === "string")) {
    erro("sem plugins.updater (pubkey/endpoints)");
  }
  return j;
}
// Seguranca do conf conferida no validar-updater (pos-2.29.0
// item 13): a migracao (tauriMigrado) forca o seguro, mas tag
// MANUAL empurrada sem passar pelo publicar nao roda migracao
// nenhuma — o CI compilava conf com withGlobalTauri ligado,
// CSP nula/fraca, assetProtocol aberto ou capability inline
// extra, e a pagina remota ganhava a API inteira/arquivo
// local. validar-updater (que o CI roda em tag/dispatch/main)
// agora recusa o conf inseguro em vez de so conferir o
// caminho feliz (pubkey/endpoint).
// Frente C (2.38.0 item 43): CSP estreitada — img sem
// data:, font/manifest so 'self', frame/worker/media
// 'none'. connect/img http:/https: ficam: a prova do
// servidor fala com origem arbitraria digitada/salva.
const CSP_ESPERADA =
  "default-src 'self' tauri: http://tauri.localhost; " +
  "script-src 'self'; style-src 'self'; " +
  "img-src 'self' blob: http: https:; " +
  "connect-src 'self' tauri: http://tauri.localhost http: https:; " +
  "font-src 'self'; media-src 'none'; frame-src 'none'; " +
  "worker-src 'none'; manifest-src 'self'; " +
  "object-src 'none'; base-uri 'none'; form-action 'none'; " +
  "frame-ancestors 'none'";
// WebView2 minimo (pos-2.36.0 item 25): sem minimum, runtime
// velho (Chromium de anos atras, sem correcoes) abria o app
// em silencio. Com o minimo, o instalador dispara a
// atualizacao do runtime pelo bootstrapper embutido quando o
// instalado e mais velho. 120 = dez/2023: piso conservador
// (Win10/11 atualizado ja esta muito acima; so PC parado no
// tempo baixa o runtime na instalacao, com internet).
const MINIMUM_WEBVIEW2_VERSION = "120.0.2210.91";
// Campos perigosos pinados (item 5): a conferencia antiga so
// olhava meia duzia de campos — beforeBuildCommand (comando no
// CI), signCommand/installerHooks (comando na assinatura/
// instalador), externalBin/resources (binario/arquivo extra no
// instalador), dangerousRemoteDomainIpcAccess e capability com
// permissao extra passavam e o CI compilava/assinava o que
// estivesse la. Agora cada nivel do conf so aceita as chaves
// conhecidas do app (fail-closed: chave nova legitima entra
// aqui de proposito, revisando o efeito) e o CONTEUDO das
// capabilities e conferido contra o esperado exato.
const TAURI_CHAVES = {
  raiz: ["$schema", "productName", "version", "identifier",
    "build", "app", "bundle", "plugins"],
  build: ["frontendDist"],
  app: ["withGlobalTauri", "windows", "security"],
  security: ["assetProtocol", "dangerousDisableAssetCspModification",
    "csp"],
  bundle: ["active", "targets", "icon", "createUpdaterArtifacts",
    "publisher", "copyright", "windows"],
  bundleWindows: ["webviewInstallMode", "allowDowngrades",
    "minimumWebview2Version", "nsis"],
  nsis: ["installMode", "languages", "installerHooks"],
  plugins: ["updater"],
  updater: ["pubkey", "endpoints", "requireSignedVersion",
    "allowDowngrades"],
};
function validarSegurancaTauri(j) {
  const erro = (msg) => {
    throw new Error(
      `tauri.conf.json inseguro: ${msg}. Rode o ` +
      "PUBLICAR-ATUALIZACAO.bat (a migracao forca o seguro " +
      "preservando a chave) ou corrija o conf; nada foi compilado.");
  };
  const soChaves = (obj, permitidas, onde) => {
    if (!obj || typeof obj !== "object" || Array.isArray(obj)) {
      erro(`${onde} nao e um objeto`);
    }
    for (const chave of Object.keys(obj)) {
      if (!permitidas.includes(chave)) {
        erro(`${onde}.${chave} nao e campo conhecido do app ` +
          "(beforeBuildCommand/signCommand/installerHooks/" +
          "externalBin/dangerousRemoteDomainIpcAccess e afins " +
          "nunca entram sem revisao)");
      }
    }
  };
  soChaves(j, TAURI_CHAVES.raiz, "conf");
  if (j.$schema !== undefined &&
      j.$schema !== "https://schema.tauri.app/config/2") {
    erro("$schema divergente do schema Tauri v2");
  }
  if (j.productName !== "FST" ||
      j.identifier !== "com.fst.discordcaseiro") {
    erro("productName/identifier divergentes da identidade do app");
  }
  soChaves(j.build, TAURI_CHAVES.build, "build");
  if (j.build.frontendDist !== "../src") {
    erro("build.frontendDist divergente de ../src (tela local)");
  }
  soChaves(j.app, TAURI_CHAVES.app, "app");
  soChaves(j.bundle, TAURI_CHAVES.bundle, "bundle");
  soChaves(j.plugins, TAURI_CHAVES.plugins, "plugins");
  soChaves(j.plugins.updater, TAURI_CHAVES.updater,
    "plugins.updater");
  const iconesEsperados = ["icons/32x32.png", "icons/128x128.png",
    "icons/128x128@2x.png", "icons/icon.ico"];
  if (JSON.stringify(j.bundle.icon) !==
      JSON.stringify(iconesEsperados)) {
    erro("bundle.icon divergente dos icones do app");
  }
  // Item 26 (2.38.0): targets EXATO ["nsis"]. Antes target
  // extra conhecido (msi/app/dmg/...) passava: o CI compilava
  // artefato que ninguem assina/confere/publica e a release
  // podia sair com instalador a mais (ou o smoke olhar o
  // errado). O app e Windows/NSIS; target novo entra aqui de
  // proposito, com smoke/assinatura proprios.
  if (JSON.stringify(j.bundle.targets) !==
      JSON.stringify(["nsis"])) {
    erro("bundle.targets divergente de [\"nsis\"] (so o " +
      "instalador NSIS que o updater entrega e a release assina)");
  }
  // Item 27 (2.38.0): metadados do executavel/instalador
  // pinados. Sem publisher o Tauri usava o 2o elemento do
  // identifier ("fst") como CompanyName e sem copyright o
  // LegalCopyright saia vazio — Propriedades do arquivo sem
  // dono. "FST" mantem a mesma chave de registro do NSIS
  // (so muda a caixa do padrao) e o smoke confere os tres
  // campos no exe instalado.
  if (j.bundle.publisher !== "FST" ||
      j.bundle.copyright !== "© FST") {
    erro("bundle.publisher/copyright divergentes de " +
      "\"FST\"/\"© FST\" (metadados do instalador/executavel)");
  }
  // Item 26 (2.38.0): endpoint repetido recusado. Duplicado
  // passava (todos do mesmo repo) e o updater tentava o mesmo
  // endereco duas vezes, mascarando endpoint de reserva que
  // alguem achou que existia.
  const endpoints = j.plugins.updater.endpoints;
  if (!Array.isArray(endpoints) ||
      new Set(endpoints).size !== endpoints.length) {
    erro("plugins.updater.endpoints com endereco repetido");
  }
  if (j.app.withGlobalTauri !== false) {
    erro("withGlobalTauri nao esta desligado (pagina remota " +
      "veria a API inteira do Tauri, nao so o shim minimo)");
  }
  if (Array.isArray(j.app.windows) && j.app.windows.length) {
    erro("app.windows declara janela (a principal nasce em " +
      "codigo, com os handlers de navegacao/download)");
  }
  const seg = j.app.security;
  if (!seg || typeof seg !== "object" || Array.isArray(seg)) {
    erro("sem app.security");
  }
  soChaves(seg, TAURI_CHAVES.security, "app.security");
  if (seg.csp !== CSP_ESPERADA) {
    erro("CSP da tela local ausente/fraca/divergente da esperada");
  }
  if (seg.dangerousDisableAssetCspModification !== false) {
    erro("dangerousDisableAssetCspModification nao esta desligado");
  }
  const asset = seg.assetProtocol;
  if (!asset || asset.enable !== false ||
      !Array.isArray(asset.scope) || asset.scope.length) {
    erro("assetProtocol ligado ou com escopo (pagina remota " +
      "leria arquivo local via asset://)");
  }
  if (seg.capabilities !== undefined) {
    erro("capabilities inline no conf (permissao fora dos " +
      "arquivos de capabilities/ conferidos)");
  }
  if (j.bundle.createUpdaterArtifacts !== true) {
    erro("createUpdaterArtifacts desligado (updater sem artefato)");
  }
  const win = (j.bundle && j.bundle.windows) || {};
  soChaves(win, TAURI_CHAVES.bundleWindows, "bundle.windows");
  // Recuperacao manual (pos-2.36.0 item 1): bundle
  // allowDowngrades LIGADO de proposito — versao nova
  // quebrada se recupera instalando o setup oficial anterior
  // POR CIMA, na mao, sem desinstalar antes (config fica).
  // Quem NAO pode rebaixar e o updater automatico:
  // plugins.updater.allowDowngrades desligado logo abaixo +
  // requireSignedVersion + o comparador de versao no Rust.
  // Sao dois campos homonimos com efeitos opostos; nao
  // "corrigir" um pelo outro.
  if (win.allowDowngrades !== true) {
    erro("bundle.windows.allowDowngrades nao esta ligado " +
      "(recuperacao manual instalando setup anterior por cima)");
  }
  if (win.minimumWebview2Version !== MINIMUM_WEBVIEW2_VERSION) {
    erro("minimumWebview2Version ausente/divergente de " +
      MINIMUM_WEBVIEW2_VERSION +
      " (runtime WebView2 velho abriria sem atualizar)");
  }
  if (j.plugins.updater.allowDowngrades !== false) {
    erro("plugins.updater.allowDowngrades nao esta desligado " +
      "(updater automatico nunca rebaixa; so o setup manual)");
  }
  // Assinatura amarra a versao (pos-2.35.2 item 25): sem
  // requireSignedVersion, manifesto adulterado pareia numero
  // novo com instalador velho assinado (downgrade forcado).
  // Ligado aqui, o app so aceita assinatura cujo trusted
  // comment traz version: igual a anunciada — o signer do CI
  // precisa de --app-version (conferido na assinatura abaixo).
  if (j.plugins.updater.requireSignedVersion !== true) {
    erro("requireSignedVersion nao esta ligado (assinatura " +
      "sem amarra de versao permite downgrade forcado)");
  }
  const webview = win.webviewInstallMode || {};
  if (webview.type !== "embedBootstrapper" ||
      webview.silent !== true ||
      Object.keys(webview).some((k) =>
        !["type", "silent"].includes(k))) {
    erro("webviewInstallMode divergente (embedBootstrapper " +
      "silencioso e o modo do app)");
  }
  const nsis = win.nsis || {};
  soChaves(nsis, TAURI_CHAVES.nsis, "bundle.windows.nsis");
  // Item 26 (2.38.0): languages EXATO ["PortugueseBR"]. Antes
  // qualquer lista bem formada passava — inclusive sem
  // portugues, e o instalador abria em outro idioma p/ todo
  // mundo sem ninguem conferir.
  if (nsis.installMode !== "currentUser" ||
      JSON.stringify(nsis.languages) !==
        JSON.stringify(["PortugueseBR"])) {
    erro("nsis divergente (installMode currentUser + " +
      "languages [\"PortugueseBR\"])");
  }
  // 2.40.0 item 3: installerHooks pinado (espera o exe
  // liberar na atualizacao passiva). Valor exato + conteudo
  // conferido por hash: hook trocado nao publica.
  if (nsis.installerHooks !== "installer-hooks.nsh") {
    erro("nsis.installerHooks divergente de " +
      "\"installer-hooks.nsh\" (espera do exe na atualizacao)");
  }
  try {
    const baseHook = typeof raiz !== "undefined"
      ? raiz : process.cwd();
    const conteudo = fs.readFileSync(path.join(baseHook,
      "desktop/src-tauri/installer-hooks.nsh"), "utf8")
      .replace(/\r\n/g, "\n");
    const hash = crypto.createHash("sha256")
      .update(conteudo).digest("hex");
    if (hash !==
        "3e4cb0e3af9c9522d4ab40c83d3d1a8dc959179227142b1e9276a832bd7a6957") {
      erro("installer-hooks.nsh com conteudo divergente do " +
        "pinado (hook do instalador nao muda sem revisao)");
    }
  } catch (e) {
    if (String(e.message).includes("installer-hooks")) throw e;
    erro("installer-hooks.nsh nao encontrado/legivel");
  }
}
// Conteudo das capabilities conferido (item 5): arquivo novo em
// capabilities/ ou permissao/remote extra num dos dois era
// compilado pelo CI sem conferencia — a pagina remota ganhava
// comando que o Rust nao esperava expor. So os dois arquivos
// conhecidos, com identifier/windows/remote/permissions exatos
// (descricao/$schema livres). Conf de plataforma
// (tauri.windows.conf.json e afins) mescla por cima do
// principal no Tauri: existindo, tambem barra.
const CAPABILITIES_ESPERADAS = {
  "default.json": {
    identifier: "default",
    windows: ["main", "config"],
    remote: null,
    // core:app:allow-version (pos-2.37.0 item 5): o rotulo
    // de versao da tela local usa getVersion do shim; sem a
    // permissao ele ficava vazio em silencio. So a tela
    // local (default.json, sem remote): a pagina do servidor
    // nao ganha comando core nenhum.
    permissions: ["allow-get-config", "allow-save-config",
      "allow-connect", "allow-verificar-atualizacao-agora",
      "allow-suspender-atalhos-globais",
      // Frente C (2.38.0): gesto confiado do shim (clique
      // p/ download/abertura externa); Rust confere origem.
      "allow-registrar-gesto-usuario",
      "core:app:allow-version"],
  },
  // Sem remote-fst.json estatico (pos-2.34.1 item 10): sufixo
  // de tunel liberava qualquer subdominio; a capability remota
  // e dinamica, so da origem exata salva (registrar_capability_
  // servidor no desktop). Arquivo a mais na pasta barra aqui.
};
// Capability estatica obsoleta (pos-2.34.1 item 10): o zip de
// atualizacao nao apaga arquivo da pasta do Rafael, entao o
// remote-fst.json antigo continua la na 1a publicacao da
// 2.35.0. Fluxo LOCAL (estado/preparar/preparar-github) tolera
// SO esse arquivo conhecido (identifier conferido) e o
// preparar agenda a remocao no commit; validar-updater do CI
// e conferirHead continuam estritos — commitado, barra.
const CAPABILITY_OBSOLETA =
  "desktop/src-tauri/capabilities/remote-fst.json";
// Agenda a remocao da obsoleta SO se ela for mesmo a conhecida
// (pos-2.35.0 item 24): o modo reparar chamava preparar sem
// passar pela conferencia de identifier e apagava qualquer
// remote-fst.json que estivesse na pasta (arquivo do usuario
// com esse nome, JSON quebrado, outra capability). Identifier
// divergente/ilegivel = erro e nada e gravado/apagado.
function agendarRemocaoObsoleta(mudancas) {
  if (!fs.existsSync(path.join(raiz, CAPABILITY_OBSOLETA))) return;
  const velha = parseJson(ler(CAPABILITY_OBSOLETA),
    CAPABILITY_OBSOLETA);
  if (!velha || typeof velha !== "object" ||
      velha.identifier !== "remote-fst") {
    throw new Error(
      `${CAPABILITY_OBSOLETA} com identifier divergente do ` +
      "obsoleto conhecido; nao apago arquivo desconhecido. " +
      "Confira/apague o arquivo na mao e rode de novo; " +
      "nada foi gravado.");
  }
  mudancas.set(CAPABILITY_OBSOLETA, null);
}
// fonte (pos-2.35.0 item 25): sem ela le o DISCO (fluxo local);
// a conferencia do HEAD passa a arvore do commit — conferir o
// disco ali aprovava capability extra/alterada COMMITADA
// (disco limpo, push levava o arquivo e o CI barrava longe da
// causa) e barrava commit limpo com disco sujo.
function validarCapabilities(permitirObsoleta = false, fonte = null) {
  const erro = (msg) => {
    throw new Error(
      `capabilities inseguras: ${msg}. Restaure os arquivos de ` +
      "desktop/src-tauri/capabilities/ do repositorio; " +
      "nada foi compilado.");
  };
  const lerTexto = fonte ? fonte.lerTexto : ler;
  for (const nome of ["tauri.windows.conf.json",
      "tauri.linux.conf.json", "tauri.macos.conf.json",
      "tauri.android.conf.json", "tauri.ios.conf.json",
      "tauri.conf.json5", "Tauri.toml"]) {
    const presente = fonte
      ? fonte.existePlataforma(nome)
      : fs.existsSync(path.join(raiz, "desktop/src-tauri", nome));
    if (presente) {
      erro(`${nome} presente (conf de plataforma mescla por ` +
        "cima do tauri.conf.json conferido)");
    }
  }
  let arquivos = [];
  if (fonte) {
    arquivos = [...fonte.arquivos];
  } else {
    const pasta = path.join(raiz, "desktop/src-tauri/capabilities");
    try { arquivos = fs.readdirSync(pasta); } catch { /* abaixo */ }
  }
  const esperado = Object.keys(CAPABILITIES_ESPERADAS).sort();
  const comObsoleta = permitirObsoleta &&
    JSON.stringify([...arquivos].sort()) ===
      JSON.stringify([...esperado, "remote-fst.json"].sort());
  if (comObsoleta) {
    const velha = parseJson(lerTexto(CAPABILITY_OBSOLETA),
      CAPABILITY_OBSOLETA);
    if (!velha || typeof velha !== "object" ||
        velha.identifier !== "remote-fst") {
      erro("remote-fst.json com identifier divergente do " +
        "obsoleto conhecido; apague o arquivo na mao");
    }
  }
  if (!comObsoleta &&
      JSON.stringify([...arquivos].sort()) !==
      JSON.stringify(esperado)) {
    erro(`arquivos ${arquivos.sort().join(", ") || "(nenhum)"} ` +
      `divergentes dos esperados (${esperado.join(", ")})`);
  }
  const mesmoConjunto = (a, b) => Array.isArray(a) &&
    a.length === b.length &&
    [...a].sort().every((v, i) => v === [...b].sort()[i]);
  for (const [nome, esp] of Object.entries(CAPABILITIES_ESPERADAS)) {
    const rel = `desktop/src-tauri/capabilities/${nome}`;
    const cap = parseJson(lerTexto(rel), rel);
    if (!cap || typeof cap !== "object" || Array.isArray(cap)) {
      erro(`${nome} nao e um objeto de capability`);
    }
    const chaves = Object.keys(cap).filter((k) =>
      !["$schema", "identifier", "description", "windows",
        "remote", "permissions"].includes(k));
    if (chaves.length) {
      erro(`${nome} com campo desconhecido: ${chaves.join(", ")}`);
    }
    if (cap.identifier !== esp.identifier ||
        !mesmoConjunto(cap.windows, esp.windows) ||
        !mesmoConjunto(cap.permissions, esp.permissions)) {
      erro(`${nome} com identifier/windows/permissions ` +
        "divergentes do esperado");
    }
    if (esp.remote === null) {
      if (cap.remote !== undefined) {
        erro(`${nome} com remote (tela local nao expoe comando ` +
          "p/ pagina remota)");
      }
    } else if (!cap.remote ||
        Object.keys(cap.remote).some((k) => k !== "urls") ||
        !mesmoConjunto(cap.remote.urls, esp.remote)) {
      erro(`${nome} com remote.urls divergente do esperado`);
    }
  }
}
function validarUpdaterConf(j, donoRepoEsperado, opcoes = {}) {
  validarEstruturaTauri(j);
  validarSegurancaTauri(j);
  validarCapabilities(!!opcoes.permitirObsoleta,
    opcoes.fonteCapabilities || null);
  validarPubkey(j.plugins.updater.pubkey);
  const repos = j.plugins.updater.endpoints.map(validarEndpoint);
  // TODOS os endpoints, nao so um (item 11): endpoint extra p/
  // outro repo passava se o primeiro batesse — o updater tenta
  // todos e o app podia atualizar (ou falhar) pelo repo errado.
  // Sem esperado, todos tem que ser o MESMO repo entre si.
  const [donoEsp, repoEsp] = donoRepoEsperado
    ? donoRepoEsperado.split("/")
    : [repos[0].dono, repos[0].repo];
  const divergente = repos.find((r) =>
    r.dono.toLowerCase() !== (donoEsp || "").toLowerCase() ||
    r.repo.toLowerCase() !== (repoEsp || "").toLowerCase());
  if (divergente) {
    throw new Error(
      `Endpoint do updater aponta p/ ${divergente.dono}/${divergente.repo}, ` +
      `nao p/ ${donoEsp}/${repoEsp} (todos os endpoints tem que ser ` +
      "o mesmo repo). Rode o PREPARAR-GITHUB.bat com a URL certa.");
  }
  return repos[0];
}

function repairTauriConf(texto) {
  const tentativas = [texto, texto.replace(/\\"/g, '"')];
  for (const base of [...tentativas]) {
    for (const chave of ["security", "bundle", "plugins"]) {
      const re = new RegExp(`("windows"\\s*:\\s*\\[\\])\\s*,?[\\s\\S]*?(?=\\s*"${chave}"\\s*:)`);
      tentativas.push(base.replace(re, "$1,"));
    }
  }
  for (const t of tentativas) {
    try { return validarEstruturaTauri(JSON.parse(t)); } catch { /* proxima */ }
  }
  throw new Error("tauri.conf.json nao e JSON valido/estruturado e nao consegui reparar. Confira o arquivo (a chave do updater esta nele; nao apague).");
}

function tauriMigrado() {
  const antes = ler(TAURI);
  const pubAntes = pubkeyDe(antes);
  const j = repairTauriConf(antes);
  j.app = j.app || {};
  j.app.windows = [];
  // Item 5: campo perigoso/desconhecido nao sobrevive a
  // migracao (beforeBuildCommand, signCommand, installerHooks,
  // externalBin, dangerousRemoteDomainIpcAccess, plugin extra
  // e afins): poda cada nivel p/ as chaves pinadas de
  // TAURI_CHAVES, preservando pubkey/endpoint/versao. O
  // validar-updater do CI recusa o mesmo conteudo em tag
  // manual (sem migracao), entao os dois caminhos convergem.
  const podar = (obj, permitidas) => {
    if (!obj || typeof obj !== "object" || Array.isArray(obj)) {
      return {};
    }
    for (const chave of Object.keys(obj)) {
      if (!permitidas.includes(chave)) delete obj[chave];
    }
    return obj;
  };
  podar(j, TAURI_CHAVES.raiz);
  j.productName = "FST";
  j.identifier = "com.fst.discordcaseiro";
  j.build = podar(j.build, TAURI_CHAVES.build);
  j.build.frontendDist = "../src";
  podar(j.app, TAURI_CHAVES.app);
  podar(j.bundle, TAURI_CHAVES.bundle);
  j.bundle.icon = ["icons/32x32.png", "icons/128x128.png",
    "icons/128x128@2x.png", "icons/icon.ico"];
  j.plugins = podar(j.plugins, TAURI_CHAVES.plugins);
  if (j.plugins.updater) {
    podar(j.plugins.updater, TAURI_CHAVES.updater);
  }
  // Item 26 (2.38.0): targets forcado p/ ["nsis"] — target
  // extra nao sobrevive a migracao (o validarSegurancaTauri
  // recusa o mesmo conteudo em tag manual; os dois caminhos
  // convergem). Item 27: publisher/copyright pinados aqui
  // tambem, preservando pubkey/endpoint/versao.
  j.bundle.targets = ["nsis"];
  j.bundle.publisher = "FST";
  j.bundle.copyright = "© FST";
  // Pos-2.22 (44/45/46): o conf do Rafael NAO e sobrescrito pelo
  // pacote (tem a chave real), entao as decisoes de instalador/
  // seguranca sao aplicadas AQUI, na migracao, preservando
  // pubkey/endpoint/versao/identidade:
  // - sem withGlobalTauri: a pagina remota so ve o shim minimo
  //   injetado pelo Rust (core.invoke/app.getVersion), nao a API
  //   inteira do Tauri;
  // - CSP da tela local (so vale p/ o conteudo embutido; a pagina
  //   remota segue a CSP do servidor): script/style so do app,
  //   connect/img p/ conferir link/servidor (http/https);
  // - instalador NSIS x64 p/ usuario atual, portugues, WebView2
  //   com bootstrapper embutido (sem baixar o bootstrapper; o
  //   runtime ainda baixa se faltar/for velho demais), downgrade
  //   manual liberado p/ recuperacao e automatico barrado.
  // Item 10: valor INSEGURO existente NAO e preservado — a
  // migracao forca o seguro (withGlobalTauri ligado, CSP nula/
  // fraca, updater rebaixando e artefato de updater desligado
  // sobreviviam a cada reparar). Preserva pubkey/endpoint/
  // versao/identidade. windows=[] e nsis presente tambem
  // sao estruturais (janela nasce em codigo; updater precisa).
  j.app.withGlobalTauri = false;
  if (!j.app.security || typeof j.app.security !== "object" ||
      Array.isArray(j.app.security)) {
    j.app.security = {};
  }
  // Item 27: assetProtocol antigo (enable + scope largo) sobrevivia
  // a migracao e a pagina remota podia ler arquivo local via
  // asset:// — o app nao usa o protocolo, entao ele nasce DESLIGADO
  // e sem escopo. Irmaos da mesma classe: capabilities inline
  // gravadas no conf (permissao extra p/ a pagina, fora dos
  // arquivos de capabilities/) e dangerousDisableAssetCspModification
  // (desliga o reforco de CSP do Tauri) tambem nao sobrevivem.
  j.app.security.assetProtocol = { enable: false, scope: [] };
  delete j.app.security.capabilities;
  // Item 5: poda o resto do security (dangerousRemoteDomain
  // IpcAccess e afins nao sobrevivem).
  for (const chave of Object.keys(j.app.security)) {
    if (!TAURI_CHAVES.security.includes(chave)) {
      delete j.app.security[chave];
    }
  }
  j.app.security.dangerousDisableAssetCspModification = false;
  j.app.security.csp = CSP_ESPERADA;
  j.bundle.createUpdaterArtifacts = true;
  // Item 25: migracao liga o requireSignedVersion no conf
  // existente (preservando pubkey/endpoint). Pos-2.36.0
  // item 1: updater allowDowngrades desligado EXPLICITO no
  // conf migrado (automatico nunca rebaixa).
  if (j.plugins.updater) {
    j.plugins.updater.requireSignedVersion = true;
    j.plugins.updater.allowDowngrades = false;
    // Item 26 (2.38.0): endpoint repetido sai na migracao
    // (o validador recusa duplicado em tag manual).
    if (Array.isArray(j.plugins.updater.endpoints)) {
      j.plugins.updater.endpoints =
        [...new Set(j.plugins.updater.endpoints)];
    }
  }
  const win = j.bundle.windows || {};
  for (const chave of Object.keys(win)) {
    if (!TAURI_CHAVES.bundleWindows.includes(chave)) {
      delete win[chave];
    }
  }
  // Pinado (item 5): modo divergente (offlineInstaller com
  // caminho, downloadBootstrapper) nao e preservado.
  win.webviewInstallMode = { type: "embedBootstrapper", silent: true };
  // Pos-2.36.0 itens 1/25: downgrade MANUAL liberado
  // (recuperacao instalando setup anterior por cima) e piso
  // de WebView2; o automatico segue barrado no updater.
  win.allowDowngrades = true;
  win.minimumWebview2Version = MINIMUM_WEBVIEW2_VERSION;
  // Item 26 (2.38.0): languages forcado p/ ["PortugueseBR"]
  // (lista divergente nao sobrevive; ver validarSegurancaTauri).
  win.nsis = {
    installMode: "currentUser",
    languages: ["PortugueseBR"],
    installerHooks: "installer-hooks.nsh",
  };
  j.bundle.windows = win;
  if (pubAntes && j.plugins?.updater?.pubkey !== pubAntes) {
    throw new Error("A chave do updater mudaria na migracao; parei sem alterar nada.");
  }
  return j;
}

// Conf migrado conferido ANTES de gravar (pos-2.36.0
// item 10): reparar/preparar gravavam o resultado da
// migracao sem validar nada — pubkey/endpoint quebrados ou
// campo inseguro que a migracao nao forcou saiam com "ok" e
// so quebravam no CI/publicacao, longe da causa. Regra:
// estrutura+seguranca+capabilities sempre; pubkey/endpoint
// de verdade validados por inteiro; placeholder dos DOIS
// lados e o conf de desenvolvimento (compilar local avisa) e
// passa so na estrutura/seguranca; placeholder de UM lado so
// e conf meio-preparado e barra aqui, sem gravar.
function validarConfMigrado(j) {
  validarEstruturaTauri(j);
  validarSegurancaTauri(j);
  validarCapabilities(true);
  const up = j.plugins.updater;
  const ehPlaceholder = (v) => /__[A-Z_]+__/.test(v || "");
  const pubPlaceholder = ehPlaceholder(up.pubkey);
  const endpointPlaceholder = up.endpoints.some(ehPlaceholder);
  if (pubPlaceholder && endpointPlaceholder) return;
  if (pubPlaceholder !== endpointPlaceholder) {
    throw new Error(
      "tauri.conf.json meio-preparado: " +
      (pubPlaceholder
        ? "endpoint real com chave publica ainda em placeholder"
        : "chave publica real com endpoint ainda em placeholder") +
      ". Rode o PREPARAR-GITHUB.bat; nada foi gravado.");
  }
  validarUpdaterConf(j, undefined, { permitirObsoleta: true });
}

function versaoToml(texto, rel, versao) {
  if (!/^version\s*=\s*"[0-9.]+"/m.test(texto)) throw new Error(`Padrao de versao nao encontrado em ${rel}`);
  return texto.replace(/^version\s*=\s*"[0-9.]+"/m, `version = "${versao}"`);
}
function versaoLock(texto, rel, nome, versao) {
  const re = new RegExp(`(name = "${nome}"\\r?\\nversion = ")[0-9.]+(")`);
  if (!re.test(texto)) throw new Error(`Padrao de versao nao encontrado em ${rel}`);
  return texto.replace(re, `$1${versao}$2`);
}

function preparar(modo, versao) {
  const mudancas = new Map();
  const tauri = tauriMigrado();
  // Item 10: reparar tambem valida o migrado antes de
  // qualquer gravacao (antes so o modo versao validava, e
  // o reparar dizia ok com conf quebrado).
  validarConfMigrado(tauri);
  if (modo === "versao") {
    if (!/^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/.test(versao)) throw new Error(`Versao invalida: ${versao}`);
    // Item 22 (2.38.0): novidades da versao exigidas JA no
    // preparar (antes de gravar qualquer arquivo), nao so no
    // latest-json do CI depois de compilar/assinar.
    novidadesDaVersao(versao, true);
    // Modo versao e passo de publicacao: placeholder nao
    // passa aqui (so o reparar local tolera os dois lados).
    validarUpdaterConf(tauri, undefined, { permitirObsoleta: true });
    tauri.version = versao;
    const pkg = parseJson(ler("desktop/package.json"), "desktop/package.json");
    pkg.version = versao;
    mudancas.set("desktop/package.json", JSON.stringify(pkg, null, 2) + "\n");
    // Lockfile obrigatorio (12): ausente, a publicacao commitava
    // sem ele e o npm ci do CI quebrava longe da causa. Nada e
    // gravado se faltar (preparar so monta o mapa).
    if (!fs.existsSync(path.join(raiz, "desktop/package-lock.json"))) {
      throw new Error("desktop/package-lock.json nao encontrado; " +
        "restaure o arquivo do pacote antes de publicar.");
    }
    {
      const lock = parseJson(ler("desktop/package-lock.json"), "desktop/package-lock.json");
      // Estrutura do lock conferida AQUI (pos-2.34.1 item 31):
      // sem packages[""] (lock v1/corrompido/editado na mao) a
      // versao da raiz nao era gravada e a divergencia so
      // aparecia tarde (versoesCompletas/npm ci no CI, longe da
      // causa). Fail-closed com instrucao, nada gravado.
      const raizLock = lock.packages && lock.packages[""];
      if (!raizLock || typeof raizLock !== "object" ||
          !(lock.lockfileVersion >= 2)) {
        throw new Error(
          "desktop/package-lock.json sem packages[\"\"] " +
          "(lockfileVersion " + (lock.lockfileVersion ?? "?") +
          "): lock velho/corrompido nao publica. Regenere com " +
          "npm install --package-lock-only na pasta desktop/ " +
          "(Node 20+) e rode de novo; nada foi gravado.");
      }
      if (raizLock.name && pkg.name && raizLock.name !== pkg.name) {
        throw new Error(
          `desktop/package-lock.json e de outro pacote ` +
          `(${raizLock.name} != ${pkg.name}); nada foi gravado.`);
      }
      lock.version = versao;
      raizLock.version = versao;
      mudancas.set("desktop/package-lock.json", JSON.stringify(lock, null, 2) + "\n");
    }
    mudancas.set("Cargo.toml", versaoToml(ler("Cargo.toml"), "Cargo.toml", versao));
    mudancas.set("desktop/src-tauri/Cargo.toml",
      versaoToml(ler("desktop/src-tauri/Cargo.toml"), "desktop/src-tauri/Cargo.toml", versao));
    mudancas.set("Cargo.lock", versaoLock(ler("Cargo.lock"), "Cargo.lock", "fst", versao));
    mudancas.set("desktop/src-tauri/Cargo.lock",
      versaoLock(ler("desktop/src-tauri/Cargo.lock"), "desktop/src-tauri/Cargo.lock", "fst-desktop", versao));
  }
  mudancas.set(TAURI, JSON.stringify(tauri, null, 2) + "\n");
  // Remocao da capability obsoleta agenda junto (null = apagar
  // no gravar, com restauracao em erro): o commit da versao
  // leva a remocao e o CI nunca ve o arquivo.
  agendarRemocaoObsoleta(mudancas);
  for (const [rel, conteudo] of mudancas) {
    if (conteudo !== null && rel.endsWith(".json")) {
      parseJson(conteudo, rel);
    }
  }
  return mudancas;
}

// Temporario IMPREVISIVEL (50) + fsync + rename; falha restaura.
// Reparo do tauri.conf guarda copia .bak-fst (fora da allowlist).
// Escrita atomica de um arquivo (temporario imprevisivel +
// fsync + rename + fsync do diretorio onde existe).
function gravarAtomico(p, conteudo) {
  const tmp = p + ".tmp-fst-" + crypto.randomBytes(8).toString("hex");
  try {
    const fd = fs.openSync(tmp, "wx");
    try {
      fs.writeSync(fd, conteudo, null, "utf8");
      fs.fsyncSync(fd);
    } finally { fs.closeSync(fd); }
    fs.renameSync(tmp, p);
  } catch (e) {
    try { fs.unlinkSync(tmp); } catch { /* ja saiu */ }
    throw e;
  }
  try {
    const dfd = fs.openSync(path.dirname(p), "r");
    try { fs.fsyncSync(dfd); } finally { fs.closeSync(dfd); }
  } catch { /* fsync de diretorio nao existe no Windows */ }
}
function gravar(mudancas, { backupTauri = false } = {}) {
  const originais = new Map();
  const gravados = [];
  try {
    for (const [rel, conteudo] of mudancas) {
      const p = path.join(raiz, rel);
      const atual = fs.existsSync(p) ? fs.readFileSync(p, "utf8") : null;
      originais.set(rel, atual);
      if (conteudo === null) {
        // Remocao agendada (capability obsoleta): apaga e entra
        // nos gravados p/ restauracao atomica em erro.
        if (atual !== null) {
          fs.unlinkSync(p);
          gravados.push(rel);
        }
        continue;
      }
      if (atual === conteudo) continue;
      if (backupTauri && rel === TAURI && atual !== null) {
        gravarAtomico(p + ".bak-fst", atual);
      }
      if (rel.endsWith(".json")) parseJson(conteudo, rel);
      gravarAtomico(p, conteudo);
      gravados.push(rel);
    }
  } catch (e) {
    // Restauracao ATOMICA (pos-2.29.0 item 28): writeFileSync
    // direto truncava o arquivo e uma queda no meio da
    // restauracao deixava o original pela metade — justo no
    // caminho de erro. Mesmo temporario+rename da gravacao;
    // falha de restauracao e REPORTADA junto, nao engolida.
    const falhasRestauracao = [];
    for (const rel of gravados) {
      const p = path.join(raiz, rel);
      try {
        if (originais.get(rel) === null) fs.unlinkSync(p);
        else gravarAtomico(p, originais.get(rel));
      } catch (e2) {
        falhasRestauracao.push(`${rel} (${e2.message})`);
      }
    }
    if (falhasRestauracao.length) {
      throw new Error(
        `${e.message} ATENCAO: nao consegui restaurar ` +
        `${falhasRestauracao.join(", ")} — confira esses ` +
        "arquivos na mao (o .bak-fst guarda o tauri.conf).");
    }
    throw e;
  }
  return gravados;
}

// Git (guardas + publicar retomavel, itens 7/49)
// Ambiente Git herdado neutralizado (pos-2.29.0 item 28):
// GIT_DIR/GIT_WORK_TREE/GIT_INDEX_FILE/GIT_OBJECT_DIRECTORY e
// cia. no ambiente apontavam TODOS os comandos daqui p/ outro
// repositorio/indice/objetos — guardas varriam uma arvore e o
// push enviava outra. GIT_CONFIG_* injetava config (hook,
// credential helper, insteadOf) sem passar pelo arquivo.
// GIT_SSH_COMMAND/GIT_ASKPASS/GIT_EXTERNAL_DIFF/GIT_PAGER
// executavam programa herdado. Tudo fora; identidade e
// credential helper continuam vindo da config normal do
// usuario (arquivo), que e o caminho legitimo.
const GIT_ENV_FORA = [
  "GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE",
  "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES",
  "GIT_COMMON_DIR", "GIT_NAMESPACE", "GIT_PREFIX",
  "GIT_CEILING_DIRECTORIES", "GIT_DISCOVERY_ACROSS_FILESYSTEM",
  "GIT_CONFIG", "GIT_CONFIG_GLOBAL", "GIT_CONFIG_SYSTEM",
  "GIT_CONFIG_COUNT", "GIT_SSH", "GIT_SSH_COMMAND",
  "GIT_ASKPASS", "SSH_ASKPASS", "GIT_EXTERNAL_DIFF",
  "GIT_PAGER", "PAGER", "GIT_EDITOR", "GIT_SEQUENCE_EDITOR",
  "GIT_MERGE_AUTOEDIT", "GIT_AUTHOR_DATE", "GIT_COMMITTER_DATE",
  // Restante (item 22): proxy que executa programa, identidade
  // herdada (autor/committer fora da config), ssh/ssl/trace.
  "GIT_PROXY_COMMAND", "GIT_SSH_VARIANT", "GIT_CONFIG_PARAMETERS",
  "GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL",
  "GIT_COMMITTER_NAME", "GIT_COMMITTER_EMAIL",
  "GIT_SSL_NO_VERIFY", "GIT_SSL_CERT", "GIT_SSL_KEY",
  "GIT_SSL_CAINFO", "GIT_EXEC_PATH", "GIT_TEMPLATE_DIR",
  "GIT_TRACE", "GIT_TRACE_PACKET", "GIT_TRACE_CURL",
  "GIT_CURL_VERBOSE",
];
function ambienteGit() {
  const env = { ...process.env };
  for (const chave of Object.keys(env)) {
    if (GIT_ENV_FORA.includes(chave) ||
        /^GIT_CONFIG_(KEY|VALUE)_\d+$/.test(chave)) {
      delete env[chave];
    }
  }
  return { ...env, ...GIT_ENV,
    GIT_EDITOR: "true", GIT_SEQUENCE_EDITOR: "true" };
}
const GIT_ENV = {
  GIT_TERMINAL_PROMPT: "0",
  // Rede travada aborta (30): sem isto ls-remote/fetch/push
  // penduravam p/ sempre numa conexao morta sem RST.
  GIT_HTTP_LOW_SPEED_LIMIT: "1",
  GIT_HTTP_LOW_SPEED_TIME: "20",
};
function git(args, { permitirFalha = false } = {}) {
  try {
    return execFileSync("git", args, {
      cwd: raiz, encoding: "utf8", timeout: 10 * 60 * 1000,
      // ls-files/status de arvore grande nao estoura o teto padrao
      // de 1 MB do execFileSync (item 25).
      maxBuffer: 64 * 1024 * 1024,
      env: ambienteGit(),
      stdio: ["ignore", "pipe", "pipe"],
    });
  } catch (e) {
    if (permitirFalha) return null;
    const detalhe = mascararUrl(
      String(e.stderr || e.stdout || e.message || ""))
      .trim().split("\n").slice(-3).join(" ");
    throw new Error(`git ${args[0]} falhou: ${detalhe}`);
  }
}
function gitBuffer(args) {
  try {
    return execFileSync("git", args, {
      cwd: raiz, env: ambienteGit(),
      timeout: 10 * 60 * 1000,
      stdio: ["ignore", "pipe", "pipe"], maxBuffer: 64 * 1024 * 1024,
    });
  } catch { return null; }
}
function gitOk(args) {
  try {
    execFileSync("git", args, {
      cwd: raiz, env: ambienteGit(),
      timeout: 10 * 60 * 1000,
      stdio: "ignore",
    });
    return true;
  } catch { return false; }
}
function listaZ(saida) {
  // SEM trim (item 40): caminho com espaco na borda (" arquivo.txt")
  // virava outro caminho e o blob staged escapava da varredura.
  return (saida || "").split("\0").filter((s) => s.length > 0);
}
function arquivosCandidatos() {
  // Um processo so: --cached --others lista rastreados + soltos
  // (conferido; o Set tira qualquer duplicado).
  return [...new Set(listaZ(git(
    ["ls-files", "--cached", "--others", "--exclude-standard", "-z"])))];
}
// Teto de tamanho de arquivo publicavel (item 25): o maior hoje
// tem ~1,2 MB. Acima disto e binario/backup disfarcado — e a
// varredura de conteudo nao pode pular blob grande em silencio
// (gitBuffer devolve null acima de 64 MB e o segredo passava).
const TETO_PUBLICAVEL_BYTES = 16 * 1024 * 1024;
// Cache por conteudo (item 40): adicionar-publicaveis roda as
// guardas duas vezes (antes/depois do add) e o mesmo blob aparece
// na arvore de trabalho, no indice e em varios commits — varrer
// uma vez por conteudo (hash + classe do arquivo), nao por vez.
const CACHE_SUSPEITO = new Map();
function classeSuspeito(rel) {
  return /\.(png|ico|wasm)$/i.test(rel) ? "bin"
    : /^testes-[a-z0-9-]+\.mjs$/.test(rel) ? "teste"
    : /\.(bat|cmd)$/i.test(rel) ? "bat"
    : /\.ps1$/i.test(rel) ? "ps1" : "geral";
}
function suspeitoCacheado(rel, buf) {
  const chave = classeSuspeito(rel) + ":" +
    crypto.createHash("sha256").update(buf).digest("hex");
  if (!CACHE_SUSPEITO.has(chave)) {
    CACHE_SUSPEITO.set(chave, conteudoSuspeito(rel, buf));
  }
  return CACHE_SUSPEITO.get(chave);
}
// Cache por OID (guardas mais rapidas sem enfraquecer): blob e
// commit sao imutaveis pelo oid, entao o resultado da varredura
// daquele oid+classe e a arvore daquele commit nao mudam entre
// as chamadas de guardas() do mesmo processo (adicionar roda 2x).
// Antes cada chamada relia cada blob com um cat-file proprio so
// p/ re-hashear o mesmo conteudo. Arquivo da arvore de trabalho
// continua lido e hasheado sempre (ele pode mudar sem mudar oid).
const CACHE_OID_SUSPEITO = new Map();
const CACHE_ARVORE_COMMIT = new Map();
function suspeitoBlobOid(rel, oid, tamanho) {
  const chave = classeSuspeito(rel) + ":" + oid;
  if (CACHE_OID_SUSPEITO.has(chave)) return CACHE_OID_SUSPEITO.get(chave);
  const blob = gitBuffer(["cat-file", "-p", oid]);
  if (blob === null && tamanho > 0) return undefined; // nao leu
  const motivo = blob ? suspeitoCacheado(rel, blob) : null;
  CACHE_OID_SUSPEITO.set(chave, motivo);
  return motivo;
}
// Tamanhos de varios blobs num processo so (item 40: era um
// cat-file por arquivo staged e por blob de cada commit).
function tamanhosBlobs(oids) {
  const mapa = new Map();
  const unicos = [...new Set(oids.filter(Boolean))];
  if (!unicos.length) return mapa;
  try {
    const saida = execFileSync("git",
      ["cat-file", "--batch-check=%(objectname) %(objectsize)"],
      { cwd: raiz, encoding: "utf8", input: unicos.join("\n") + "\n",
        env: ambienteGit(),
        // Timeout (pos-2.34.1 item 31): era o unico git sem
        // teto — cat-file travado (repo/objeto pendurado)
        // pendurava a publicacao p/ sempre. Batch local de
        // tamanhos responde em segundos; 60s e folga larga.
        timeout: 60 * 1000,
        stdio: ["pipe", "pipe", "pipe"], maxBuffer: 64 * 1024 * 1024 });
    for (const linha of saida.split("\n")) {
      const [oid, tamanho] = linha.trim().split(/\s+/);
      if (oid && /^\d+$/.test(tamanho || "")) {
        mapa.set(oid, Number(tamanho));
      }
    }
  } catch { /* sem tamanho: a leitura do blob decide */ }
  return mapa;
}
// Arquivos obrigatorios da arvore final (pos-2.29.0 item 28):
// apagar src/main.rs/web/app.js/capability e publicar passava
// nas guardas (allowlist so barra o que SOBRA, nao o que
// FALTA) e a release saia quebrada. Faltando qualquer um,
// nao publica.
const ARQUIVOS_OBRIGATORIOS = [
  "src/main.rs", "Cargo.toml", "Cargo.lock", "Dockerfile",
  "docker-compose.yml", "Caddyfile", "README.md",
  ".github/workflows/publicar-app.yml",
  "web/index.html", "web/app.js", "web/sw.js",
  "desktop/package.json", "desktop/package-lock.json",
  "desktop/src/index.html", "desktop/src/main.js",
  "desktop/src-tauri/Cargo.toml", "desktop/src-tauri/Cargo.lock",
  "desktop/src-tauri/src/main.rs", "desktop/src-tauri/build.rs",
  "desktop/src-tauri/tauri.conf.json",
  "desktop/src-tauri/installer-hooks.nsh",
  "desktop/src-tauri/capabilities/default.json",
  "INICIAR.bat", "INICIAR-COM-LINK.bat", "iniciar.sh",
  "iniciar-com-link.sh", "instalar-na-nuvem.sh",
  "PUBLICAR-VERSAO.mjs", "PUBLICAR-LINK.ps1", "acha-tailscale.ps1",
  "link-atual.txt",
  // Item 19: .bat principais, .gitattributes e icones tambem
  // sao obrigatorios (apagar e publicar saia quebrado/sem icone).
  "PREPARAR-GITHUB.bat", "PUBLICAR-ATUALIZACAO.bat",
  "PUBLICAR-VERSAO.ps1", "desktop/COMPILAR-APP.bat",
  ".gitattributes", ".gitignore",
  "desktop/src-tauri/icons/32x32.png",
  "desktop/src-tauri/icons/128x128.png",
  "desktop/src-tauri/icons/128x128@2x.png",
  "desktop/src-tauri/icons/icon.ico",
  "desktop/src-tauri/icons/icon.png",
  "desktop/src/logo.png", "desktop/src/style.css",
  "web/manifest.webmanifest", "web/logo.png",
  "web/apple-touch-icon.png", "web/icon-192.png",
  "web/icon-512.png", "web/icon-maskable-512.png",
  "web/style.css",
  // Item 6: resto da allowlist que faltava — apagar qualquer
  // um e publicar passava (toolchain/nvmrc mudando o build,
  // .dockerignore deixando segredo entrar na imagem, testes
  // sumindo do CI, rnnoise quebrando a supressao de ruido).
  // Conferido contra PUBLICAVEIS_EXATOS/PADROES: todo arquivo
  // publicavel existente esta aqui.
  "rust-toolchain.toml", ".dockerignore", ".nvmrc",
  ".github/dependabot.yml", ".github/scripts/smoke-instalador.ps1",
  ".github/scripts/smoke-updater-e2e.ps1", "NOVIDADES.md",
  "desktop/.gitignore",
  "desktop/README.md", "testes-logica.mjs", "conferir-ci-local.mjs",
  "testes-integracao.mjs", "web/rnnoise-worklet.js",
  "web/rnnoise.wasm", "web/rnnoise-LICENSE.txt",
];
function guardas(opcoes = {}) {
  const problemas = [];
  for (const rel of ARQUIVOS_OBRIGATORIOS) {
    if (!fs.existsSync(path.join(raiz, rel))) {
      problemas.push(`${rel} (arquivo obrigatorio faltando na ` +
        "arvore; restaure do pacote antes de publicar)");
    }
  }
  const candidatos = arquivosCandidatos();
  for (const rel of candidatos) {
    const p = path.join(raiz, rel);
    // Symlink nao publica (item 41): o git grava o ALVO como
    // conteudo e a varredura lia o arquivo apontado — link p/
    // fora da pasta (chave, config) escapava da conferencia do
    // que realmente vai no commit. Submodule (gitlink) idem:
    // conferido pelo modo no indice/arvore, abaixo.
    let ehLink = false;
    try { ehLink = fs.lstatSync(p).isSymbolicLink(); } catch { /* nao existe */ }
    if (ehLink) {
      problemas.push(`${rel} (link simbolico nao publica: ` +
        "troque pelo arquivo de verdade ou tire do git/pasta)");
      continue;
    }
    const existe = fs.existsSync(p) && fs.statSync(p).isFile();
    if (ignorado(rel)) {
      // Item 1: LEIA-ME/LIMPAR rastreado nao publica e nao trava —
      // MAS o conteudo e varrido: segredo colado num LEIA-ME ja
      // commitado escapava de todas as guardas e ia p/ o historico
      // publico no push (a remocao do indice nao apaga o passado).
      if (existe) {
        if (fs.statSync(p).size > TETO_PUBLICAVEL_BYTES) {
          problemas.push(`${rel} (arquivo ignorado gigante rastreado)`);
        } else {
          const motivo = suspeitoCacheado(rel, fs.readFileSync(p));
          if (motivo) {
            problemas.push(`${rel} (arquivo ignorado com ${motivo}: ` +
              "tire o segredo e considere-o vazado se ja foi enviado)");
          }
        }
      }
      continue;
    }
    if (!publicavel(rel)) {
      problemas.push(`${rel} (fora da allowlist de publicaveis: ` +
        "se for arquivo novo legitimo do projeto, adicione o nome " +
        "exato em PUBLICAVEIS_EXATOS no PUBLICAR-VERSAO.mjs depois " +
        "de revisar o conteudo; se nao for, tire da pasta/git)");
      continue;
    }
    if (existe) {
      if (fs.statSync(p).size > TETO_PUBLICAVEL_BYTES) {
        problemas.push(`${rel} (maior que 16 MB: nao e arquivo do ` +
          "projeto; binario/backup nao publica)");
        continue;
      }
      const motivo = suspeitoCacheado(rel, fs.readFileSync(p));
      if (motivo) problemas.push(`${rel} (${motivo})`);
    }
  }
  // Staged pelo indice (oid direto, sem ":caminho" que quebrava
  // com espaco na borda — item 40) e tamanho em lote.
  const staged = listaZ(git(["diff", "--cached", "--name-only", "-z"]));
  const indice = new Map();
  for (const entrada of listaZ(git(["ls-files", "--stage", "-z"]))) {
    const tab = entrada.indexOf("\t");
    if (tab < 0) continue;
    const meta = entrada.slice(0, tab).trim().split(/\s+/);
    if (meta[1]) indice.set(entrada.slice(tab + 1),
      { modo: meta[0], oid: meta[1] });
  }
  // Bit executavel dos .sh no indice (pos-2.34.1 item 32):
  // clone no Linux/Mac com .sh 100644 quebra o ./iniciar.sh
  // (permissao negada) e ninguem conferia o modo — no Windows
  // ele nem aparece. O repositorio atual esta 100644, entao
  // barrar aqui travaria a publicacao pedindo comando manual:
  // o adicionarPublicaveis corrige o modo no indice sozinho e
  // so a conferencia FINAL (exigirModoSh) barra se nao corrigiu.
  for (const [rel, entrada] of indice) {
    if (opcoes.exigirModoSh && /\.sh$/i.test(rel) &&
        entrada.modo !== "100755") {
      problemas.push(
        `${rel} (modo ${entrada.modo} no indice, esperado ` +
        "100755: rode git update-index --chmod=+x " + rel +
        " e publique de novo; sem isso o clone no Linux/Mac " +
        "nao executa o script)");
    }
  }
  const tamanhosStaged = tamanhosBlobs(
    staged.map((rel) => indice.get(rel)?.oid));
  for (const rel of staged) {
    if (!ignorado(rel) && !publicavel(rel)) {
      problemas.push(`${rel} staged (fora da allowlist)`);
      continue;
    }
    const entradaIndice = indice.get(rel);
    // Symlink (120000) e submodule/gitlink (160000) staged nao
    // publicam (item 41): o blob e o alvo/commit alheio, nao o
    // conteudo varrido.
    if (entradaIndice &&
        (entradaIndice.modo === "120000" ||
         entradaIndice.modo === "160000")) {
      problemas.push(`${rel} staged (link simbolico/submodule ` +
        "nao publica; troque pelo arquivo de verdade)");
      continue;
    }
    const oid = entradaIndice?.oid;
    // Tamanho antes de ler o blob (item 25): blob >64 MB fazia o
    // gitBuffer devolver null e a varredura pulava em silencio.
    const tamanho = oid ? tamanhosStaged.get(oid) : undefined;
    if (tamanho !== undefined && tamanho > TETO_PUBLICAVEL_BYTES) {
      problemas.push(`${rel} staged (maior que 16 MB; nao publica)`);
      continue;
    }
    // Deletado staged nao tem blob no indice: nao e problema.
    if (oid) {
      const motivo = suspeitoBlobOid(rel, oid,
        tamanho === undefined ? 1 : tamanho);
      if (motivo === undefined) {
        problemas.push(`${rel} staged (nao consegui ler p/ varrer; nao publica)`);
      } else if (motivo) {
        problemas.push(`${rel} staged (${motivo})`);
      }
    }
  }
  if (gitOk(["rev-parse", "--verify", "-q", "HEAD"])) {
    // Item 3: varre CADA commit que o push envia, nao so o diff
    // liquido origin..HEAD — segredo que entrou num commit e saiu
    // no seguinte some do diff, mas continua no historico.
    // Item 11: sem origin/main (primeiro push do PREPARAR), o
    // historico INTEIRO vai junto — varre todos os commits do
    // HEAD, nao nenhum (antes a guarda pulava justo no primeiro
    // envio, com o historico que ja existia na pasta).
    const temOrigin = gitOk(
      ["rev-parse", "--verify", "-q", "origin/main"]);
    const faixa = temOrigin ? "origin/main..HEAD" : "HEAD";
    const commits = (git(["rev-list", faixa],
      { permitirFalha: true }) || "")
      .split("\n").map((c) => c.trim()).filter(Boolean);
    // Mensagens em lote (item 40: era um git log por commit).
    if (commits.length) {
      // Autor/committer tambem varridos (item 28): segredo
      // colado no nome/e-mail do autor ia p/ o historico
      // publico sem passar pela varredura da mensagem.
      const log = gitBuffer(["log",
        "--format=%H%x1f%an <%ae> %cn <%ce>%n%B%x1e", faixa]);
      if (!log) {
        // Buffer estourado/erro nao pula a varredura (item 41):
        // mensagem de commit sem conferir nao publica.
        problemas.push("mensagens dos commits (nao consegui ler " +
          "p/ varrer; nao publica)");
      } else {
        for (const registro of log.toString("utf8").split("\x1e")) {
          const sep = registro.indexOf("\x1f");
          if (sep < 0) continue;
          const commit = registro.slice(0, sep).trim();
          const motivo = suspeitoCacheado("commit",
            Buffer.from(registro.slice(sep + 1), "utf8"));
          if (motivo && commit) {
            problemas.push(
              `commit ${commit.slice(0, 8)} (mensagem: ${motivo})`);
          }
        }
      }
    }
    // Tags locais (item 28): mensagem/tagger de tag anotada
    // tambem vai p/ o GitHub no push e nao era varrida.
    const tags = gitBuffer(["for-each-ref", "refs/tags",
      "--format=%(refname:short)%x1f%(taggername) <%(taggeremail)>%n%(contents)%x1e"]);
    if (!tags) {
      // Fail-closed (item 22): for-each-ref falhou nao e "sem
      // tag" — mensagem/tagger sem conferir nao publica.
      problemas.push("tags locais (nao consegui ler p/ varrer; " +
        "nao publica)");
    } else {
      for (const registro of tags.toString("utf8").split("\x1e")) {
        const sep = registro.indexOf("\x1f");
        if (sep < 0) continue;
        const nomeTag = registro.slice(0, sep).trim();
        const motivo = suspeitoCacheado("commit",
          Buffer.from(registro.slice(sep + 1), "utf8"));
        if (motivo && nomeTag) {
          problemas.push(`tag ${nomeTag} (mensagem/tagger: ${motivo})`);
        }
      }
    }
    const blobsVistos = new Set();
    for (const commit of commits) {
      // ls-tree -l ja traz o tamanho (item 40): nada de cat-file
      // por blob/commit. Formato: "<modo> <tipo> <oid> <tam>\t<rel>".
      // Arvore cacheada pelo oid do commit (imutavel) entre as
      // chamadas de guardas() deste processo.
      if (!CACHE_ARVORE_COMMIT.has(commit)) {
        CACHE_ARVORE_COMMIT.set(commit,
          gitBuffer(["ls-tree", "-r", "-l", "-z", commit]));
      }
      const arvore = CACHE_ARVORE_COMMIT.get(commit);
      if (!arvore) {
        problemas.push(`commit ${commit.slice(0, 8)} (arvore nao ` +
          "lida p/ varrer — buffer/erro; nao publica)");
        continue;
      }
      for (const entrada of arvore.toString("utf8").split("\0").filter(Boolean)) {
        const tab = entrada.indexOf("\t");
        if (tab < 0) continue;
        const meta = entrada.slice(0, tab).trim().split(/\s+/);
        const oid = meta[2];
        // rel ANTES do ramo symlink/gitlink (item 6): usar rel na
        // mensagem antes do const era TDZ — a guarda morria com
        // ReferenceError sem dizer arquivo/commit, em vez de barrar
        // o link com a mensagem certa.
        const rel = entrada.slice(tab + 1);
        if (meta[0] === "120000" || meta[0] === "160000") {
          problemas.push(
            `${rel} em commit ${commit.slice(0, 8)} (link ` +
            "simbolico/submodule nao publica)");
          continue;
        }
        const tamanho = /^\d+$/.test(meta[3] || "")
          ? Number(meta[3]) : NaN;
        if (!ignorado(rel) && !publicavel(rel)) {
          problemas.push(
            `${rel} em commit ${commit.slice(0, 8)} (fora da allowlist)`);
          continue;
        }
        if (Number.isFinite(tamanho) &&
            tamanho > TETO_PUBLICAVEL_BYTES) {
          problemas.push(
            `${rel} em commit ${commit.slice(0, 8)} (maior que 16 MB)`);
          continue;
        }
        // Visto por oid+classe: mesmo blob como .bat e como geral
        // tem regras diferentes; pular pela segunda classe furava.
        const visto = oid ? classeSuspeito(rel) + ":" + oid : "";
        if (!oid || blobsVistos.has(visto)) continue;
        blobsVistos.add(visto);
        const motivo = suspeitoBlobOid(rel, oid,
          Number.isFinite(tamanho) ? tamanho : 1);
        if (motivo === undefined) {
          problemas.push(
            `${rel} em commit ${commit.slice(0, 8)} (nao consegui ler p/ varrer)`);
        } else if (motivo) {
          problemas.push(
            `${rel} em commit ${commit.slice(0, 8)} (${motivo})`);
        }
      }
    }
  }
  if (problemas.length) {
    throw new Error(
      "Arquivo perigoso seria publicado:\n  " +
      [...new Set(problemas)].join("\n  ") +
      "\nTire do git/pasta (ou, se for arquivo novo legitimo, adicione " +
      "na allowlist do PUBLICAR-VERSAO.mjs revisando o conteudo).");
  }
  return candidatos;
}
function adicionarPublicaveis() {
  const candidatos = guardas();
  // Ignorados nunca entram: se um dia foram rastreados, saem do
  // indice (arquivo continua no disco) e a remocao vai no commit.
  const ignorados = candidatos.filter((rel) => ignorado(rel));
  if (ignorados.length) {
    git(["rm", "-r", "--cached", "-q", "--ignore-unmatch", "--",
      ...ignorados], { permitirFalha: true });
  }
  const publicaveis = candidatos.filter((rel) => publicavel(rel));
  const existentes = publicaveis.filter((rel) =>
    fs.existsSync(path.join(raiz, rel)));
  if (existentes.length) git(["add", "--", ...existentes]);
  const deletados = publicaveis.filter((rel) =>
    !fs.existsSync(path.join(raiz, rel)));
  if (deletados.length) git(["add", "-u", "--", ...deletados]);
  // Modo executavel dos .sh corrigido no indice (item 32): no
  // Windows o bit nao existe no disco, o git add grava 100644;
  // update-index --chmod=+x grava 100755 no commit sem o Rafael
  // rodar comando nenhum.
  const scriptsSh = existentes.filter((rel) => /\.sh$/i.test(rel));
  if (scriptsSh.length) {
    git(["update-index", "--chmod=+x", "--", ...scriptsSh]);
  }
  guardas({ exigirModoSh: true });
}

function compararVersao(a, b) {
  const pa = a.split(".").map(Number), pb = b.split(".").map(Number);
  for (let i = 0; i < 3; i++) if (pa[i] !== pb[i]) return pa[i] - pb[i];
  return 0;
}
function versoesArquivos() {
  const conf = parseJson(ler(TAURI), TAURI);
  const pkg = parseJson(ler("desktop/package.json"), "desktop/package.json");
  const cargo = (ler("Cargo.toml").match(/^version = "(.+)"/m) || [])[1];
  const cargoApp = (ler("desktop/src-tauri/Cargo.toml")
    .match(/^version = "(.+)"/m) || [])[1];
  // Lockfiles tambem (12): retomada apos queda no meio do gravar
  // pode ter conf/package/Cargo na versao nova e lock velho.
  const versaoLockArquivo = (rel, nome) =>
    (ler(rel).match(new RegExp(
      `name = "${nome}"\\r?\\nversion = "(.+?)"`)) || [])[1];
  let pkgLock, pkgLockRaiz;
  if (fs.existsSync(path.join(raiz, "desktop/package-lock.json"))) {
    const lock = parseJson(ler("desktop/package-lock.json"),
      "desktop/package-lock.json");
    pkgLock = lock.version;
    pkgLockRaiz = lock.packages && lock.packages[""]
      ? lock.packages[""].version : undefined;
  }
  return { conf, atual: conf.version, pkg: pkg.version, cargo, cargoApp,
    pkgLock, pkgLockRaiz,
    cargoLock: versaoLockArquivo("Cargo.lock", "fst"),
    cargoAppLock: versaoLockArquivo(
      "desktop/src-tauri/Cargo.lock", "fst-desktop") };
}
function versoesCompletas(v, versao) {
  return v.atual === versao && v.pkg === versao &&
    v.cargo === versao && v.cargoApp === versao &&
    v.pkgLock === versao && v.pkgLockRaiz === versao &&
    v.cargoLock === versao && v.cargoAppLock === versao;
}
function donoRepoDoRemote(url) {
  const m = /^(?:https:\/\/github\.com\/|git@github\.com:|ssh:\/\/git@github\.com\/)([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+?)(?:\.git)?\/?$/
    .exec((url || "").trim());
  return m ? { dono: m[1], repo: m[2] } : null;
}

// status --porcelain -z (pos-2.29.0 item 28): sem -z, caminho
// com espaco/aspas/acento vinha citado ("...") e rename vinha
// "velho -> novo" — a lista de sujos mentia e o sincronizar
// decidia rebase com base em nome errado. Com -z: XY + espaco
// + caminho cru; rename/copy traz o caminho antigo no campo
// seguinte.
function sujosPorcelain() {
  const campos = listaZ(git(["status", "--porcelain", "-z"]));
  const sujos = [];
  for (let i = 0; i < campos.length; i++) {
    const campo = campos[i];
    if (campo.length < 4) continue;
    const estado = campo.slice(0, 2);
    sujos.push(campo.slice(3));
    if (estado.includes("R") || estado.includes("C")) i++;
  }
  return sujos;
}
function estadoPublicacao(versao) {
  if (!/^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/.test(versao)) {
    throw new Error(`Versao invalida: ${versao}. Use X.Y.Z numerico.`);
  }
  if (!gitOk(["rev-parse", "--git-dir"])) {
    throw new Error("Esta pasta nao e o repositorio git do FST. Rode o PREPARAR-GITHUB.bat.");
  }
  // symbolic-ref le a branch mesmo sem commit (rev-parse devolvia
  // "HEAD" na branch recem-nascida); destacado = vazio, sem fallback.
  const branch = (git(["symbolic-ref", "--short", "-q", "HEAD"],
    { permitirFalha: true }) || "").trim();
  if (branch !== "main") {
    throw new Error(`Branch atual e "${branch || "(destacado, sem branch)"}", nao main. Publicacao so sai da main.`);
  }
  const { conf, atual } = versoesArquivos();
  const destino = validarUpdaterConf(conf, undefined,
    { permitirObsoleta: true });
  // Arquivos de link conferidos AQUI, na publicacao local (item
  // 11): antes so o validar-updater do CI conferia — link
  // apontando p/ outro repo so falhava depois do push, com a
  // tag ja queimada. conferirLinkRepo e declaracao hoisted e
  // ARQUIVOS_LINK_REPO ja esta inicializado quando isto roda.
  conferirLinkRepo(destino.dono, destino.repo);
  const remoteUrl = git(["remote", "get-url", "origin"],
    { permitirFalha: true });
  if (!remoteUrl || !remoteUrl.trim()) {
    throw new Error("Remote origin nao configurado. Rode o PREPARAR-GITHUB.bat.");
  }
  {
    // Sem flag de teste p/ pular esta conferencia (32): bypass
    // no script de producao publicava p/ remote errado.
    // Pushurl tambem (item 31) e TODAS elas (item 7): com varias
    // pushurls o git empurra p/ todas — conferir so a primeira
    // deixava a segunda (errada) receber a release. Fetch idem.
    const urlsDe = (args) => (git(args, { permitirFalha: true }) || "")
      .split("\n").map((u) => u.trim()).filter(Boolean);
    const pushUrls = urlsDe(["remote", "get-url", "--push", "--all", "origin"]);
    if (!pushUrls.length) {
      throw new Error(
        "O origin nao tem URL de PUSH conferivel. Confira com: git remote -v");
    }
    for (const pushUrl of pushUrls) {
      const doPush = donoRepoDoRemote(pushUrl);
      if (!doPush || doPush.dono.toLowerCase() !== destino.dono.toLowerCase() ||
          doPush.repo.toLowerCase() !== destino.repo.toLowerCase()) {
        throw new Error(
          `Uma URL de PUSH do origin (${mascararUrl(pushUrl)}) nao e o repositorio do updater (${destino.dono}/${destino.repo}). Confira com: git remote -v`);
      }
    }
    const fetchUrls = urlsDe(["remote", "get-url", "--all", "origin"]);
    for (const fetchUrl of fetchUrls.length ? fetchUrls : [remoteUrl]) {
      const doRemote = donoRepoDoRemote(fetchUrl);
      if (!doRemote) {
        throw new Error("O remote origin nao e um repositorio do GitHub. Confira com: git remote -v");
      }
      if (doRemote.dono.toLowerCase() !== destino.dono.toLowerCase() ||
          doRemote.repo.toLowerCase() !== destino.repo.toLowerCase()) {
        throw new Error(
          `Remote origin (${doRemote.dono}/${doRemote.repo}) nao e o repositorio do updater (${destino.dono}/${destino.repo}). Rode o PREPARAR-GITHUB.bat com a URL certa.`);
      }
    }
  }
  const rel = compararVersao(versao, atual);
  if (rel < 0) {
    throw new Error(`Versao ${versao} e MENOR que a atual ${atual}. Escolha um numero maior.`);
  }
  const tagRemota = git(["ls-remote", "--tags", "origin",
    `refs/tags/v${versao}`], { permitirFalha: true });
  if (tagRemota === null) {
    throw new Error("Sem contato com o GitHub (ls-remote falhou). Confira internet/login e rode de novo; nada foi alterado.");
  }
  if (tagRemota.trim()) {
    // Push ja chegou: rodar a MESMA versao aqui nao retoma nada
    // (a tag ja existe e nao e recriada). Retomada de release
    // falhada e no Actions; numero maior e p/ codigo novo.
    const alvo = git(["ls-remote", "origin",
      `refs/tags/v${versao}^{}`], { permitirFalha: true }) || "";
    const commitTag = (alvo.trim().split(/\s+/)[0] ||
      tagRemota.trim().split(/\s+/)[0] || "");
    const headLocal = git(["rev-parse", "HEAD"],
      { permitirFalha: true });
    const mesmoCommit = headLocal &&
      commitTag === headLocal.trim();
    throw new Error(
      `A tag v${versao} ja existe NO GITHUB` +
      (mesmoCommit
        ? " neste mesmo commit: o push ja chegou, nao ha o que " +
          "retomar por aqui. "
        : ` apontando p/ outro commit (${commitTag.slice(0, 8)}): ` +
          "essa versao ja foi publicada de outra arvore. ") +
      `Se a compilacao/release da v${versao} falhou, retome no ` +
      "GitHub: aba Actions > Re-run jobs na execucao da tag, ou " +
      `Run workflow (workflow_dispatch) informando a tag v${versao}. ` +
      "Para publicar codigo novo, escolha um numero maior.");
  }
  git(["fetch", "-q", "origin", "main"]);
  const [atras, frente] = git(["rev-list", "--left-right", "--count",
    "origin/main...HEAD"]).trim().split(/\s+/).map(Number);
  const sujos = sujosPorcelain().filter((f) => !ignorado(f));
  return { atual, destino, retomar: rel === 0, atras, frente, sujos };
}

function conferirPublicacao(versao) {
  const e = estadoPublicacao(versao);
  guardas();
  console.log(`Versao atual nos arquivos: ${e.atual}`);
  if (e.retomar) {
    console.log(`Retomando a publicacao da v${versao} (versao ja gravada ` +
      "nos arquivos e a tag ainda NAO existe no GitHub; commit/tag/" +
      "push que faltarem sao completados, sem duplicar).");
    if (!versoesCompletas(versoesArquivos(), versao)) {
      console.log("Arquivos de versao/lockfiles divergentes (queda " +
        "no meio da gravacao anterior): serao regravados na " +
        "publicacao antes do commit.");
    }
    console.log("A migracao de seguranca do tauri.conf.json roda " +
      "tambem na retomada (pubkey real preservada).");
  } else {
    console.log(`Nova versao: ${versao} (maior que a atual).`);
  }
  if (e.atras && e.frente) {
    console.log(`Local divergiu do GitHub (${e.frente} commit(s) seus, ` +
      `${e.atras} do GitHub — ex.: link publicado). Vou rebasear os seus ` +
      "por cima, sem perder nada; conflito para tudo sem alterar.");
  } else if (e.atras) {
    console.log(`Local esta ${e.atras} commit(s) atras do GitHub ` +
      "(ex.: link publicado): vou atualizar (fast-forward) antes.");
  } else if (e.frente) {
    console.log(`${e.frente} commit(s) local(is) nao publicado(s) vao junto.`);
  }
  if (e.sujos.length) {
    console.log(`Alteracoes locais que entrarao no commit: ${e.sujos.join(", ")}`);
  }
  console.log("Guardas ok: so arquivo publicavel, nenhum segredo detectado.");
}

// Sincroniza com origin/main sem perder alteracao local (8/49).
function sincronizarComOrigin() {
  git(["fetch", "-q", "origin", "main"]);
  const [atras, frente] = git(["rev-list", "--left-right", "--count",
    "origin/main...HEAD"]).trim().split(/\s+/).map(Number);
  if (!atras) return;
  const linkLocal = fs.existsSync(path.join(raiz, "link-atual.txt"))
    ? fs.readFileSync(path.join(raiz, "link-atual.txt"), "utf8") : null;
  const sujos = sujosPorcelain()
    .filter((f) => f !== "link-atual.txt" && !ignorado(f));
  if (frente && sujos.length) {
    throw new Error(
      "Local divergiu do GitHub e ha alteracao nao commitada (" +
      sujos.join(", ") + "). Commite ou guarde (git stash) e rode de " +
      "novo — nao vou rebasear por cima de trabalho solto. Nada foi perdido.");
  }
  if (linkLocal !== null) git(["checkout", "--", "link-atual.txt"],
    { permitirFalha: true });
  try {
    if (!frente) {
      git(["merge", "--ff-only", "-q", "origin/main"]);
    } else {
      try {
        git(["rebase", "-q", "origin/main"]);
      } catch {
        git(["rebase", "--abort"], { permitirFalha: true });
        throw new Error(
          "Rebase sobre o GitHub deu conflito; desfiz o rebase e nada " +
          "foi perdido. Resolva na mao (git pull --rebase) e publique de novo.");
      }
    }
  } finally {
    if (linkLocal !== null) {
      fs.writeFileSync(path.join(raiz, "link-atual.txt"), linkLocal, "utf8");
    }
  }
  // Re-guarda depois do ff/rebase (item 41): commit reescrito
  // pelo rebase e arvore nova — varre de novo antes de qualquer
  // push que venha depois desta sincronizacao.
  guardas();
}

// Conferencia do HEAD que vai ser empurrado (extraida p/ o
// retry pos-rebase reusar, pos-2.34.1 item 36): obrigatorios,
// allowlist, segredo em ignorado rastreado, modo executavel
// dos .sh na arvore (item 32), versoes COMPLETAS no commit
// (conf/package/Cargos/lockfiles) e arquivos de link x repo
// do updater como estao NO COMMIT (item 11). Qualquer
// divergencia lanca erro e nada e enviado/taggeado.
function conferirHeadPublicacao(versao) {
  const arvore = listaZ(
    git(["ls-tree", "-r", "--name-only", "-z", "HEAD"]));
  const faltando = ARQUIVOS_OBRIGATORIOS.filter(
    (rel) => !arvore.includes(rel));
  if (faltando.length) {
    throw new Error(
      `Arvore do commit sem arquivo(s) obrigatorio(s): ` +
      `${faltando.join(", ")}. Nada foi enviado; restaure e ` +
      "rode de novo.");
  }
  const fora = arvore.filter((rel) => !publicavel(rel) && !ignorado(rel));
  if (fora.length) {
    throw new Error(`Commit contem arquivo fora da allowlist: ${fora.join(", ")}. Nada foi enviado; tire do git e rode de novo.`);
  }
  // Item 1: LEIA-ME rastreado no HEAD so sai no proximo commit de
  // remocao; se tiver segredo, o push envia o blob mesmo assim.
  for (const rel of arvore.filter((r) => ignorado(r))) {
    const blob = gitBuffer(["show", `HEAD:${rel}`]);
    if (blob && conteudoSuspeito(rel, blob)) {
      throw new Error(
        `${rel} rastreado no commit contem segredo detectado. ` +
        "Nada foi enviado; remova o segredo do arquivo/historico " +
        "e considere-o vazado se ja foi publicado alguma vez.");
    }
  }
  const confHead = parseJson(git(["show", `HEAD:${TAURI}`]), TAURI);
  if (confHead.version !== versao) {
    throw new Error(`Versao no commit e ${confHead.version}, nao ${versao}. Nada foi enviado.`);
  }
  // Capabilities COMO ESTAO NO COMMIT (pos-2.35.0 item 25):
  // validarUpdaterConf sem fonte lia a pasta do disco — disco
  // limpo aprovava remote-fst.json/capability alterada que so
  // existia no HEAD (push levava, CI barrava), e disco sujo
  // barrava commit limpo. A fonte aqui e a arvore do HEAD:
  // lista, conteudo e conf de plataforma vem do commit.
  const prefixoCaps = "desktop/src-tauri/capabilities/";
  const fonteHead = {
    arquivos: arvore
      .filter((rel) => rel.startsWith(prefixoCaps))
      .map((rel) => rel.slice(prefixoCaps.length)),
    lerTexto: (rel) => {
      const texto = git(["show", `HEAD:${rel}`],
        { permitirFalha: true });
      if (texto === null) {
        throw new Error(
          `${rel} nao esta no commit; nada foi enviado.`);
      }
      return texto.replace(/^\uFEFF/, "");
    },
    existePlataforma: (nome) =>
      arvore.includes(`desktop/src-tauri/${nome}`),
  };
  const destinoHead = validarUpdaterConf(confHead, undefined,
    { fonteCapabilities: fonteHead });
  // E os arquivos de link COMO ESTAO NO COMMIT (item 11): o
  // estadoPublicacao conferiu a arvore de trabalho; o que o CI
  // le e o HEAD empurrado. Divergencia entre os dois (arquivo
  // alterado fora do commit) falha aqui, antes da tag/push.
  for (const [rel, re, esperado] of ARQUIVOS_LINK_REPO) {
    const textoHead = git(["show", `HEAD:${rel}`],
      { permitirFalha: true });
    if (textoHead === null) {
      throw new Error(
        `${rel} nao esta no commit; nada foi enviado. ` +
        "Restaure o arquivo do pacote e rode de novo.");
    }
    conferirLinkRepoTexto(rel, re, esperado,
      textoHead, destinoHead.dono, destinoHead.repo);
  }
  // Versoes completas NO HEAD (item 36): o retry pos-rebase
  // recriava a tag sem reconferir — rebase sobre commit que
  // mexeu em versao/link podia empurrar arvore divergente com
  // a tag desta versao. Arvore de trabalho nao basta: vale o
  // que esta no commit.
  const textoHead = (rel) => {
    const texto = git(["show", `HEAD:${rel}`],
      { permitirFalha: true });
    if (texto === null) {
      throw new Error(
        `${rel} nao esta no commit; nada foi enviado.`);
    }
    return texto;
  };
  const versaoTomlHead = (rel) =>
    (textoHead(rel).match(/^version = "(.+)"/m) || [])[1];
  const versaoLockHead = (rel, nome) =>
    (textoHead(rel).match(new RegExp(
      `name = "${nome}"\\r?\\nversion = "(.+?)"`)) || [])[1];
  const pkgHead = parseJson(textoHead("desktop/package.json"),
    "desktop/package.json");
  const lockHead = parseJson(textoHead("desktop/package-lock.json"),
    "desktop/package-lock.json");
  const versoesHead = {
    conf: confHead.version,
    pkg: pkgHead.version,
    cargo: versaoTomlHead("Cargo.toml"),
    cargoApp: versaoTomlHead("desktop/src-tauri/Cargo.toml"),
    pkgLock: lockHead.version,
    pkgLockRaiz: lockHead.packages && lockHead.packages[""]
      ? lockHead.packages[""].version : undefined,
    cargoLock: versaoLockHead("Cargo.lock", "fst"),
    cargoAppLock: versaoLockHead(
      "desktop/src-tauri/Cargo.lock", "fst-desktop"),
  };
  const divergentes = Object.entries(versoesHead)
    .filter(([, v]) => v !== versao)
    .map(([k, v]) => `${k}=${v ?? "(ausente)"}`);
  if (divergentes.length) {
    throw new Error(
      `Versoes no commit divergem de ${versao} ` +
      `(${divergentes.join(", ")}). Nada foi enviado; ` +
      "rode o PUBLICAR de novo com a mesma versao p/ " +
      "regravar ou escolha numero maior se o GitHub avancou.");
  }
  // Modo executavel dos .sh na arvore do HEAD (item 32).
  for (const entrada of listaZ(
      git(["ls-tree", "-r", "-z", "HEAD"]))) {
    const tab = entrada.indexOf("\t");
    if (tab < 0) continue;
    const modo = entrada.slice(0, tab).trim().split(/\s+/)[0];
    const rel = entrada.slice(tab + 1);
    if (/\.sh$/i.test(rel) && modo !== "100755") {
      throw new Error(
        `${rel} esta com modo ${modo} no commit (esperado ` +
        "100755). Nada foi enviado; rode git update-index " +
        `--chmod=+x ${rel}, commite e publique de novo.`);
    }
  }
  return destinoHead;
}

function publicar(versao) {
  let e = estadoPublicacao(versao);
  sincronizarComOrigin();
  e = estadoPublicacao(versao);
  // Pos-2.28.0 item 34: preparar SEMPRE, inclusive retomada com
  // versao ja completa nos arquivos. Pular quando completo
  // pulava tambem a MIGRACAO DE SEGURANCA do tauri.conf
  // (tauriMigrado: withGlobalTauri/CSP/assetProtocol/NSIS) — conf
  // antigo/inseguro com a versao certa publicava como estava.
  // preparar e idempotente e gravar so escreve o que mudou,
  // preservando a pubkey real (tauriMigrado confere e para se ela
  // mudaria); lockfile velho de retomada (12) tambem se corrige
  // aqui, como antes.
  gravar(preparar("versao", versao), { backupTauri: true });
  adicionarPublicaveis();
  const staged = git(["diff", "--cached", "--name-only"]).trim();
  if (staged) {
    git(["commit", "-q", "-m", `FST app v${versao}`]);
    console.log(`Commit da v${versao} feito.`);
  } else {
    console.log("Nada novo para commitar (retomada).");
  }
  conferirHeadPublicacao(versao);
  const tagLocal = git(["rev-list", "-n", "1", `v${versao}`],
    { permitirFalha: true });
  const head = git(["rev-parse", "HEAD"]).trim();
  if (tagLocal && tagLocal.trim() !== head) {
    git(["tag", "-d", `v${versao}`]);
    console.log(`Tag local v${versao} antiga (nunca enviada) refeita neste commit.`);
  }
  if (!gitOk(["rev-parse", "-q", "--verify", `refs/tags/v${versao}`])) {
    git(["tag", `v${versao}`]);
  }
  for (let tentativa = 1; tentativa <= 2; tentativa++) {
    try {
      git(["push", "--atomic", "origin", "main", `refs/tags/v${versao}`]);
      console.log(`Enviado! O GitHub esta compilando a v${versao} ` +
        "(aba Actions). A release so vira 'latest' completa, com " +
        "instalador assinado; os apps atualizam ao abrir.");
      return;
    } catch (err) {
      const mainRemota = git(["ls-remote", "origin", "refs/heads/main"],
        { permitirFalha: true }) || "";
      const tagRemota = git(["ls-remote", "--tags", "origin",
        `refs/tags/v${versao}`], { permitirFalha: true }) || "";
      if (tagRemota.trim()) {
        // Corrida (item 25): tag remota criada no meio so e "nosso
        // envio anterior" se apontar p/ ESTE commit. Tag de outro
        // commit (outra maquina/pessoa) nao e sucesso: a versao
        // publicada nao e esta arvore.
        const alvo = git(["ls-remote", "origin",
          `refs/tags/v${versao}^{}`], { permitirFalha: true }) || "";
        const commitRemoto = (alvo.trim().split(/\s+/)[0] ||
          tagRemota.trim().split(/\s+/)[0] || "");
        const headAtual = git(["rev-parse", "HEAD"]).trim();
        if (commitRemoto === headAtual) {
          console.log(`A tag v${versao} ja esta no GitHub neste ` +
            "mesmo commit (o push tinha chegado). Nada a reenviar: " +
            "se a compilacao/release falhar, retome no Actions " +
            "(Re-run jobs ou workflow_dispatch com a tag " +
            `v${versao}), nao rodando o PUBLICAR de novo.`);
          return;
        }
        throw new Error(
          `A tag v${versao} ja existe no GitHub apontando p/ outro ` +
          `commit (${commitRemoto.slice(0, 8)}), nao p/ este ` +
          `(${headAtual.slice(0, 8)}). Essa versao ja foi publicada ` +
          "de outra arvore: p/ este codigo escolha um numero maior " +
          `(release da v${versao} falhada se retoma no Actions, ` +
          "Re-run jobs ou workflow_dispatch com a tag).");
      }
      if (tentativa === 1 && !mainRemota.startsWith(head)) {
        console.log("O GitHub avancou no meio (link publicado?): " +
          "sincronizando e tentando de novo, sem perder nada.");
        sincronizarComOrigin();
        // Reconferir ANTES de recriar a tag (pos-2.34.1 item
        // 36): o rebase/ff pode ter trazido versao/link/repo
        // divergentes (outra publicacao no meio) e a tag era
        // recriada sobre a arvore nova sem conferir nada.
        // Divergiu = aborta sem recriar tag nem enviar; a
        // retomada com a mesma versao refaz o caminho inteiro.
        try {
          estadoPublicacao(versao);
          conferirHeadPublicacao(versao);
        } catch (e2) {
          throw new Error(
            `O GitHub avancou e, depois de sincronizar, a ` +
            `conferencia nao bateu (${e2.message}) Abortei ` +
            `antes de recriar a tag v${versao}: nada foi ` +
            "enviado nesta tentativa. Confira o que entrou " +
            "no GitHub e rode o PUBLICAR de novo (mesma " +
            "versao p/ retomar, numero maior se ja publicaram).");
        }
        const novoHead = git(["rev-parse", "HEAD"]).trim();
        if (novoHead !== head) {
          git(["tag", "-d", `v${versao}`], { permitirFalha: true });
          git(["tag", `v${versao}`]);
        }
        continue;
      }
      throw new Error(
        `${err.message} Commit e tag locais estao prontos e a tag ` +
        `v${versao} ainda nao apareceu no GitHub: confira login/` +
        "internet e rode o PUBLICAR de novo com a MESMA versao " +
        `${versao} para retomar o push (nao escolha numero novo). ` +
        `Se a tag v${versao} aparecer no GitHub no meio tempo, o ` +
        "push chegou e nao ha retomada por aqui: release falhada " +
        "se retoma no Actions (Re-run jobs ou workflow_dispatch " +
        `com a tag v${versao}), codigo novo pede numero maior.`);
    }
  }
}

// Link atual x repositorio (pos-2.21.2 item 27): o app/web buscam
// link-atual.txt num repo fixo no codigo. Se o PREPARAR trocar o
// repo do updater mas nao esses enderecos, os apps seguem buscando
// o link no repo antigo p/ sempre. Preparar reescreve os tres e
// validar-updater confere que batem com o endpoint.
const ARQUIVOS_LINK_REPO = [
  ["desktop/src/main.js",
   /https:\/\/raw\.githubusercontent\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/main\/link-atual\.txt/g,
   (dono, repo) =>
     `https://raw.githubusercontent.com/${dono}/${repo}/main/link-atual.txt`],
  ["web/sw.js",
   /https:\/\/raw\.githubusercontent\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/main\/link-atual\.txt/g,
   (dono, repo) =>
     `https://raw.githubusercontent.com/${dono}/${repo}/main/link-atual.txt`],
  ["web/app.js",
   /https:\/\/github\.com\/[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+\/releases(?=["'\s])/g,
   (dono, repo) => `https://github.com/${dono}/${repo}/releases`],
];
function conferirLinkRepo(dono, repo) {
  for (const [rel, re, esperado] of ARQUIVOS_LINK_REPO) {
    conferirLinkRepoTexto(rel, re, esperado, ler(rel), dono, repo);
  }
}
function conferirLinkRepoTexto(rel, re, esperado, texto, dono, repo) {
    const achados = texto.match(re) || [];
    if (!achados.length) {
      throw new Error(
        `${rel} sem endereco do repositorio (link atual/releases); ` +
        "nao consigo conferir o repo. Restaure o arquivo do pacote.");
    }
    // Caixa nao diferencia repo no GitHub (32): dono/repo com
    // maiusculas diferentes e o MESMO repo; comparar exato
    // barrava publicacao valida apos renomear so a caixa.
    if (!achados.every((a) =>
        a.toLowerCase() === esperado(dono, repo).toLowerCase())) {
      throw new Error(
        `${rel} aponta p/ outro repositorio (${achados[0]}), nao ` +
        `${dono}/${repo}. Rode o PREPARAR-GITHUB.bat com a URL certa.`);
    }
}

// Assinatura minisign conferida DE VERDADE (pos-2.21.2 item 7):
// pubkey do tauri.conf x assinatura x bytes do instalador, ponta a
// ponta. Antes so o formato/nome no trusted comment eram olhados:
// segredo de assinatura trocado (chave nova sem PREPARAR de novo)
// promovia latest que TODO app rejeitava em silencio. Ed25519 via
// crypto do Node; prehashed = BLAKE2b-512 do arquivo (formato que
// o signer do Tauri gera), legado = arquivo cru.
function verificarAssinaturaMinisign(pubkey, assinatura, bytes, instalador) {
  const erro = (msg) => {
    throw new Error(`Assinatura do instalador nao confere: ${msg}. ` +
      "Nada vira latest; confira se o secret TAURI_SIGNING_PRIVATE_KEY " +
      "e o par da chave publica do tauri.conf.json (PREPARAR-GITHUB).");
  };
  const pubTexto = Buffer.from(pubkey, "base64").toString("utf8");
  const linhaChave = pubTexto.split(/\r?\n/)
    .find((l) => /^RW[A-Za-z0-9+/=]+$/.test(l.trim()));
  if (!linhaChave) erro("chave publica sem linha RW");
  const chaveBin = Buffer.from(linhaChave.trim(), "base64");
  if (chaveBin.length !== 42 ||
      chaveBin.subarray(0, 2).toString("latin1") !== "Ed") {
    erro("chave publica em formato inesperado");
  }
  const sigTexto = Buffer.from(assinatura, "base64").toString("utf8");
  const linhas = sigTexto.split(/\r?\n/).filter((l) => l.length);
  if (linhas.length !== 4 ||
      !linhas[0].startsWith("untrusted comment:") ||
      !linhas[2].startsWith("trusted comment: ")) {
    erro("arquivo .sig em formato inesperado");
  }
  const sigBin = Buffer.from(linhas[1].trim(), "base64");
  const algoritmo = sigBin.subarray(0, 2).toString("latin1");
  if (sigBin.length !== 74 || !["Ed", "ED"].includes(algoritmo)) {
    erro("assinatura em formato inesperado");
  }
  if (!sigBin.subarray(2, 10).equals(chaveBin.subarray(2, 10))) {
    erro("assinatura e de OUTRA chave (key id diferente da publica)");
  }
  const trusted = linhas[2].slice("trusted comment: ".length);
  // Item 25: trusted comment tem que amarrar a VERSAO
  // (version:X.Y.Z, gravado pelo signer com --app-version) e
  // ela tem que ser a do instalador. Sem isto o app com
  // requireSignedVersion rejeita a atualizacao — melhor
  // barrar aqui, na publicacao, que no PC de todo mundo.
  // Assinatura antiga sem version: nao promove mais.
  const versaoAssinada =
    (trusted.match(/(?:^|\t)version:\s*([^\t]+)/) || [])[1];
  const versaoInstalador = instalador
    ? (instalador.match(/^FST_(\d+\.\d+\.\d+)_/) || [])[1]
    : null;
  if (versaoInstalador && !versaoAssinada) {
    erro("assinatura sem version: no trusted comment " +
      "(signer sem --app-version); o app rejeitaria esta " +
      "atualizacao com requireSignedVersion");
  }
  if (versaoInstalador && versaoAssinada &&
      versaoAssinada.trim().replace(/^v/, "") !== versaoInstalador) {
    erro(`assinatura amarra a versao ${versaoAssinada}, ` +
      `nao a ${versaoInstalador} do instalador`);
  }
  const arquivoAssinado = (trusted.match(/\bfile:\s*(\S+)/) || [])[1];
  // item 27 (pos-2.26.0): trusted comment sem file: nao confere
  if (instalador && !arquivoAssinado) {
    erro("trusted comment sem file: (nao diz o que foi assinado)");
  }
  if (instalador && arquivoAssinado && arquivoAssinado !== instalador) {
    erro(`assinatura e do arquivo ${arquivoAssinado}, nao de ${instalador}`);
  }
  const chave = crypto.createPublicKey({
    key: Buffer.concat([
      Buffer.from("302a300506032b6570032100", "hex"),
      chaveBin.subarray(10, 42)]),
    format: "der", type: "spki",
  });
  const assinaturaBin = sigBin.subarray(10, 74);
  const mensagem = algoritmo === "ED"
    ? crypto.createHash("blake2b512").update(bytes).digest()
    : bytes;
  if (!crypto.verify(null, mensagem, chave, assinaturaBin)) {
    erro("assinatura nao vale p/ os bytes deste instalador");
  }
  const globalBin = Buffer.from(linhas[3].trim(), "base64");
  if (globalBin.length !== 64 ||
      !crypto.verify(null,
        Buffer.concat([assinaturaBin, Buffer.from(trusted, "utf8")]),
        chave, globalBin)) {
    erro("assinatura global do trusted comment nao vale");
  }
}

// Chave privada do updater reusada (item 20): arquivo vazio ou
// corrompido era reusado sem conferir e so quebrava no secret/
// assinatura, longe da causa. Formato do Tauri signer: base64 do
// arquivo minisign cifrado (cabecalho "untrusted comment:" da
// chave cifrada + blob base64 de 118 bytes Ed/Sc/B2).
// Aceita tambem o arquivo minisign cru (2 linhas). NUNCA ecoa o
// conteudo: erro diz so o que esta errado no formato.
function validarChavePrivada(caminho) {
  if (!caminho || !fs.existsSync(caminho)) {
    throw new Error("Chave privada do updater nao encontrada " +
      `em ${caminho || "(sem caminho)"}. Nada foi gravado nem enviado.`);
  }
  const bruto = fs.readFileSync(caminho, "utf8").trim();
  const erro = (msg) => {
    throw new Error(`Chave privada do updater invalida: ${msg}. ` +
      "Nao apague sem certeza (chave nova = apps antigos sem " +
      "atualizacao automatica); confira a pasta .fst/backup e " +
      "rode o PREPARAR-GITHUB de novo.");
  };
  if (!bruto) erro("arquivo vazio");
  let textoChave = bruto;
  if (!bruto.includes("untrusted comment:")) {
    // Forma do Tauri: uma linha base64 do arquivo minisign.
    const compacto = bruto.replace(/\s+/g, "");
    if (!/^[A-Za-z0-9+/]+={0,2}$/.test(compacto)) {
      erro("nao e o base64 da chave gerada pelo Tauri signer");
    }
    textoChave = Buffer.from(compacto, "base64").toString("utf8");
  }
  const linhas = textoChave.split(/\r?\n/)
    .map((l) => l.trim()).filter(Boolean);
  if (linhas.length !== 2 ||
      !/^untrusted comment: minisign encrypted secret ke[y](?:: [0-9A-Fa-f]+)?$/
        .test(linhas[0])) {
    erro("cabecalho minisign cifrado ausente/inesperado");
  }
  if (!/^[A-Za-z0-9+/]+={0,2}$/.test(linhas[1])) {
    erro("blob da chave nao e base64");
  }
  const blob = Buffer.from(linhas[1], "base64");
  // Estrutura minisign: "Ed" + "Sc" (KDF) + "B2" (checksum) +
  // salt/limites/chave cifrada = 118 bytes no total.
  if (blob.length !== 118 ||
      blob.subarray(0, 2).toString("latin1") !== "Ed" ||
      blob.subarray(2, 4).toString("latin1") !== "Sc" ||
      blob.subarray(4, 6).toString("latin1") !== "B2") {
    erro("blob da chave com tamanho/algoritmo inesperado " +
      "(arquivo truncado ou de outra ferramenta)");
  }
  console.log("Chave privada do updater conferida (formato " +
    "minisign cifrado ok; conteudo nao mostrado).");
}

// PREPARAR-GITHUB (item 5): sempre atualiza endpoint + pubkey.
function prepararGithub(urlRepo, caminhoPub) {
  // Dono do GitHub: letra/numero/hifen (sem _ nem ponto); repo:
  // letra/numero/._- (item 31: aspas/&/espaco nunca passam).
  const m = /^https:\/\/github\.com\/([A-Za-z0-9](?:[A-Za-z0-9-]*[A-Za-z0-9])?)\/([A-Za-z0-9][A-Za-z0-9._-]*?)(?:\.git)?\/?$/
    .exec((urlRepo || "").trim());
  if (!m) throw new Error(`URL invalida: ${mascararUrl(urlRepo)}. Use https://github.com/voce/fst-discord`);
  const [, dono, repo] = m;
  if (!caminhoPub || !fs.existsSync(caminhoPub)) {
    throw new Error(`Chave publica nao encontrada em ${caminhoPub || "(sem caminho)"}. Nada foi gravado.`);
  }
  const pubkey = validarPubkey(fs.readFileSync(caminhoPub, "utf8"));
  const j = tauriMigrado();
  j.plugins.updater.pubkey = pubkey;
  j.plugins.updater.endpoints = [
    `https://github.com/${dono}/${repo}/releases/latest/download/latest.json`];
  validarUpdaterConf(j, `${dono}/${repo}`,
    { permitirObsoleta: true });
  // Item 27: link atual/releases apontam p/ o MESMO repo, na
  // mesma gravacao atomica (falha restaura tudo).
  const mudancas = new Map([[TAURI, JSON.stringify(j, null, 2) + "\n"]]);
  agendarRemocaoObsoleta(mudancas);
  for (const [rel, re, esperado] of ARQUIVOS_LINK_REPO) {
    const texto = ler(rel);
    if (!(texto.match(re) || []).length) {
      throw new Error(
        `${rel} sem endereco do repositorio; nada foi gravado. ` +
        "Restaure o arquivo do pacote e rode de novo.");
    }
    mudancas.set(rel, texto.replace(re, esperado(dono, repo)));
  }
  gravar(mudancas, { backupTauri: true });
  const relido = parseJson(ler(TAURI), TAURI);
  validarUpdaterConf(relido, `${dono}/${repo}`,
    { permitirObsoleta: true });
  if (relido.plugins.updater.pubkey !== pubkey) {
    throw new Error("A chave gravada nao confere com a lida de volta. Nada foi publicado.");
  }
  conferirLinkRepo(dono, repo);
  console.log(`Chave publica e endereco do GitHub (${dono}/${repo}) gravados e conferidos no app (updater + link atual).`);
}

// Item 22 (2.38.0): notas REAIS da versao, da secao
// "## vX.Y.Z" do NOVIDADES.md (raiz). Antes o latest.json
// levava texto generico fixo e o dialogo de atualizacao nao
// dizia o que mudou. Teto p/ o dialogo nao virar parede de
// texto; secao ausente/vazia barra a geracao e o preparar
// versao (descobrir no CI, depois de assinar, era tarde).
// Retomada de release antiga (sem NOVIDADES.md/secao) segue
// aceita no conferirRelease com notes legadas nao vazias.
const NOVIDADES_TETO = 4000;
function novidadesDaVersao(versao, exigir = false) {
  let texto = "";
  try { texto = ler("NOVIDADES.md"); } catch { /* ausente */ }
  const linhas = texto.split(/\r?\n/);
  const inicio = linhas.findIndex((l) =>
    l.trim() === `## v${versao}`);
  let secao = null;
  if (inicio >= 0) {
    const resto = linhas.slice(inicio + 1);
    const fim = resto.findIndex((l) => /^##\s/.test(l));
    secao = (fim >= 0 ? resto.slice(0, fim) : resto)
      .join("\n").trim();
    if (!secao) secao = null;
  }
  if (!secao && exigir) {
    throw new Error(
      `NOVIDADES.md sem secao "## v${versao}" com as novidades ` +
      "da versao; escreva a secao (o que mudou, em linguagem " +
      "do usuario) antes de publicar — o dialogo de " +
      "atualizacao mostra esse texto. Nada foi gravado/gerado.");
  }
  if (secao && secao.length > NOVIDADES_TETO) {
    throw new Error(
      `Secao "## v${versao}" do NOVIDADES.md tem ` +
      `${secao.length} caracteres (teto ${NOVIDADES_TETO}); ` +
      "resuma p/ o dialogo de atualizacao. Nada foi gerado.");
  }
  return secao;
}

function gerarLatestJson(versao, instalador, caminhoSig, donoRepo, saida) {
  if (!/^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/.test(versao)) {
    throw new Error(`Versao invalida: ${versao}`);
  }
  if (instalador !== `FST_${versao}_x64-setup.exe`) {
    throw new Error(
      `Instalador ${instalador} nao e o da versao ${versao} ` +
      `(esperado FST_${versao}_x64-setup.exe); nao gero latest.json ` +
      "apontando p/ instalador velho/trocado.");
  }
  if (!/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(donoRepo || "")) {
    throw new Error(`Repositorio invalido: ${donoRepo}`);
  }
  const assinatura = fs.readFileSync(caminhoSig, "utf8").trim();
  if (!assinatura || !/^[A-Za-z0-9+/=]+$/.test(assinatura)) {
    throw new Error("Assinatura do instalador vazia/invalida; nao gero latest.json.");
  }
  // A .sig tem que ser a assinatura minisign DESTE instalador
  // (trusted comment traz o nome do arquivo assinado): sig de
  // outra versao/arquivo promovida no latest.json quebraria a
  // atualizacao de todo mundo em silencio.
  const sigDecodificada = Buffer.from(assinatura, "base64").toString("utf8");
  if (!/^untrusted comment:/m.test(sigDecodificada) ||
      !/^trusted comment:.*\bfile:\s*\S+/m.test(sigDecodificada)) {
    throw new Error("Assinatura nao decodifica como .sig minisign do Tauri; nao gero latest.json.");
  }
  const arquivoAssinado = (sigDecodificada.match(
    /^trusted comment:.*\bfile:\s*(\S+)/m) || [])[1];
  if (arquivoAssinado && arquivoAssinado !== instalador) {
    throw new Error(
      `Assinatura e do arquivo ${arquivoAssinado}, nao de ${instalador}; nao gero latest.json.`);
  }
  // Item 7 ponta a ponta: endpoint x repo, pubkey x assinatura x
  // bytes do instalador (ao lado do .sig). Sem isto, segredo
  // trocado promovia latest que todo app rejeitava.
  const conf = parseJson(ler(TAURI), TAURI);
  // URL na caixa do ENDPOINT (32): github.repository pode vir
  // com caixa canonica diferente da gravada; o app busca no
  // endpoint, entao latest.json segue a mesma caixa dele.
  const destino = validarUpdaterConf(conf, donoRepo);
  // Versao do conf x latest.json (pos-2.36.0 item 33): o
  // conferir-release ja barrava, mas gerar antes dele
  // produzia latest.json anunciando versao que o app dentro
  // do instalador nao tem (tag manual sem bump) — updater em
  // loop/rejeitado pelo requireSignedVersion no PC de todo
  // mundo. Barra na geracao, com a causa nomeada.
  if (conf.version !== versao) {
    throw new Error(
      `Versao do tauri.conf.json e ${conf.version}, nao ${versao}; ` +
      "nao gero latest.json anunciando versao diferente da do " +
      "app compilado. Publique pelo PUBLICAR-ATUALIZACAO.bat " +
      "(ele grava a versao nos arquivos antes da tag).");
  }
  const caminhoInstalador = path.join(path.dirname(caminhoSig), instalador);
  if (!fs.existsSync(caminhoInstalador)) {
    throw new Error(
      `Instalador ${instalador} nao esta ao lado da assinatura ` +
      `(${caminhoInstalador}); nao gero latest.json sem conferir os bytes.`);
  }
  verificarAssinaturaMinisign(conf.plugins.updater.pubkey, assinatura,
    fs.readFileSync(caminhoInstalador), instalador);
  const dados = {
    version: versao,
    notes: novidadesDaVersao(versao, true),
    pub_date: new Date().toISOString(),
    platforms: {
      "windows-x86_64": {
        signature: assinatura,
        url: `https://github.com/${destino.dono}/${destino.repo}/releases/download/v${versao}/${encodeURIComponent(instalador)}`,
      },
    },
  };
  fs.writeFileSync(saida, JSON.stringify(dados, null, 2) + "\n", "utf8");
  console.log(`latest.json da v${versao} gerado (${instalador}).`);
}

// Release completa conferida ponta a ponta antes de promover
// (item 7/29): vale tambem p/ retomada "ja completa" — antes so
// os NOMES dos assets eram olhados e um latest.json/assinatura
// velhos ou trocados eram promovidos sem conferir conteudo.
function conferirRelease(versao, donoRepo, pasta) {
  if (!/^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/.test(versao)) {
    throw new Error(`Versao invalida: ${versao}`);
  }
  if (!/^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/.test(donoRepo || "")) {
    throw new Error(`Repositorio invalido: ${donoRepo}`);
  }
  const instalador = `FST_${versao}_x64-setup.exe`;
  const conf = parseJson(ler(TAURI), TAURI);
  const destino = validarUpdaterConf(conf, donoRepo);
  if (conf.version !== versao) {
    throw new Error(
      `Versao do tauri.conf.json e ${conf.version}, nao ${versao}; ` +
      "release nao confere com os arquivos desta tag.");
  }
  const caminho = (nome) => path.join(pasta, nome);
  for (const nome of [instalador, `${instalador}.sig`, "latest.json"]) {
    if (!fs.existsSync(caminho(nome))) {
      throw new Error(`Release incompleta: falta ${nome} em ${pasta}.`);
    }
  }
  const assinatura = fs.readFileSync(caminho(`${instalador}.sig`), "utf8").trim();
  const latest = parseJson(
    fs.readFileSync(caminho("latest.json"), "utf8"), "latest.json");
  const plataforma = latest.platforms &&
    latest.platforms["windows-x86_64"];
  // Caixa do dono/repo nao diferencia (32): aceita a do endpoint
  // (a que gerarLatestJson grava) e a do argumento (canonica do
  // GitHub); nome do instalador/versao seguem exatos.
  const urlsEsperadas = [
    `https://github.com/${destino.dono}/${destino.repo}/releases/download/v${versao}/`,
    `https://github.com/${donoRepo}/releases/download/v${versao}/`,
  ].map((base) => base + encodeURIComponent(instalador));
  // item 27: pub_date valida e plausivel; so a plataforma
  // windows; notes texto (latest adulterado nao promove).
  // Item 22 (2.38.0): notes nao vazias e dentro do teto; com
  // secao no NOVIDADES.md, notes tem que ser EXATAMENTE ela
  // (o que o gerarLatestJson grava) — notes trocadas/genericas
  // nao promovem. Sem secao (release antiga retomada), notes
  // legadas nao vazias seguem aceitas.
  const pubDate = Date.parse(latest.pub_date || "");
  const novidades = novidadesDaVersao(versao);
  if (!Number.isFinite(pubDate) ||
      pubDate < Date.parse("2020-01-01T00:00:00Z") ||
      pubDate > Date.now() + 24 * 60 * 60 * 1000 ||
      typeof latest.notes !== "string" ||
      !latest.notes.trim() ||
      latest.notes.length > NOVIDADES_TETO ||
      (novidades !== null && latest.notes.trim() !== novidades) ||
      Object.keys(latest.platforms || {}).length !== 1) {
    throw new Error(
      "latest.json nao confere (pub_date/plataformas/notes); " +
      "nao promovo. Refaça a assinatura/latest.json.");
  }
  if (latest.version !== versao || !plataforma ||
      !urlsEsperadas.includes(plataforma.url) ||
      plataforma.signature !== assinatura) {
    throw new Error(
      "latest.json nao confere (versao/url/assinatura divergem da " +
      "release); nao promovo. Refaça a assinatura/latest.json.");
  }
  verificarAssinaturaMinisign(conf.plugins.updater.pubkey, assinatura,
    fs.readFileSync(caminho(instalador)), instalador);
  console.log(
    `Release v${versao} conferida ponta a ponta: instalador, ` +
    "assinatura (pubkey x bytes) e latest.json batem.");
}

// Notas da release no lugar do download (pos-2.37.0 item
// 19): quem baixa o setup na mao ve SmartScreen/downgrade/
// WebView2 NA PAGINA da release, nao so no README do repo.
// Fonte unica aqui; o workflow grava o arquivo e usa
// --notes-file na criacao e garante a secao ao promover
// (release antiga retomada ganha as instrucoes tambem).
// O marcador permite nao duplicar a secao em rerun.
const MARCADOR_NOTAS_RELEASE = "<!-- fst-instrucoes-instalacao -->";
function notasRelease(versao, saida) {
  if (!/^(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})\.(0|[1-9][0-9]{0,8})$/.test(versao)) {
    throw new Error(`Versao invalida: ${versao}`);
  }
  if (!saida) {
    throw new Error("notas-release exige o arquivo de saida.");
  }
  // Item 22 (2.38.0): novidades reais tambem na pagina da
  // release (mesma secao do NOVIDADES.md que vai no
  // latest.json); sem secao (release antiga), so instrucoes.
  const novidades = novidadesDaVersao(versao);
  const texto = [
    `Nova versão do aplicativo FST (v${versao}). Quem já tem o app recebe a atualização automática ao abrir; o instalador abaixo é para a primeira instalação ou para recuperação manual.`,
    "",
    ...(novidades
      ? ["## Novidades", "", novidades, ""]
      : []),
    MARCADOR_NOTAS_RELEASE,
    "## Instalação manual (Windows x86_64)",
    "",
    "- Baixe o `FST_" + versao + "_x64-setup.exe` desta página e execute. A instalação é por usuário, sem pedir administrador.",
    "- **SmartScreen**: o instalador não tem assinatura Authenticode (certificado pago; o projeto não tem um). O Windows pode mostrar \"O Windows protegeu o computador\" — clique em **Mais informações → Executar assim mesmo** somente se o arquivo veio desta release oficial. As atualizações automáticas são protegidas por outra assinatura (minisign, conferida pelo app antes de instalar); ela não cobre a primeira instalação baixada na mão.",
    "- **WebView2**: o instalador embute o bootstrapper oficial da Microsoft e exige o runtime 120 ou mais novo. Num Windows 10/11 atualizado ele já está presente e nada baixa; se faltar ou for velho demais, o instalador baixa/atualiza o runtime durante a instalação (precisa de internet nesse caso).",
    "- **Recuperação/downgrade manual**: se esta versão quebrar, baixe o setup oficial da versão anterior e instale **por cima** (sem desinstalar antes; a configuração fica). Quem nunca rebaixa é a atualização automática: ela só instala versão maior, com assinatura amarrada à versão.",
    "",
  ].join("\n");
  fs.writeFileSync(saida, texto, "utf8");
  console.log(`Notas da release v${versao} gravadas em ${saida}.`);
}

try {
  const [modo, a1 = "", a2 = "", a3 = "", a4 = "", a5 = ""] =
    process.argv.slice(2);
  if (modo === "reparar") {
    const gravados = gravar(preparar("reparar", ""), { backupTauri: true });
    // Item 10: reler do disco e revalidar (gravacao conferida,
    // nao presumida — mesmo padrao do preparar-github).
    validarConfMigrado(parseJson(ler(TAURI), TAURI));
    if (gravados.length) console.log("tauri.conf.json ok: windows vazio (janela nasce em codigo), chave do updater preservada e conf migrado validado.");
    else console.log("tauri.conf.json ja estava migrado e validado; nada gravado.");
  } else if (modo === "versao") {
    gravar(preparar("versao", a1), { backupTauri: true });
    const relido = parseJson(ler(TAURI), TAURI);
    validarConfMigrado(relido);
    if (relido.version !== a1) {
      throw new Error(
        `Versao relida do tauri.conf.json e ${relido.version}, ` +
        `nao ${a1}; confira os arquivos antes de publicar.`);
    }
    console.log(`Versao ${a1} gravada e conferida nos arquivos.`);
  } else if (modo === "validar-updater") {
    const conf = parseJson(ler(TAURI), TAURI);
    const destino = validarUpdaterConf(conf, a1 || undefined);
    conferirLinkRepo(destino.dono, destino.repo);
    console.log(`Updater ok: chave publica valida, endpoint ${destino.dono}/${destino.repo}, link atual no mesmo repo.`);
  } else if (modo === "preparar-github") {
    prepararGithub(a1, a2);
  } else if (modo === "validar-chave-privada") {
    validarChavePrivada(a1);
  } else if (modo === "sincronizar-origin") {
    sincronizarComOrigin();
    console.log("Sincronizado com o GitHub (origin/main), sem perder alteracao local.");
  } else if (modo === "guardas") {
    guardas();
    console.log("Guardas ok: so arquivo publicavel, nenhum segredo detectado.");
  } else if (modo === "adicionar-publicaveis") {
    adicionarPublicaveis();
    console.log("Arquivos publicaveis adicionados ao commit (allowlist).");
  } else if (modo === "conferir-publicacao") {
    conferirPublicacao(a1);
  } else if (modo === "publicar") {
    publicar(a1);
  } else if (modo === "latest-json") {
    gerarLatestJson(a1, a2, a3, a4, a5);
  } else if (modo === "conferir-release") {
    conferirRelease(a1, a2, a3);
  } else if (modo === "notas-release") {
    notasRelease(a1, a2);
  } else {
    throw new Error(`Modo desconhecido: ${modo}`);
  }
} catch (e) {
  console.log(`[ERRO] ${e.message}`);
  process.exit(1);
}
