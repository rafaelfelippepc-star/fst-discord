# Smoke do updater PONTA A PONTA (2.38.0 item 1).
#
# O smoke do instalador so prova o CHECK com proxy morto
# (hermetico): download pelo plugin, requireSignedVersion,
# instalacao NSIS passiva e relancamento --atualizado nunca
# rodavam juntos antes de publicar. Aqui o exercicio e real,
# no runner Windows, SEM segredo real e SEM hook no app
# distribuido:
#   1. gera chave minisign SINTETICA descartavel no temp do
#      job (senha aleatoria, nunca impressa; apagada no fim);
#   2. compila a variante A (versao atual) e a variante B
#      (patch+1 ficticia) do MESMO codigo, com o tauri.conf
#      temporariamente apontando p/ endpoint LOCAL
#      http://127.0.0.1:<porta>/latest.json, pubkey sintetica
#      e dangerousInsecureTransportProtocol SO na variante
#      de teste (o app distribuido segue HTTPS/GitHub, sem
#      essa opcao; requireSignedVersion e allowDowngrades
#      ficam como no conf real);
#   3. assina o instalador B com a chave sintetica e
#      --app-version B (a amarra que o requireSignedVersion
#      confere) e serve latest.json + instalador B num
#      servidor Node local que registra cada GET;
#   4. instala A silencioso, abre o app, espera o dialogo
#      "FST - atualizacao" e clica "Atualizar agora" via
#      UI Automation (estimulo --configuracoes se a oferta
#      adiar por janela fora de foco);
#   5. prova: GET do latest.json E do instalador no log do
#      servidor, DisplayVersion vira B, o app relanca
#      --atualizado visivel e a tela local inicializa na
#      versao B no log.
# O tauri.conf.json e o instalador pre-existente na pasta
# bundle (a variante A tem o mesmo nome do instalador da
# release) sao restaurados no finally com conferencia de
# SHA-256: o passo seguinte do workflow sobe/assina os
# bytes originais, nao os da variante.
#
# Limites honestos: o endpoint e HTTP local (o transporte
# HTTPS/GitHub em si nao e exercitado; quem o cobre e o
# conferir-release + o check hermetico do outro smoke) e a
# chave e sintetica (a assinatura real segue so no passo de
# assinar, com o segredo). O clique e UI Automation de
# verdade: se o dialogo nao aparecer/clicar no prazo, o
# smoke FALHA com diagnostico (nao vira aviso).
#
# SO CI, como o smoke do instalador: instala/desinstala de
# verdade e exige ambiente limpo (sem FST instalado/config).
param(
  [Parameter(Mandatory = $true)][string]$Versao,
  [string]$PastaDiagnostico = '',
  [switch]$PermitirForaDoCi
)
$ErrorActionPreference = 'Stop'

if ($env:CI -ne 'true' -and -not $PermitirForaDoCi) {
  throw 'Smoke updater E2E so roda no CI (instala/atualiza de verdade).'
}
if ($Versao -notmatch '^([0-9]+)\.([0-9]+)\.([0-9]+)$') {
  throw "Versao invalida p/ o smoke E2E: $Versao"
}
$VersaoB = "$($Matches[1]).$($Matches[2]).$([int]$Matches[3] + 1)"
$Raiz = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$ConfTauri = Join-Path $Raiz 'desktop\src-tauri\tauri.conf.json'
$PastaBundle = Join-Path $Raiz `
  'desktop\src-tauri\target\release\bundle\nsis'
$TauriCmd = Join-Path $Raiz 'desktop\node_modules\.bin\tauri.cmd'
if (-not (Test-Path $TauriCmd)) {
  throw 'CLI do Tauri nao encontrada (rode npm ci em desktop/ antes).'
}
$PastaConfig = Join-Path $env:APPDATA 'com.fst.discordcaseiro'
$ArquivoConfig = Join-Path $PastaConfig 'config.json'
$ArquivoLog = Join-Path $PastaConfig 'fst-desktop.log'
if (-not $PastaDiagnostico) {
  $baseDiag = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { $env:TEMP }
  $PastaDiagnostico = Join-Path $baseDiag 'smoke-fst-diagnostico'
}
$baseTemp = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { $env:TEMP }
$Temp = Join-Path $baseTemp `
  "fst-updater-e2e-$([guid]::NewGuid().ToString('N'))"
$Servido = Join-Path $Temp 'servido'
New-Item -ItemType Directory -Force -Path $Servido | Out-Null
$script:Servidor = $null
$script:PastaInstalacao = $null
$script:ConfBackup = $null
$script:ConfHash = $null
$script:InstaladorBackup = $null
$script:InstaladorHash = $null
$script:InstaladorOriginal = Join-Path $PastaBundle `
  "FST_${Versao}_x64-setup.exe"
$script:ProxyAmbienteSalvo = @{}
foreach ($nome in 'HTTPS_PROXY', 'HTTP_PROXY', 'https_proxy',
    'http_proxy', 'NO_PROXY', 'no_proxy') {
  $script:ProxyAmbienteSalvo[$nome] =
    [Environment]::GetEnvironmentVariable($nome)
}

if (-not ('FstE2EWin32' -as [type])) {
  Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class FstE2EWin32 {
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int max);
  public delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")]
  public static extern bool EnumWindows(EnumProc cb, IntPtr p);
  [DllImport("user32.dll")]
  public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  public static string Titulo(IntPtr h) {
    var s = new StringBuilder(512);
    GetWindowTextW(h, s, s.Capacity);
    return s.ToString();
  }
  public static IntPtr JanelaDoProcesso(int pidAlvo, string titulo) {
    IntPtr achada = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr p) {
      uint pid; GetWindowThreadProcessId(h, out pid);
      if ((int)pid == pidAlvo && Titulo(h) == titulo) {
        achada = h; return false;
      }
      return true;
    }, IntPtr.Zero);
    return achada;
  }
}
'@
}

function Falhar([string]$Mensagem) {
  $curta = if ($Mensagem.Length -gt 900) {
    $Mensagem.Substring(0, 900) + '...' } else { $Mensagem }
  $esc = $curta -replace '%', '%25' -replace "`r", '%0D' `
    -replace "`n", '%0A'
  Write-Host "::error title=Smoke updater E2E FST::$esc"
  throw "Smoke updater E2E: $Mensagem"
}
function Registro-FST {
  foreach ($hive in 'HKCU:', 'HKLM:',
      'HKLM:\Software\WOW6432Node') {
    $base = if ($hive -like '*WOW6432Node') { $hive }
      else { "$hive\Software" }
    $chaves = Get-ChildItem `
      "$base\Microsoft\Windows\CurrentVersion\Uninstall" `
      -ErrorAction SilentlyContinue
    foreach ($chave in $chaves) {
      $reg = Get-ItemProperty $chave.PSPath `
        -ErrorAction SilentlyContinue
      if ($reg -and $reg.DisplayName -match '^FST(\s|$)') { return $reg }
    }
  }
  return $null
}
function Ler-Log {
  if (-not (Test-Path $ArquivoLog)) { return '' }
  # FileShare.Delete: ler o log nao pode bloquear o rename
  # da rotacao do app (tag v2.38.2 #137).
  $fluxo = [IO.FileStream]::new($ArquivoLog,
    [IO.FileMode]::Open, [IO.FileAccess]::Read,
    [IO.FileShare]'ReadWrite, Delete')
  try {
    $leitor = [IO.StreamReader]::new($fluxo,
      [Text.Encoding]::UTF8)
    return $leitor.ReadToEnd()
  } finally { $fluxo.Dispose() }
}
function Matar-AppE2E {
  if (-not $script:PastaInstalacao) { return }
  $procs = @(Get-Process -ErrorAction SilentlyContinue |
    Where-Object {
      try {
        $_.Path -and
          $_.Path.StartsWith($script:PastaInstalacao)
      } catch { $false }
    })
  foreach ($proc in $procs) {
    # Arvore inteira (neto WebView2 segura arquivo); igual
    # ao Matar-Arvore do smoke do instalador.
    & taskkill.exe /PID $proc.Id /T /F 2>$null | Out-Null
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
  }
}
function Compilar-Variante([string]$VersaoVariante,
    [string]$Pubkey, [int]$Porta) {
  # Conf da variante a partir do backup original (sem
  # deriva entre A e B): so versao/pubkey/endpoint e o
  # transporte inseguro LOCAL mudam.
  $conf = [IO.File]::ReadAllText($script:ConfBackup) |
    ConvertFrom-Json
  $conf.version = $VersaoVariante
  $conf.plugins.updater.pubkey = $Pubkey
  $conf.plugins.updater.endpoints =
    @("http://127.0.0.1:$Porta/latest.json")
  $conf.plugins.updater |
    Add-Member -NotePropertyName dangerousInsecureTransportProtocol `
      -NotePropertyValue $true -Force
  [IO.File]::WriteAllText($ConfTauri,
    ($conf | ConvertTo-Json -Depth 10),
    [Text.UTF8Encoding]::new($false))
  Write-Host "Smoke E2E: compilando variante v$VersaoVariante (endpoint local, chave sintetica)..."
  Push-Location (Join-Path $Raiz 'desktop')
  try {
    # Out-Host: sem ele o stdout do npm vira retorno da
    # funcao junto com o caminho do instalador.
    npm run build -- --no-sign --bundles nsis -- --locked | Out-Host
    if ($LASTEXITCODE -ne 0) {
      Falhar "build da variante v$VersaoVariante falhou"
    }
  } finally { Pop-Location }
  $gerado = Join-Path $PastaBundle `
    "FST_${VersaoVariante}_x64-setup.exe"
  if (-not (Test-Path $gerado)) {
    Falhar "instalador da variante v$VersaoVariante nao gerado"
  }
  $copia = Join-Path $Temp "FST_${VersaoVariante}_x64-setup.exe"
  Copy-Item $gerado $copia -Force
  return $copia
}

$sucesso = $false
try {
  if (Registro-FST) {
    throw 'Ja existe FST instalado; smoke E2E exige ambiente limpo.'
  }
  if (Test-Path $ArquivoConfig) {
    throw "Ja existe config em $ArquivoConfig; smoke E2E nao sobrescreve."
  }
  # Backups com hash: conf + instalador da release na pasta
  # bundle (a variante A sobrescreve o mesmo nome).
  $script:ConfBackup = Join-Path $Temp 'tauri.conf.json.bak'
  Copy-Item $ConfTauri $script:ConfBackup -Force
  $script:ConfHash =
    (Get-FileHash $ConfTauri -Algorithm SHA256).Hash
  if (Test-Path $script:InstaladorOriginal) {
    $script:InstaladorBackup =
      Join-Path $Temp 'instalador-original.exe'
    Copy-Item $script:InstaladorOriginal `
      $script:InstaladorBackup -Force
    $script:InstaladorHash = (Get-FileHash `
      $script:InstaladorOriginal -Algorithm SHA256).Hash
  }
  # Chave sintetica descartavel (nunca a real, nunca impressa).
  $senha = [guid]::NewGuid().ToString('N')
  $chavePrivada = Join-Path $Temp 'chave-sintetica.key'
  & $TauriCmd signer generate --ci -w $chavePrivada -p $senha |
    Out-Null
  if ($LASTEXITCODE -ne 0 -or
      -not (Test-Path "$chavePrivada.pub")) {
    Falhar 'geracao da chave sintetica falhou'
  }
  $pubkey = (Get-Content -Raw "$chavePrivada.pub").Trim()
  # Porta livre p/ o servidor local.
  $ouvinte = [Net.Sockets.TcpListener]::new(
    [Net.IPAddress]::Loopback, 0)
  $ouvinte.Start()
  $porta = $ouvinte.LocalEndpoint.Port
  $ouvinte.Stop()

  $instaladorA = Compilar-Variante $Versao $pubkey $porta
  $instaladorB = Compilar-Variante $VersaoB $pubkey $porta
  # Conf volta ja: o resto do exercicio nao compila nada.
  Copy-Item $script:ConfBackup $ConfTauri -Force

  # Assina B com a chave sintetica, amarrada a versao B.
  $setupB = Join-Path $Servido "FST_${VersaoB}_x64-setup.exe"
  Copy-Item $instaladorB $setupB -Force
  $env:TAURI_SIGNING_PRIVATE_KEY =
    Get-Content -Raw $chavePrivada
  $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = $senha
  try {
    & $TauriCmd signer sign --app-version $VersaoB $setupB |
      Out-Null
    if ($LASTEXITCODE -ne 0 -or -not (Test-Path "$setupB.sig")) {
      Falhar 'assinatura sintetica do instalador B falhou'
    }
  } finally {
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY `
      -ErrorAction SilentlyContinue
    Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD `
      -ErrorAction SilentlyContinue
  }
  $assinatura = (Get-Content -Raw "$setupB.sig").Trim()
  $latest = [ordered]@{
    version = $VersaoB
    notes = 'Atualizacao de teste do smoke E2E do updater.'
    pub_date = (Get-Date).ToUniversalTime().ToString('o')
    platforms = [ordered]@{
      'windows-x86_64' = [ordered]@{
        signature = $assinatura
        url = "http://127.0.0.1:$porta/FST_${VersaoB}_x64-setup.exe"
      }
    }
  }
  [IO.File]::WriteAllText((Join-Path $Servido 'latest.json'),
    ($latest | ConvertTo-Json -Depth 5),
    [Text.UTF8Encoding]::new($false))

  # Servidor local que registra cada GET (a prova do
  # download e o log dele, nao o log do app).
  $pedidos = Join-Path $Temp 'pedidos.log'
  $servidorJs = Join-Path $Temp 'servidor.cjs'
  [IO.File]::WriteAllText($servidorJs, @"
const http = require('http');
const fs = require('fs');
const path = require('path');
const pasta = process.argv[2];
const pedidos = process.argv[3];
const porta = Number(process.argv[4]);
http.createServer((req, res) => {
  fs.appendFileSync(pedidos, 'GET ' + req.url + '\n');
  const nome = path.basename(decodeURIComponent(req.url));
  const arquivo = path.join(pasta, nome);
  if (!fs.existsSync(arquivo)) { res.writeHead(404); res.end(); return; }
  res.writeHead(200, { 'Content-Type': 'application/octet-stream' });
  fs.createReadStream(arquivo).pipe(res);
}).listen(porta, '127.0.0.1');
"@, [Text.UTF8Encoding]::new($false))
  $script:Servidor = Start-Process node -PassThru `
    -WindowStyle Hidden `
    -ArgumentList @($servidorJs, $Servido, $pedidos, $porta) `
    -RedirectStandardOutput (Join-Path $Temp 'servidor.out') `
    -RedirectStandardError (Join-Path $Temp 'servidor.err')
  $prazoServidor = (Get-Date).AddSeconds(30)
  $servidorOk = $false
  while ((Get-Date) -lt $prazoServidor) {
    if ($script:Servidor.HasExited) { break }
    try {
      $cliente = [Net.Sockets.TcpClient]::new()
      $cliente.Connect('127.0.0.1', $porta)
      $cliente.Close()
      $servidorOk = $true; break
    } catch { Start-Sleep -Milliseconds 400 }
  }
  if (-not $servidorOk) {
    Falhar 'servidor local do latest.json nao subiu'
  }

  # Ambiente do app: sem proxy (o endpoint e loopback) e
  # bypass explicito; restaurado no finally.
  foreach ($nome in 'HTTPS_PROXY', 'HTTP_PROXY', 'https_proxy',
      'http_proxy') {
    Remove-Item "Env:$nome" -ErrorAction SilentlyContinue
  }
  $env:NO_PROXY = '127.0.0.1,localhost'
  $env:no_proxy = '127.0.0.1,localhost'

  # Config semeada minima (localhost, sem autostart) e
  # marcador no log p/ recortar o trecho do exercicio.
  New-Item -ItemType Directory -Force -Path $PastaConfig | Out-Null
  $cfg = [ordered]@{
    server_url = 'http://localhost:3000'
    ptt_shortcut = ''; ptt_mouse = ''; mute_shortcut = ''
    deafen_shortcut = ''; autostart = $false
    autostart_minimized = $true; minimize_to_tray = $true
    update_defer_voice = $true; game_presence = $false
    game_extra = @()
  }
  [IO.File]::WriteAllText($ArquivoConfig,
    ($cfg | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
  $marcador = "SMOKE-E2E-$([guid]::NewGuid().ToString('N'))"
  [IO.File]::AppendAllText($ArquivoLog, "$marcador`n",
    [Text.UTF8Encoding]::new($false))

  # Instala A e abre.
  $inst = Start-Process $instaladorA -ArgumentList @('/S') -PassThru
  if (-not $inst.WaitForExit(240000) -or $inst.ExitCode -ne 0) {
    Falhar "instalacao silenciosa da variante A falhou (codigo $($inst.ExitCode))"
  }
  $reg = Registro-FST
  if (-not $reg -or $reg.DisplayVersion -ne $Versao) {
    Falhar "variante A instalada com DisplayVersion $($reg.DisplayVersion), esperado $Versao"
  }
  # InstallLocation do NSIS vem ENTRE ASPAS (tag v2.38.1
  # #134 no outro smoke; irmao aqui achado na auditoria
  # pos-2.38.4: sem tirar as aspas o Get-ChildItem morria
  # e a limpeza nao desinstalava a variante A).
  $script:PastaInstalacao = ([string]$reg.InstallLocation).Trim().Trim('"')
  $exe = @(Get-ChildItem $script:PastaInstalacao -Filter '*.exe' |
    Where-Object { $_.Name -notlike 'uninstall*' })[0].FullName
  Write-Host "Smoke E2E: variante A v$Versao instalada; abrindo (endpoint local 127.0.0.1:$porta)..."
  $app = Start-Process $exe -PassThru

  # Espera o dialogo e clica "Atualizar agora". A oferta
  # pode adiar se a janela nao estiver na frente: traz p/
  # frente a cada volta e, a cada ~30s sem dialogo, a
  # segunda abertura --configuracoes e o estimulo (abre
  # janela visivel e dispara a pendente).
  Add-Type -AssemblyName UIAutomationClient
  Add-Type -AssemblyName UIAutomationTypes
  # 600s: check adiado (janela fora de foco) + minimo de
  # 5 min entre checks pode empurrar o dialogo p/ ~5-6 min.
  $prazoDialogo = (Get-Date).AddSeconds(600)
  $ultimoEstimulo = Get-Date
  $clicou = $false
  while ((Get-Date) -lt $prazoDialogo) {
    if ($app.HasExited) {
      Falhar "app A encerrou antes do dialogo de atualizacao (codigo $($app.ExitCode))"
    }
    $hwndMain = [FstE2EWin32]::JanelaDoProcesso(
      $app.Id, 'FST - Discord caseiro')
    if ($hwndMain -ne 0) {
      [void][FstE2EWin32]::SetForegroundWindow($hwndMain)
    }
    $condicao = [System.Windows.Automation.PropertyCondition]::new(
      [System.Windows.Automation.AutomationElement]::ProcessIdProperty,
      $app.Id)
    $janelas = [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
      [System.Windows.Automation.TreeScope]::Children, $condicao)
    foreach ($janela in $janelas) {
      if ($janela.Current.Name -ne 'FST — atualização') { continue }
      $botoes = $janela.FindAll(
        [System.Windows.Automation.TreeScope]::Descendants,
        [System.Windows.Automation.PropertyCondition]::new(
          [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
          [System.Windows.Automation.ControlType]::Button))
      foreach ($botao in $botoes) {
        if ($botao.Current.Name -match '^&?Atualizar agora$' -and
            $botao.Current.IsEnabled) {
          $padrao = $null
          if ($botao.TryGetCurrentPattern(
              [System.Windows.Automation.InvokePattern]::Pattern,
              [ref]$padrao)) {
            Write-Host 'Smoke E2E: dialogo de atualizacao aberto; clicando Atualizar agora.'
            $padrao.Invoke()
            $clicou = $true
            break
          }
        }
      }
      if ($clicou) { break }
    }
    if ($clicou) { break }
    if (((Get-Date) - $ultimoEstimulo).TotalSeconds -ge 30) {
      $ultimoEstimulo = Get-Date
      $segundo = Start-Process $exe `
        -ArgumentList @('--configuracoes') -PassThru
      [void]$segundo.WaitForExit(20000)
    }
    Start-Sleep -Milliseconds 900
  }
  if (-not $clicou) {
    Falhar 'dialogo de atualizacao nao apareceu/clicou em 600s (ver log no diagnostico)'
  }

  # Download + instalacao + relancamento: prova pelo log do
  # servidor (GETs), pelo registro (versao B) e pelo log do
  # app (abertura B --atualizado, tela local B).
  $prazoFim = (Get-Date).AddSeconds(420)
  $provado = $false
  while ((Get-Date) -lt $prazoFim) {
    $pedidosTexto = if (Test-Path $pedidos) {
      Get-Content -Raw $pedidos } else { '' }
    $regAgora = Registro-FST
    $log = Ler-Log
    $trecho = $log.Substring(
      [Math]::Max(0, $log.LastIndexOf($marcador)))
    if ($pedidosTexto -match 'GET /latest\.json' -and
        $pedidosTexto -match "GET /FST_${VersaoB}_x64-setup\.exe" -and
        $regAgora -and $regAgora.DisplayVersion -eq $VersaoB -and
        $trecho -match [regex]::Escape(
          "abrindo FST desktop v$VersaoB") -and
        $trecho -match '--atualizado' -and
        $trecho -match [regex]::Escape(
          "tela local inicializou (janela main, versao $VersaoB)")) {
      $provado = $true; break
    }
    Start-Sleep -Seconds 2
  }
  if (-not $provado) {
    $pedidosTexto = if (Test-Path $pedidos) {
      Get-Content -Raw $pedidos } else { '(nenhum)' }
    Falhar "atualizacao ponta a ponta nao provou em 420s (pedidos ao servidor: $pedidosTexto; DisplayVersion: $((Registro-FST).DisplayVersion); esperado GET latest.json + GET instalador B + versao $VersaoB + relancamento --atualizado)"
  }
  if ((Ler-Log) -match '(?i)\bpanic\b|panicou|panicked') {
    Falhar 'panic no log durante a atualizacao ponta a ponta'
  }
  $sucesso = $true
  Write-Host "Smoke updater E2E OK: check local, download assinado (requireSignedVersion), instalacao NSIS e relancamento --atualizado provados (v$Versao -> v$VersaoB ficticia, chave sintetica)."
} catch {
  if ($_.Exception.Message -notlike 'Smoke updater E2E:*') {
    $linha = ''
    if ($_.InvocationInfo) {
      $linha = " (linha $($_.InvocationInfo.ScriptLineNumber))"
    }
    $msg = "$($_.Exception.Message)$linha"
    $curta = if ($msg.Length -gt 900) {
      $msg.Substring(0, 900) + '...' } else { $msg }
    $esc = $curta -replace '%', '%25' -replace "`r", '%0D' `
      -replace "`n", '%0A'
    Write-Host "::error title=Smoke updater E2E FST::$esc"
  }
  try {
    New-Item -ItemType Directory -Force `
      -Path $PastaDiagnostico | Out-Null
    foreach ($arq in $ArquivoLog, $ArquivoConfig,
        (Join-Path $Temp 'pedidos.log'),
        (Join-Path $Temp 'servidor.err')) {
      if (Test-Path $arq) {
        Copy-Item $arq (Join-Path $PastaDiagnostico `
          ("e2e-" + (Split-Path $arq -Leaf))) -Force `
          -ErrorAction SilentlyContinue
      }
    }
    Write-Host "::group::Smoke updater E2E diagnostico"
    Write-Host $_.Exception.Message
    $logDiag = Ler-Log
    if ($logDiag) {
      ($logDiag -split "`n" | Select-Object -Last 60) |
        ForEach-Object { Write-Host $_ }
    }
    Write-Host '::endgroup::'
  } catch { }
  throw
} finally {
  # Limpeza: app fora, desinstala, servidor fora, chave
  # sintetica apagada com o temp, conf/instalador originais
  # restaurados e conferidos por hash, proxy do ambiente
  # de volta. Nada da variante vaza p/ os passos seguintes.
  try { Matar-AppE2E } catch { }
  try {
    if ($script:PastaInstalacao) {
      $desinstalador = Join-Path $script:PastaInstalacao `
        'uninstall.exe'
      if (Test-Path $desinstalador) {
        # Sem _?= (2.38.4): copia temp apaga a pasta toda;
        # pai sai cedo, poll ate o exe sumir.
        $des = Start-Process $desinstalador -PassThru `
          -ArgumentList '/S'
        [void]$des.WaitForExit(120000)
        $prazoLimpeza = (Get-Date).AddSeconds(60)
        while ((Get-Date) -lt $prazoLimpeza -and
            ((Test-Path (Join-Path $script:PastaInstalacao `
              'fst-desktop.exe')) -or (Registro-FST))) {
          Start-Sleep -Milliseconds 500
        }
      }
    }
  } catch { }
  try {
    if ($script:Servidor -and -not $script:Servidor.HasExited) {
      Stop-Process -Id $script:Servidor.Id -Force `
        -ErrorAction SilentlyContinue
    }
  } catch { }
  foreach ($arq in $ArquivoConfig, $ArquivoLog) {
    Remove-Item $arq -Force -ErrorAction SilentlyContinue
  }
  if ($script:ConfBackup -and (Test-Path $script:ConfBackup)) {
    Copy-Item $script:ConfBackup $ConfTauri -Force
    $hashAgora = (Get-FileHash $ConfTauri -Algorithm SHA256).Hash
    if ($hashAgora -ne $script:ConfHash) {
      throw 'Smoke updater E2E: tauri.conf.json nao restaurou (hash divergente); nada segue p/ assinar/publicar.'
    }
  }
  if ($script:InstaladorBackup) {
    Copy-Item $script:InstaladorBackup `
      $script:InstaladorOriginal -Force
    $hashAgora = (Get-FileHash $script:InstaladorOriginal `
      -Algorithm SHA256).Hash
    if ($hashAgora -ne $script:InstaladorHash) {
      throw 'Smoke updater E2E: instalador da release nao restaurou (hash divergente); nada segue p/ assinar/publicar.'
    }
  } elseif (Test-Path $script:InstaladorOriginal) {
    # Nao havia instalador antes: a variante A nao fica.
    Remove-Item $script:InstaladorOriginal -Force `
      -ErrorAction SilentlyContinue
  }
  foreach ($nome in $script:ProxyAmbienteSalvo.Keys) {
    $valor = $script:ProxyAmbienteSalvo[$nome]
    if ($null -eq $valor) {
      Remove-Item "Env:$nome" -ErrorAction SilentlyContinue
    } else { Set-Item "Env:$nome" -Value $valor }
  }
  Remove-Item $Temp -Recurse -Force -ErrorAction SilentlyContinue
  if (-not $sucesso) {
    Write-Host 'Smoke updater E2E falhou; limpeza feita (ver diagnostico).'
  }
}
