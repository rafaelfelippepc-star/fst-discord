// Prevencao estrutural (pedido do Rafael, 2026-12-23, apos
// falhas repetidas de tag no GitHub): reproduz LOCALMENTE
// todos os passos do CI que da p/ reproduzir fora do
// Windows/GitHub, ANTES de entregar/publicar qualquer pacote.
// Uso: node conferir-ci-local.mjs [--rapido]
//   [--permitir-avisos]  (sem a flag, ferramenta ausente
//   REPROVA: aviso com exit 0 foi o verde falso que deixou
//   o lint PowerShell sem rodar local -- pos-2.38.4)
//   padrao: tudo (servidor, desktop, logica, integracao,
//     lint Node/PowerShell/shell, YAML, copia CRLF)
//   --rapido: sem integracao nem build release
// O que SO roda no Windows/GitHub (declarado no fim, nunca
// fingido): bundle NSIS, cargo test MSVC, docker/coturn do
// CI, assinar/promover release. Smoke do instalador/updater
// fora do CI desde a v2.39.0 (decisao do Rafael): abertura
// do app nao e provada no CI nem aqui; os asserts estaticos
// abaixo so guardam os scripts que ficaram no repo.
// Ferramenta ausente aqui (pwsh, shellcheck) vira AVISO
// nomeado, nao silencio.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const raiz = path.dirname(fileURLToPath(import.meta.url));
const rapido = process.argv.includes("--rapido");
const permitirAvisos =
  process.argv.includes("--permitir-avisos");
let repetiuIntegracao = false;
const falhas = [];
const avisos = [];
function tem(cmd) {
  return spawnSync(cmd, ["--version"],
    { encoding: "utf8" }).status === 0;
}
function passo(nome, cmd, args, opcoes = {}) {
  process.stdout.write(`\n== ${nome}\n`);
  const r = spawnSync(cmd, args, {
    cwd: opcoes.cwd || raiz, stdio: "inherit",
    // Sem vazamento: RUSTFLAGS/NODE_OPTIONS do ambiente
    // mudavam o resultado sem aparecer no resumo.
    env: { ...process.env, RUSTFLAGS: undefined,
      NODE_OPTIONS: undefined, ...(opcoes.env || {}) },
    timeout: opcoes.timeout || 30 * 60 * 1000,
    shell: process.platform === "win32",
  });
  if (r.status !== 0) falhas.push(nome);
  return r.status === 0;
}
const cargo = fs.existsSync(path.join(os.homedir(),
  ".cargo/bin/cargo")) && process.platform !== "win32"
  ? path.join(os.homedir(), ".cargo/bin/cargo") : "cargo";

// Ferramentas pinadas (pwsh/shellcheck): PATH se a versao
// conferir; senao baixa o tarball oficial p/ cache com
// SHA-256 conferido (mesmo padrao do workflow). Sem rede
// e sem cache = aviso, que sem --permitir-avisos reprova.
import crypto from "node:crypto";
function baixarPinado(nome, url, sha256, arquivo) {
  const cache = path.join(os.homedir(), ".cache",
    "fst-ci-tools", nome);
  const destino = path.join(cache, arquivo);
  if (fs.existsSync(destino)) return destino;
  if (process.platform !== "linux" ||
      process.arch !== "x64") return null;
  try {
    fs.mkdirSync(cache, { recursive: true });
    const tarball = path.join(cache, "pacote.tar.gz");
    const dl = spawnSync("curl", ["-q", "-fsSL", "--retry",
      "3", "--max-time", "180", "-o", tarball, url],
      { stdio: "inherit" });
    if (dl.status !== 0) return null;
    const hash = crypto.createHash("sha256")
      .update(fs.readFileSync(tarball)).digest("hex");
    if (hash !== sha256) {
      avisos.push(`${nome}: SHA-256 divergente, nao uso`);
      return null;
    }
    const ex = spawnSync("tar", ["-xf", tarball, "-C", cache],
      { stdio: "inherit" });
    if (ex.status !== 0 || !fs.existsSync(destino)) return null;
    fs.chmodSync(destino, 0o755);
    return destino;
  } catch { return null; }
}
function pwshBin() {
  if (tem("pwsh")) return "pwsh";
  if (process.platform === "win32" && tem("powershell"))
    return "powershell";
  return baixarPinado("pwsh-7.4.6",
    "https://github.com/PowerShell/PowerShell/releases/" +
    "download/v7.4.6/powershell-7.4.6-linux-x64.tar.gz",
    "6f6015203c47806c5cc444c19d8ed019695e610fbd948154264bf9ca8e157561",
    "pwsh");
}
function shellcheckBin() {
  // Versao pinada e a do workflow (fonte unica la).
  const wf = fs.readFileSync(path.join(raiz,
    ".github/workflows/publicar-app.yml"), "utf8");
  const versao = (wf.match(/SHELLCHECK_VERSAO:\s*(\S+)/) ||
    [])[1];
  const sha = (wf.match(/SHELLCHECK_SHA256:\s*(\S+)/) ||
    [])[1];
  if (tem("shellcheck")) {
    const v = spawnSync("shellcheck", ["--version"],
      { encoding: "utf8" }).stdout || "";
    if (versao && v.includes(versao.replace(/^v/, "")))
      return "shellcheck";
  }
  if (!versao || !sha) return null;
  return baixarPinado(`shellcheck-${versao}`,
    "https://github.com/koalaman/shellcheck/releases/" +
    `download/${versao}/shellcheck-${versao}.linux.x86_64.tar.xz`,
    sha, `shellcheck-${versao}/shellcheck`);
}
// Lint Node (mesmos arquivos do workflow).
for (const f of ["PUBLICAR-VERSAO.mjs", "testes-logica.mjs",
  "testes-integracao.mjs", "conferir-ci-local.mjs",
  "web/app.js", "web/sw.js", "web/rnnoise-worklet.js",
  "desktop/src/main.js"]) {
  passo(`node --check ${f}`, process.execPath, ["--check", f]);
}
// Lint PowerShell (parse, igual ao workflow).
const ps1 = [".github/scripts/smoke-instalador.ps1",
  ".github/scripts/smoke-updater-e2e.ps1",
  "PUBLICAR-LINK.ps1", "PUBLICAR-VERSAO.ps1",
  "acha-tailscale.ps1"];
const pwsh = pwshBin();
function parsePs(arquivo) {
  // Parse AST completo (Tokenize deixava gramatica passar).
  return passo(`parse PowerShell ${arquivo}`, pwsh,
    ["-NoProfile", "-Command",
     "$t=$null;$e=$null;" +
     "[void][System.Management.Automation.Language.Parser]" +
     `::ParseFile('${arquivo}',[ref]$t,[ref]$e);` +
     "if($e){$e|ForEach-Object{$_.Message};exit 1}"]);
}
if (pwsh) {
  for (const f of ps1) parsePs(path.join(raiz, f));
  // Blocos pwsh INLINE do workflow (21): extrai via python
  // yaml, troca ${{ }} por 0 e parseia cada um -- erro ali
  // so aparecia executando o passo no runner.
  if (tem("python3")) {
    const tmpPs = fs.mkdtempSync(
      path.join(os.tmpdir(), "fst-pwsh-inline-"));
    try {
      const ex = spawnSync("python3", ["-c", `
import yaml, re, sys, os
wf = yaml.safe_load(open(sys.argv[1]))
n = 0
for job in (wf.get("jobs") or {}).values():
    for passo in (job.get("steps") or []):
        if passo.get("shell") == "pwsh" and passo.get("run"):
            codigo = re.sub(r"[$][{][{].*?[}][}]", "0",
                            passo["run"], flags=re.S)
            open(os.path.join(sys.argv[2],
                 f"inline-{n}.ps1"), "w").write(codigo)
            n += 1
print(n)`,
        path.join(raiz, ".github/workflows/publicar-app.yml"),
        tmpPs], { encoding: "utf8" });
      const blocos = fs.readdirSync(tmpPs)
        .filter((f) => f.endsWith(".ps1")).sort();
      if (ex.status !== 0 || blocos.length === 0) {
        falhas.push("extrair blocos pwsh inline do workflow");
      } else {
        console.log(`blocos pwsh inline do workflow: ` +
          blocos.length);
        for (const b of blocos) parsePs(path.join(tmpPs, b));
      }
    } finally {
      fs.rmSync(tmpPs, { recursive: true, force: true });
    }
  } else avisos.push("python3 ausente: blocos pwsh inline nao parseados");
} else avisos.push("pwsh ausente e download pinado falhou: parse PowerShell nao rodou");
// Lint shell + shellcheck pinado quando presente.
for (const f of ["iniciar.sh", "iniciar-com-link.sh",
  "instalar-na-nuvem.sh"]) {
  passo(`bash -n ${f}`, "bash", ["-n", f]);
}
const shellcheck = shellcheckBin();
if (shellcheck) {
  passo("shellcheck -S warning (pinado)", shellcheck,
    ["-S", "warning", "iniciar.sh", "iniciar-com-link.sh",
     "instalar-na-nuvem.sh"]);
} else avisos.push("shellcheck pinado ausente e download falhou: lint shell parcial");
// Checks baratos do testes-linux que faltavam: bit
// executavel dos .sh e toolchain x Dockerfile.
{
  const problemas = [];
  for (const f of ["iniciar.sh", "iniciar-com-link.sh",
    "instalar-na-nuvem.sh"]) {
    if (!(fs.statSync(path.join(raiz, f)).mode & 0o111))
      problemas.push(`${f} sem bit executavel`);
  }
  const canal = (fs.readFileSync(path.join(raiz,
    "rust-toolchain.toml"), "utf8")
    .match(/channel = "([0-9.]+)"/) || [])[1];
  const dockerRust = (fs.readFileSync(path.join(raiz,
    "Dockerfile"), "utf8")
    .match(/FROM rust:([0-9.]+)-/) || [])[1];
  if (!canal || canal !== dockerRust)
    problemas.push(`toolchain divergente: toml=${canal} ` +
      `Dockerfile=${dockerRust}`);
  console.log("\n== .sh executavel + toolchain x Dockerfile");
  if (problemas.length) {
    console.log(problemas.join("\n"));
    falhas.push(".sh executavel/toolchain");
  } else console.log("ok");
}
// YAML do workflow/compose/dependabot (python3+pyyaml).
if (tem("python3")) {
  passo("YAML workflow/compose/dependabot (sem chave duplicada)",
    "python3", ["-c", `
import yaml, sys
class Loader(yaml.SafeLoader): pass
def sem_dup(loader, node, deep=False):
    chaves = [k.value for k, _ in node.value]
    dup = {c for c in chaves if chaves.count(c) > 1}
    if dup: raise ValueError(f"chave duplicada: {dup}")
    return yaml.SafeLoader.construct_mapping(loader, node, deep)
Loader.add_constructor(
    yaml.resolver.BaseResolver.DEFAULT_MAPPING_TAG, sem_dup)
for f in sys.argv[1:]:
    yaml.load(open(f), Loader=Loader)
print("yaml ok")`,
    ".github/workflows/publicar-app.yml",
    "docker-compose.yml", ".github/dependabot.yml"]);
} else avisos.push("python3 ausente: YAML nao parseado");
// Asserts estaticos dos DOIS smoke (padrao proibido nos
// dois, nao so presenca num): foi assim que o
// InstallLocation com aspas sobreviveu no E2E apos a
// correcao no smoke do instalador (pos-2.38.4).
{
  console.log("\n== asserts estaticos dos smoke (.ps1)");
  const ler = (f) => fs.readFileSync(path.join(raiz, f),
    "utf8").replace(/\r\n/g, "\n");
  const smoke = ler(".github/scripts/smoke-instalador.ps1");
  const e2e = ler(".github/scripts/smoke-updater-e2e.ps1");
  const wf = ler(".github/workflows/publicar-app.yml");
  const desk = ler("desktop/src-tauri/src/main.rs");
  const conf = ler("desktop/src-tauri/tauri.conf.json");
  const problemas = [];
  // v2.39.0: smoke fora do CI -- workflow nao pode voltar a
  // chamar os scripts nem subir artefato de diagnostico.
  for (const proibido of ["smoke-instalador.ps1",
      "smoke-updater-e2e.ps1", "Smoke do",
      "smoke-fst-diagnostico", "upload-artifact"]) {
    if (wf.includes(proibido))
      problemas.push(`workflow voltou a ter smoke: ${proibido}`);
  }
  for (const [nome, codigo] of [["smoke", smoke],
      ["e2e", e2e]]) {
    if (/= \$reg\.InstallLocation\s*$/m.test(codigo))
      problemas.push(`${nome}: InstallLocation cru (aspas ` +
        "do NSIS nao tiradas)");
    if (!codigo.includes("Trim().Trim('\"')"))
      problemas.push(`${nome}: sem Trim das aspas do ` +
        "InstallLocation");
    if (codigo.includes('"_?='))
      problemas.push(`${nome}: uninstall com _?= (residuo)`);
    if (!codigo.includes("[IO.FileShare]'ReadWrite, Delete'"))
      problemas.push(`${nome}: leitura de log sem ` +
        "FileShare Delete (bloqueia rotacao)");
    if (/Get-Content \$ArquivoLog/.test(codigo))
      problemas.push(`${nome}: Get-Content no log ` +
        "(bloqueia rotacao)");
    if (!codigo.includes("taskkill"))
      problemas.push(`${nome}: matar app sem taskkill /T`);
    // Tag #152: handle principal do .NET devolve a vigia
    // -siw com a principal escondida (--minimized).
    if (codigo.includes("MainWindowHandle"))
      problemas.push(`${nome}: MainWindowHandle (vigia ` +
        "-siw no lugar da principal escondida)");
    // Tag #156: falha sem anotacao ::error (excecao fora
    // do Falhar ou anotacao longa descartada).
    if (!codigo.includes("Substring(0, 900)"))
      problemas.push(`${nome}: anotacao ::error sem ` +
        "truncamento (longa demais pode ser descartada)");
  }
  // Contrato de invocacao: parametros do param() x
  // argumentos que o workflow passa.
  for (const [nome, codigo] of [["smoke", smoke],
      ["e2e", e2e]]) {
    // param() ate o ")" sozinho na linha (Parameter(...)
    // tem parenteses dentro); params sao [tipo]$Nome.
    const bloco = (codigo.match(
      /param\(\n([\s\S]*?)\n\)/) || [])[1] || "";
    const params = [...bloco.matchAll(
      /\[(?:string|switch|int|bool)\]\$(\w+)/g)]
      .map((m) => m[1]);
    const script = nome === "smoke"
      ? "smoke-instalador.ps1" : "smoke-updater-e2e.ps1";
    for (const linha of wf.split("\n")) {
      // So invocacao de verdade (& ...script -Arg ...),
      // args depois do nome do script.
      const inv = linha.match(
        new RegExp("&.*" + script.replace(".", "\\.") +
          "(.*)$"));
      if (!inv) continue;
      for (const arg of inv[1].matchAll(/\s-(\w+)\b/g)) {
        if (!params.includes(arg[1]) &&
            !["NoProfile", "ExecutionPolicy", "File"]
              .includes(arg[1]))
          problemas.push(`${nome}: workflow passa ` +
            `-${arg[1]} que nao existe no param()`);
      }
    }
  }
  // Strings cruzadas smoke x fonte do app/conf.
  if (!desk.includes("FST - Discord caseiro"))
    problemas.push("titulo da janela sumiu do desktop");
  const minSmoke = (smoke.match(
    /\[version\]'([0-9.]+)'/) || [])[1];
  const minConf = (conf.match(
    /"minimumWebview2Version":\s*"([0-9.]+)"/) || [])[1];
  if (minSmoke && minConf && minSmoke !== minConf)
    problemas.push(`WebView2 minimo diverge: smoke=` +
      `${minSmoke} conf=${minConf}`);
  if (problemas.length) {
    console.log(problemas.join("\n"));
    falhas.push("asserts estaticos dos smoke");
  } else console.log("ok (dois smoke, contrato, strings)");
}
// npm ci dry-run: lock dessincronizado so aparecia no CI.
passo("npm ci --dry-run (desktop)", "npm",
  ["ci", "--dry-run", "--ignore-scripts",
   "--fetch-timeout=60000", "--fetch-retries=1"],
  { cwd: path.join(raiz, "desktop") });
// Testes servidor + logica.
passo("cargo test servidor", cargo, ["test", "--locked"]);
passo("testes-logica", process.execPath, ["testes-logica.mjs"]);
// Desktop: testes de verdade (Linux) + check alvo Windows
// (compila cfg(windows) e os testes; link MSVC so no CI).
passo("cargo test desktop", cargo,
  ["test", "--locked", "--manifest-path",
   "desktop/src-tauri/Cargo.toml"],
  // Linux: rust-lld nao acha as libs GTK/WebKit do sistema
  // (link falha mesmo com .so presente); cc acha. Sem isto o
  // passo falhava local por ambiente, nao por codigo.
  process.platform === "linux"
    ? { env: { RUSTFLAGS: "-C linker=cc" } } : {});
// Toolchain pinada (rust-toolchain.toml) nao traz o alvo
// Windows; a stable local traz. Sem ela, aviso nomeado.
passo("cargo check desktop alvo Windows (testes)", cargo,
  ["check", "--tests", "--locked", "--target",
   "x86_64-pc-windows-gnu", "--manifest-path",
   "desktop/src-tauri/Cargo.toml"],
  { env: { RUSTUP_TOOLCHAIN: "stable" } });
// cfg(windows) do SERVIDOR tambem compila local (antes so
// o desktop; servidor Windows so quebrava no runner).
passo("cargo check servidor alvo Windows (testes)", cargo,
  ["check", "--tests", "--locked", "--target",
   "x86_64-pc-windows-gnu"],
  { env: { RUSTUP_TOOLCHAIN: "stable" } });
// Logica em copia CRLF (checkout Windows simulado).
{
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "fst-crlf-"));
  try {
    fs.cpSync(raiz, tmp, { recursive: true, filter: (src) =>
      !/[/\\](target|node_modules|\.git)([/\\]|$)/.test(src) });
    // Todos .ps1/.bat p/ CRLF, como o checkout Windows
    // (.gitattributes eol=crlf); parse dos .ps1 convertidos.
    const converter = ["testes-logica.mjs", "web/app.js"];
    const andar = (dir) => {
      for (const e of fs.readdirSync(dir,
          { withFileTypes: true })) {
        const p = path.join(dir, e.name);
        if (e.isDirectory()) andar(p);
        else if (/\.(ps1|bat)$/.test(e.name))
          converter.push(path.relative(tmp, p));
      }
    };
    andar(tmp);
    for (const rel of converter) {
      const p = path.join(tmp, rel);
      fs.writeFileSync(p, fs.readFileSync(p, "utf8")
        .replace(/\r?\n/g, "\r\n"));
    }
    passo("testes-logica em copia CRLF", process.execPath,
      ["testes-logica.mjs"], { cwd: tmp });
    if (pwsh) {
      for (const rel of converter
          .filter((f) => f.endsWith(".ps1")))
        parsePs(path.join(tmp, rel));
    }
  } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
}
if (!rapido) {
  passo("cargo build release servidor", cargo,
    ["build", "--release", "--locked"]);
  const bin = path.join(raiz, "target/release",
    process.platform === "win32" ? "fst.exe"
      : "fst");
  // CI repete a integracao uma vez (flake de tempo conhecido).
  // TEMP com espaco e acento, igual ao CI (quoting de
  // caminho de usuario real).
  const tmpUsuario = fs.mkdtempSync(path.join(os.tmpdir(),
    "fst pasta com espaco e acento ç-"));
  const envInt = { FST_BIN: bin, TEMP: tmpUsuario,
    TMP: tmpUsuario, TMPDIR: tmpUsuario };
  try {
    if (!passo("testes-integracao", process.execPath,
        ["testes-integracao.mjs"], { env: envInt })) {
      falhas.pop();
      repetiuIntegracao = true;
      passo("testes-integracao (repeticao, igual ao CI)",
        process.execPath, ["testes-integracao.mjs"],
        { env: envInt });
    }
  } finally {
    fs.rmSync(tmpUsuario, { recursive: true, force: true });
  }
}
console.log("\n== Resumo conferir-ci-local" +
  (rapido ? " (--rapido: SEM build release/integracao)" : "") +
  (repetiuIntegracao
    ? " (integracao repetida 1x por flake, igual ao CI)" : ""));
for (const a of avisos) console.log(`AVISO: ${a}`);
if (avisos.length && !permitirAvisos) {
  falhas.push("avisos sem --permitir-avisos (incompleto " +
    "nao e verde)");
}
console.log("SO no Windows/GitHub (nao provado aqui): bundle " +
  "NSIS, cargo test MSVC, docker/coturn do CI, " +
  "assinar/promover. Sem smoke no CI desde a v2.39.0: " +
  "abertura do app nao e provada no CI.");
if (falhas.length) {
  console.log(`FALHOU: ${falhas.join("; ")}`);
  process.exit(1);
}
console.log("Tudo que da p/ reproduzir localmente passou.");
