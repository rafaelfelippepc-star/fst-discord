# Smoke do instalador/app de PC (pos-2.36.0 item 1).
#
# O CI compilava o NSIS mas NUNCA instalava nem abria o app:
# a 2.35.1 publicou verde e nao abria no PC de ninguem
# (panic antes da janela). Este smoke roda no runner Windows
# com o instalador recem-compilado (bundle de teste em
# push/PR e instalador da release em tag, ANTES de assinar/
# promover):
#   1. instala silencioso (/S) e confere registro/versao/exe;
#   2. abre o app com config semeada vazia, localhost e
#      tunel, conferindo processo vivo, janela criada e a
#      linha de abertura no log (sem panic novo);
#   3. instala POR CIMA (/S /UPDATE, como o updater) com
#      config semeada e confere que ela nao muda;
#   4. desinstala silencioso e confere exe/registro fora e
#      config PRESERVADA.
# Sem servidor FST de verdade e sem docker compose: localhost
# sem servidor e tunel falso sao justamente os cenarios de
# "procurando" que a tela local tem que aguentar.
#
# SO CI: instala/desinstala de verdade e mexe na pasta de
# config do usuario do runner. Fora do CI, exige a chave
# -PermitirForaDoCi e mesmo assim recusa se ja houver FST
# instalado ou config existente (nao destroi instalacao de
# ninguem p/ testar).
param(
  [Parameter(Mandatory = $true)][string]$Instalador,
  [Parameter(Mandatory = $true)][string]$Versao,
  [switch]$PermitirForaDoCi
)
$ErrorActionPreference = 'Stop'

if ($env:CI -ne 'true' -and -not $PermitirForaDoCi) {
  throw 'Smoke do instalador so roda no CI (instala/desinstala de verdade).'
}
if ($Versao -notmatch '^[0-9]+\.[0-9]+\.[0-9]+$') {
  throw "Versao invalida p/ o smoke: $Versao"
}
if (-not (Test-Path $Instalador)) {
  throw "Instalador nao encontrado: $Instalador"
}
$Instalador = (Resolve-Path $Instalador).Path
$PastaConfig = Join-Path $env:APPDATA 'com.fst.discordcaseiro'
$ArquivoConfig = Join-Path $PastaConfig 'config.json'
$ArquivoLog = Join-Path $PastaConfig 'fst-desktop.log'
$script:PastaInstalacao = $null
$script:ExeApp = $null

function Mostrar-Log {
  if (Test-Path $ArquivoLog) {
    Write-Host '--- fst-desktop.log (ultimas 60 linhas) ---'
    Get-Content $ArquivoLog -Tail 60 | ForEach-Object { Write-Host $_ }
    Write-Host '--- fim do log ---'
  } else {
    Write-Host "(sem log em $ArquivoLog)"
  }
}
function Falhar([string]$Mensagem) {
  Mostrar-Log
  throw "SMOKE FALHOU: $Mensagem"
}
function Registro-Desinstalacao {
  $chaves = @(
    'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
    'HKLM:\Software\Microsoft\Windows\CurrentVersion\Uninstall',
    'HKLM:\Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall'
  )
  foreach ($base in $chaves) {
    if (-not (Test-Path $base)) { continue }
    foreach ($chave in Get-ChildItem $base) {
      $props = Get-ItemProperty $chave.PSPath -ErrorAction SilentlyContinue
      if ($props -and $props.DisplayName -match '^FST(\s|$)') { return $props }
    }
  }
  return $null
}
function Esperar-Processo($Processo, [int]$Segundos, [string]$Oque) {
  if (-not $Processo.WaitForExit($Segundos * 1000)) {
    try { $Processo.Kill() } catch { }
    Falhar "$Oque nao terminou em ${Segundos}s"
  }
  if ($Processo.ExitCode -ne 0) {
    Falhar "$Oque saiu com codigo $($Processo.ExitCode)"
  }
}
function Conferir-Instalado([string]$Etapa) {
  $reg = Registro-Desinstalacao
  if (-not $reg) { Falhar "${Etapa}: FST nao aparece no registro de desinstalacao" }
  if ($reg.DisplayVersion -ne $Versao) {
    Falhar "${Etapa}: DisplayVersion $($reg.DisplayVersion) != $Versao"
  }
  $pasta = $reg.InstallLocation
  if (-not $pasta -or -not (Test-Path $pasta)) {
    Falhar "${Etapa}: InstallLocation ausente/inexistente ($pasta)"
  }
  $script:PastaInstalacao = $pasta
  $exes = @(Get-ChildItem $pasta -Filter '*.exe' |
    Where-Object { $_.Name -notlike 'uninstall*' })
  if ($exes.Count -ne 1) {
    Falhar "${Etapa}: esperava 1 exe do app em $pasta, achei $($exes.Count): $($exes.Name -join ', ')"
  }
  $script:ExeApp = $exes[0].FullName
  $versaoExe = $exes[0].VersionInfo.FileVersion
  if ($versaoExe -and -not $versaoExe.StartsWith($Versao)) {
    Falhar "${Etapa}: FileVersion do exe ($versaoExe) nao comeca com $Versao"
  }
  Write-Host "Smoke: $Etapa ok (exe $($exes[0].Name), versao $Versao)."
}
function Matar-App {
  # Filhos (WebView2) primeiro, depois o app; so processos
  # cujo exe esta na pasta de instalacao sao alvo direto.
  $alvos = @()
  if ($script:PastaInstalacao) {
    $alvos = @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
      try { $_.Path -and $_.Path.StartsWith($script:PastaInstalacao) }
      catch { $false }
    })
  }
  foreach ($proc in $alvos) {
    $filhos = @(Get-CimInstance Win32_Process `
      -Filter "ParentProcessId = $($proc.Id)" -ErrorAction SilentlyContinue)
    foreach ($filho in $filhos) {
      Stop-Process -Id $filho.ProcessId -Force -ErrorAction SilentlyContinue
    }
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
  }
  $prazo = (Get-Date).AddSeconds(20)
  while ((Get-Date) -lt $prazo) {
    $vivos = @()
    if ($script:PastaInstalacao) {
      $vivos = @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
        try { $_.Path -and $_.Path.StartsWith($script:PastaInstalacao) }
        catch { $false }
      })
    }
    if ($vivos.Count -eq 0) { return }
    Start-Sleep -Milliseconds 500
  }
  Falhar 'app nao encerrou p/ o smoke seguir (arquivo travado?)'
}
# Sem tipo [string]: $null viraria '' e a config vazia sumia.
function Semear-Config($ServerUrl) {
  if ($null -eq $ServerUrl) {
    Remove-Item $ArquivoConfig -Force -ErrorAction SilentlyContinue
    return
  }
  New-Item -ItemType Directory -Force -Path $PastaConfig | Out-Null
  $cfg = [ordered]@{
    server_url = $ServerUrl
    ptt_shortcut = ''; ptt_mouse = ''; mute_shortcut = ''
    deafen_shortcut = ''; autostart = $false
    autostart_minimized = $true; minimize_to_tray = $true
    update_defer_voice = $true; game_presence = $false
    game_extra = @()
  }
  [IO.File]::WriteAllText($ArquivoConfig,
    ($cfg | ConvertTo-Json), [Text.UTF8Encoding]::new($false))
}
function Contar-Aberturas {
  if (-not (Test-Path $ArquivoLog)) { return 0 }
  $texto = Get-Content -Raw $ArquivoLog
  return ([regex]::Matches($texto,
    [regex]::Escape("abrindo FST desktop v$Versao"))).Count
}
function Abrir-App([string]$Cenario, $ServerUrl) {
  Semear-Config $ServerUrl
  $aberturasAntes = Contar-Aberturas
  $logAntes = if (Test-Path $ArquivoLog) {
    (Get-Item $ArquivoLog).Length } else { 0 }
  $proc = Start-Process $script:ExeApp -PassThru
  $prazo = (Get-Date).AddSeconds(60)
  $janelaOk = $false
  while ((Get-Date) -lt $prazo) {
    if ($proc.HasExited) {
      Falhar "cenario ${Cenario}: app encerrou sozinho (codigo $($proc.ExitCode)) antes de abrir a janela"
    }
    $proc.Refresh()
    if ($proc.MainWindowHandle -ne 0 -and
        (Contar-Aberturas) -gt $aberturasAntes) {
      $janelaOk = $true; break
    }
    Start-Sleep -Milliseconds 500
  }
  if (-not $janelaOk) {
    Falhar "cenario ${Cenario}: janela/log de abertura nao apareceram em 60s"
  }
  # Vivo de verdade, nao so o primeiro desenho (panic tardio
  # no setup/updater/hook derrubava depois da janela).
  Start-Sleep -Seconds 5
  $proc.Refresh()
  if ($proc.HasExited) {
    Falhar "cenario ${Cenario}: app morreu logo depois de abrir (codigo $($proc.ExitCode))"
  }
  if (Test-Path $ArquivoLog) {
    $novo = [IO.File]::ReadAllText($ArquivoLog)
    if ($novo.Length -gt $logAntes) {
      $trecho = $novo.Substring([Math]::Min($logAntes, $novo.Length))
      if ($trecho -match 'panicked|panic durante') {
        Falhar "cenario ${Cenario}: panic novo no log"
      }
    }
  }
  Write-Host "Smoke: cenario $Cenario abriu (janela + log, processo vivo)."
  Matar-App
}
function Config-Atual {
  if (-not (Test-Path $ArquivoConfig)) { return $null }
  return (Get-Content -Raw $ArquivoConfig | ConvertFrom-Json)
}

try {
  if (Registro-Desinstalacao) {
    throw 'Ja existe FST instalado neste ambiente; smoke exige ambiente limpo.'
  }
  if (Test-Path $ArquivoConfig) {
    throw "Ja existe config em $ArquivoConfig; smoke nao sobrescreve config existente."
  }

  # 1. Instala silencioso como usuario novo.
  $inst = Start-Process $Instalador -ArgumentList '/S' -PassThru
  Esperar-Processo $inst 240 'instalador silencioso'
  Conferir-Instalado 'instalacao'

  # 2. Abre nos tres estados de config semeada.
  Abrir-App 'config vazia (primeira abertura)' $null
  Abrir-App 'localhost sem servidor' 'http://localhost:3000'
  $cfg = Config-Atual
  if (-not $cfg -or $cfg.server_url -ne 'http://localhost:3000') {
    Falhar "localhost: config foi alterada na abertura ($($cfg.server_url))"
  }
  Abrir-App 'tunel salvo' 'https://smoke-fst-teste.trycloudflare.com'
  $cfg = Config-Atual
  if ($cfg -and $cfg.server_url -and
      $cfg.server_url -notmatch 'trycloudflare\.com|ngrok') {
    Falhar "tunel: config virou endereco inesperado ($($cfg.server_url))"
  }

  # 3. Instala por cima como o updater (/S /UPDATE), config intacta.
  Semear-Config 'http://localhost:3000'
  $hashAntes = (Get-FileHash $ArquivoConfig -Algorithm SHA256).Hash
  $inst = Start-Process $Instalador -ArgumentList '/S', '/UPDATE' -PassThru
  Esperar-Processo $inst 240 'instalador por cima (/UPDATE)'
  Conferir-Instalado 'instalacao por cima'
  $hashDepois = (Get-FileHash $ArquivoConfig -Algorithm SHA256).Hash
  if ($hashAntes -ne $hashDepois) {
    Falhar 'instalacao por cima alterou o config.json'
  }
  Abrir-App 'depois de instalar por cima' 'http://localhost:3000'

  # 4. Desinstala: exe/registro fora, config preservada.
  $desinstalador = Join-Path $script:PastaInstalacao 'uninstall.exe'
  if (-not (Test-Path $desinstalador)) {
    Falhar "uninstall.exe nao encontrado em $($script:PastaInstalacao)"
  }
  # _?= mantem o desinstalador no lugar (sem ele o NSIS se
  # copia p/ temp e o processo pai sai antes de terminar).
  $des = Start-Process $desinstalador -PassThru -ArgumentList `
    '/S', "`"_?=$($script:PastaInstalacao)`"
  Esperar-Processo $des 180 'desinstalador silencioso'
  $prazo = (Get-Date).AddSeconds(30)
  while ((Get-Date) -lt $prazo -and
      ((Test-Path $script:ExeApp) -or (Registro-Desinstalacao))) {
    Start-Sleep -Milliseconds 500
  }
  if (Test-Path $script:ExeApp) { Falhar 'desinstalar: exe continua na pasta' }
  if (Registro-Desinstalacao) { Falhar 'desinstalar: registro continua presente' }
  $cfg = Config-Atual
  if (-not $cfg -or $cfg.server_url -ne 'http://localhost:3000') {
    Falhar 'desinstalar: config.json nao foi preservada'
  }
  Write-Host "Smoke do instalador OK: instala, abre (vazia/localhost/tunel), instala por cima e desinstala preservando a config (v$Versao)."
} finally {
  try { Matar-App } catch { Write-Host "Smoke: limpeza final: $_" }
}
