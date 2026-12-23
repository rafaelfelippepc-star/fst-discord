// Prevencao estrutural (pedido do Rafael, 2026-12-23, apos
// falhas repetidas de tag no GitHub): reproduz LOCALMENTE
// todos os passos do CI que da p/ reproduzir fora do
// Windows/GitHub, ANTES de entregar/publicar qualquer pacote.
// Uso: node conferir-ci-local.mjs [--rapido]
//   padrao: tudo (servidor, desktop, logica, integracao,
//     lint Node/PowerShell/shell, YAML, copia CRLF)
//   --rapido: sem integracao nem build release
// O que SO roda no Windows/GitHub (declarado no fim, nunca
// fingido): bundle NSIS, smoke do instalador, smoke do
// updater E2E, cargo test MSVC, docker/coturn do CI,
// assinar/promover release. Ferramenta ausente aqui (pwsh,
// shellcheck) vira AVISO nomeado, nao silencio.
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const raiz = path.dirname(fileURLToPath(import.meta.url));
const rapido = process.argv.includes("--rapido");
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
    env: { ...process.env, ...(opcoes.env || {}) },
    shell: process.platform === "win32",
  });
  if (r.status !== 0) falhas.push(nome);
  return r.status === 0;
}
const cargo = fs.existsSync(path.join(os.homedir(),
  ".cargo/bin/cargo")) && process.platform !== "win32"
  ? path.join(os.homedir(), ".cargo/bin/cargo") : "cargo";

// Lint Node (mesmos arquivos do workflow).
for (const f of ["PUBLICAR-VERSAO.mjs", "testes-logica.mjs",
  "testes-integracao.mjs", "conferir-ci-local.mjs",
  "web/app.js", "web/sw.js", "desktop/src/main.js"]) {
  passo(`node --check ${f}`, process.execPath, ["--check", f]);
}
// Lint PowerShell (parse, igual ao workflow).
const ps1 = [".github/scripts/smoke-instalador.ps1",
  ".github/scripts/smoke-updater-e2e.ps1",
  "PUBLICAR-LINK.ps1", "PUBLICAR-VERSAO.ps1"];
if (tem("pwsh")) {
  for (const f of ps1) {
    passo(`parse PowerShell ${f}`, "pwsh", ["-NoProfile",
      "-Command",
      `$e=$null;[void][System.Management.Automation.PSParser]::Tokenize((Get-Content -Raw '${f}'),[ref]$e);if($e){$e|ForEach-Object{$_.Message};exit 1}`]);
  }
} else avisos.push("pwsh ausente: parse PowerShell nao rodou");
// Lint shell + shellcheck pinado quando presente.
for (const f of ["iniciar.sh", "iniciar-com-link.sh",
  "instalar-na-nuvem.sh"]) {
  passo(`bash -n ${f}`, "bash", ["-n", f]);
}
if (tem("shellcheck")) {
  passo("shellcheck -S warning", "shellcheck",
    ["-S", "warning", "iniciar.sh", "iniciar-com-link.sh",
     "instalar-na-nuvem.sh"]);
} else avisos.push("shellcheck ausente: lint shell parcial");
// YAML do workflow/compose/dependabot (python3+pyyaml).
if (tem("python3")) {
  passo("YAML workflow/compose/dependabot", "python3", ["-c",
    "import yaml,sys; [yaml.safe_load(open(f)) for f in sys.argv[1:]]",
    ".github/workflows/publicar-app.yml",
    "docker-compose.yml", ".github/dependabot.yml"]);
} else avisos.push("python3 ausente: YAML nao parseado");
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
// Logica em copia CRLF (checkout Windows simulado).
{
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "fst-crlf-"));
  try {
    fs.cpSync(raiz, tmp, { recursive: true, filter: (src) =>
      !/[/\\](target|node_modules|\.git)([/\\]|$)/.test(src) });
    for (const rel of ["testes-logica.mjs", "web/app.js",
      ".github/scripts/smoke-instalador.ps1"]) {
      const p = path.join(tmp, rel);
      fs.writeFileSync(p, fs.readFileSync(p, "utf8")
        .replace(/\r?\n/g, "\r\n"));
    }
    passo("testes-logica em copia CRLF", process.execPath,
      ["testes-logica.mjs"], { cwd: tmp });
  } finally { fs.rmSync(tmp, { recursive: true, force: true }); }
}
if (!rapido) {
  passo("cargo build release servidor", cargo,
    ["build", "--release", "--locked"]);
  const bin = path.join(raiz, "target/release",
    process.platform === "win32" ? "fst.exe"
      : "fst");
  // CI repete a integracao uma vez (flake de tempo conhecido).
  if (!passo("testes-integracao", process.execPath,
      ["testes-integracao.mjs"], { env: { FST_BIN: bin } })) {
    falhas.pop();
    passo("testes-integracao (repeticao, igual ao CI)",
      process.execPath, ["testes-integracao.mjs"],
      { env: { FST_BIN: bin } });
  }
}
console.log("\n== Resumo conferir-ci-local");
for (const a of avisos) console.log(`AVISO: ${a}`);
console.log("SO no Windows/GitHub (nao provado aqui): bundle " +
  "NSIS, smoke do instalador, smoke do updater E2E, cargo " +
  "test MSVC, docker/coturn do CI, assinar/promover.");
if (falhas.length) {
  console.log(`FALHOU: ${falhas.join("; ")}`);
  process.exit(1);
}
console.log("Tudo que da p/ reproduzir localmente passou.");
