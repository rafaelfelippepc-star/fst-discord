// Auxiliar do PUBLICAR-ATUALIZACAO.bat / COMPILAR-APP.bat (Node).
//   node PUBLICAR-VERSAO.mjs reparar
//   node PUBLICAR-VERSAO.mjs versao 2.19.1
// JSON e tratado com JSON.parse/stringify (o ConvertFrom-Json do
// PowerShell 5.1 recusa package-lock.json valido e a publicacao
// parava). Nada e gravado sem validar: tudo e preparado em memoria,
// escrito em temporario, conferido e so entao substitui; em falha,
// os originais sao restaurados.
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const raiz = path.dirname(fileURLToPath(import.meta.url));
const TAURI = "desktop/src-tauri/tauri.conf.json";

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

// Repara tauri.conf.json cortado pela migracao antiga (regex ate o
// primeiro "]") ou com aspas escapadas gravadas. So aceita reparo
// que volta a ser JSON valido.
function repairTauriConf(texto) {
  const tentativas = [texto, texto.replace(/\\"/g, '"')];
  for (const base of [...tentativas]) {
    for (const chave of ["security", "bundle", "plugins"]) {
      const re = new RegExp(`("windows"\\s*:\\s*\\[\\])\\s*,?[\\s\\S]*?(?=\\s*"${chave}"\\s*:)`);
      tentativas.push(base.replace(re, "$1,"));
    }
  }
  for (const t of tentativas) {
    try { return JSON.parse(t); } catch { /* proxima */ }
  }
  throw new Error("tauri.conf.json nao e JSON valido e nao consegui reparar. Confira o arquivo (a chave do updater esta nele; nao apague).");
}

// Devolve o tauri.conf.json migrado (windows: []) como objeto.
function tauriMigrado() {
  const antes = ler(TAURI);
  const pubAntes = pubkeyDe(antes);
  const j = repairTauriConf(antes);
  j.app = j.app || {};
  j.app.windows = [];
  if (pubAntes && j.plugins?.updater?.pubkey !== pubAntes) {
    throw new Error("A chave do updater mudaria na migracao; parei sem alterar nada.");
  }
  return j;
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

// Prepara {rel: conteudoNovo} validando tudo antes de gravar.
function preparar(modo, versao) {
  const mudancas = new Map();
  const tauri = tauriMigrado();
  if (modo === "versao") {
    if (!/^[0-9]+\.[0-9]+\.[0-9]+$/.test(versao)) throw new Error(`Versao invalida: ${versao}`);
    tauri.version = versao;
    const pkg = parseJson(ler("desktop/package.json"), "desktop/package.json");
    pkg.version = versao;
    mudancas.set("desktop/package.json", JSON.stringify(pkg, null, 2) + "\n");
    if (fs.existsSync(path.join(raiz, "desktop/package-lock.json"))) {
      const lock = parseJson(ler("desktop/package-lock.json"), "desktop/package-lock.json");
      lock.version = versao;
      if (lock.packages && lock.packages[""]) lock.packages[""].version = versao;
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
  // valida o resultado final de cada JSON antes de tocar no disco
  for (const [rel, conteudo] of mudancas) {
    if (rel.endsWith(".json")) parseJson(conteudo, rel);
  }
  return mudancas;
}

// Grava via temporario + rename; em qualquer falha restaura tudo.
function gravar(mudancas) {
  const originais = new Map();
  const gravados = [];
  try {
    for (const [rel, conteudo] of mudancas) {
      const p = path.join(raiz, rel);
      const atual = fs.existsSync(p) ? fs.readFileSync(p, "utf8") : null;
      originais.set(rel, atual);
      if (atual === conteudo) continue;
      const tmp = p + ".tmp-fst";
      fs.writeFileSync(tmp, conteudo, "utf8");
      if (rel.endsWith(".json")) parseJson(fs.readFileSync(tmp, "utf8"), rel);
      fs.renameSync(tmp, p);
      gravados.push(rel);
    }
  } catch (e) {
    for (const rel of gravados) {
      const p = path.join(raiz, rel);
      try {
        if (originais.get(rel) === null) fs.unlinkSync(p);
        else fs.writeFileSync(p, originais.get(rel), "utf8");
      } catch { /* melhor esforco */ }
    }
    for (const rel of mudancas.keys()) {
      try { fs.unlinkSync(path.join(raiz, rel) + ".tmp-fst"); } catch { /* ok */ }
    }
    throw e;
  }
  return gravados;
}

try {
  const [modo, versao = ""] = process.argv.slice(2);
  if (modo !== "reparar" && modo !== "versao") throw new Error(`Modo desconhecido: ${modo}`);
  const gravados = gravar(preparar(modo, versao));
  if (modo === "reparar") {
    if (gravados.length) console.log("tauri.conf.json ok: windows vazio (janela nasce em codigo), chave do updater preservada.");
  } else {
    console.log(`Versao ${versao} gravada e conferida nos arquivos.`);
  }
} catch (e) {
  console.log(`[ERRO] ${e.message} Nada foi publicado.`);
  process.exit(1);
}
