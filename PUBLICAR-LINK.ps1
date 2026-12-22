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
  [int]$PaiPid = 0,
  [string]$PaiCriado = '', 
  [int]$ServidorPid = 0,
  [int]$TunelPid = 0,
  [string]$ServidorCriado = '',
  [string]$TunelCriado = '',
  [string]$LinkEsperado = '',
  [string]$Heartbeat = '',
  [int]$Porta = 0
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$env:GIT_TERMINAL_PROMPT = '0'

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
      Write-Host "[AVISO] URL de push do origin ($pushUrl) nao e o repo dos apps ($esperado); link nao publicado."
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
      '^https://[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$') {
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
    $esperado = (Resolve-Path (Join-Path $PSScriptRoot $ExeRelativo)).Path
    return ($proc.Path -eq $esperado)
  } catch { return $false }
}
function Encerrar-Orfao([int]$ProcessoPid, [string]$ExeRelativo,
    [string]$Criado = '') {
  # So mata se o PID ainda for exatamente o nosso executavel
  # (PID reutilizado por outro programa nunca e morto).
  if (ProcessoNosso $ProcessoPid $ExeRelativo $Criado) {
    Stop-Process -Id $ProcessoPid -Force -ErrorAction SilentlyContinue
    return
  }
  # Vigia sem PID do tunel (item 15): a busca inicial do .bat
  # pode nao achar o PID e o tunel ficava orfao p/ sempre ao
  # fechar a janela. Sem PID, encerra pelo executavel EXATO +
  # linha de comando desta porta (nunca cloudflared alheio).
  if ($ProcessoPid -le 0 -and $Porta -gt 0 -and
      $ExeRelativo -like '*cloudflared.exe') {
    try {
      $exe = (Resolve-Path (Join-Path $PSScriptRoot $ExeRelativo)).Path
      Get-CimInstance Win32_Process -Filter "Name='cloudflared.exe'" |
        Where-Object { $_.ExecutablePath -eq $exe -and
          $_.CommandLine -like "*tunnel --url http://127.0.0.1:$Porta *" } |
        ForEach-Object {
          Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue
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
function PaiVivo {
  # Sem PID do pai (item 15): o heartbeat e a prova de vida —
  # antes o vigia nem era iniciado nesse caso e fechar a janela
  # deixava servidor/tunel orfaos com o link publicado.
  if ($PaiPid -le 0) {
    if (-not $Heartbeat -or -not (Test-Path $Heartbeat)) {
      return $false
    }
    $idade = (Get-Date) - (Get-Item $Heartbeat).LastWriteTime
    return ($idade.TotalSeconds -le 180)
  }
  $proc = Get-Process -Id $PaiPid -ErrorAction SilentlyContinue
  if (-not $proc) { return $false }
  # ProcessName/StartTime de processo que acabou de morrer lancam
  # excecao (item 24) e matavam o vigia sem limpar nada.
  try {
    if ($proc.ProcessName -ne 'cmd') { return $false }
  } catch { return $false }
  # PID reutilizado: mesmo numero, outra criacao = janela morreu.
  # Ticks ilegivel nao condena sozinho (heartbeat e a outra prova).
  $ticks = CriadoTicks $proc
  if ($PaiCriado -and $ticks -and $ticks -ne $PaiCriado) {
    return $false
  }
  return $true
}
$tunelAvisado = $false
$proximaLimpeza = [DateTime]::MinValue
$esperaLimpeza = 20
$ultimoCiclo = Get-Date
$gracaAte = [DateTime]::MinValue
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
  # Pai cmd que nunca morre (item 30): .bat rodado de um cmd /k
  # ou terminal que fica aberto — o processo pai segue vivo
  # depois que o .bat acabou. O heartbeat que a supervisao do
  # .bat renova e a prova de vida de verdade: parado ha 3 min
  # (folga p/ um publicar lento no meio), a janela acabou.
  if ($paiVivo -and $Heartbeat -and (Test-Path $Heartbeat) -and
      $agora -ge $gracaAte) {
    $idade = (Get-Date) - (Get-Item $Heartbeat).LastWriteTime
    if ($idade.TotalSeconds -gt 180) { $paiVivo = $false }
  }
  # Servidor/tunel vivos = PID ainda e o NOSSO executavel (PID
  # reutilizado por outro programa nao segura o link no ar).
  $servidorVivo = ProcessoNosso $ServidorPid 'target\release\fst.exe' $ServidorCriado
  if (-not $paiVivo) {
    # Janela fechada / Ctrl+C matou o .bat: encerra orfaos e limpa
    # o link publicado (antes ele ficava no ar apontando p/ nada).
    Encerrar-Orfao $TunelPid 'ferramentas\cloudflared.exe' $TunelCriado
    Encerrar-Orfao $ServidorPid 'target\release\fst.exe' $ServidorCriado
    Limpar-Link-ComRetry
    if ($Heartbeat) {
      Remove-Item $Heartbeat -Force -ErrorAction SilentlyContinue
    }
    exit 0
  }
  if (-not $servidorVivo) {
    Encerrar-Orfao $TunelPid 'ferramentas\cloudflared.exe' $TunelCriado
    Limpar-Link-ComRetry
    if ($Heartbeat) {
      Remove-Item $Heartbeat -Force -ErrorAction SilentlyContinue
    }
    exit 0
  }
  if ($TunelPid -gt 0 -and
      -not (ProcessoNosso $TunelPid 'ferramentas\cloudflared.exe' $TunelCriado) -and
      -not $tunelAvisado -and (Get-Date) -ge $proximaLimpeza) {
    # So marca avisado quando limpar de verdade; falhou, tenta de
    # novo com backoff (item 30: git fetch a cada 2s com o tunel
    # caido martelava o GitHub e a rede a noite toda).
    $limpouTunel = $false
    try { $limpouTunel = Publicar-Link '' $LinkEsperado } catch {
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
