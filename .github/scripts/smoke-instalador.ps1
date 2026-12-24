# Smoke do instalador/app de PC (pos-2.36.0 item 1;
# endurecido pos-2.37.0 itens 1,2,6,7,8,18,28,31).
#
# O CI compilava o NSIS mas NUNCA instalava nem abria o app:
# a 2.35.1 publicou verde e nao abria no PC de ninguem
# (panic antes da janela). Este smoke roda no runner Windows
# com o instalador recem-compilado (bundle de teste em
# push/PR e instalador da release em tag, ANTES de assinar/
# promover) e prova, nesta ordem:
#   1. versao do WebView2 Runtime presente (>= minimo do
#      tauri.conf) registrada antes/depois; instalacao
#      silenciosa (/S) com hive HKCU, pasta local
#      (%LOCALAPPDATA%), registro/versao/exe e atalho do
#      menu Iniciar apontando p/ o exe;
#   2. abertura de verdade (janela VISIVEL, titulo exato,
#      retangulo na tela, filho WebView2 e pixels
#      renderizados amostrados da tela -- nao so handle+log)
#      com config vazia, localhost sem servidor, tunel salvo
#      e config completa semeada (geometria/atalhos/
#      autostart/[::1]:3000, com prova forte de leitura:
#      atalhos registrados no log, entrada Run criada,
#      geometria aplicada e campos preservados);
#   3. log sem panic de verdade: o trecho novo e recortado
#      por MARCADOR unico (nao por offset de bytes contra
#      texto decodificado, que desalinhava com multibyte) e
#      lido em fst-desktop.log.1 + fst-desktop.log, entao a
#      rotacao de 1 MB no meio da abertura nao pula a
#      conferencia -- um cenario semeia o log acima do teto
#      (com multibyte) p/ forcar a rotacao. Panic reconhecido
#      nas formas reais do app: "PANIC em ...", "... panicou
#      na abertura", "panic durante ..." e o panicked padrao;
#   4. hermetico (item 28 + 2.38.0 item 4): durante cada
#      abertura, o proxy do usuario (WinINET, p/ a pagina/
#      WebView2) e o proxy por ambiente (p/ o updater/
#      reqwest) apontam p/ 127.0.0.1:9 (morto), com bypass
#      p/ loopback, e FICAM ate o app fechar (Matar-App
#      restaura) -- inclusive nos cenarios -ManterAberto e
#      na segunda abertura, que antes restauravam com o app
#      ainda aberto. O resultado da verificacao de
#      atualizacao tem que aparecer no log; com o proxy
#      morto o esperado e "nao consegui checar" (ou
#      "updater indisponivel" no bundle de teste com chave
#      placeholder, que nem monta o updater). Resposta de
#      rede de verdade (ja esta na mais nova / atualizacao
#      anunciada) apesar do proxy morto FALHA o smoke: a
#      rede real foi alcancada e o hermetico vazou.
#      Instalador/bootstrapper NAO rodam sob o proxy morto:
#      se o runtime faltasse, ele precisaria baixar da
#      Microsoft (ver item 7 abaixo) -- por isso o cenario
#      de instalar com o app aberto restaura o proxy do
#      AMBIENTE/registro antes do setup (o processo do app
#      ja herdou o ambiente morto; o que volta e o do
#      instalador);
#   5. upgrade/downgrade/instalar-com-app-aberto na medida
#      viavel no runner (item 6): nao ha instalador antigo
#      no job e baixar um da release quebraria o hermetico,
#      entao o DisplayVersion do registro e adulterado p/
#      0.0.1 (upgrade simulado, /S /UPDATE como o updater) e
#      p/ 999.0.0 (downgrade manual: primeiro tentativa
#      INTERATIVA de verdade, clicando nos botoes via
#      UI Automation; se a UI nao completar no prazo, o
#      instalador e morto, o fato e registrado como aviso e
#      o downgrade silencioso /S prova o caminho manual sem
#      /UPDATE). O binario e sempre o mesmo: o que se prova
#      e a DECISAO do instalador (aceitar versao maior/menor
#      registrada, allowDowngrades), nao um binario antigo
#      de verdade. Instalar por cima com o app ABERTO tambem
#      e exercitado (/S /UPDATE), e o relancamento
#      --atualizado x --minimized: --minimized sobe
#      escondido na bandeja, segunda abertura --minimized
#      nao pipoca, segunda abertura --atualizado traz a
#      janela visivel (instancia unica);
#   6. tela local viva (2.38.0 item 3): cada abertura
#      visivel exige no log "tela local inicializou (janela
#      main, versao X)" -- linha que so sai se o main.js
#      rodou, leu a versao e preencheu o rotulo; e a
#      segunda abertura --configuracoes abre a janela de
#      Configuracoes de verdade (titulo exato + linha
#      "janela config" no log). main.js morto nao passa;
#   7. metadados (2.38.0 item 27): FileVersion do exe
#      instalado comeca com a versao, CompanyName=FST e
#      LegalCopyright contem FST (publisher/copyright
#      pinados no conf); FileVersion do setup conferido
#      quando o NSIS o expoe;
#   8. desinstalacao com autostart LIGADO: exe, registro,
#      atalhos e entrada Run (autostart orfao) fora, pasta
#      de instalacao sem residuo, config PRESERVADA.
#
# Limites honestos (documentados, nao fingidos):
#   - WebView2 (item 7): o caminho do bootstrapper embutido
#     (baixar/atualizar o runtime) NAO e exercitado: isso
#     exigiria remover/rebaixar o runtime do runner
#     (destrutivo e com rede real). O que se prova e a
#     versao do runtime presente >= minimo, que a
#     instalacao com ele presente nao o altera, e o conf
#     pinado (embedBootstrapper silencioso + minimo) e
#     conferido pelo PUBLICAR-VERSAO.mjs validar-updater.
#   - Upgrade com binario antigo real e downgrade p/ um
#     binario antigo real: idem item 5 acima.
#   - Sem servidor FST de verdade e sem docker compose:
#     localhost/[::1] sem servidor e tunel falso sao os
#     cenarios de "procurando" que a tela local aguenta.
#
# Falha (item 31): diagnostico completo (resumo, log, log.1,
# config, registro, atalhos, autostart, processos, janela,
# WebView2) vai p/ a pasta de diagnostico -- o workflow a
# sobe como artefato em falha e o resumo sai no log do job.
# Depois de coletar, a limpeza local mata o app, desinstala
# o que sobrou, remove a entrada Run semeada, restaura o
# proxy e apaga config/log semeados (o ambiente era limpo
# na entrada; nada de ninguem e destruido).
#
# SO CI: instala/desinstala de verdade e mexe na pasta de
# config do usuario do runner. Fora do CI, exige a chave
# -PermitirForaDoCi e mesmo assim recusa se ja houver FST
# instalado ou config existente (nao destroi instalacao de
# ninguem p/ testar).
param(
  [Parameter(Mandatory = $true)][string]$Instalador,
  [Parameter(Mandatory = $true)][string]$Versao,
  [string]$PastaDiagnostico = '',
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
$ArquivoLogAntigo = Join-Path $PastaConfig 'fst-desktop.log.1'
if (-not $PastaDiagnostico) {
  $baseDiag = if ($env:RUNNER_TEMP) { $env:RUNNER_TEMP } else { $env:TEMP }
  $PastaDiagnostico = Join-Path $baseDiag 'smoke-fst-diagnostico'
}
$script:PastaInstalacao = $null
$script:ExeApp = $null
$script:ChaveRegistro = $null
$script:WebView2Antes = $null
$script:ProxySalvo = $null
$script:DiagnosticoColetado = $false
$script:AmbienteLimpo = $false
# Etapa corrente p/ a anotacao de falha nomear ONDE parou
# mesmo quando a excecao nao passa pelo Falhar (tag #156:
# nenhuma anotacao ::error saiu e a causa ficou ilegivel).
$script:EtapaAtual = 'inicio'
# Formas reais de panic no log do app (item 1): o hook grava
# "PANIC em <local>: <msg>", executar_sem_panico grava
# "<passo> panicou na abertura", a montagem grava "panic
# durante a montagem" e o hook padrao do Rust diz panicked.
# O regex antigo (panicked|panic durante) nao via as duas
# primeiras -- justamente as do caminho de abertura.
$script:RegexPanic = '(?i)\bpanic\b|panicou|panicked|ERRO ao montar'

# Win32 p/ provar janela de verdade (item 2) e amostrar
# pixels renderizados sem depender de System.Drawing.
if (-not ('FstSmokeWin32' -as [type])) {
  Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class FstSmokeWin32 {
  [StructLayout(LayoutKind.Sequential)]
  public struct RECT { public int Left; public int Top;
    public int Right; public int Bottom; }
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int max);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)]
  public static extern int GetClassNameW(IntPtr h, StringBuilder s, int max);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern int GetSystemMetrics(int i);
  public delegate bool EnumProc(IntPtr h, IntPtr p);
  [DllImport("user32.dll")]
  public static extern bool EnumChildWindows(IntPtr pai, EnumProc cb, IntPtr p);
  [DllImport("user32.dll")]
  public static extern bool EnumWindows(EnumProc cb, IntPtr p);
  [DllImport("user32.dll")]
  public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  // O handle principal do .NET so enxerga janela VISIVEL
  // (e devolve a vigia -siw com a principal escondida): a
  // janela da bandeja (--minimized) precisa ser achada
  // por PID+titulo enumerando as top-level.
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
  [DllImport("user32.dll")] public static extern IntPtr GetDC(IntPtr h);
  [DllImport("user32.dll")] public static extern int ReleaseDC(IntPtr h, IntPtr dc);
  [DllImport("gdi32.dll")] public static extern uint GetPixel(IntPtr dc, int x, int y);
  public static string Titulo(IntPtr h) {
    var s = new StringBuilder(512);
    GetWindowTextW(h, s, s.Capacity);
    return s.ToString();
  }
  public static string[] ClassesFilhas(IntPtr pai) {
    var lista = new List<string>();
    EnumChildWindows(pai, delegate(IntPtr h, IntPtr p) {
      var s = new StringBuilder(256);
      GetClassNameW(h, s, s.Capacity);
      lista.Add(s.ToString());
      return true;
    }, IntPtr.Zero);
    return lista.ToArray();
  }
  // Amostra grade de pixels da tela dentro do retangulo:
  // devolve [amostras, coresDistintas, diferentesDoCanto].
  public static int[] AmostrarPixels(int x0, int y0, int x1, int y1) {
    IntPtr dc = GetDC(IntPtr.Zero);
    try {
      var cores = new HashSet<uint>();
      // Canto da AREA DO CLIENTE (abaixo da barra de
      // titulo): fundo escuro da tela local.
      uint canto = GetPixel(dc, x0 + 8, y0 + 48);
      int amostras = 0, diferentes = 0;
      int passoX = Math.Max(1, (x1 - x0) / 80);
      int passoY = Math.Max(1, (y1 - y0) / 50);
      for (int y = y0 + 44; y < y1 - 4; y += passoY) {
        for (int x = x0 + 4; x < x1 - 4; x += passoX) {
          uint c = GetPixel(dc, x, y);
          if (c == 0xFFFFFFFF) continue;
          amostras++;
          cores.Add(c);
          if (c != canto) diferentes++;
        }
      }
      return new int[] { amostras, cores.Count, diferentes };
    } finally { ReleaseDC(IntPtr.Zero, dc); }
  }
}
'@
}

function Ler-ArquivoCompartilhado([string]$Caminho) {
  if (-not (Test-Path $Caminho)) { return '' }
  # FileShare.Delete e essencial: sem ele, o smoke lendo o
  # log a cada 500ms bloqueia o rename da rotacao do app
  # (sharing violation) e o .1 nunca nasce (tag v2.38.2
  # #137: log de 1,36 MB sem girar). ReadWrite sozinho nao
  # permite renomear/apagar com o handle aberto.
  # Retry curto: lido a cada 500ms nos loops, o log pode
  # estar no meio da rotacao/rename do app -- IOException
  # crua aqui derrubava o smoke sem anotacao (tag #156).
  for ($tentativa = 0; $tentativa -lt 5; $tentativa++) {
    try {
      $fluxo = [IO.File]::Open($Caminho, [IO.FileMode]::Open,
        [IO.FileAccess]::Read,
        [IO.FileShare]'ReadWrite, Delete')
      try {
        $leitor = [IO.StreamReader]::new($fluxo,
          [Text.Encoding]::UTF8)
        return $leitor.ReadToEnd()
      } finally { $fluxo.Dispose() }
    } catch [IO.IOException] {
      Start-Sleep -Milliseconds 200
    } catch [UnauthorizedAccessException] {
      Start-Sleep -Milliseconds 200
    }
  }
  return ''
}
function Mostrar-Log {
  foreach ($arq in $ArquivoLogAntigo, $ArquivoLog) {
    if (Test-Path $arq) {
      Write-Host "--- $arq (ultimas 60 linhas) ---"
      # Leitura compartilhada (FileShare Delete): nem o
      # diagnostico bloqueia a rotacao do log do app.
      ((Ler-ArquivoCompartilhado $arq) -split "`n" |
        Select-Object -Last 60) |
        ForEach-Object { Write-Host $_ }
      Write-Host '--- fim do log ---'
    }
  }
  if (-not (Test-Path $ArquivoLog)) {
    Write-Host "(sem log em $ArquivoLog)"
  }
}
function Falhar([string]$Mensagem) {
  # 2.38.7: a causa sai como anotacao do GitHub (::error) --
  # sem isto a API so mostrava "exit code 1" e o motivo ficava
  # preso no artefato de diagnostico (login p/ baixar), rodada
  # apos rodada sem nomear o cenario que falhou.
  # Trunca: anotacao longa demais (residuo com dezenas de
  # arquivos, config inteira) pode ser descartada pelo
  # runner e a causa some de novo. O texto completo segue
  # no throw/diagnostico.
  $curta = if ($Mensagem.Length -gt 900) {
    $Mensagem.Substring(0, 900) + '...' } else { $Mensagem }
  $esc = $curta -replace '%', '%25' -replace "`r", '%0D' `
    -replace "`n", '%0A'
  Write-Host "::error title=Smoke instalador FST::$esc"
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
      if ($props -and $props.DisplayName -match '^FST(\s|$)') {
        $props | Add-Member -NotePropertyName SmokeHive `
          -NotePropertyValue ($base.Split(':')[0]) -Force
        $props | Add-Member -NotePropertyName SmokeChave `
          -NotePropertyValue $chave.PSPath -Force
        return $props
      }
    }
  }
  return $null
}
function Entradas-Autostart {
  # Entrada Run do FST nas duas hives (item 18): nome do
  # valor = productName ("FST") ou nome antigo do crate.
  $achadas = @()
  foreach ($hive in 'HKCU', 'HKLM') {
    $chave = "${hive}:\Software\Microsoft\Windows\CurrentVersion\Run"
    if (-not (Test-Path $chave)) { continue }
    $props = Get-ItemProperty $chave -ErrorAction SilentlyContinue
    foreach ($nome in 'FST', 'fst-desktop') {
      $valor = $props.$nome
      if ($valor) {
        $achadas += [pscustomobject]@{
          Hive = $hive; Nome = $nome; Comando = [string]$valor }
      }
    }
  }
  return $achadas
}
function Atalhos-FST {
  $candidatos = @(
    (Join-Path $env:APPDATA `
      'Microsoft\Windows\Start Menu\Programs\FST.lnk'),
    (Join-Path ([Environment]::GetFolderPath('Desktop')) 'FST.lnk'),
    (Join-Path $env:PUBLIC 'Desktop\FST.lnk')
  )
  $achados = @()
  $shell = New-Object -ComObject WScript.Shell
  foreach ($lnk in $candidatos) {
    if (Test-Path $lnk) {
      $alvo = ''
      try { $alvo = $shell.CreateShortcut($lnk).TargetPath } catch { }
      $achados += [pscustomobject]@{ Caminho = $lnk; Alvo = $alvo }
    }
  }
  return $achados
}
function Versao-WebView2 {
  # Runtime Evergreen: clientes do EdgeUpdate com nome
  # WebView2, valor pv = versao (item 7). Sem GUID fixo:
  # procura pelo nome exibido nas hives conhecidas.
  $versoes = @()
  $bases = @(
    'HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients',
    'HKLM:\SOFTWARE\Microsoft\EdgeUpdate\Clients',
    'HKCU:\Software\Microsoft\EdgeUpdate\Clients'
  )
  foreach ($base in $bases) {
    if (-not (Test-Path $base)) { continue }
    foreach ($chave in Get-ChildItem $base -ErrorAction SilentlyContinue) {
      $props = Get-ItemProperty $chave.PSPath -ErrorAction SilentlyContinue
      if ($props -and $props.pv -and
          ($props.name -match 'WebView2' -or
           $props.DisplayName -match 'WebView2')) {
        $versoes += [string]$props.pv
      }
    }
  }
  if ($versoes.Count -eq 0) { return $null }
  return ($versoes | Sort-Object { [version]$_ } |
    Select-Object -Last 1)
}
function Conferir-WebView2([string]$Etapa) {
  $v = Versao-WebView2
  Write-Host "Smoke: WebView2 Runtime ($Etapa): $(if ($v) { $v } else { 'nao encontrado' })"
  if (-not $v) {
    Falhar "${Etapa}: WebView2 Runtime nao encontrado no registro (bootstrapper teria que baixar; caminho nao exercitado de proposito)"
  }
  if ([version]$v -lt [version]'120.0.2210.91') {
    Falhar "${Etapa}: WebView2 $v abaixo do minimo 120.0.2210.91 do tauri.conf"
  }
  return $v
}
# Item 13 (2.38.0): matar a ARVORE, nao so o pai. O NSIS
# relanca como filho (e o desinstalador idem): Kill() no pai
# deixava o filho vivo segurando arquivo/pasta e o passo
# seguinte falhava longe da causa. taskkill /T mata os
# descendentes; Kill() fica de reserva.
function Matar-Arvore($Processo) {
  if (-not $Processo -or $Processo.HasExited) { return }
  try {
    & taskkill.exe /PID $Processo.Id /T /F 2>$null | Out-Null
  } catch { }
  try {
    if (-not $Processo.WaitForExit(10000)) {
      $Processo.Kill()
      [void]$Processo.WaitForExit(10000)
    }
  } catch { }
}
function Esperar-Processo($Processo, [int]$Segundos, [string]$Oque) {
  if (-not $Processo.WaitForExit($Segundos * 1000)) {
    Matar-Arvore $Processo
    Falhar "$Oque nao terminou em ${Segundos}s"
  }
  if ($Processo.ExitCode -ne 0) {
    Falhar "$Oque saiu com codigo $($Processo.ExitCode)"
  }
}
function Conferir-Instalado([string]$Etapa) {
  $reg = Registro-Desinstalacao
  if (-not $reg) { Falhar "${Etapa}: FST nao aparece no registro de desinstalacao" }
  # Item 18: instalacao por usuario = hive HKCU + pasta
  # local. Hive HKLM aqui seria instalacao p/ todos (admin)
  # divergente do installMode currentUser pinado.
  if ($reg.SmokeHive -ne 'HKCU') {
    Falhar "${Etapa}: registro na hive $($reg.SmokeHive), esperado HKCU (currentUser)"
  }
  $script:ChaveRegistro = $reg.SmokeChave
  if ($reg.DisplayVersion -ne $Versao) {
    Falhar "${Etapa}: DisplayVersion $($reg.DisplayVersion) != $Versao"
  }
  # Template NSIS do Tauri grava InstallLocation ENTRE
  # ASPAS ("C:\..."): sem tirar, Test-Path/StartsWith
  # falham e o smoke morre em segundos (tag v2.38.1 #134).
  $pasta = ([string]$reg.InstallLocation).Trim().Trim('"')
  if (-not $pasta -or -not (Test-Path $pasta)) {
    Falhar "${Etapa}: InstallLocation ausente/inexistente ($pasta)"
  }
  if (-not $pasta.StartsWith($env:LOCALAPPDATA,
      [StringComparison]::OrdinalIgnoreCase)) {
    Falhar "${Etapa}: InstallLocation fora do %LOCALAPPDATA% ($pasta)"
  }
  $script:PastaInstalacao = $pasta
  $exes = @(Get-ChildItem $pasta -Filter '*.exe' |
    Where-Object { $_.Name -notlike 'uninstall*' })
  if ($exes.Count -ne 1) {
    Falhar "${Etapa}: esperava 1 exe do app em $pasta, achei $($exes.Count): $($exes.Name -join ', ')"
  }
  $script:ExeApp = $exes[0].FullName
  # Item 27 (2.38.0): metadados do exe conferidos de
  # verdade (antes FileVersion vazia passava). Publisher/
  # copyright pinados no tauri.conf viram CompanyName/
  # LegalCopyright; sem eles o arquivo saia sem dono.
  $infoExe = $exes[0].VersionInfo
  $versaoExe = $infoExe.FileVersion
  if (-not $versaoExe -or -not $versaoExe.StartsWith($Versao)) {
    Falhar "${Etapa}: FileVersion do exe ($versaoExe) ausente ou nao comeca com $Versao"
  }
  if ($infoExe.CompanyName -ne 'FST') {
    Falhar "${Etapa}: CompanyName do exe ($($infoExe.CompanyName)) != FST (bundle.publisher)"
  }
  if ($infoExe.LegalCopyright -notmatch 'FST') {
    Falhar "${Etapa}: LegalCopyright do exe ($($infoExe.LegalCopyright)) sem FST (bundle.copyright)"
  }
  $versaoSetup = (Get-Item $Instalador).VersionInfo.FileVersion
  if ($versaoSetup -and -not $versaoSetup.StartsWith($Versao)) {
    Falhar "${Etapa}: FileVersion do instalador ($versaoSetup) nao comeca com $Versao"
  }
  Write-Host "Smoke: metadados ok (exe FileVersion=$versaoExe CompanyName=$($infoExe.CompanyName) LegalCopyright=$($infoExe.LegalCopyright); setup FileVersion=$versaoSetup)."
  # Atalho do menu Iniciar tem que existir e apontar p/ o
  # exe instalado (item 18); atalho da area de trabalho e
  # opcional do instalador, so registrado.
  $atalhos = @(Atalhos-FST)
  $menuIniciar = @($atalhos | Where-Object {
    $_.Caminho -like '*Start Menu*' })
  if ($menuIniciar.Count -eq 0) {
    Falhar "${Etapa}: atalho do menu Iniciar nao criado"
  }
  foreach ($atalho in $atalhos) {
    if ($atalho.Alvo -and
        $atalho.Alvo -ne $script:ExeApp) {
      Falhar "${Etapa}: atalho $($atalho.Caminho) aponta p/ $($atalho.Alvo), nao p/ $($script:ExeApp)"
    }
  }
  Write-Host "Smoke: $Etapa ok (exe $($exes[0].Name), versao $Versao, hive HKCU, pasta local, atalhos: $($atalhos.Caminho -join '; '))."
}
function Processos-App {
  # 2.38.6: so o exe do app -- uninstall.exe na mesma
  # pasta NAO e alvo (Matar-App matava desinstalador vivo).
  if (-not $script:ExeApp) { return @() }
  return @(Get-Process -ErrorAction SilentlyContinue | Where-Object {
    try { $_.Path -and $_.Path -eq $script:ExeApp }
    catch { $false }
  })
}
function Matar-App {
  # 2.38.6: loop de matar ate QUIETO (3s sem processo do
  # app): app relancado pelo instalador depois da primeira
  # enumeracao nao fica vivo p/ contaminar o cenario
  # seguinte (single-instance) nem travar arquivo.
  $prazo = (Get-Date).AddSeconds(45)
  $quietoDesde = $null
  while ((Get-Date) -lt $prazo) {
    $procs = @(Processos-App)
    if ($procs.Count -eq 0) {
      if (-not $quietoDesde) { $quietoDesde = Get-Date }
      if (((Get-Date) - $quietoDesde).TotalSeconds -ge 3) {
        Restaurar-Proxy
        return
      }
    } else {
      $quietoDesde = $null
      foreach ($proc in $procs) {
        # 2.38.7: arvore inteira (WebView2/vigia filhos seguravam
        # arquivo e o cenario seguinte falhava longe da causa).
        try {
          & taskkill.exe /PID $proc.Id /T /F 2>$null | Out-Null
        } catch { }
        Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
      }
    }
    Start-Sleep -Milliseconds 500
  }
  Falhar 'app nao encerrou p/ o smoke seguir (arquivo travado?)'
}
# Hermetico (item 28): proxy morto p/ a abertura do app.
# WinINET (registro do usuario) cobre a pagina/WebView2;
# HTTPS_PROXY/HTTP_PROXY cobrem o updater (reqwest).
# Bypass de loopback p/ localhost/[::1] seguirem diretos.
# Tudo restaurado em Restaurar-Proxy (finally).
function Ativar-ProxyMorto {
  $chave = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
  # Item 4 (2.38.0): idempotente. Segunda abertura com o
  # proxy ja morto NAO sobrescreve o estado salvo (antes a
  # restauracao reaplicava o proprio proxy morto como se
  # fosse o original). So a primeira ativacao salva.
  if (-not $script:ProxySalvo) {
    $antes = Get-ItemProperty $chave -ErrorAction SilentlyContinue
    $script:ProxySalvo = @{
      ProxyEnable = $antes.ProxyEnable
      ProxyServer = $antes.ProxyServer
      ProxyOverride = $antes.ProxyOverride
    # Chaves de hash sao case-insensitive no PowerShell e as
    # variaveis de ambiente tambem no Windows: guardar so a
    # forma maiuscula (a restauracao reaplica nas duas grafias).
      HTTPS_PROXY = $env:HTTPS_PROXY; HTTP_PROXY = $env:HTTP_PROXY
      NO_PROXY = $env:NO_PROXY
    }
  }
  Set-ItemProperty $chave -Name ProxyEnable -Value 1
  Set-ItemProperty $chave -Name ProxyServer -Value '127.0.0.1:9'
  Set-ItemProperty $chave -Name ProxyOverride `
    -Value 'localhost;127.*;[::1];<local>'
  $env:HTTPS_PROXY = 'http://127.0.0.1:9'
  $env:HTTP_PROXY = 'http://127.0.0.1:9'
  $env:https_proxy = 'http://127.0.0.1:9'
  $env:http_proxy = 'http://127.0.0.1:9'
  $env:NO_PROXY = 'localhost,127.0.0.1,::1'
  $env:no_proxy = 'localhost,127.0.0.1,::1'
}
function Restaurar-Proxy {
  if (-not $script:ProxySalvo) { return }
  $chave = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Internet Settings'
  foreach ($nome in 'ProxyEnable', 'ProxyServer', 'ProxyOverride') {
    $valor = $script:ProxySalvo[$nome]
    if ($null -eq $valor) {
      Remove-ItemProperty $chave -Name $nome -ErrorAction SilentlyContinue
    } else {
      Set-ItemProperty $chave -Name $nome -Value $valor `
        -ErrorAction SilentlyContinue
    }
  }
  foreach ($nome in 'HTTPS_PROXY', 'HTTP_PROXY', 'https_proxy',
      'http_proxy', 'NO_PROXY', 'no_proxy') {
    $valor = $script:ProxySalvo[$nome]
    if ($null -eq $valor) {
      Remove-Item "Env:$nome" -ErrorAction SilentlyContinue
    } else { Set-Item "Env:$nome" -Value $valor }
  }
  $script:ProxySalvo = $null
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
# Config COMPLETA (item 8): todos os campos que o app le,
# com valores distinguiveis do padrao p/ a prova de leitura
# ser forte (geometria fora do padrao, atalhos F13-F15 que
# ninguem usa, autostart ligado, [::1] IPv6 loopback).
function Semear-ConfigCompleta([string]$ServerUrl, [bool]$Autostart) {
  New-Item -ItemType Directory -Force -Path $PastaConfig | Out-Null
  $cfg = [ordered]@{
    server_url = $ServerUrl
    ptt_shortcut = 'F13'; ptt_mouse = 'Mouse5'
    mute_shortcut = 'Ctrl+Shift+F14'
    deafen_shortcut = 'Ctrl+Shift+F15'
    autostart = $Autostart
    autostart_minimized = $true; minimize_to_tray = $true
    update_defer_voice = $true; game_presence = $false
    game_extra = @([ordered]@{
      name = 'Smoke'; process = 'smoke-jogo.exe' })
    window_width = 920.0; window_height = 640.0
    window_x = 60.0; window_y = 50.0
    window_maximized = $false
    window_phys_x = 60; window_phys_y = 50
    window_phys_w = 920; window_phys_h = 640
    window_max_x = $null; window_max_y = $null
  }
  [IO.File]::WriteAllText($ArquivoConfig,
    ($cfg | ConvertTo-Json -Depth 5),
    [Text.UTF8Encoding]::new($false))
}
function Config-Atual {
  # Retry: o app grava a config de forma atomica, mas ler
  # no meio da troca/morte do processo pode pegar arquivo
  # parcial ou travado -- excecao crua sem anotacao.
  for ($tentativa = 0; $tentativa -lt 5; $tentativa++) {
    if (-not (Test-Path $ArquivoConfig)) { return $null }
    try {
      $texto = Ler-ArquivoCompartilhado $ArquivoConfig
      if (-not $texto) { throw 'config vazia na leitura' }
      return ($texto | ConvertFrom-Json)
    } catch {
      Start-Sleep -Milliseconds 300
    }
  }
  return $null
}
# Marcador unico no log antes de abrir (item 1): o trecho
# novo e tudo depois dele em log.1+log (ordem cronologica),
# sem offset bytes x caracteres e sem pular na rotacao.
function Marcar-Log {
  New-Item -ItemType Directory -Force -Path $PastaConfig | Out-Null
  $marcador = "SMOKE-MARCADOR-$([guid]::NewGuid().ToString('N'))"
  for ($tentativa = 0; ; $tentativa++) {
    try {
      [IO.File]::AppendAllText($ArquivoLog, "$marcador`n",
        [Text.UTF8Encoding]::new($false))
      break
    } catch {
      if ($tentativa -ge 4) { throw }
      Start-Sleep -Milliseconds 300
    }
  }
  return $marcador
}
function Trecho-LogDesde([string]$Marcador) {
  $tudo = (Ler-ArquivoCompartilhado $ArquivoLogAntigo) +
    (Ler-ArquivoCompartilhado $ArquivoLog)
  $pos = $tudo.LastIndexOf($Marcador)
  if ($pos -lt 0) {
    # Rotacao dupla apagou o marcador: o log atual inteiro
    # e posterior a ele (nunca tratar como trecho vazio).
    return (Ler-ArquivoCompartilhado $ArquivoLog)
  }
  return $tudo.Substring($pos + $Marcador.Length)
}
function Conferir-SemPanic([string]$Trecho, [string]$Cenario) {
  if ($Trecho -match $script:RegexPanic) {
    $linha = ($Trecho -split "`n" |
      Where-Object { $_ -match $script:RegexPanic } |
      Select-Object -First 1)
    Falhar "cenario ${Cenario}: panic/erro de montagem no log: $linha"
  }
}
function Info-Janela($Processo) {
  # 2.38.8 (tag #152): NUNCA o handle principal do .NET.
  # Com a principal escondida na bandeja (--minimized), ele
  # devolve a janela vigia de instancia unica
  # (com.fst.discordcaseiro-siw, 16x16, visivel) e o
  # cenario reprovava em 60s com o app certo. Titulo exato
  # enumerando as top-level acha a principal visivel OU
  # escondida, e so ela.
  $hwnd = [FstSmokeWin32]::JanelaDoProcesso(
    $Processo.Id, 'FST - Discord caseiro')
  if ($hwnd -eq 0) { return $null }
  $rect = [FstSmokeWin32+RECT]::new()
  [void][FstSmokeWin32]::GetWindowRect($hwnd, [ref]$rect)
  return [pscustomobject]@{
    Hwnd = $hwnd
    Titulo = [FstSmokeWin32]::Titulo($hwnd)
    Visivel = [FstSmokeWin32]::IsWindowVisible($hwnd)
    Minimizada = [FstSmokeWin32]::IsIconic($hwnd)
    X = $rect.Left; Y = $rect.Top
    Largura = $rect.Right - $rect.Left
    Altura = $rect.Bottom - $rect.Top
  }
}
# Conteudo renderizado (item 2): filho WebView2 presente +
# pixels da tela dentro do retangulo com cores variadas e
# diferente do fundo. Retenta por ate 20s (primeiro desenho
# do WebView2 pode atrasar em relacao a janela).
function Conferir-Renderizado($Processo, [string]$Cenario) {
  $prazo = (Get-Date).AddSeconds(25)
  $ultimo = ''
  while ((Get-Date) -lt $prazo) {
    if ($Processo.HasExited) {
      Falhar "cenario ${Cenario}: app morreu esperando renderizar"
    }
    $janela = Info-Janela $Processo
    if ($janela -and $janela.Visivel) {
      $classes = [FstSmokeWin32]::ClassesFilhas($janela.Hwnd)
      $temWebView = @($classes | Where-Object {
        $_ -match 'Chrome_WidgetWin|WebView|Intermediate D3D' }).Count -gt 0
      [void][FstSmokeWin32]::SetForegroundWindow($janela.Hwnd)
      Start-Sleep -Milliseconds 700
      $amostra = [FstSmokeWin32]::AmostrarPixels(
        $janela.X, $janela.Y,
        $janela.X + $janela.Largura, $janela.Y + $janela.Altura)
      $ultimo = "filhos=[$($classes -join ',')] amostras=$($amostra[0]) cores=$($amostra[1]) diferentesDoFundo=$($amostra[2])"
      if ($temWebView -and $amostra[0] -gt 500 -and
          $amostra[1] -ge 10 -and
          $amostra[2] -gt ($amostra[0] * 0.005)) {
        Write-Host "Smoke: cenario $Cenario renderizou ($ultimo)."
        return
      }
    }
    Start-Sleep -Milliseconds 800
  }
  Falhar "cenario ${Cenario}: conteudo nao renderizou de verdade em 25s ($ultimo)"
}
# Abre o app e prova abertura. -ManterAberto devolve
# @{Processo; Marcador} sem matar (p/ instalar com app
# aberto e segunda abertura); sem ele, mata ao fim.
function Abrir-App([string]$Cenario, $ServerUrl,
    [hashtable]$Opcoes = @{}) {
  # 2.38.6: nenhum app vivo antes de semear config
  # (relancado por instalador contaminava o cenario).
  $script:EtapaAtual = "cenario $Cenario"
  if (@(Processos-App).Count -gt 0) { Matar-App }
  Write-Host "Smoke: cenario $Cenario ($(Get-Date -Format HH:mm:ss))."
  if ($Opcoes.ContainsKey('ConfigCompleta')) {
    Semear-ConfigCompleta $ServerUrl ([bool]$Opcoes.Autostart)
  } else {
    Semear-Config $ServerUrl
  }
  if ($Opcoes.EncherLog) {
    # Forca a rotacao de 1 MB na abertura, com multibyte
    # (item 1: bytes != caracteres no corte antigo).
    New-Item -ItemType Directory -Force -Path $PastaConfig | Out-Null
    $linha = "smoke-enchimento çãõé— " + ('x' * 180) + "`n"
    $enchimento = $linha * 6500
    [IO.File]::AppendAllText($ArquivoLog, $enchimento,
      [Text.UTF8Encoding]::new($false))
    $tamanho = (Get-Item $ArquivoLog).Length
    if ($tamanho -le 1048576) {
      Falhar "cenario ${Cenario}: enchimento do log nao passou do teto ($tamanho bytes)"
    }
    Write-Host "Smoke: log semeado com $tamanho bytes p/ forcar rotacao."
  }
  $marcador = Marcar-Log
  $argumentos = if ($Opcoes.ContainsKey('Argumentos')) {
    @($Opcoes.Argumentos) } else { @() }
  $esperaVisivel = -not $Opcoes.EsperaEscondida
  Ativar-ProxyMorto
  # Item 4 (2.38.0): o proxy morto (ambiente + WinINET)
  # FICA durante todo o cenario, inclusive -ManterAberto;
  # quem restaura e o Matar-App, com o app ja fechado.
  # Antes o ambiente voltava logo apos o Start-Process e o
  # registro no finally, com o app ainda aberto: qualquer
  # verificacao tardia do updater/pagina alcancava a rede
  # real e o hermetico vazava sem ninguem ver.
  if ($argumentos.Count -gt 0) {
    $proc = Start-Process $script:ExeApp `
      -ArgumentList $argumentos -PassThru
  } else {
    $proc = Start-Process $script:ExeApp -PassThru
  }
  $cenarioOk = $false
  try {
    $prazo = (Get-Date).AddSeconds(60)
    $abriu = $false
    while ((Get-Date) -lt $prazo) {
      if ($proc.HasExited) {
        Falhar "cenario ${Cenario}: app encerrou sozinho (codigo $($proc.ExitCode)) antes de abrir a janela"
      }
      $trecho = Trecho-LogDesde $marcador
      Conferir-SemPanic $trecho $Cenario
      $janela = Info-Janela $proc
      $logOk = $trecho -match [regex]::Escape(
        "abrindo FST desktop v$Versao")
      # Item 3 (2.38.0): tela local viva. A linha so sai se
      # o main.js rodou, leu a versao (getVersion) e
      # preencheu o rotulo -- janela aberta com main.js
      # morto nao passa mais. Escondida na bandeja
      # (--minimized) nao exige: o WebView pode adiar o JS
      # sem janela visivel; quem prova e a abertura visivel.
      if ($esperaVisivel) {
        $logOk = $logOk -and ($trecho -match [regex]::Escape(
          "tela local inicializou (janela main, versao $Versao)"))
      }
      if ($logOk -and $janela) {
        if ($esperaVisivel -and $janela.Visivel -and
            -not $janela.Minimizada) { $abriu = $true; break }
        if (-not $esperaVisivel -and -not $janela.Visivel) {
          $abriu = $true; break
        }
      }
      Start-Sleep -Milliseconds 500
    }
    if (-not $abriu) {
      $janela = Info-Janela $proc
      Falhar "cenario ${Cenario}: abertura esperada nao apareceu em 60s (janela: $($janela | ConvertTo-Json -Compress))"
    }
    # Vivo de verdade, nao so o primeiro desenho (panic
    # tardio no setup/updater/hook derrubava depois).
    Start-Sleep -Seconds 5
    if ($proc.HasExited) {
      Falhar "cenario ${Cenario}: app morreu logo depois de abrir (codigo $($proc.ExitCode))"
    }
    $janela = Info-Janela $proc
    if (-not $janela) {
      Falhar "cenario ${Cenario}: janela sumiu depois de abrir"
    }
    if ($janela.Titulo -ne 'FST - Discord caseiro') {
      Falhar "cenario ${Cenario}: titulo da janela '$($janela.Titulo)' != 'FST - Discord caseiro'"
    }
    if ($esperaVisivel) {
      # Retangulo plausivel e na tela (item 2).
      $vx = [FstSmokeWin32]::GetSystemMetrics(76)
      $vy = [FstSmokeWin32]::GetSystemMetrics(77)
      $vw = [FstSmokeWin32]::GetSystemMetrics(78)
      $vh = [FstSmokeWin32]::GetSystemMetrics(79)
      if ($janela.Largura -lt 400 -or $janela.Altura -lt 300 -or
          $janela.X -ge ($vx + $vw) -or $janela.Y -ge ($vy + $vh) -or
          ($janela.X + $janela.Largura) -le $vx -or
          ($janela.Y + $janela.Altura) -le $vy) {
        Falhar "cenario ${Cenario}: retangulo fora da tela/pequeno demais ($($janela.X),$($janela.Y) $($janela.Largura)x$($janela.Altura); tela virtual $vx,$vy ${vw}x${vh})"
      }
      Conferir-Renderizado $proc $Cenario
    } else {
      if ($janela.Visivel -and -not $janela.Minimizada) {
        Falhar "cenario ${Cenario}: janela deveria nascer escondida (bandeja) e esta visivel"
      }
      Write-Host "Smoke: cenario $Cenario subiu escondido na bandeja (titulo/retangulo conferidos)."
    }
    if ($Opcoes.EsperarUpdater) {
      # Item 28: a verificacao tem que REPORTAR resultado.
      $prazoUpdater = (Get-Date).AddSeconds(90)
      $resultado = $null
      while ((Get-Date) -lt $prazoUpdater) {
        $trecho = Trecho-LogDesde $marcador
        Conferir-SemPanic $trecho $Cenario
        if ($trecho -match 'updater: não consegui checar') {
          $resultado = 'nao conseguiu checar (proxy morto, hermetico)'; break
        }
        if ($trecho -match 'updater: já está na versão mais nova') {
          $resultado = 'ja esta na mais nova'; break
        }
        if ($trecho -match 'atualização disponível:|aviso da .* adiado|versao anunciada .* nao e maior') {
          $resultado = 'atualizacao anunciada/adiada'; break
        }
        if ($trecho -match 'updater indisponível') {
          $resultado = 'updater indisponivel'; break
        }
        if ($proc.HasExited) {
          Falhar "cenario ${Cenario}: app morreu esperando o resultado do updater"
        }
        Start-Sleep -Milliseconds 700
      }
      if (-not $resultado) {
        Falhar "cenario ${Cenario}: verificacao de atualizacao nao reportou resultado em 90s"
      }
      Write-Host "Smoke: updater reportou: $resultado."
      # Item 4 (2.38.0): resposta de rede de verdade apesar
      # do proxy morto FALHA (antes era so aviso e o vazamento
      # do hermetico passava verde). 'updater indisponivel'
      # nao e resposta de rede: e o bundle de teste com chave
      # placeholder, que nem monta o updater.
      if ($resultado -eq 'ja esta na mais nova' -or
          $resultado -eq 'atualizacao anunciada/adiada') {
        Falhar "cenario ${Cenario}: updater respondeu '$resultado' apesar do proxy morto -- a rede real foi alcancada (hermetico vazou)"
      }
    }
    $trecho = Trecho-LogDesde $marcador
    Conferir-SemPanic $trecho $Cenario
    if ($Opcoes.EncherLog) {
      if (-not (Test-Path $ArquivoLogAntigo)) {
        Falhar "cenario ${Cenario}: log acima do teto nao girou p/ fst-desktop.log.1"
      }
      if ($trecho -notmatch [regex]::Escape(
          "abrindo FST desktop v$Versao")) {
        Falhar "cenario ${Cenario}: linha de abertura perdida na rotacao do log"
      }
      Write-Host 'Smoke: rotacao do log provada (marcador no .1, abertura no log novo).'
    }
    Write-Host "Smoke: cenario $Cenario abriu (janela visivel=$esperaVisivel, titulo, retangulo, log sem panic)."
    $cenarioOk = $true
    if ($Opcoes.ManterAberto) {
      return [pscustomobject]@{
        Processo = $proc; Marcador = $marcador }
    }
    Matar-App
    return $null
  } finally {
    # Item 4 (2.38.0): -ManterAberto com sucesso devolve o
    # app aberto SOB o proxy morto (Matar-App restaura ao
    # fechar). Falha no cenario restaura aqui; o finally
    # externo + limpeza sao a rede de seguranca.
    if (-not ($cenarioOk -and $Opcoes.ManterAberto)) {
      Restaurar-Proxy
    }
  }
}
# Segunda abertura (instancia unica): lanca o exe de novo
# com argumentos e espera a janela da instancia viva
# reagir (mostrar ou continuar escondida).
function Segunda-Abertura($Aberto, [string[]]$Argumentos,
    [bool]$DeveMostrar, [string]$Cenario) {
  $script:EtapaAtual = "cenario $Cenario"
  $marcador = Marcar-Log
  # Item 4 (2.38.0): proxy morto mantido (idempotente) --
  # a instancia original segue aberta sob ele; restaurar
  # aqui vazava o hermetico p/ ela. Matar-App restaura.
  Ativar-ProxyMorto
  $segundo = Start-Process $script:ExeApp `
    -ArgumentList $Argumentos -PassThru
  # O segundo processo sai sozinho (single-instance) ou
  # fica como instancia se a primeira morreu -- o que nao
  # pode e a primeira morrer nem janela duplicar visivel.
  $prazo = (Get-Date).AddSeconds(30)
  $reagiu = $false
  while ((Get-Date) -lt $prazo) {
    if ($Aberto.Processo.HasExited) {
      Falhar "cenario ${Cenario}: instancia original morreu na segunda abertura"
    }
    $janela = Info-Janela $Aberto.Processo
    if ($janela) {
      if ($DeveMostrar -and $janela.Visivel -and
          -not $janela.Minimizada) { $reagiu = $true; break }
      if (-not $DeveMostrar -and -not $janela.Visivel -and
          $segundo.HasExited) { $reagiu = $true; break }
    }
    Start-Sleep -Milliseconds 500
  }
  if (-not $reagiu) {
    Falhar "cenario ${Cenario}: segunda abertura ($($Argumentos -join ' ')) nao reagiu como esperado (mostrar=$DeveMostrar)"
  }
  if (-not $segundo.HasExited) {
    # Instancia unica: o segundo processo tem que sair.
    if (-not $segundo.WaitForExit(15000)) {
      Matar-Arvore $segundo
      Falhar "cenario ${Cenario}: segundo processo nao saiu (instancia unica quebrada?)"
    }
  }
  Conferir-SemPanic (Trecho-LogDesde $marcador) $Cenario
  if ($DeveMostrar) {
    Conferir-Renderizado $Aberto.Processo $Cenario
  }
  Write-Host "Smoke: cenario $Cenario ok (segunda abertura $($Argumentos -join ' '), mostrar=$DeveMostrar)."
}
# Configuracoes de verdade (item 3, 2.38.0): segunda
# abertura --configuracoes abre a janela de Configuracoes
# da instancia viva (titulo exato, visivel) e a tela local
# dela inicializa com a versao no log (main.js vivo na
# janela config, rotulo preenchido). Sem isto, o smoke
# nunca abria Configuracoes e um main.js quebrado so nela
# passava verde.
function Abrir-Configuracoes($Aberto, [string]$Cenario) {
  $script:EtapaAtual = "cenario $Cenario"
  $marcador = Marcar-Log
  Ativar-ProxyMorto
  $segundo = Start-Process $script:ExeApp `
    -ArgumentList @('--configuracoes') -PassThru
  $prazo = (Get-Date).AddSeconds(60)
  $abriu = $false
  while ((Get-Date) -lt $prazo) {
    if ($Aberto.Processo.HasExited) {
      Falhar "cenario ${Cenario}: instancia original morreu ao abrir Configuracoes"
    }
    $trecho = Trecho-LogDesde $marcador
    Conferir-SemPanic $trecho $Cenario
    # Titulo montado por codigo (arquivo sem BOM: sob
    # PowerShell 5.1 o literal acentuado vira mojibake).
    $tituloConfig = 'FST ' + [char]0x2014 +
      ' Configura' + [char]0xE7 + [char]0xF5 +
      'es do aplicativo'
    $hwnd = [FstSmokeWin32]::JanelaDoProcesso(
      $Aberto.Processo.Id, $tituloConfig)
    # Janela config pre-criada oculta pode ter inicializado
    # na abertura do app, antes deste marcador.
    $trechoTudo = Trecho-LogDesde $Aberto.Marcador
    $logOk = $trechoTudo -match [regex]::Escape(
      "tela local inicializou (janela config, versao $Versao)")
    if ($hwnd -ne 0 -and
        [FstSmokeWin32]::IsWindowVisible($hwnd) -and $logOk) {
      $abriu = $true; break
    }
    Start-Sleep -Milliseconds 500
  }
  if (-not $abriu) {
    Falhar "cenario ${Cenario}: Configuracoes nao abriram/inicializaram em 60s (titulo/log da tela local)"
  }
  if (-not $segundo.HasExited) {
    if (-not $segundo.WaitForExit(15000)) {
      Matar-Arvore $segundo
      Falhar "cenario ${Cenario}: segundo processo (--configuracoes) nao saiu (instancia unica quebrada?)"
    }
  }
  Conferir-SemPanic (Trecho-LogDesde $marcador) $Cenario
  Write-Host "Smoke: cenario $Cenario ok (Configuracoes abertas, tela local config v$Versao no log)."
}
function Adulterar-DisplayVersion([string]$Valor) {
  # 2.38.6: chave FRESCA (interativo pode recriar a chave
  # em outro caminho; a velha derrubava o smoke).
  $reg = Registro-Desinstalacao
  if ($reg) { $script:ChaveRegistro = $reg.SmokeChave }
  if (-not $script:ChaveRegistro) {
    Falhar 'sem chave de registro conhecida p/ adulterar DisplayVersion'
  }
  Set-ItemProperty $script:ChaveRegistro `
    -Name DisplayVersion -Value $Valor
  Write-Host "Smoke: DisplayVersion adulterado p/ $Valor (simulacao de versao instalada)."
}
function Instalar-Silencioso([string[]]$Argumentos, [string]$Oque) {
  $script:EtapaAtual = $Oque
  $inicioInst = Get-Date
  $inst = Start-Process $Instalador -ArgumentList $Argumentos -PassThru
  Esperar-Processo $inst 240 $Oque
  Write-Host "Smoke: $Oque levou $([int]((Get-Date) - $inicioInst).TotalSeconds)s."
  # 2.38.7: o pai NSIS pode sair antes do filho terminar de
  # gravar registro/exe (relancamento p/ temp/elevacao): conferir
  # logo em seguida lia DisplayVersion adulterado/ausente e
  # reprovava por corrida, longe da causa. Espera a instalacao
  # ESTAVEL (registro na versao + exe presente, duas leituras
  # iguais) antes de qualquer assert.
  $prazo = (Get-Date).AddSeconds(120)
  $estavel = 0
  while ((Get-Date) -lt $prazo) {
    $reg = Registro-Desinstalacao
    if ($reg -and $reg.DisplayVersion -eq $Versao -and
        $script:ExeApp -and (Test-Path $script:ExeApp)) {
      $estavel++
      if ($estavel -ge 2) { return }
    } else {
      # Primeira instalacao: ExeApp ainda nao conhecido; o
      # Conferir-Instalado descobre. Estavel = registro certo.
      if ($reg -and $reg.DisplayVersion -eq $Versao -and
          -not $script:ExeApp) {
        $estavel++
        if ($estavel -ge 2) { return }
      } else { $estavel = 0 }
    }
    Start-Sleep -Milliseconds 700
  }
  $reg = Registro-Desinstalacao
  Falhar "${Oque}: instalacao nao estabilizou em 120s (DisplayVersion=$($reg.DisplayVersion), esperado $Versao)"
}
# Downgrade manual INTERATIVO (item 6): lanca o setup sem
# /S e clica nos botoes via UI Automation. Devolve $true
# se completou e a versao voltou; $false (com aviso) se a
# UI nao completou -- quem chama prova o silencioso e o
# limite fica registrado, sem travar o CI numa UI que o
# runner nao deixou automatizar.
function Tentar-DowngradeInterativo {
  $script:EtapaAtual = 'downgrade interativo'
  try {
    Add-Type -AssemblyName UIAutomationClient
    Add-Type -AssemblyName UIAutomationTypes
  } catch {
    Write-Warning "Smoke: UI Automation indisponivel ($_) -- downgrade interativo nao exercitado."
    return $false
  }
  $proc = $null
  $prazo = (Get-Date).AddSeconds(180)
  $ultimoProgresso = Get-Date
  # 2.38.7: o instalador e so PortugueseBR -- o botao Next
  # do MUI e "Proximo" com acento; sem ele o interativo
  # nunca clicava na pagina Welcome e queimava 45s sempre.
  # Acentos via [char] (arquivo sem BOM, PS 5.1 mojibake).
  $proximo = 'Pr' + [char]0xF3 + 'ximo'
  $avancar = 'Avan' + [char]0xE7 + 'ar'
  $preferidos = '^&?(Instalar|Install|Next|' + $proximo + '|' +
    $avancar + '|Seguinte|Concluir|Finish|Fechar|Close|Sim|Yes|OK|Reinstalar|Reinstall|Desinstalar|Uninstall|I Agree|Concordo|Aceito|Retry|Run anyway)\b'
  try {
    $proc = Start-Process $Instalador -PassThru
    while ((Get-Date) -lt $prazo) {
      if ($proc.HasExited) { break }
      if (((Get-Date) - $ultimoProgresso).TotalSeconds -gt 45) {
        Write-Warning 'Smoke: downgrade interativo sem progresso ha 45s; provando o caminho silencioso.'
        Matar-Arvore $proc
        return $false
      }
      $condicao = [System.Windows.Automation.PropertyCondition]::new(
        [System.Windows.Automation.AutomationElement]::ProcessIdProperty,
        $proc.Id)
      $janelas = [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
        [System.Windows.Automation.TreeScope]::Children, $condicao)
      # NSIS relanca como filho e o downgrade interativo
      # chama o DESINSTALADOR interativo como outro processo
      # escondendo a propria janela (auditoria pos-2.38.4:
      # buscar titulo so com Count 0 nunca achava a janela
      # de confirmacao e queimava os 120s sempre). Mescla
      # sempre: janelas do PID + janelas FST visiveis de
      # qualquer PID (nunca a do app, nunca offscreen).
      $todas = [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
        [System.Windows.Automation.TreeScope]::Children,
        [System.Windows.Automation.Condition]::TrueCondition)
      $porTitulo = @($todas | Where-Object {
        $_.Current.Name -match 'FST' -and
        $_.Current.Name -ne 'FST - Discord caseiro' -and
        -not $_.Current.IsOffscreen })
      $janelas = @($janelas) + $porTitulo
      $clicou = $false
      foreach ($janela in $janelas) {
       try {
        # Desmarca "executar ao concluir"/"apagar dados"
        # se vierem marcados (relancaria o app/apagaria a
        # config no meio do smoke).
        $caixas = $janela.FindAll(
          [System.Windows.Automation.TreeScope]::Descendants,
          [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
            [System.Windows.Automation.ControlType]::CheckBox))
        foreach ($caixa in $caixas) {
          try {
            if ($caixa.Current.Name -match 'Run|Executar|Delete app data|Apagar') {
              $tog = $null
              if ($caixa.TryGetCurrentPattern(
                  [System.Windows.Automation.TogglePattern]::Pattern,
                  [ref]$tog) -and
                  $tog.Current.ToggleState -eq
                    [System.Windows.Automation.ToggleState]::On) {
                $tog.Toggle()
              }
            }
          } catch { }
        }
        $botoes = $janela.FindAll(
          [System.Windows.Automation.TreeScope]::Descendants,
          [System.Windows.Automation.PropertyCondition]::new(
            [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
            [System.Windows.Automation.ControlType]::Button))
        foreach ($botao in $botoes) {
         try {
          $nome = $botao.Current.Name
          if ($nome -match $preferidos -and
              $nome -notmatch 'Cancelar|Cancel' -and
              $botao.Current.IsEnabled) {
            $padrao = $null
            if ($botao.TryGetCurrentPattern(
                [System.Windows.Automation.InvokePattern]::Pattern,
                [ref]$padrao)) {
              Write-Host "Smoke: downgrade interativo: clicando '$nome'."
              $padrao.Invoke()
              $clicou = $true
              $ultimoProgresso = Get-Date
              break
            }
          }
         } catch { }
        }
        if ($clicou) { break }
       } catch { }
      }
      Start-Sleep -Milliseconds 900
    }
    if (-not $proc.HasExited) {
      Write-Warning 'Smoke: downgrade interativo nao completou no prazo; matando o instalador (arvore) e provando o caminho silencioso.'
      # Item 13 (2.38.0): arvore inteira -- o NSIS relanca
      # como filho e matar so o pai deixava o filho vivo.
      Matar-Arvore $proc
      return $false
    }
    if ($proc.ExitCode -ne 0) {
      Write-Warning "Smoke: instalador interativo saiu com codigo $($proc.ExitCode); provando o caminho silencioso."
      return $false
    }
    # Pai NSIS sai cedo; filho pode seguir instalando.
    # Espera registro estavel + nenhum app vivo.
    Start-Sleep -Seconds 3
    if (@(Processos-App).Count -gt 0) { Matar-App }
    $reg = Registro-Desinstalacao
    if ($reg -and $reg.DisplayVersion -eq $Versao) {
      Write-Host 'Smoke: downgrade manual INTERATIVO completou (setup sem /S, botoes clicados).'
      return $true
    }
    Write-Warning "Smoke: instalador interativo terminou mas DisplayVersion=$($reg.DisplayVersion); provando o caminho silencioso."
    return $false
  } catch {
    Write-Warning "Smoke: downgrade interativo falhou na automacao ($_); provando o caminho silencioso."
    Matar-Arvore $proc
    return $false
  }
}
function Coletar-Diagnostico([string]$Motivo) {
  if ($script:DiagnosticoColetado) { return }
  $script:DiagnosticoColetado = $true
  try {
    New-Item -ItemType Directory -Force `
      -Path $PastaDiagnostico | Out-Null
    $linhas = @(
      "motivo: $Motivo"
      "versao esperada: $Versao"
      "instalador: $Instalador"
      "webview2 antes: $($script:WebView2Antes)"
      "webview2 agora: $(Versao-WebView2)"
      "pasta instalacao: $($script:PastaInstalacao)"
      "exe: $($script:ExeApp)"
      "data/hora: $(Get-Date -Format o)"
      ''
      '--- registro de desinstalacao ---'
      ((Registro-Desinstalacao | Format-List * | Out-String))
      '--- autostart (Run) ---'
      ((Entradas-Autostart | Format-List * | Out-String))
      '--- atalhos ---'
      ((Atalhos-FST | Format-List * | Out-String))
      '--- processos do app ---'
      ((Processos-App | Format-Table Id, ProcessName, Path |
        Out-String))
      '--- pasta de config ---'
      ((Get-ChildItem $PastaConfig -ErrorAction SilentlyContinue |
        Format-Table Name, Length, LastWriteTime | Out-String))
      '--- pasta de instalacao ---'
      $(if ($script:PastaInstalacao) {
        (Get-ChildItem $script:PastaInstalacao `
          -ErrorAction SilentlyContinue |
          Format-Table Name, Length | Out-String)
      } else { '(sem pasta de instalacao)' })
    )
    [IO.File]::WriteAllText(
      (Join-Path $PastaDiagnostico 'resumo.txt'),
      ($linhas -join "`n"), [Text.UTF8Encoding]::new($false))
    foreach ($arq in $ArquivoLog, $ArquivoLogAntigo, $ArquivoConfig) {
      if (Test-Path $arq) {
        Copy-Item $arq (Join-Path $PastaDiagnostico `
          (Split-Path $arq -Leaf)) -Force -ErrorAction SilentlyContinue
      }
    }
    Write-Host "::group::Smoke diagnostico ($PastaDiagnostico)"
    $linhas | ForEach-Object { Write-Host $_ }
    Mostrar-Log
    Write-Host '::endgroup::'
  } catch {
    Write-Host "Smoke: nao consegui coletar diagnostico: $_"
  }
}
function Limpeza-Local {
  # Item 31: depois do diagnostico, nao deixa instalacao,
  # autostart orfao, proxy morto nem config/log semeados.
  # So limpa o que o smoke criou: se o ambiente nao estava
  # limpo na entrada (recusa inicial), nada e apagado.
  if (-not $script:AmbienteLimpo) { Restaurar-Proxy; return }
  try { Matar-App } catch { Write-Host "Smoke: limpeza (matar app): $_" }
  try {
    $reg = Registro-Desinstalacao
    if ($reg -and $script:PastaInstalacao) {
      $desinstalador = Join-Path $script:PastaInstalacao 'uninstall.exe'
      if (Test-Path $desinstalador) {
        # Sem _?= (2.38.4): copia temp apaga a pasta toda.
        $des = Start-Process $desinstalador -PassThru `
          -ArgumentList '/S'
        [void]$des.WaitForExit(60000)
        $prazoLimpeza = (Get-Date).AddSeconds(30)
        while ((Get-Date) -lt $prazoLimpeza -and
            (Test-Path (Join-Path $script:PastaInstalacao `
              'fst-desktop.exe'))) {
          Start-Sleep -Milliseconds 500
        }
      }
    }
  } catch { Write-Host "Smoke: limpeza (desinstalar): $_" }
  try {
    foreach ($entrada in @(Entradas-Autostart)) {
      if ($entrada.Hive -eq 'HKCU') {
        Remove-ItemProperty `
          'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' `
          -Name $entrada.Nome -ErrorAction SilentlyContinue
      }
    }
  } catch { Write-Host "Smoke: limpeza (autostart): $_" }
  Restaurar-Proxy
  foreach ($arq in $ArquivoConfig, $ArquivoLog, $ArquivoLogAntigo) {
    Remove-Item $arq -Force -ErrorAction SilentlyContinue
  }
  if ((Test-Path $PastaConfig) -and
      @(Get-ChildItem $PastaConfig -Force).Count -eq 0) {
    Remove-Item $PastaConfig -Force -ErrorAction SilentlyContinue
  }
  if ($script:PastaInstalacao -and
      (Test-Path $script:PastaInstalacao) -and
      @(Get-ChildItem $script:PastaInstalacao -Force).Count -eq 0) {
    Remove-Item $script:PastaInstalacao -Force `
      -ErrorAction SilentlyContinue
  }
}

$sucesso = $false
try {
  if (Registro-Desinstalacao) {
    throw 'Ja existe FST instalado neste ambiente; smoke exige ambiente limpo.'
  }
  if (Test-Path $ArquivoConfig) {
    throw "Ja existe config em $ArquivoConfig; smoke nao sobrescreve config existente."
  }
  if (@(Entradas-Autostart).Count -gt 0) {
    throw 'Ja existe entrada de autostart do FST neste ambiente; smoke exige ambiente limpo.'
  }
  $script:AmbienteLimpo = $true

  # 0. WebView2 antes (item 7): registrado e >= minimo.
  $script:WebView2Antes = Conferir-WebView2 'antes de instalar'

  # 1. Instala silencioso como usuario novo.
  Instalar-Silencioso @('/S') 'instalador silencioso'
  Conferir-Instalado 'instalacao'
  $webviewDepois = Conferir-WebView2 'depois de instalar'
  if ($webviewDepois -ne $script:WebView2Antes) {
    Write-Host "Smoke: WebView2 mudou na instalacao ($($script:WebView2Antes) -> $webviewDepois)."
  }

  # 2. Abre nos estados de config semeada. O primeiro
  # cenario tambem espera o resultado do updater (item 28).
  Abrir-App 'config vazia (primeira abertura)' $null `
    @{ EsperarUpdater = $true }
  # Localhost com log acima do teto: rotacao forcada +
  # multibyte (item 1).
  Abrir-App 'localhost sem servidor' 'http://localhost:3000' `
    @{ EncherLog = $true }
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

  # 3. Config completa (item 8): geometria/atalhos/
  # autostart/[::1]:3000 com prova forte de leitura.
  $aberto = Abrir-App 'config completa [::1] com autostart' `
    'http://[::1]:3000' `
    @{ ConfigCompleta = $true; Autostart = $true;
       ManterAberto = $true }
  $trecho = Trecho-LogDesde $aberto.Marcador
  foreach ($atalho in 'apertar para falar = F13',
      'mutar = Ctrl+Shift+F14', 'ensurdecer = Ctrl+Shift+F15') {
    if ($trecho -notmatch [regex]::Escape(
        "atalho registrado: $atalho")) {
      Falhar "config completa: atalho nao registrado no log ($atalho) -- config semeada nao foi lida/aplicada"
    }
  }
  $janela = Info-Janela $aberto.Processo
  $proporcao = $janela.Largura / [double]$janela.Altura
  if ($janela.Largura -lt 700 -or
      [Math]::Abs($proporcao - (920.0 / 640.0)) -gt 0.2) {
    Falhar "config completa: geometria semeada 920x640 nao aplicada (janela $($janela.Largura)x$($janela.Altura) em $($janela.X),$($janela.Y))"
  }
  $run = @(Entradas-Autostart | Where-Object {
    $_.Hive -eq 'HKCU' -and $_.Comando -like "*$($script:ExeApp)*" -and
    $_.Comando -like '*--minimized*' })
  if ($run.Count -eq 0) {
    Falhar "config completa: autostart ligado nao criou entrada Run HKCU p/ o exe com --minimized ($((Entradas-Autostart | ConvertTo-Json -Compress)))"
  }
  $cfg = Config-Atual
  if ($cfg.server_url -ne 'http://[::1]:3000' -or
      $cfg.ptt_shortcut -ne 'F13' -or
      $cfg.ptt_mouse -ne 'Mouse5' -or
      $cfg.mute_shortcut -ne 'Ctrl+Shift+F14' -or
      $cfg.deafen_shortcut -ne 'Ctrl+Shift+F15' -or
      $cfg.autostart -ne $true -or
      # Fisico semeado e o retangulo EXTERNO e manda: o
      # logico regravado e externo-moldura (~904x601), nao
      # 920x640. Assertar logico +-2 reprovaria sempre.
      [Math]::Abs([double]$cfg.window_phys_w - 920.0) -gt 2 -or
      [Math]::Abs([double]$cfg.window_phys_h - 640.0) -gt 2 -or
      [double]$cfg.window_width -lt 880 -or
      [double]$cfg.window_width -gt 922 -or
      [double]$cfg.window_height -lt 576 -or
      [double]$cfg.window_height -gt 642) {
    Falhar "config completa: campos semeados nao preservados apos abrir ($($cfg | ConvertTo-Json -Compress -Depth 5))"
  }
  Write-Host 'Smoke: config completa lida de verdade (atalhos, geometria, autostart Run, [::1] preservado).'
  Matar-App

  # Autostart desligado na config remove a entrada Run
  # (sem orfao quando o usuario desliga a opcao).
  Abrir-App 'config completa sem autostart' 'http://[::1]:3000' `
    @{ ConfigCompleta = $true; Autostart = $false }
  if (@(Entradas-Autostart).Count -gt 0) {
    Falhar "autostart desligado: entrada Run continua presente ($((Entradas-Autostart | ConvertTo-Json -Compress)))"
  }
  Write-Host 'Smoke: autostart desligado removeu a entrada Run.'

  # 4. Upgrade simulado + downgrade manual (item 6), com a
  # config completa intacta (hash conferido).
  Semear-ConfigCompleta 'http://localhost:3000' $false
  Adulterar-DisplayVersion '0.0.1'
  Instalar-Silencioso @('/S', '/UPDATE') `
    'upgrade simulado (/S /UPDATE sobre 0.0.1)'
  if (@(Processos-App).Count -gt 0) { Matar-App }
  Conferir-Instalado 'upgrade simulado'
  # Conteudo, nao hash: /UPDATE pode relancar o app e ele
  # regrava a config com outra serializacao (mesma regra
  # do downgrade).
  $cfg = Config-Atual
  if ($cfg.server_url -ne 'http://localhost:3000' -or
      $cfg.ptt_shortcut -ne 'F13' -or
      $cfg.autostart -ne $false) {
    Falhar "upgrade simulado alterou a config ($($cfg | ConvertTo-Json -Compress -Depth 5))"
  }
  Adulterar-DisplayVersion '999.0.0'
  $interativoOk = Tentar-DowngradeInterativo
  Matar-App
  if (-not $interativoOk) {
    # O instalador interativo pode ter deixado a versao
    # adulterada ou meia-instalacao: o silencioso manual
    # (sem /UPDATE) e o caminho do setup baixado na mao.
    $reg = Registro-Desinstalacao
    if (-not $reg) {
      # Interativo desinstalou tudo: reinstala p/ o
      # silencioso provar downgrade de verdade, nao
      # instalacao nova.
      Instalar-Silencioso @('/S') 'reinstalar p/ downgrade'
      $reg = Registro-Desinstalacao
    }
    if ($reg.DisplayVersion -ne '999.0.0') {
      Adulterar-DisplayVersion '999.0.0'
    }
    Instalar-Silencioso @('/S') `
      'downgrade manual silencioso (/S sobre 999.0.0)'
  }
  Conferir-Instalado 'downgrade manual'
  # Sem hash aqui: o setup interativo pode lancar o app no
  # fim e o app regrava a geometria (mesmos valores, outra
  # serializacao). O que nao pode mudar e o conteudo.
  $cfg = Config-Atual
  if ($cfg.server_url -ne 'http://localhost:3000' -or
      $cfg.ptt_shortcut -ne 'F13' -or
      $cfg.mute_shortcut -ne 'Ctrl+Shift+F14' -or
      $cfg.autostart -ne $false) {
    Falhar "downgrade manual alterou a config ($($cfg | ConvertTo-Json -Compress -Depth 5))"
  }
  Write-Host 'Smoke: upgrade simulado e downgrade manual aceitos, config intacta.'

  # 5. Instala por cima com o app ABERTO (item 6), como
  # aconteceria se o usuario rodasse o setup com o FST em
  # uso; depois relanca --atualizado visivel.
  $aberto = Abrir-App 'antes de instalar com app aberto' `
    'http://localhost:3000' `
    @{ ConfigCompleta = $true; Autostart = $false;
       ManterAberto = $true }
  # Item 4 (2.38.0): instalador nao roda sob proxy morto
  # (bootstrapper precisaria baixar o runtime). Restaurar
  # aqui so afeta o ambiente/registro do smoke e do setup;
  # o processo do app ja herdou o ambiente morto.
  Restaurar-Proxy
  Adulterar-DisplayVersion '0.0.1'
  Instalar-Silencioso @('/S', '/UPDATE') `
    'instalador por cima com app aberto (/S /UPDATE)'
  Conferir-Instalado 'instalacao com app aberto'
  $appSobreviveu = -not $aberto.Processo.HasExited
  Write-Host "Smoke: instalar com app aberto ok (app anterior $(if ($appSobreviveu) { 'continuou vivo' } else { 'foi encerrado pelo instalador' }))."
  Matar-App
  Abrir-App 'relancado --atualizado' 'http://localhost:3000' `
    @{ ConfigCompleta = $true; Autostart = $false;
       Argumentos = @('--atualizado') }

  # 6. --minimized x --atualizado (item 6): sobe escondido,
  # segunda --minimized nao pipoca, segunda --atualizado
  # traz a janela (instancia unica).
  $aberto = Abrir-App 'autostart --minimized' `
    'http://localhost:3000' `
    @{ ConfigCompleta = $true; Autostart = $true;
       Argumentos = @('--minimized'); EsperaEscondida = $true;
       ManterAberto = $true }
  Segunda-Abertura $aberto @('--minimized') $false `
    'segunda abertura --minimized nao pipoca'
  Segunda-Abertura $aberto @('--minimized', '--atualizado') $true `
    'segunda abertura --atualizado mostra'
  # Item 3 (2.38.0): Configuracoes abertas de verdade.
  Abrir-Configuracoes $aberto 'segunda abertura --configuracoes'
  Matar-App

  # 7. Desinstala com autostart LIGADO (item 18): exe,
  # registro, atalhos e Run fora, sem residuo na pasta,
  # config preservada.
  Semear-ConfigCompleta 'http://localhost:3000' $true
  Abrir-App 'autostart ligado antes de desinstalar' `
    'http://localhost:3000' `
    @{ ConfigCompleta = $true; Autostart = $true }
  if (@(Entradas-Autostart).Count -eq 0) {
    Falhar 'pre-desinstalacao: entrada Run nao existia (teste do orfao sem sentido)'
  }
  $script:EtapaAtual = 'desinstalar'
  $atalhosAntes = @(Atalhos-FST)
  $desinstalador = Join-Path $script:PastaInstalacao 'uninstall.exe'
  if (-not (Test-Path $desinstalador)) {
    Falhar "uninstall.exe nao encontrado em $($script:PastaInstalacao)"
  }
  # SEM _?= (2.38.4, tag #141 cenario seguinte): com _?= o
  # uninstall.exe em execucao nao se apaga e sobra residuo
  # na pasta (assert abaixo reprovaria sempre). Sem _?= o
  # NSIS se copia p/ temp, o pai sai cedo e quem prova o
  # fim e o poll completo (exe/registro/Run/atalhos -- o
  # DeleteRegValue do Run vem depois do registro).
  $des = Start-Process $desinstalador -PassThru -ArgumentList '/S'
  Esperar-Processo $des 180 'desinstalador silencioso'
  # 2.38.6: poll COMPLETO (incl. pasta vazia/ausente) --
  # assert de residuo logo apos poll parcial reprova por
  # corrida com o filho do desinstalador ainda apagando.
  # 2.38.7: poll com assinatura estavel -- residuo que nao muda
  # por 45s com o desinstalador ja fora nao vai sumir sozinho;
  # falhar nomeando o residuo em vez de queimar 180s calado.
  # Pasta vazia (so diretorios) nao e residuo.
  $prazo = (Get-Date).AddSeconds(180)
  $assinatura = ''
  $estavelDesde = Get-Date
  while ((Get-Date) -lt $prazo) {
    $arquivos = @()
    if (Test-Path $script:PastaInstalacao) {
      try {
        $arquivos = @(Get-ChildItem $script:PastaInstalacao `
          -Recurse -Force -File -ErrorAction SilentlyContinue |
          ForEach-Object { $_.FullName })
      } catch { $arquivos = @() }
    }
    $pendencias = @()
    if (Test-Path $script:ExeApp) { $pendencias += 'exe' }
    if (Registro-Desinstalacao) { $pendencias += 'registro' }
    foreach ($e in @(Entradas-Autostart)) {
      $pendencias += "autostart $($e.Hive)/$($e.Nome)=$($e.Comando)"
    }
    foreach ($a in @($atalhosAntes | Where-Object {
        Test-Path $_.Caminho })) { $pendencias += "atalho $($a.Caminho)" }
    foreach ($f in $arquivos) { $pendencias += "arquivo $f" }
    if ($pendencias.Count -eq 0) { break }
    $atual = $pendencias -join '|'
    if ($atual -ne $assinatura) {
      $assinatura = $atual; $estavelDesde = Get-Date
    } elseif (((Get-Date) - $estavelDesde).TotalSeconds -gt 45) {
      Falhar "desinstalar: residuo estavel ha 45s: $($pendencias -join '; ')"
    }
    Start-Sleep -Milliseconds 500
  }
  if (Test-Path $script:ExeApp) { Falhar 'desinstalar: exe continua na pasta' }
  if (Registro-Desinstalacao) { Falhar 'desinstalar: registro continua presente' }
  if (@(Entradas-Autostart).Count -gt 0) {
    Falhar "desinstalar: autostart orfao na entrada Run ($((Entradas-Autostart | ConvertTo-Json -Compress)))"
  }
  foreach ($atalho in $atalhosAntes) {
    if (Test-Path $atalho.Caminho) {
      Falhar "desinstalar: atalho continua presente ($($atalho.Caminho))"
    }
  }
  if (Test-Path $script:PastaInstalacao) {
    $residuo = @(Get-ChildItem $script:PastaInstalacao -Recurse `
      -Force -File -ErrorAction SilentlyContinue)
    if ($residuo.Count -gt 0) {
      Falhar "desinstalar: residuo na pasta de instalacao ($($residuo.FullName -join '; '))"
    }
    Write-Host 'Smoke: pasta de instalacao sobrou vazia (sem residuo).'
  }
  $cfg = Config-Atual
  if (-not $cfg -or $cfg.server_url -ne 'http://localhost:3000') {
    Falhar 'desinstalar: config.json nao foi preservada'
  }
  $sucesso = $true
  Write-Host "Smoke do instalador OK: instala (HKCU/local/atalhos/WebView2 $($script:WebView2Antes)), abre visivel e renderizado (vazia/localhost+rotacao/tunel/config completa [::1]), updater reportou, upgrade simulado, downgrade manual$(if ($interativoOk) { ' interativo' } else { ' silencioso (interativo nao completou, ver aviso)' }), instala com app aberto, --minimized/--atualizado, desinstala sem residuo/autostart orfao preservando a config (v$Versao)."
} catch {
  # Tag #156: excecao fora do Falhar nao emitia anotacao
  # nenhuma e a API so mostrava "exit code 1". Agora TODA
  # falha sai nomeada (etapa + excecao + linha), truncada.
  if ($_.Exception.Message -notlike 'SMOKE FALHOU:*') {
    $linha = ''
    if ($_.InvocationInfo) {
      $linha = " (linha $($_.InvocationInfo.ScriptLineNumber))"
    }
    $msg = "etapa $($script:EtapaAtual): " +
      "$($_.Exception.Message)$linha"
    $curta = if ($msg.Length -gt 900) {
      $msg.Substring(0, 900) + '...' } else { $msg }
    $esc = $curta -replace '%', '%25' -replace "`r", '%0D' `
      -replace "`n", '%0A'
    Write-Host "::error title=Smoke instalador FST::$esc"
  }
  Coletar-Diagnostico $_.Exception.Message
  throw
} finally {
  Restaurar-Proxy
  if (-not $sucesso) {
    # Diagnostico ja coletado no catch (ou aqui, se a falha
    # foi fora dele); limpeza local sem mascarar o erro.
    Coletar-Diagnostico 'falha do smoke (ver log do job)'
  }
  Limpeza-Local
}
