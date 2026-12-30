# Publica/limpa o link-atual.txt no GitHub SEM envenenar o repo
# local (auditoria pos-2.19.2, itens 8/9/46):
#
# - Modo publicar: commit ISOLADO por plumbing (indice temporario,
#   arvore do origin/main + link-atual.txt novo, commit-tree, push
#   desse commit p/ main). Nao toca HEAD, indice nem arquivos do
#   Rafael: funciona atras, na frente ou divergido do origin, e
#   nunca leva commit/alteracao local junto. Push que perde corrida
#   (outro link no meio) refaz sobre o origin novo, uma vez.
# - Modo vigia: processo escondido que observa a janela do
#   INICIAR-COM-LINK.bat e os PIDs do servidor/tunel. Fechar a
#   janela/Ctrl+C que mata o .bat, ou o servidor morrer, limpa o
#   link publicado e encerra orfaos (so mata PID cujo executavel e
#   exatamente o nosso). Link velho nao fica publicado.
param(
  [Parameter(Mandatory = $true)][ValidateSet('publicar', 'vigia')][string]$Modo,
  [string]$Link = '',
  [string]$PaiPid = '0',
  [string]$PaiCriado = '', 
  [string]$ServidorPid = '0',
  [string]$TunelPid = '0',
  [string]$ServidorCriado = '',
  [string]$TunelCriado = '',
  [string]$LinkEsperado = '',
  [string]$Heartbeat = '',
  [string]$Porta = '0',
  # Lancamento do vigia (2.31.1): o .bat chama este script com
  # -IniciarVigia; ele se relanca escondido (sem o switch),
  # imprime o PID do filho e sai. Substitui o Start-Process
  # -ArgumentList com aspas escapadas dentro de -Command/for /f
  # do .bat, que fazia o vigia nao subir sem mostrar o erro.
  [switch]$IniciarVigia,
  # Log do vigia (2.31.1): janela escondida nao pode engolir o
  # motivo de sair/morrer. Sem senha e sem link no log.
  [string]$Log = '',
  # Vigia de SUBIDA (pos-2.29.0 item 18): sobe cedo, antes de
  # compilar/baixar; so observa pai/heartbeat. Fechar a janela
  # durante a subida encerra tunel/servidor orfaos e limpa o
  # link (anterior ou o novo ja publicado). O vigia principal
  # assume depois e o .bat encerra este.
  [switch]$Subida,
  # Token da ligacao (pos-2.34.1 item 6): o .bat grava o token
  # desta ligacao no marcador (ferramentas\ligacao-atual-
  # <porta>.txt) ao subir. Vigia orfao de ligacao anterior
  # (saida de erro + relancar na hora) via o marcador trocado e
  # NAO mata servidor/tunel por executavel+porta nem limpa o
  # link da ligacao nova — antes ele matava os processos novos
  # e adotava o link-atual.txt recem-publicado p/ limpar.
  [string]$TokenLigacao = '',
  [string]$MarcadorLigacao = '',
  # Resultado do lancamento em arquivo (2.40.16): o .bat lanca
  # em segundo plano e espera com timeout duro; aqui grava
  # '<pidFilho>;<paiPid>;<paiTicks>' ou 'erro;...'. O arquivo
  # '<resultado>.lancador' leva o PID deste lancador p/ o .bat
  # matar a arvore se estourar o prazo.
  [string]$ResultadoArquivo = '',
  # Executavel do tunel (pos-2.40.19): cloudflared ou o
  # ssh.exe do Windows (tunel reserva Pinggy/localhost.run).
  [string]$TunelExe = 'ferramentas\cloudflared.exe'
)
# PIDs/porta tolerantes (2.40.14): chegam como texto e viram
# numero aqui; vazio/sujo vira 0 (vigia degradado pelo
# heartbeat) em vez de o PowerShell recusar o parametro
# inteiro e matar o vigia na largada, como em 28/12
# ("Falta um argumento para o parametro PaiPid").
foreach ($nomePid in @('PaiPid','ServidorPid','TunelPid','Porta')) {
  $nPid = 0
  $brutoPid = [string](Get-Variable $nomePid -ValueOnly)
  if ([int]::TryParse($brutoPid.Trim(), [ref]$nPid) -and
      $nPid -gt 0) {
    Set-Variable $nomePid $nPid
  } else {
    Set-Variable $nomePid 0
  }
}
# TunelExe so aceita os dois conhecidos (nunca caminho cru
# vindo de fora virando alvo de Encerrar-Orfao).
if ($TunelExe -ne 'ferramentas\cloudflared.exe' -and
    $TunelExe -notlike '*\OpenSSH\ssh.exe') {
  $TunelExe = 'ferramentas\cloudflared.exe'
}
# Link esperado pelo ambiente (2.40.16) + formato conferido:
# o .bat nao interpola link-atual.txt na linha de comando
# (aspas no arquivo quebravam o lancamento) e link fora do
# formato de tunel conhecido e descartado, nunca usado cru.
if (-not $LinkEsperado -and $env:FST_LINK_ESPERADO_ENV) {
  $LinkEsperado = $env:FST_LINK_ESPERADO_ENV
}
Remove-Item Env:FST_LINK_ESPERADO_ENV -ErrorAction SilentlyContinue
if ($LinkEsperado -and
    $LinkEsperado -notmatch '^https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com$' -and
    $LinkEsperado -notmatch '^https://[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$' -and
    $LinkEsperado -notmatch '^https://[a-z0-9-]+\.[a-z]+\.pinggy\.link$' -and
    $LinkEsperado -notmatch '^https://[a-z0-9-]+(\.[a-z0-9-]+)?\.lhr\.life$') {
  $LinkEsperado = ''
}
# Sinal de vida NA PRIMEIRA linha executavel (2.40.13): em
# 27-28/12/2026 o vigia "nao subiu" duas ligacoes seguidas e
# nem o log existia p/ mostrar o motivo - o filho morria (ou
# era morto) antes do primeiro Log-Vigia, que so vinha depois
# da limpeza de ambiente e das definicoes. Agora o processo
# grava que comecou antes de qualquer outra coisa, e o erro
# padrao do filho escondido vai p/ <log>.erro em vez de sumir
# com a janela oculta. Quem lanca confere este sinal.
if ($Log) {
  try {
    Add-Content -LiteralPath $Log -Encoding utf8 -ErrorAction Stop `
      -Value ('[{0}] processo comecou pid={1} modo={2} iniciarVigia={3} subida={4}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $PID, $Modo, [bool]$IniciarVigia, [bool]$Subida)
  } catch { }
  if ($Modo -eq 'vigia' -and -not $IniciarVigia) {
    try {
      # Compartilhado (2.40.18): vigia de subida e principal
      # coexistem por instantes; abrir .erro/.saida sem
      # FileShare fazia o segundo falhar ("arquivo em uso").
      $fluxoErro = New-Object System.IO.FileStream("$Log.erro", [System.IO.FileMode]::Append, [System.IO.FileAccess]::Write, ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
      $script:ErroVigia = New-Object System.IO.StreamWriter($fluxoErro)
      $script:ErroVigia.AutoFlush = $true
      [Console]::SetError($script:ErroVigia)
      # Saida padrao tambem p/ arquivo (2.40.15): o filho nao
      # pode segurar o cano de saida do lancador (ver
      # Lancar-VigiaFilho) nem escrever num cano ja fechado.
      $fluxoSaida = New-Object System.IO.FileStream("$Log.saida", [System.IO.FileMode]::Append, [System.IO.FileAccess]::Write, ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
      $script:SaidaVigia = New-Object System.IO.StreamWriter($fluxoSaida)
      $script:SaidaVigia.AutoFlush = $true
      [Console]::SetOut($script:SaidaVigia)
    } catch { }
  }
}
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
# Senhas fora daqui (item 18): o vigia escondido herdava
# FST_SENHA/FST_DONO_SENHA do .bat e ficava com elas no ambiente
# a sessao inteira (visivel p/ processo filho/inspecao). Este
# script nunca usa senha: apaga ja na entrada, antes de relancar
# o vigia escondido — o filho nasce limpo. Nao afeta o .bat nem
# o servidor (processos separados, ambiente proprio).
foreach ($chaveSenha in @('FST_SENHA','FST_DONO_SENHA',
    'FST_TURN_SECRET','FST_TURN_PASS','TURN_PASS')) {
  Remove-Item "Env:$chaveSenha" -ErrorAction SilentlyContinue
}
$env:GIT_TERMINAL_PROMPT = '0'
# Ambiente Git herdado neutralizado (pos-2.29.0 item 28/29):
# GIT_DIR/GIT_WORK_TREE/GIT_INDEX_FILE e cia. apontavam os
# comandos daqui p/ outro repo/indice; GIT_CONFIG_* injetava
# config. Fora (o indice temporario proprio e definido na
# hora, por cima).
foreach ($chaveGit in @('GIT_DIR','GIT_WORK_TREE','GIT_INDEX_FILE',
    'GIT_OBJECT_DIRECTORY','GIT_ALTERNATE_OBJECT_DIRECTORIES',
    'GIT_COMMON_DIR','GIT_NAMESPACE','GIT_PREFIX',
    'GIT_CEILING_DIRECTORIES','GIT_DISCOVERY_ACROSS_FILESYSTEM',
    'GIT_CONFIG','GIT_CONFIG_GLOBAL','GIT_CONFIG_SYSTEM',
    'GIT_CONFIG_COUNT','GIT_SSH','GIT_SSH_COMMAND','GIT_ASKPASS',
    'SSH_ASKPASS','GIT_EXTERNAL_DIFF','GIT_PAGER','PAGER',
    # Restante (item 22): proxy que executa programa, identidade
    # herdada, ssh/ssl/trace/config.
    'GIT_PROXY_COMMAND','GIT_SSH_VARIANT','GIT_CONFIG_PARAMETERS',
    'GIT_AUTHOR_NAME','GIT_AUTHOR_EMAIL','GIT_AUTHOR_DATE',
    'GIT_COMMITTER_NAME','GIT_COMMITTER_EMAIL','GIT_COMMITTER_DATE',
    'GIT_SSL_NO_VERIFY','GIT_SSL_CERT','GIT_SSL_KEY',
    'GIT_SSL_CAINFO','GIT_EXEC_PATH','GIT_TEMPLATE_DIR',
    'GIT_TRACE','GIT_TRACE_PACKET','GIT_TRACE_CURL',
    'GIT_CURL_VERBOSE','GIT_MERGE_AUTOEDIT')) {
  Remove-Item "Env:$chaveGit" -ErrorAction SilentlyContinue
}
Get-ChildItem Env: | Where-Object {
  $_.Name -match '^GIT_CONFIG_(KEY|VALUE)_\d+$' } |
  ForEach-Object { Remove-Item "Env:$($_.Name)" -ErrorAction SilentlyContinue }
$env:GIT_EDITOR = 'true'
$env:GIT_SEQUENCE_EDITOR = 'true'

function Log-Vigia([string]$Mensagem) {
  if (-not $Log) { return }
  try {
    # Teto do log (item 14): log sem trava de "ja avisei" em
    # algum caminho futuro nao enche o disco a sessao inteira —
    # passou de 5 MB, gira p/ .1 (um so) e recomeca.
    $infoLog = Get-Item -LiteralPath $Log -ErrorAction SilentlyContinue
    if ($infoLog -and $infoLog.Length -gt 5MB) {
      Move-Item -LiteralPath $Log -Destination "$Log.1" -Force `
        -ErrorAction SilentlyContinue
    }
    $linha = '[{0}] {1}' -f (Get-Date -Format 'yyyy-MM-dd HH:mm:ss'), $Mensagem
    # Dois vigias no mesmo log por instantes (2.40.18):
    # colisao momentanea tenta de novo, nao perde a linha.
    for ($tentLog = 0; $tentLog -lt 3; $tentLog++) {
      try {
        Add-Content -LiteralPath $Log -Value $linha -Encoding utf8 -ErrorAction Stop
        break
      } catch {
        if ($tentLog -eq 2) { throw }
        Start-Sleep -Milliseconds 100
      }
    }
  } catch { }
}
function Ler-TextoCompartilhado([string]$Caminho) {
  # Le sem travar quem escreve (2.40.18): Get-Content -Raw do
  # heartbeat/marcador segurava o arquivo e o echo do .bat
  # falhava com "arquivo ja esta sendo usado". FileShare
  # ReadWrite+Delete deixa truncar/renomear durante a leitura.
  $fluxo = New-Object System.IO.FileStream($Caminho,
    [System.IO.FileMode]::Open, [System.IO.FileAccess]::Read,
    ([System.IO.FileShare]::ReadWrite -bor [System.IO.FileShare]::Delete))
  try {
    $leitor = New-Object System.IO.StreamReader($fluxo)
    try { return $leitor.ReadToEnd() } finally { $leitor.Dispose() }
  } finally { $fluxo.Dispose() }
}
function Citar-Arg([string]$Valor) {
  # Citacao padrao do Windows p/ a linha de comando do filho:
  # sempre entre aspas, aspas internas e barras finais escapadas.
  if ($null -eq $Valor) { $Valor = '' }
  $v = $Valor -replace '(\\*)"', '$1$1\"'
  $v = $v -replace '(\\+)$', '$1$1'
  return '"' + $v + '"'
}
trap {
  # Erro fatal nunca some com a janela escondida (2.40.13):
  # fica no log com a mensagem antes de sair.
  Log-Vigia ("ERRO FATAL pid={0}: {1}" -f $PID, $_.Exception.Message)
  exit 1
}
function Lancar-VigiaFilho([bool]$Visivel) {
  $partes = @('-NoProfile', '-ExecutionPolicy', 'Bypass',
    '-WindowStyle', $(if ($Visivel) { 'Minimized' } else { 'Hidden' }),
    '-File', (Citar-Arg $PSCommandPath),
    '-Modo', 'vigia',
    '-PaiPid', (Citar-Arg "$PaiPid"), '-PaiCriado', (Citar-Arg $PaiCriado),
    '-ServidorPid', (Citar-Arg "$ServidorPid"),
    '-TunelPid', (Citar-Arg "$TunelPid"),
    '-ServidorCriado', (Citar-Arg $ServidorCriado),
    '-TunelCriado', (Citar-Arg $TunelCriado),
    '-LinkEsperado', (Citar-Arg $LinkEsperado),
    '-Heartbeat', (Citar-Arg $Heartbeat),
    '-Log', (Citar-Arg $Log),
    '-TokenLigacao', (Citar-Arg $TokenLigacao),
    '-MarcadorLigacao', (Citar-Arg $MarcadorLigacao),
    '-Porta', (Citar-Arg "$Porta"),
    '-TunelExe', (Citar-Arg $TunelExe))
  if ($Subida) { $partes += '-Subida' }
  $psi = New-Object System.Diagnostics.ProcessStartInfo
  $psi.FileName = 'powershell.exe'
  $psi.Arguments = ($partes -join ' ')
  $psi.WorkingDirectory = $PSScriptRoot
  if ($Visivel) {
    # Reserva visivel: janela minimizada propria (conhost via
    # UseShellExecute), nao herda a janela do .bat.
    $psi.UseShellExecute = $true
    $psi.WindowStyle = [System.Diagnostics.ProcessWindowStyle]::Minimized
  } else {
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    # NUNCA herdar os canos do lancador (2.40.15): o .bat
    # captura a saida do lancador com for /f, que so termina
    # quando TODOS os donos do cano fecham. Filho escondido
    # herdando o stdout segurava o cano a sessao inteira e a
    # ligacao travava no passo 3/6 por minutos, mesmo com o
    # vigia ja no ar. Canos proprios redirecionados: o filho
    # troca Console.Out/Error p/ arquivo na largada.
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.RedirectStandardInput = $true
  }
  $procFilho = [System.Diagnostics.Process]::Start($psi)
  if (-not $Visivel) {
    # Fecha a entrada do filho ja: ele nao le stdin e cano
    # aberto a mais e so risco de segurar alguem (2.40.16).
    try { $procFilho.StandardInput.Close() } catch { }
  }
  return $procFilho
}
function Confirmar-VigiaFilho($Filho) {
  # Lancamento CONFIRMADO (2.40.13): nao basta o processo
  # existir no instante do Start - em 27-28/12 ele morria em
  # seguida sem log e o .bat so dizia "nao subiu". Espera o
  # sinal "processo comecou pid=<filho>" no log (ate ~5s,
  # folga p/ antivirus varrendo o script) ou a morte dele.
  # Vivo sem sinal no prazo = devolve vivo mesmo assim (lento
  # nao e morto); morto = devolve o codigo de saida.
  $prazo = (Get-Date).AddSeconds(5)
  while ((Get-Date) -lt $prazo) {
    if ($Filho.HasExited) {
      return @{ Vivo = $false; Codigo = $Filho.ExitCode }
    }
    if ($Log -and (Test-Path -LiteralPath $Log)) {
      try {
        $cauda = Get-Content -LiteralPath $Log -Tail 20 `
          -ErrorAction Stop
        if ($cauda -match ("processo comecou pid={0} " -f $Filho.Id)) {
          return @{ Vivo = $true; Codigo = 0 }
        }
      } catch { }
    }
    Start-Sleep -Milliseconds 250
  }
  if ($Filho.HasExited) {
    return @{ Vivo = $false; Codigo = $Filho.ExitCode }
  }
  return @{ Vivo = $true; Codigo = 0 }
}
function Gravar-Resultado([string]$Valor) {
  # Escrita atomica (2.40.16): temporario + Move, o .bat nunca
  # le resultado pela metade e degrada com o vigia no ar.
  if (-not $ResultadoArquivo) { return }
  try {
    Set-Content -LiteralPath "$ResultadoArquivo.tmp$PID" `
      -Value $Valor -Encoding ascii -ErrorAction Stop
    Move-Item -LiteralPath "$ResultadoArquivo.tmp$PID" `
      -Destination $ResultadoArquivo -Force -ErrorAction Stop
  } catch { }
}
if ($IniciarVigia) {
  # PID do lancador p/ o timeout duro do .bat (2.40.16).
  if ($ResultadoArquivo) {
    try {
      Set-Content -LiteralPath "$ResultadoArquivo.lancador.tmp$PID" `
        -Value $PID -Encoding ascii -ErrorAction Stop
      Move-Item -LiteralPath "$ResultadoArquivo.lancador.tmp$PID" `
        -Destination "$ResultadoArquivo.lancador" -Force `
        -ErrorAction Stop
    } catch { }
  }
  try {
    # Captura do cmd pai AQUI (2.40.16): pai deste lancador e
    # o cmd da janela de ligacao. Antes o .bat capturava com
    # chamada sincrona sem timeout no passo 3 e travava a
    # ligacao inteira; agora quem trava e so este lancador, e
    # o .bat mata a arvore no prazo e degrada sem vigia.
    if ($PaiPid -le 0) {
      try {
        $eu = Get-CimInstance Win32_Process `
          -Filter "ProcessId=$PID" -ErrorAction Stop
        $paiCandidato = [int]$eu.ParentProcessId
        $procPai = Get-Process -Id $paiCandidato `
          -ErrorAction SilentlyContinue
        if ($procPai -and $procPai.ProcessName -eq 'cmd') {
          $PaiPid = $paiCandidato
          try { $PaiCriado = $procPai.StartTime.Ticks.ToString() }
          catch { $PaiCriado = '' }
        }
      } catch {
        Log-Vigia ("iniciar-vigia: captura do pai falhou: {0}" -f $_.Exception.Message)
      }
    }
    $filho = Lancar-VigiaFilho $false
    Log-Vigia ("iniciar-vigia: filho pid={0} subida={1}" -f $filho.Id, [bool]$Subida)
    $conf = Confirmar-VigiaFilho $filho
    if (-not $conf.Vivo) {
      # Filho escondido morreu na largada (antivirus/protecao
      # costuma matar powershell oculto gerando powershell
      # oculto): tenta UMA vez com janela minimizada visivel,
      # que nao e o padrao bloqueado e mostra o erro se cair.
      Log-Vigia ("iniciar-vigia: filho escondido morreu (codigo {0}); tentando janela minimizada visivel" -f $conf.Codigo)
      Write-Host "[AVISO] O vigia escondido nao subiu; tentando com janela minimizada visivel (pode minimizar, nao feche)."
      $filho = Lancar-VigiaFilho $true
      Log-Vigia ("iniciar-vigia: filho visivel pid={0} subida={1}" -f $filho.Id, [bool]$Subida)
      $conf = Confirmar-VigiaFilho $filho
    }
    if (-not $conf.Vivo) {
      Log-Vigia ("iniciar-vigia FALHOU: filho morreu na largada (codigo {0})" -f $conf.Codigo)
      Write-Host ("[AVISO] Nao consegui iniciar o vigia do link (filho morreu na largada, codigo {0})." -f $conf.Codigo)
      if ($Log -and (Test-Path -LiteralPath "$Log.erro")) {
        Write-Host 'Ultimas linhas do erro do vigia:'
        Get-Content -LiteralPath "$Log.erro" -Tail 10 `
          -ErrorAction SilentlyContinue | Write-Host
      }
      Gravar-Resultado ("erro;{0};{1}" -f $PaiPid, $PaiCriado)
      exit 1
    }
    Gravar-Resultado ("{0};{1};{2}" -f $filho.Id, $PaiPid, $PaiCriado)
    Write-Output $filho.Id
    exit 0
  } catch {
    Log-Vigia ("iniciar-vigia FALHOU: {0}" -f $_.Exception.Message)
    Write-Host ("[AVISO] Nao consegui iniciar o vigia do link: {0}" -f $_.Exception.Message)
    Gravar-Resultado ("erro;{0};{1}" -f $PaiPid, $PaiCriado)
    exit 1
  }
}

function Mascarar-Url([string]$Texto) {
  # URL sem credencial p/ tela/log (pos-2.29.0 item 14).
  $t = "$Texto" -replace '([a-z][a-z0-9+.-]*://)[^/@\s]+@', '$1***@'
  $t = $t -replace '([?&](token|access_token|password|senha|secret|key)=)[^&#\s]+', '$1***'
  return $t
}
function CaminhoExe([string]$ExeRelativo) {
  # Caminho montado SEM exigir existencia (pos-2.29.0 item 29):
  # Resolve-Path lancava se o exe foi movido/renomeado com o
  # servidor rodando, e o vigia concluia "morreu" e limpava o
  # link com o servidor vivo. GetFullPath nao toca o disco.
  if ([IO.Path]::IsPathRooted($ExeRelativo)) {
    return [IO.Path]::GetFullPath($ExeRelativo)
  }
  return [IO.Path]::GetFullPath((Join-Path $PSScriptRoot $ExeRelativo))
}
function Encerrar-Gracioso([int]$ProcessoPid) {
  # NUNCA CloseMainWindow (2.40.2): servidor/tunel sobem com
  # start /b na MESMA janela de console do cmd; WM_CLOSE na
  # janela principal deles fecha o terminal inteiro (o
  # LIGAR-FST "fechando" ao relancar com vigia orfao). Encerra
  # so o PID conferido por quem chama, sem tocar na janela.
  try {
    $proc = Get-Process -Id $ProcessoPid -ErrorAction SilentlyContinue
    if (-not $proc) { return }
    Stop-Process -Id $ProcessoPid -Force -ErrorAction SilentlyContinue
    $null = $proc.WaitForExit(3000)
  } catch {
    Stop-Process -Id $ProcessoPid -Force -ErrorAction SilentlyContinue
  }
}

function Repo-Confere {
  # Publicar/limpar so no repo que os apps consultam (5): o
  # endpoint do updater no tauri.conf e esse repo (o PREPARAR
  # grava o mesmo no link atual). Origin trocado publicava o link
  # num repo que nenhum app le, em silencio.
  try {
    $conf = Get-Content -Raw -LiteralPath `
      (Join-Path $PSScriptRoot 'desktop\src-tauri\tauri.conf.json')
  } catch { return $false }
  # Arquivo vazio: Get-Content -Raw devolve $null no PS 5.1 e o
  # regex em $null lanca excecao em vez de "nao casou".
  if (-not $conf) { return $false }
  $m = [regex]::Match($conf,
    'github\.com/([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+)/releases/latest/download/latest\.json')
  if (-not $m.Success) {
    Write-Host '[AVISO] Updater sem repo configurado (rode o PREPARAR-GITHUB.bat); link nao publicado.'
    return $false
  }
  $esperado = "$($m.Groups[1].Value)/$($m.Groups[2].Value)"
  $origin = (git remote get-url origin 2>$null | Out-String).Trim()
  $mo = [regex]::Match($origin,
    '^(?:https://github\.com/|git@github\.com:|ssh://git@github\.com/)([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+?)(?:\.git)?/?$')
  if (-not $mo.Success) {
    Write-Host '[AVISO] Remote origin nao e um repo do GitHub; link nao publicado.'
    return $false
  }
  $atualRepo = "$($mo.Groups[1].Value)/$($mo.Groups[2].Value)"
  if ($atualRepo -ine $esperado) {
    Write-Host "[AVISO] Origin ($atualRepo) nao e o repo dos apps ($esperado); link nao publicado."
    return $false
  }
  # Pushurl tambem (fetch certo + push p/ outro repo publicava o
  # link onde nenhum app le). --all: com varias pushurls o git
  # empurra p/ TODAS, entao todas tem que ser o repo esperado.
  $pushUrls = @(git remote get-url --push --all origin 2>$null)
  if ($pushUrls.Count -eq 0) {
    Write-Host '[AVISO] Origin sem URL de push; link nao publicado.'
    return $false
  }
  foreach ($pushUrl in $pushUrls) {
    $mp = [regex]::Match("$pushUrl".Trim(),
      '^(?:https://github\.com/|git@github\.com:|ssh://git@github\.com/)([A-Za-z0-9_.-]+)/([A-Za-z0-9_.-]+?)(?:\.git)?/?$')
    if (-not $mp.Success -or
        "$($mp.Groups[1].Value)/$($mp.Groups[2].Value)" -ine $esperado) {
      Write-Host "[AVISO] URL de push do origin ($(Mascarar-Url $pushUrl)) nao e o repo dos apps ($esperado); link nao publicado."
      return $false
    }
  }
  return $true
}

function Publicar-Link([string]$NovoLink, [string]$Esperado = '') {
  # So link de tunel conhecido (ou vazio p/ limpar) e publicado:
  # texto qualquer nunca vira o endereco que os apps seguem.
  if ($NovoLink -and $NovoLink -notmatch
      '^https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com$' -and
      $NovoLink -notmatch
      '^https://[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$' -and
      $NovoLink -notmatch '^https://[a-z0-9-]+\.[a-z]+\.pinggy\.link$' -and
      $NovoLink -notmatch '^https://[a-z0-9-]+(\.[a-z0-9-]+)?\.lhr\.life$') {
    Write-Host '[AVISO] Link em formato desconhecido; nao publico.'
    return $false
  }
  # Arquivo local (item 8): so grava DEPOIS de conferir o que
  # esta publicado. Zerar antes apagava o link local de outra
  # ligacao quando a limpeza era recusada pelo compare-e-limpa.
  # Limpar so zera o local se ele for o link desta ligacao.
  # Pos-2.28.0 item 18: gravar o link LOCAL nunca lanca excecao.
  # Arquivo travado/somente-leitura com ErrorActionPreference
  # Stop matava o VIGIA inteiro (sem limpar link nem encerrar
  # orfaos) em vez de so falhar esta publicacao. Devolve $true/
  # $false e quem chama propaga: sucesso remoto com falha local
  # vira publicacao falhada (o retry do vigia tenta de novo).
  $gravarLocal = {
    try {
      $caminhoLocal = Join-Path $PSScriptRoot 'link-atual.txt'
      if ($NovoLink) {
        [IO.File]::WriteAllText($caminhoLocal,
          $NovoLink + "`n", (New-Object Text.UTF8Encoding $false))
      } else {
        $localAtual = ''
        if (Test-Path $caminhoLocal) {
          # PS 5.1: Get-Content -Raw de arquivo VAZIO devolve $null
          # e .Trim() em $null derrubava a limpeza (link-atual.txt
          # vazio e o estado normal sem link).
          $conteudoLocal = Get-Content -Raw $caminhoLocal
          if ($conteudoLocal) { $localAtual = $conteudoLocal.Trim() }
        }
        if (-not $localAtual -or
            ($Esperado -and $localAtual -eq $Esperado.Trim())) {
          [IO.File]::WriteAllText($caminhoLocal,
            '', (New-Object Text.UTF8Encoding $false))
        }
      }
      return $true
    } catch {
      Write-Host "[AVISO] Nao consegui gravar o link-atual.txt local ($($_.Exception.Message)); publicacao marcada como falhada, vigia segue vivo."
      return $false
    }
  }
  if (-not (Get-Command git -ErrorAction SilentlyContinue)) {
    $null = & $gravarLocal; return $false
  }
  if (-not (Test-Path (Join-Path $PSScriptRoot '.git'))) {
    $null = & $gravarLocal; return $false
  }
  if (-not (Repo-Confere)) { $null = & $gravarLocal; return $false }
  try {
  foreach ($tentativa in 1..2) {
    $env:GIT_HTTP_LOW_SPEED_LIMIT='1'; $env:GIT_HTTP_LOW_SPEED_TIME='20'; git fetch -q origin main 2>$null
    if ($LASTEXITCODE -ne 0) {
      $null = & $gravarLocal
      Write-Host '[AVISO] Sem contato com o GitHub: link gravado local, nao publicado.'
      return $false
    }
    git cat-file -e 'origin/main:link-atual.txt' 2>$null
    $atual = ''
    if ($LASTEXITCODE -eq 0) {
      $atual = (git show 'origin/main:link-atual.txt' 2>$null | Out-String).Trim()
    }
    if ($atual -eq $NovoLink.Trim()) { return (& $gravarLocal) }
    # Limpar so o link DESTA ligacao (5/8): esperado VAZIO nao
    # apaga link de outra ligacao, e esperado diferente tambem
    # nao. Quem limpa tem que dizer qual link e o seu.
    if (-not $NovoLink -and $atual -and
        (-not $Esperado -or $atual -ne $Esperado.Trim())) {
      Write-Host 'Link publicado e de outra ligacao; nao limpo.'
      return (& $gravarLocal)
    }
    $indiceTmp = Join-Path ([IO.Path]::GetTempPath()) `
      ('fst-link-index-' + [Guid]::NewGuid().ToString('N'))
    $indiceAnterior = $env:GIT_INDEX_FILE
    try {
      $env:GIT_INDEX_FILE = $indiceTmp
      git read-tree origin/main
      if ($LASTEXITCODE -ne 0) { throw 'read-tree falhou' }
      # Bytes exatos via arquivo temporario: string pelo pipeline
      # do PowerShell ganhava quebra de linha extra no blob.
      $blobTmp = Join-Path ([IO.Path]::GetTempPath()) `
        ('fst-link-blob-' + [Guid]::NewGuid().ToString('N'))
      try {
        $conteudo = if ($NovoLink) { $NovoLink + "`n" } else { '' }
        [IO.File]::WriteAllText($blobTmp, $conteudo,
          (New-Object Text.UTF8Encoding $false))
        $blob = git hash-object -w -- $blobTmp
      } finally {
        Remove-Item $blobTmp -Force -ErrorAction SilentlyContinue
      }
      if ($LASTEXITCODE -ne 0 -or -not $blob) { throw 'hash-object falhou' }
      git update-index --add --cacheinfo "100644,$($blob.Trim()),link-atual.txt"
      if ($LASTEXITCODE -ne 0) { throw 'update-index falhou' }
      $arvore = (git write-tree).Trim()
      if ($LASTEXITCODE -ne 0 -or -not $arvore) { throw 'write-tree falhou' }
    } finally {
      if ($null -eq $indiceAnterior) {
        Remove-Item Env:GIT_INDEX_FILE -ErrorAction SilentlyContinue
      } else { $env:GIT_INDEX_FILE = $indiceAnterior }
      Remove-Item $indiceTmp -Force -ErrorAction SilentlyContinue
    }
    # Identidade: a configurada, ou uma neutra so p/ este commit.
    if (-not $env:GIT_AUTHOR_NAME -or -not $env:GIT_AUTHOR_EMAIL -or
        -not $env:GIT_COMMITTER_NAME -or -not $env:GIT_COMMITTER_EMAIL) {
      $nome = git config user.name 2>$null
      $email = git config user.email 2>$null
      if (-not $nome) { $nome = 'FST (link)' }
      if (-not $email) { $email = 'fst-link@localhost' }
      if (-not $env:GIT_AUTHOR_NAME) { $env:GIT_AUTHOR_NAME = $nome }
      if (-not $env:GIT_COMMITTER_NAME) { $env:GIT_COMMITTER_NAME = $nome }
      if (-not $env:GIT_AUTHOR_EMAIL) { $env:GIT_AUTHOR_EMAIL = $email }
      if (-not $env:GIT_COMMITTER_EMAIL) { $env:GIT_COMMITTER_EMAIL = $email }
    }
    $commit = (git commit-tree $arvore -p origin/main -m 'link atual do servidor').Trim()
    if ($LASTEXITCODE -ne 0 -or -not $commit) {
      $null = & $gravarLocal
      Write-Host '[AVISO] Nao consegui commitar o link; amigos colam o link na mao.'
      return $false
    }
    git push -q origin "${commit}:main" 2>$null
    if ($LASTEXITCODE -eq 0) {
      $localOk = & $gravarLocal
      if ($NovoLink) {
        Write-Host 'Link publicado no GitHub: quem tem o app detecta sozinho.'
      } else {
        Write-Host 'Link antigo limpo no GitHub (app dos amigos para de tentar o morto).'
      }
      return $localOk
    }
    # Corrida: origin avancou entre fetch e push; refaz uma vez.
    if ($tentativa -eq 2) {
      $null = & $gravarLocal
      Write-Host '[AVISO] Nao consegui publicar o link no GitHub - os amigos'
      Write-Host '        com o app vao precisar colar o link na mao desta vez.'
      return $false
    }
  }
  } catch {
    $null = & $gravarLocal
    Write-Host "[AVISO] Falha ao publicar o link ($($_.Exception.Message)); link local preservado."
    return $false
  }
  return $false
}

function CriadoTicks($Proc) {
  # StartTime lanca excecao se o processo morreu entre o
  # Get-Process e a leitura (ou sem acesso) — item 24: com
  # ErrorActionPreference Stop, isso MATAVA o vigia no meio do
  # ciclo, sem limpar o link nem encerrar orfaos. '' = nao deu
  # p/ ler; quem chama decide pelo resto (caminho/nome).
  try { return "$($Proc.StartTime.Ticks)" } catch { return '' }
}
function ProcessoNosso([int]$ProcessoPid, [string]$ExeRelativo,
    [string]$Criado = '') {
  if ($ProcessoPid -le 0) { return $false }
  $proc = Get-Process -Id $ProcessoPid -ErrorAction SilentlyContinue
  if (-not $proc) { return $false }
  # PID reutilizado por OUTRA ligacao do mesmo exe (5): mesmo
  # caminho, outra criacao = nao e o nosso; vigia velho nao mata
  # servidor/tunel novos nem segura link morto. Ticks ilegivel
  # (morreu na corrida/sem acesso) nao condena sozinho: o caminho
  # exato abaixo decide (processo morto nao devolve Path).
  $ticks = CriadoTicks $proc
  if ($Criado -and $ticks -and $ticks -ne $Criado) {
    return $false
  }
  try {
    $esperado = CaminhoExe $ExeRelativo
    return ($proc.Path -eq $esperado)
  } catch { return $false }
}
function LigacaoAindaNossa {
  # Sem token/marcador (chamada antiga) = comportamento de
  # antes. Com token, marcador vazio/ilegivel/ausente e
  # FAIL-CLOSED (2.40.2): a ligacao nova grava o marcador
  # antes de subir o vigia, entao marcador sumido nao prova
  # que ainda e nossa -- orfao nao mata nem limpa nada (so
  # sai). Leitura tenta 3x (antivirus travando o arquivo na
  # troca nao derruba o vigia legitimo).
  if (-not $TokenLigacao -or -not $MarcadorLigacao) { return $true }
  for ($tentativa = 0; $tentativa -lt 3; $tentativa++) {
    try {
      $atual = (Ler-TextoCompartilhado $MarcadorLigacao).Trim()
      if ($atual) { return ($atual -eq $TokenLigacao.Trim()) }
    } catch { }
    if ($tentativa -lt 2) { Start-Sleep -Milliseconds 300 }
  }
  return $false
}
function Encerrar-Orfao([int]$ProcessoPid, [string]$ExeRelativo,
    [string]$Criado = '') {
  # Token reconferido antes de QUALQUER morte (2.40.2): orfao
  # de ligacao anterior nao mata nem pelo PID conhecido.
  if (-not (LigacaoAindaNossa)) {
    Log-Vigia 'outra ligacao assumiu (token trocado/ilegivel); nao mato processo nenhum'
    return
  }
  # So mata se o PID ainda for exatamente o nosso executavel
  # (PID reutilizado por outro programa nunca e morto).
  if (ProcessoNosso $ProcessoPid $ExeRelativo $Criado) {
    Encerrar-Gracioso $ProcessoPid
    return
  }
  # Vigia sem PID do tunel (item 15): a busca inicial do .bat
  # pode nao achar o PID e o tunel ficava orfao p/ sempre ao
  # fechar a janela. Sem PID, encerra pelo executavel EXATO +
  # linha de comando desta porta (nunca cloudflared alheio).
  if ($ProcessoPid -le 0 -and -not (LigacaoAindaNossa)) {
    Log-Vigia 'outra ligacao assumiu (token trocado); nao mato processo por executavel+porta'
    return
  }
  if ($ProcessoPid -le 0 -and $Porta -gt 0 -and
      $ExeRelativo -like '*cloudflared.exe') {
    try {
      $exe = CaminhoExe $ExeRelativo
      Get-CimInstance Win32_Process -Filter "Name='cloudflared.exe'" |
        Where-Object { $_.ExecutablePath -eq $exe -and
          $_.CommandLine -like "*tunnel --url http://127.0.0.1:$Porta *" } |
        ForEach-Object { Encerrar-Gracioso $_.ProcessId }
    } catch { }
  }
  # Tunel reserva SSH sem PID: exe exato + destino conhecido
  # + porta na linha de comando (nunca ssh alheio).
  if ($ProcessoPid -le 0 -and $Porta -gt 0 -and
      $ExeRelativo -like '*\OpenSSH\ssh.exe') {
    try {
      $exe = CaminhoExe $ExeRelativo
      Get-CimInstance Win32_Process -Filter "Name='ssh.exe'" |
        Where-Object { $_.ExecutablePath -eq $exe -and
          ($_.CommandLine -like '*a.pinggy.io*' -or
           $_.CommandLine -like '*nokey@localhost.run*') -and
          $_.CommandLine -like "*127.0.0.1:$Porta*" } |
        ForEach-Object { Encerrar-Gracioso $_.ProcessId }
    } catch { }
  }
  # Vigia de subida sem PID do servidor (item 18): quem escuta
  # na porta e e o nosso fst.exe e orfao da subida interrompida.
  # Listener alheio na frente nao esconde o nosso (item 29:
  # itera TODOS, nao so o primeiro).
  if ($ProcessoPid -le 0 -and $Porta -gt 0 -and
      $ExeRelativo -like '*fst.exe') {
    try {
      $exe = CaminhoExe $ExeRelativo
      Get-NetTCPConnection -LocalPort $Porta -State Listen `
          -ErrorAction SilentlyContinue |
        ForEach-Object {
          $proc = Get-Process -Id $_.OwningProcess `
            -ErrorAction SilentlyContinue
          if ($proc -and $proc.Path -eq $exe) {
            Encerrar-Gracioso $proc.Id
          }
        }
    } catch { }
  }
}

if ($Modo -eq 'publicar') {
  if (Publicar-Link $Link $LinkEsperado) { exit 0 } else { exit 1 }
}

function Limpar-Link-ComRetry {
  # Limpeza que falha (rede/GitHub fora) tenta de novo com
  # backoff (item 30: nada de git fetch a cada 2s/20s p/ sempre
  # com o tunel caido): 20s, 40s, 80s... teto 5 min por espera e
  # ~15 min no TOTAL (prazo, nao contagem de tentativas: 12
  # tentativas com esse backoff somavam ~45 min de espera, bem
  # alem do anunciado). Compare-e-limpa protege link mais novo.
  $espera = 20
  $prazo = (Get-Date).AddMinutes(15)
  while ($true) {
    if (-not (LigacaoAindaNossa)) {
      Log-Vigia 'outra ligacao assumiu (token trocado); nao limpo o link dela'
      return
    }
    $limpou = $false
    try { $limpou = Publicar-Link '' $LinkEsperado } catch {
      Write-Host "[AVISO] Limpeza do link falhou ($($_.Exception.Message)); vigia segue tentando."
    }
    if ($limpou) { return }
    $restante = ($prazo - (Get-Date)).TotalSeconds
    if ($restante -le 0) { return }
    Start-Sleep -Seconds ([Math]::Min($espera, [Math]::Ceiling($restante)))
    $espera = [Math]::Min($espera * 2, 300)
  }
}

# --- vigia ---
function HeartbeatFresco([int]$LimiarSegundos) {
  if (-not $Heartbeat -or -not (Test-Path $Heartbeat)) {
    return $false
  }
  try {
    $idade = (Get-Date) - (Get-Item $Heartbeat).LastWriteTime
    return ($idade.TotalSeconds -le $LimiarSegundos)
  } catch { return $false }
}
function PaiTemFilhoTrabalhando {
  # O .bat esta no meio de um comando longo (cargo compilando,
  # download do cloudflared, prompt de senha, git publicando):
  # o cmd pai tem um filho trabalhando que NAO e o servidor nem
  # o tunel (esses sobrevivem ao .bat e nao provam nada). E a
  # prova que permite limiar CURTO de heartbeat na subida sem
  # condenar janela viva compilando (item 4): heartbeat velho +
  # nenhum filho trabalhando = .bat acabou/abortou num cmd /k.
  # Leitura que falha nao condena (devolve $true; o teto de
  # 1800s da guarda principal continua valendo).
  try {
    $exeServidor = CaminhoExe 'target\release\fst.exe'
    $exeTunel = CaminhoExe $TunelExe
    $filhos = @(Get-CimInstance Win32_Process `
      -Filter "ParentProcessId=$PaiPid" -ErrorAction Stop)
    foreach ($filho in $filhos) {
      if ($filho.ProcessId -eq $ServidorPid -or
          $filho.ProcessId -eq $TunelPid) { continue }
      if ($filho.ExecutablePath -eq $exeServidor -or
          $filho.ExecutablePath -eq $exeTunel) { continue }
      # Console classico: conhost/OpenConsole e filho do cmd
      # ocioso e nao prova trabalho (2.40.2).
      if ($filho.Name -eq 'conhost.exe' -or
          $filho.Name -eq 'OpenConsole.exe') { continue }
      return $true
    }
    return $false
  } catch { return $true }
}
function PaiVivo {
  # Limiar curto (item 4): antes a subida usava 1800s em tudo —
  # fechar a janela compilando/baixando so limpava link/orfaos
  # ate ~30 min depois. Agora quem prova janela viva e a
  # identidade do cmd pai (o .bat passa o PID do cmd, nao o do
  # avo/explorer: fechar a janela mata o cmd na hora) +
  # heartbeat fresco (90s na subida, 180s na supervisao, que
  # renova a cada ~10s) + filho trabalhando nos comandos
  # longos (guarda no laco principal). 1800s so resta p/ sem
  # PID nenhum (captura falhou: sem identidade, heartbeat
  # velho de compilacao nao pode condenar) e como teto anti-
  # vazamento de cmd /k esquecido.
  $limiarFresco = if ($Subida) { 90 } else { 180 }
  if ($PaiPid -le 0) {
    return (HeartbeatFresco $(if ($Subida) { 1800 } else { 180 }))
  }
  $proc = Get-Process -Id $PaiPid -ErrorAction SilentlyContinue
  if (-not $proc) { return $false }
  # ProcessName/StartTime de processo que acabou de morrer lancam
  # excecao (item 24) e matavam o vigia sem limpar nada.
  try {
    if ($proc.ProcessName -ne 'cmd') {
      # PID reutilizado por outro programa (ou pai que nao e o
      # cmd do .bat): heartbeat fresco ainda prova a janela
      # viva; sem ele, condena no limiar curto.
      return (HeartbeatFresco $limiarFresco)
    }
  } catch { return $false }
  # PID reutilizado: mesmo numero, outra criacao = janela morreu.
  # Ticks ilegivel nao condena sozinho (heartbeat e a outra prova).
  $ticks = CriadoTicks $proc
  if ($PaiCriado -and $ticks -and $ticks -ne $PaiCriado) {
    # Heartbeat fresco prova a janela viva mesmo com ticks
    # divergente (2.31.1): valor capturado/relancado com
    # formato diferente nao pode declarar a janela morta e
    # limpar link/servidor vivos. Sem heartbeat fresco, o
    # ticks divergente continua condenando (PID reutilizado).
    return (HeartbeatFresco $limiarFresco)
  }
  return $true
}
function Adotar-ServidorPorPorta {
  # ServidorPid=0/errado no vigia principal (2.40.18) nao
  # pode virar "servidor morreu": quem escuta na porta e e
  # exatamente o nosso fst.exe E o servidor desta ligacao
  # (token ja conferido no laco). Adota PID+criacao e loga.
  if ($Porta -le 0) { return $false }
  try {
    $exe = CaminhoExe 'target\release\fst.exe'
    foreach ($conexao in @(Get-NetTCPConnection -LocalPort $Porta `
        -State Listen -ErrorAction SilentlyContinue)) {
      $proc = Get-Process -Id $conexao.OwningProcess `
        -ErrorAction SilentlyContinue
      if ($proc -and $proc.Path -eq $exe) {
        $script:ServidorPid = $proc.Id
        $script:ServidorCriado = CriadoTicks $proc
        Log-Vigia ("servidor adotado pela porta {0}: pid={1}" -f $Porta, $proc.Id)
        return $true
      }
    }
  } catch { }
  return $false
}
$tunelAvisado = $false
$tunelNaoConfirmadoAvisado = $false
$servidorNaoConfirmadoAvisado = $false
$proximaConferenciaFilho = [DateTime]::MinValue
$filhoTrabalhandoCache = $true
$linkMortoN = 0
$linkConfirmado = $false
$ciclosSaudeLink = 0
$proximaLimpeza = [DateTime]::MinValue
$esperaLimpeza = 20
$ultimoCiclo = Get-Date
$gracaAte = [DateTime]::MinValue
$mortosSeguidos = 0
$primeiroCiclo = $true
Log-Vigia ("vigia comecou: pid={0} subida={1} paiPid={2} servidorPid={3} tunelPid={4} porta={5} heartbeatExiste={6}" -f $PID, [bool]$Subida, $PaiPid, $ServidorPid, $TunelPid, $Porta, [bool]($Heartbeat -and (Test-Path $Heartbeat)))
while ($true) {
  Start-Sleep -Seconds 2
  $agora = Get-Date
  if (($agora - $ultimoCiclo).TotalSeconds -gt 30) {
    # Hibernou/suspendeu (item 15): o heartbeat ficou velho
    # dormindo, nao porque a janela fechou. Graca de 3 min p/
    # a supervisao renovar ao acordar antes de declarar morte.
    $gracaAte = $agora.AddSeconds(180)
  }
  $ultimoCiclo = $agora
  $paiVivo = PaiVivo
  if (-not $paiVivo -and $agora -lt $gracaAte -and $Heartbeat -and
      (Test-Path $Heartbeat)) {
    $paiVivo = $true
  }
  # Heartbeat com PID (pos-2.29.0 item 29): o conteudo e
  # "vivo <paiPid>"; se o PID gravado nao e o pai desta
  # ligacao, o arquivo e de outra (ou o pai trocou) e nao
  # prova vida desta janela.
  if ($paiVivo -and $PaiPid -gt 0 -and $Heartbeat -and
      (Test-Path $Heartbeat)) {
    try {
      $conteudoHb = Ler-TextoCompartilhado $Heartbeat
      # PaiPid pode vir vazio no heartbeat inicial (2.40.16:
      # captura dentro do lancador); token continua conferido.
      if ($conteudoHb -match 'vivo\s+(\d+)\s' -and
          [int]$Matches[1] -ne $PaiPid) { $paiVivo = $false }
      if ($TokenLigacao -and
          $conteudoHb -match 'vivo\s+\d*\s+(\S+)' -and
          $Matches[1] -ne $TokenLigacao.Trim()) { $paiVivo = $false }
    } catch { }
  }
  # Pai cmd que nunca morre (item 30): .bat rodado de um cmd /k
  # ou terminal que fica aberto — o processo pai segue vivo
  # depois que o .bat acabou. O heartbeat que a supervisao do
  # .bat renova e a prova de vida de verdade: parado ha 3 min
  # (folga p/ um publicar lento no meio), a janela acabou.
  if ($paiVivo -and $Heartbeat -and (Test-Path $Heartbeat) -and
      $agora -ge $gracaAte) {
    $idade = (Get-Date) - (Get-Item $Heartbeat).LastWriteTime
    # Limiar curto (item 4): heartbeat parado ha 90s na subida
    # (180s na supervisao) so condena se o cmd pai NAO tem
    # filho trabalhando — compilacao/download/prompt/git sao
    # um comando so, sem renovar heartbeat, e nao podem ser
    # condenados vivos. Filho conferido no maximo a cada ~30s
    # (CIM nao e de graca a cada ciclo de 2s). Teto de 1800s
    # continua: cmd /k esquecido com outro programa rodando
    # nao segura o vigia p/ sempre.
    $limiar = if ($Subida) { 90 } else { 180 }
    if ($idade.TotalSeconds -gt 1800) {
      $paiVivo = $false
    } elseif ($idade.TotalSeconds -gt $limiar -and $PaiPid -gt 0) {
      if ($agora -ge $proximaConferenciaFilho) {
        $proximaConferenciaFilho = $agora.AddSeconds(30)
        $filhoTrabalhandoCache = PaiTemFilhoTrabalhando
      }
      if (-not $filhoTrabalhandoCache) { $paiVivo = $false }
    }
  }
  # Servidor/tunel vivos = PID ainda e o NOSSO executavel (PID
  # reutilizado por outro programa nao segura o link no ar).
  if (-not $Subida -and
      -not (ProcessoNosso $ServidorPid 'target\release\fst.exe' $ServidorCriado)) {
    $null = Adotar-ServidorPorPorta
  }
  $servidorVivo = ProcessoNosso $ServidorPid 'target\release\fst.exe' $ServidorCriado
  if ($primeiroCiclo) {
    $primeiroCiclo = $false
    Log-Vigia ("primeiro ciclo: paiVivo={0} servidorVivo={1} subida={2} servidorPid={3} tunelPid={4}" -f $paiVivo, $servidorVivo, [bool]$Subida, $ServidorPid, $TunelPid)
  }
  # Servidor existe mas nao confirmou caminho/ticks (2.31.1):
  # divergencia de FORMATO nao e prova de morte — mas PID
  # reutilizado por OUTRO programa (caminho legivel e diferente
  # do nosso fst.exe) E morte: antes qualquer processo vivo no
  # PID forcava "vivo" p/ sempre, logando a cada ciclo (~2s,
  # sem trava) e nunca limpando o link (item 14). Mesma guarda
  # do tunel: so forca vivo com caminho ilegivel ou exato, e
  # loga uma vez so.
  if (-not $Subida -and -not $servidorVivo -and $ServidorPid -gt 0) {
    $procServidor = Get-Process -Id $ServidorPid `
      -ErrorAction SilentlyContinue
    if ($procServidor) {
      $caminhoServidor = ''
      try { $caminhoServidor = $procServidor.Path } catch { }
      if (-not $caminhoServidor -or
          $caminhoServidor -eq (CaminhoExe 'target\release\fst.exe')) {
        if (-not $servidorNaoConfirmadoAvisado) {
          $servidorNaoConfirmadoAvisado = $true
          Log-Vigia 'servidor existe mas nao confirmou caminho/ticks; nao vou limpar o link por isso'
        }
        $servidorVivo = $true
      }
    }
  }
  # Morte precisa persistir 3 ciclos seguidos (~6s) antes de
  # limpar/matar (2.31.1): falha transitoria de leitura nao
  # derruba link/servidor vivos; o motivo fica no log.
  if (-not $paiVivo -or (-not $Subida -and -not $servidorVivo)) {
    $mortosSeguidos++
    Log-Vigia ("ciclo morto {0}/3: paiVivo={1} servidorVivo={2} subida={3}" -f $mortosSeguidos, $paiVivo, $servidorVivo, [bool]$Subida)
    if ($mortosSeguidos -lt 3) { continue }
  } else {
    $mortosSeguidos = 0
  }
  if (-not (LigacaoAindaNossa)) {
    # Outra ligacao assumiu esta porta/pasta (item 6): este
    # vigia e orfao da anterior. Sair sem matar servidor/tunel
    # nem limpar link — sao da ligacao nova.
    Log-Vigia 'saindo: outra ligacao assumiu (token trocado); nao mato nem limpo nada dela'
    if ($Heartbeat) {
      Remove-Item $Heartbeat -Force -ErrorAction SilentlyContinue
    }
    exit 0
  }
  if ($Subida -and -not $paiVivo) {
    # Janela fechada DURANTE a subida (item 18): tunel/servidor
    # orfaos encerrados pelo executavel+porta (ainda nao ha PID
    # conhecido) e link limpo — o novo ja publicado se o
    # link-atual.txt local tiver um, senao o anterior. Sem
    # isto, fechar na compilacao/download deixava orfao e/ou
    # link publicado apontando p/ nada.
    Encerrar-Orfao 0 'ferramentas\cloudflared.exe' ''
    Encerrar-Orfao 0 'C:\Windows\System32\OpenSSH\ssh.exe' ''
    Encerrar-Orfao 0 'target\release\fst.exe' ''
    try {
      $localSubida = Get-Content -Raw `
        (Join-Path $PSScriptRoot 'link-atual.txt') -ErrorAction Stop
      if ($localSubida -and $localSubida.Trim() -and
          (LigacaoAindaNossa)) {
        $script:LinkEsperado = $localSubida.Trim()
      }
    } catch { }
    Log-Vigia 'saindo: janela fechou durante a subida; limpando orfaos/link'
    Limpar-Link-ComRetry
    if ($Heartbeat) {
      Remove-Item $Heartbeat -Force -ErrorAction SilentlyContinue
    }
    exit 0
  }
  if (-not $paiVivo) {
    # Janela fechada / Ctrl+C matou o .bat: encerra orfaos e limpa
    # o link publicado (antes ele ficava no ar apontando p/ nada).
    Log-Vigia 'saindo: janela fechou; encerrando orfaos e limpando o link'
    Encerrar-Orfao $TunelPid $TunelExe $TunelCriado
    Encerrar-Orfao $ServidorPid 'target\release\fst.exe' $ServidorCriado
    Limpar-Link-ComRetry
    if ($Heartbeat) {
      Remove-Item $Heartbeat -Force -ErrorAction SilentlyContinue
    }
    exit 0
  }
  if (-not $Subida -and -not $servidorVivo) {
    Log-Vigia 'saindo: servidor morreu; encerrando tunel e limpando o link'
    Encerrar-Orfao $TunelPid $TunelExe $TunelCriado
    Limpar-Link-ComRetry
    if ($Heartbeat) {
      Remove-Item $Heartbeat -Force -ErrorAction SilentlyContinue
    }
    exit 0
  }
  # Link morto sem PID do tunel ou com PID nao confirmado
  # (pos-2.30.1 item 18 + item 7): com
  # TunelPid=0 o vigia nao tinha como saber que o tunel morreu
  # e o link morto ficava publicado ate a janela fechar. A
  # cada ~30s confere o health EXATO do link esperado; falhas
  # seguidas (3 se ja confirmou, 6 se nunca - propagacao)
  # limpam o publicado com o mesmo backoff. O .bat faz o mesmo
  # na supervisao e avisa na tela; aqui e a rede de seguranca
  # se a supervisao travar. Compare-e-limpa protege link novo.
  # Tunel existe mas nao confirmou caminho/ticks (item 7, mesma
  # guarda do servidor): divergencia de formato nao condena o
  # link vivo. O health abaixo e quem decide (falhas seguidas
  # limpam, igual ao TunelPid=0); caminho de OUTRO programa
  # (PID reutilizado de verdade) nao entra na guarda.
  $tunelExisteNaoConfirmado = $false
  if (-not $Subida -and $TunelPid -gt 0 -and -not $tunelAvisado -and
      -not (ProcessoNosso $TunelPid $TunelExe $TunelCriado)) {
    $procTunel = Get-Process -Id $TunelPid -ErrorAction SilentlyContinue
    if ($procTunel) {
      $caminhoTunel = ''
      try { $caminhoTunel = $procTunel.Path } catch { }
      if (-not $caminhoTunel -or
          $caminhoTunel -eq (CaminhoExe $TunelExe)) {
        $tunelExisteNaoConfirmado = $true
        if (-not $tunelNaoConfirmadoAvisado) {
          $tunelNaoConfirmadoAvisado = $true
          Log-Vigia 'tunel existe mas nao confirmou caminho/ticks; nao vou limpar o link por isso (health decide)'
        }
      }
    }
  }
  # Item 17: health do vigia reconhece ngrok alem do
  # trycloudflare (mesmos formatos que Publicar-Link aceita) -
  # link ngrok morto sem PID do tunel ficava publicado p/ sempre.
  if (-not $Subida -and ($TunelPid -le 0 -or $tunelExisteNaoConfirmado) -and -not $tunelAvisado -and
      ($LinkEsperado -match '^https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com$' -or
       $LinkEsperado -match '^https://[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$' -or
       $LinkEsperado -match '^https://[a-z0-9-]+\.[a-z]+\.pinggy\.link$' -or
       $LinkEsperado -match '^https://[a-z0-9-]+(\.[a-z0-9-]+)?\.lhr\.life$')) {
    $ciclosSaudeLink++
    if ($ciclosSaudeLink -ge 15) {
      $ciclosSaudeLink = 0
      $linkVivo = $false
      try {
        $curlExe = Get-Command curl.exe -ErrorAction SilentlyContinue
        if ($curlExe) {
          $corpo = & curl.exe -q -fs --noproxy '*' --max-time 5 `
            "$LinkEsperado/api/health" 2>$null
          if ($LASTEXITCODE -eq 0 -and
              ("$corpo" -replace '\s', '') -eq '{"status":"ok"}') {
            $linkVivo = $true
          }
        } else {
          $resp = Invoke-RestMethod -Uri "$LinkEsperado/api/health" `
            -TimeoutSec 5 -ErrorAction Stop
          if ($resp.status -eq 'ok') { $linkVivo = $true }
        }
      } catch { $linkVivo = $false }
      if ($linkVivo) {
        $linkMortoN = 0
        $linkConfirmado = $true
      } else {
        $linkMortoN++
        $limiteMorto = if ($linkConfirmado) { 3 } else { 6 }
        if ($linkMortoN -ge $limiteMorto -and
            (Get-Date) -ge $proximaLimpeza) {
          $limpouMorto = $false
          if (-not (LigacaoAindaNossa)) { $tunelAvisado = $true }
          try { if (LigacaoAindaNossa) { $limpouMorto = Publicar-Link '' $LinkEsperado } } catch {
            Write-Host "[AVISO] Limpeza do link morto falhou ($($_.Exception.Message)); vigia segue vivo."
          }
          if ($limpouMorto) {
            $tunelAvisado = $true
          } else {
            $linkMortoN = 0
            $proximaLimpeza = (Get-Date).AddSeconds($esperaLimpeza)
            $esperaLimpeza = [Math]::Min($esperaLimpeza * 2, 300)
          }
        }
      }
    }
  }
  if (-not $Subida -and $TunelPid -gt 0 -and
      -not $tunelExisteNaoConfirmado -and
      -not (ProcessoNosso $TunelPid $TunelExe $TunelCriado) -and
      -not $tunelAvisado -and (Get-Date) -ge $proximaLimpeza) {
    # So marca avisado quando limpar de verdade; falhou, tenta de
    # novo com backoff (item 30: git fetch a cada 2s com o tunel
    # caido martelava o GitHub e a rede a noite toda).
    $limpouTunel = $false
    if (-not (LigacaoAindaNossa)) { $tunelAvisado = $true }
    try { if (LigacaoAindaNossa) { $limpouTunel = Publicar-Link '' $LinkEsperado } } catch {
      Write-Host "[AVISO] Limpeza do link do tunel falhou ($($_.Exception.Message)); vigia segue vivo."
    }
    if ($limpouTunel) {
      $tunelAvisado = $true
    } else {
      $proximaLimpeza = (Get-Date).AddSeconds($esperaLimpeza)
      $esperaLimpeza = [Math]::Min($esperaLimpeza * 2, 300)
    }
  }
}
