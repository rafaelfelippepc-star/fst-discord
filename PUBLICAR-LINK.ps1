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
  [string]$LinkEsperado = ''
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
  # Arquivo local sempre gravado: o servidor libera o host exato dele.
  if ($NovoLink) {
    [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'link-atual.txt'),
      $NovoLink + "`n", (New-Object Text.UTF8Encoding $false))
  } else {
    [IO.File]::WriteAllText((Join-Path $PSScriptRoot 'link-atual.txt'),
      '', (New-Object Text.UTF8Encoding $false))
  }
  if (-not (Get-Command git -ErrorAction SilentlyContinue)) { return $false }
  if (-not (Test-Path (Join-Path $PSScriptRoot '.git'))) { return $false }
  if (-not (Repo-Confere)) { return $false }
  foreach ($tentativa in 1..2) {
    $env:GIT_HTTP_LOW_SPEED_LIMIT='1'; $env:GIT_HTTP_LOW_SPEED_TIME='20'; git fetch -q origin main 2>$null
    if ($LASTEXITCODE -ne 0) {
      Write-Host '[AVISO] Sem contato com o GitHub: link gravado local, nao publicado.'
      return $false
    }
    git cat-file -e 'origin/main:link-atual.txt' 2>$null
    $atual = ''
    if ($LASTEXITCODE -eq 0) {
      $atual = (git show 'origin/main:link-atual.txt' 2>$null | Out-String).Trim()
    }
    if ($atual -eq $NovoLink.Trim()) { return $true }
    # Limpar so o link DESTA ligacao (5): vigia velho/limpeza
    # atrasada nao apaga link mais novo ja publicado por outra
    # ligacao.
    if (-not $NovoLink -and $Esperado -and $atual -and
        $atual -ne $Esperado.Trim()) {
      Write-Host 'Link publicado ja e outro (mais novo); nao limpo.'
      return $true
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
      Write-Host '[AVISO] Nao consegui commitar o link; amigos colam o link na mao.'
      return $false
    }
    git push -q origin "${commit}:main" 2>$null
    if ($LASTEXITCODE -eq 0) {
      if ($NovoLink) {
        Write-Host 'Link publicado no GitHub: quem tem o app detecta sozinho.'
      } else {
        Write-Host 'Link antigo limpo no GitHub (app dos amigos para de tentar o morto).'
      }
      return $true
    }
    # Corrida: origin avancou entre fetch e push; refaz uma vez.
    if ($tentativa -eq 2) {
      Write-Host '[AVISO] Nao consegui publicar o link no GitHub - os amigos'
      Write-Host '        com o app vao precisar colar o link na mao desta vez.'
      return $false
    }
  }
  return $false
}

function ProcessoNosso([int]$ProcessoPid, [string]$ExeRelativo,
    [string]$Criado = '') {
  if ($ProcessoPid -le 0) { return $false }
  $proc = Get-Process -Id $ProcessoPid -ErrorAction SilentlyContinue
  if (-not $proc) { return $false }
  # PID reutilizado por OUTRA ligacao do mesmo exe (5): mesmo
  # caminho, outra criacao = nao e o nosso; vigia velho nao mata
  # servidor/tunel novos nem segura link morto.
  if ($Criado -and "$($proc.StartTime.Ticks)" -ne $Criado) {
    return $false
  }
  try {
    $esperado = (Resolve-Path (Join-Path $PSScriptRoot $ExeRelativo)).Path
    return ($proc.Path -eq $esperado)
  } catch { return $false }
}
function Vivo([int]$ProcessoPid) {
  return ($ProcessoPid -gt 0 -and
    [bool](Get-Process -Id $ProcessoPid -ErrorAction SilentlyContinue))
}
function Encerrar-Orfao([int]$ProcessoPid, [string]$ExeRelativo,
    [string]$Criado = '') {
  # So mata se o PID ainda for exatamente o nosso executavel
  # (PID reutilizado por outro programa nunca e morto).
  if (ProcessoNosso $ProcessoPid $ExeRelativo $Criado) {
    Stop-Process -Id $ProcessoPid -Force -ErrorAction SilentlyContinue
  }
}

if ($Modo -eq 'publicar') {
  if (Publicar-Link $Link $LinkEsperado) { exit 0 } else { exit 1 }
}

function Limpar-Link-ComRetry {
  # Limpeza que falha (rede/GitHub fora) tenta de novo por ate
  # ~10 min (5): desistir na primeira deixava link morto publicado
  # p/ sempre. Compare-e-limpa protege link mais novo no caminho.
  foreach ($tentativa in 1..30) {
    if (Publicar-Link '' $LinkEsperado) { return }
    Start-Sleep -Seconds 20
  }
}

# --- vigia ---
function PaiVivo {
  if ($PaiPid -le 0) { return $false }
  $proc = Get-Process -Id $PaiPid -ErrorAction SilentlyContinue
  if (-not $proc) { return $false }
  if ($proc.ProcessName -ne 'cmd') { return $false }
  # PID reutilizado: mesmo numero, outra criacao = janela morreu.
  if ($PaiCriado -and "$($proc.StartTime.Ticks)" -ne $PaiCriado) {
    return $false
  }
  return $true
}
$tunelAvisado = $false
while ($true) {
  Start-Sleep -Seconds 2
  $paiVivo = PaiVivo
  # Servidor/tunel vivos = PID ainda e o NOSSO executavel (PID
  # reutilizado por outro programa nao segura o link no ar).
  $servidorVivo = ProcessoNosso $ServidorPid 'target\release\fst.exe' $ServidorCriado
  if (-not $paiVivo) {
    # Janela fechada / Ctrl+C matou o .bat: encerra orfaos e limpa
    # o link publicado (antes ele ficava no ar apontando p/ nada).
    Encerrar-Orfao $TunelPid 'ferramentas\cloudflared.exe' $TunelCriado
    Encerrar-Orfao $ServidorPid 'target\release\fst.exe' $ServidorCriado
    Limpar-Link-ComRetry
    exit 0
  }
  if (-not $servidorVivo) {
    Encerrar-Orfao $TunelPid 'ferramentas\cloudflared.exe' $TunelCriado
    Limpar-Link-ComRetry
    exit 0
  }
  if ($TunelPid -gt 0 -and
      -not (ProcessoNosso $TunelPid 'ferramentas\cloudflared.exe' $TunelCriado) -and
      -not $tunelAvisado) {
    # So marca avisado quando limpar de verdade; falhou, tenta no
    # proximo ciclo do vigia (sem bloquear a vigilancia do pai).
    if (Publicar-Link '' $LinkEsperado) { $tunelAvisado = $true }
  }
}
