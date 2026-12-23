@echo off
chcp 65001 >nul
title FST - preparar GitHub
cd /d "%~dp0"
setlocal EnableDelayedExpansion
rem PowerShell ausente (pos-2.29.0 item 29): sem ele, checagem
rem via powershell devolvia 9009 e era lida como resultado real
rem (senha curta/dono igual/health). Erro honesto ja no inicio.
where powershell >nul 2>nul
if errorlevel 1 (
  echo [ERRO] O PowerShell nao foi encontrado neste Windows.
  echo        Ele e necessario p/ este script funcionar direito.
  pause
  exit /b 1
)
set "GIT_TERMINAL_PROMPT=0"
rem Rede travada nao pendura ls-remote/fetch/push p/ sempre (30)
set "GIT_HTTP_LOW_SPEED_LIMIT=1"
set "GIT_HTTP_LOW_SPEED_TIME=20"
rem Ambiente Git herdado neutralizado (item 22): GIT_DIR e cia.
rem apontavam git/publicar p/ outro repo; GIT_PROXY_COMMAND e
rem GIT_SSH_COMMAND executam programa herdado; autor/committer
rem do ambiente furavam a identidade da config. Tudo fora aqui
rem (identidade legitima vem da config do git).
for %%V in (GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_COMMON_DIR GIT_NAMESPACE GIT_PREFIX GIT_CEILING_DIRECTORIES GIT_DISCOVERY_ACROSS_FILESYSTEM GIT_CONFIG GIT_CONFIG_GLOBAL GIT_CONFIG_SYSTEM GIT_CONFIG_COUNT GIT_CONFIG_PARAMETERS GIT_PROXY_COMMAND GIT_SSH GIT_SSH_COMMAND GIT_SSH_VARIANT GIT_ASKPASS SSH_ASKPASS GIT_EXTERNAL_DIFF GIT_PAGER PAGER GIT_EDITOR GIT_SEQUENCE_EDITOR GIT_MERGE_AUTOEDIT GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_AUTHOR_DATE GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_COMMITTER_DATE GIT_SSL_NO_VERIFY GIT_SSL_CERT GIT_SSL_KEY GIT_SSL_CAINFO GIT_EXEC_PATH GIT_TEMPLATE_DIR GIT_TRACE GIT_TRACE_PACKET GIT_TRACE_CURL GIT_CURL_VERBOSE) do set "%%V="

echo ==================================================
echo   FST no GitHub + atualizacao automatica do app
echo   Rode uma vez (rodar de novo atualiza repo/chave).
echo   Depois, publicar = PUBLICAR-ATUALIZACAO.bat
echo ==================================================
echo.
echo Antes: crie um repositorio VAZIO e PUBLICO no github.com
echo (botao New, nome ex.: fst-discord, sem README).
echo Publico e necessario para os amigos baixarem/atualizarem
echo sem conta. O codigo fica visivel; senhas NAO vao para la.
echo.
rem Limpa antes do set /p (22): Enter sozinho mantem o valor
rem herdado do ambiente (REPO_URL/EMAIL de outro contexto).
set "REPO_URL="
set /p "REPO_URL=Cole a URL do repositorio (https://github.com/voce/fst-discord): "
if not defined REPO_URL ( echo Sem URL, cancelando. & pause & exit /b 1 )
rem Etapa D (58) + item 31: URL conferida antes de qualquer
rem passo, so com caracteres de dono/repo do GitHub. A regex
rem antiga aceitava aspas e & colados: a URL depois entra em
rem comandos do cmd e um & executava o resto da linha.
rem SEM espaco antes do pipe: "echo !REPO_URL! | findstr" punha um
rem espaco no fim da linha e a regex ancorada no $ recusava TODA
rem URL valida. Repo comeca com letra/numero ("." e ".." fora) e
rem o sufixo .git e recusado na conferencia seguinte.
set "REPO_URL_INVALIDA="
echo !REPO_URL!| findstr /R /I "^https://github\.com/[A-Za-z0-9][A-Za-z0-9-]*/[A-Za-z0-9][A-Za-z0-9._-]*$" >nul
if errorlevel 1 set "REPO_URL_INVALIDA=1"
if not defined REPO_URL_INVALIDA echo !REPO_URL!| findstr /R /I "\.git$" >nul
if not defined REPO_URL_INVALIDA if not errorlevel 1 set "REPO_URL_INVALIDA=1"
if defined REPO_URL_INVALIDA (
  echo [ERRO] URL invalida: "!REPO_URL!"
  echo Use o formato https://github.com/voce/fst-discord ^(sem .git^).
  pause & exit /b 1
)

where git >nul 2>nul
if errorlevel 1 (
  echo [FALTA] Git nao instalado. Abrindo a pagina oficial...
  start "" "https://git-scm.com/download/win"
  echo Instale e rode este arquivo de novo.
  pause & exit /b 1
)
where node >nul 2>nul
if errorlevel 1 (
  echo [FALTA] Node.js nao instalado. Abrindo a pagina oficial...
  start "" "https://nodejs.org"
  pause & exit /b 1
)

for /f "delims=" %%V in ('node -v 2^>nul') do set "NODE_VERSAO=%%V"
echo !NODE_VERSAO!| findstr /R "^v[2-9][0-9][0-9]*\." >nul
if errorlevel 1 (
  echo [ERRO] Node !NODE_VERSAO! encontrado, mas o app usa Node 20 ou mais novo.
  echo Instale o Node 20 ou mais novo em https://nodejs.org e rode de novo.
  pause & exit /b 1
)

rem --- chave de assinatura das atualizacoes (fora do repositorio) ---
set "CHAVE_DIR=%USERPROFILE%\.fst"
rem Symlink/junction recusado (pos-2.29.0 item 29): .fst ou
rem updater.key como link apontava a chave p/ outro lugar
rem (pasta sincronizada/compartilhada) e icacls/geracao seguiam
rem o link em silencio. Reparse point = para aqui.
powershell -NoProfile -Command "foreach ($c in @($env:USERPROFILE + '\.fst', $env:USERPROFILE + '\.fst\updater.key', $env:USERPROFILE + '\.fst\updater.key.pub')) { $i=Get-Item -LiteralPath $c -Force -ErrorAction SilentlyContinue; if ($i -and ($i.Attributes -band [IO.FileAttributes]::ReparsePoint)) { exit 1 } }; exit 0"
if errorlevel 1 (
  echo [ERRO] %CHAVE_DIR% ou a chave e um link ^(symlink/junction^).
  echo        Nao sigo link com a chave privada: apague o link e
  echo        deixe a pasta/arquivo de verdade em %CHAVE_DIR%.
  pause & exit /b 1
)
if not exist "%CHAVE_DIR%" mkdir "%CHAVE_DIR%"
rem Pos-2.28.0 item 31: pasta da chave com ACL RESTRITA (so este
rem usuario + SYSTEM, sem heranca). Pasta pre-criada com ACL larga
rem (ou perfil compartilhado) deixava outro usuario local ler a
rem chave privada. Falha aqui PARA antes de gerar/copiar chave.
rem ACE EXPLICITA ampla antiga tambem sai (item 3):
rem /inheritance:r + /grant:r nao removem concessao explicita
rem pre-existente p/ Everyone/Users/etc. — ela continuava dando
rem leitura da chave a outro usuario local. Remocao por SID
rem (nome localizado nao importa): Everyone, Authenticated
rem Users, INTERACTIVE, NETWORK, Anonymous Logon, Users, Guests.
icacls "%CHAVE_DIR%" /inheritance:r /grant:r "%USERDOMAIN%\%USERNAME%:(OI)(CI)F" /grant:r "SYSTEM:(OI)(CI)F" /remove:g *S-1-1-0 /remove:g *S-1-5-11 /remove:g *S-1-5-4 /remove:g *S-1-5-2 /remove:g *S-1-5-7 /remove:g *S-1-5-32-545 /remove:g *S-1-5-32-546 >nul
if errorlevel 1 (
  echo [ERRO] Nao consegui restringir as permissoes de %CHAVE_DIR%
  echo        ^(so o seu usuario deveria ler a chave^). Nada foi gerado
  echo        nem copiado. Confira a pasta e rode de novo.
  pause & exit /b 1
)
if not exist "%CHAVE_DIR%\updater.key" (
  echo.
  echo Gerando a chave de assinatura das atualizacoes...
  echo Ela vai pedir uma SENHA para a chave: escolha uma e guarde.
  echo Sem essa chave/senha, ninguem recebe atualizacao depois.
  pushd desktop
  rem npm ci SEMPRE (31): node_modules existente podia estar velho
  rem ou pela metade (instalacao interrompida) e o signer gerava
  rem com CLI errada/falhava sem explicar. --ignore-scripts: nenhum
  rem postinstall roda perto da geracao da chave (24).
  call npm ci --ignore-scripts --fetch-timeout=120000 --fetch-retries=2
  if errorlevel 1 (
    echo [ERRO] Nao consegui instalar as dependencias do app.
    popd
    pause & exit /b 1
  )
  call ".\node_modules\.bin\tauri.cmd" signer generate -w "%CHAVE_DIR%\updater.key"
  set "SIGNER_CODIGO=!ERRORLEVEL!"
  popd
  if not "!SIGNER_CODIGO!"=="0" (
    echo [ERRO] A geracao da chave falhou ^(codigo !SIGNER_CODIGO!^).
    echo        Se sobrou arquivo parcial em %CHAVE_DIR%, confira antes
    echo        de rodar de novo: par incompleto nao e reusado.
    pause & exit /b 1
  )
  if not exist "%CHAVE_DIR%\updater.key" (
    echo [ERRO] A chave nao foi gerada. Veja as mensagens acima.
    pause & exit /b 1
  )
  if not exist "%CHAVE_DIR%\updater.key.pub" (
    echo [ERRO] A chave publica nao foi gerada junto da privada.
    echo        Par incompleto em %CHAVE_DIR%: nao sigo com ele.
    pause & exit /b 1
  )
) else (
  echo Chave de assinatura ja existe em %CHAVE_DIR%\updater.key - reusando.
)
rem Formato da chave conferido (item 20): reusar updater.key vazio
rem ou corrompido so quebrava no secret/assinatura, longe da
rem causa. Conferencia de formato sem mostrar a chave.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo validar-chave-privada -Versao "%CHAVE_DIR%\updater.key"
if errorlevel 1 (
  echo [ERRO] A chave de assinatura em %CHAVE_DIR%\updater.key nao
  echo        confere o formato ^(vazia/corrompida^). Nada foi
  echo        gravado nem enviado. Confira a pasta .fst/backup;
  echo        nao apague sem certeza ^(chave nova = apps antigos
  echo        sem atualizacao automatica^).
  pause & exit /b 1
)

rem Arquivos da chave tambem restritos (item 31), gerados agora ou
rem reusados de rodada antiga com ACL larga.
icacls "%CHAVE_DIR%\updater.key" /inheritance:r /grant:r "%USERDOMAIN%\%USERNAME%:F" /grant:r "SYSTEM:F" /remove:g *S-1-1-0 /remove:g *S-1-5-11 /remove:g *S-1-5-4 /remove:g *S-1-5-2 /remove:g *S-1-5-7 /remove:g *S-1-5-32-545 /remove:g *S-1-5-32-546 >nul
if errorlevel 1 (
  echo [ERRO] Nao consegui restringir as permissoes da chave privada.
  echo        Nada foi enviado nem copiado. Confira %CHAVE_DIR% e rode de novo.
  pause & exit /b 1
)
if exist "%CHAVE_DIR%\updater.key.pub" icacls "%CHAVE_DIR%\updater.key.pub" /inheritance:r /grant:r "%USERDOMAIN%\%USERNAME%:F" /grant:r "SYSTEM:F" /remove:g *S-1-1-0 /remove:g *S-1-5-11 /remove:g *S-1-5-4 /remove:g *S-1-5-2 /remove:g *S-1-5-7 /remove:g *S-1-5-32-545 /remove:g *S-1-5-32-546 >nul
rem Conferencia final da ACL (item 3): se alguma ACE ampla de
rem permissao SOBROU na pasta ou na chave privada (remocao nao
rem pegou), para aqui em vez de seguir com a chave legivel p/
rem outro usuario local. So nomeia o caminho, nunca a chave.
powershell -NoProfile -Command "$amplos=@('S-1-1-0','S-1-5-11','S-1-5-4','S-1-5-2','S-1-5-7','S-1-5-32-545','S-1-5-32-546'); foreach ($c in @($env:USERPROFILE + '\.fst', $env:USERPROFILE + '\.fst\updater.key')) { $acl=Get-Acl -LiteralPath $c; foreach ($regra in $acl.Access) { if ($regra.AccessControlType -eq 'Allow') { try { $sid=$regra.IdentityReference.Translate([Security.Principal.SecurityIdentifier]).Value } catch { $sid='' }; if ($amplos -contains $sid) { Write-Host ('[ERRO] ACE ampla (' + $sid + ') sobrou em ' + $c); exit 1 } } } }; exit 0"
if errorlevel 1 (
  echo [ERRO] A pasta/chave continua acessivel a grupo amplo.
  echo        Nada foi enviado nem copiado. Restrinja %CHAVE_DIR%
  echo        ^(so o seu usuario + SYSTEM^) e rode de novo.
  pause & exit /b 1
)

rem --- grava chave publica + endereco do GitHub no app ---
rem Item 5: SEMPRE atualiza (repo/chave trocados nao ficam velhos),
rem valida a chave antes e so diz sucesso depois de reler o arquivo
rem gravado. Logica no PUBLICAR-VERSAO.mjs (modo preparar-github).
if not exist "%CHAVE_DIR%\updater.key.pub" (
  echo [ERRO] A chave publica %CHAVE_DIR%\updater.key.pub nao existe
  echo        ^(so a privada^). Sem o par, nao gravo nada: confira a
  echo        pasta .fst ou gere um par novo apagando updater.key
  echo        ^(so se tiver certeza: chave nova = apps antigos nao
  echo        recebem mais atualizacao automatica^).
  pause & exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo preparar-github -Versao "!REPO_URL!" -Argumento2 "%CHAVE_DIR%\updater.key.pub"
if errorlevel 1 (
  echo [ERRO] Nao consegui gravar/conferir chave publica e endereco.
  echo        Nada foi enviado ao GitHub.
  pause & exit /b 1
)

rem --- primeiro envio do codigo ---
if not exist .git git init -b main
rem Pos-2.28.0 item 31: user.name nao e fixo no script (commit
rem saia com nome de outra pessoa p/ quem reusasse o pacote).
rem Sem config, pergunta; Enter usa o dono do repositorio.
git config user.name >nul 2>nul
if errorlevel 1 (
  set "DONO_REPO="
  for /f "tokens=3 delims=/" %%O in ("!REPO_URL!") do set "DONO_REPO=%%O"
  set "NOME_GIT="
  set /p "NOME_GIT=Seu nome p/ os commits (Enter = !DONO_REPO!): "
  if not defined NOME_GIT set "NOME_GIT=!DONO_REPO!"
  if not defined NOME_GIT (
    echo [ERRO] Sem nome p/ commit. Configure: git config user.name "Seu Nome"
    pause & exit /b 1
  )
  rem Aspas/controle no nome quebram o git config "..." (item 29)
  set "FST_TMP_VALOR=!NOME_GIT!"
  powershell -NoProfile -Command "if ($env:FST_TMP_VALOR -match '[\x22\x00-\x1f]') { exit 1 } else { exit 0 }"
  if errorlevel 1 (
    echo [ERRO] Nome com aspas/caractere de controle nao vale p/ commit.
    echo        Configure na mao: git config user.name "Seu Nome"
    pause & exit /b 1
  )
  git config user.name "!NOME_GIT!"
  if errorlevel 1 (
    echo [ERRO] Nao consegui gravar o user.name. Nada foi enviado.
    pause & exit /b 1
  )
)
rem EMAIL limpo antes (22): herdado do ambiente, ele sobrescrevia
rem o user.email ja configurado mesmo sem o set /p rodar.
set "EMAIL="
git config user.email >nul 2>nul || set /p "EMAIL=Seu e-mail do GitHub: "
if defined EMAIL (
  set "FST_TMP_VALOR=!EMAIL!"
  powershell -NoProfile -Command "if ($env:FST_TMP_VALOR -match '[\x22\x00-\x20]') { exit 1 } else { exit 0 }"
  if errorlevel 1 (
    echo [ERRO] E-mail com aspas/espaco/controle nao vale.
    echo        Configure na mao: git config user.email "voce@exemplo.com"
    pause & exit /b 1
  )
  git config user.email "!EMAIL!"
  if errorlevel 1 (
    echo [ERRO] Nao consegui gravar o user.email. Nada foi enviado.
    pause & exit /b 1
  )
)
set "FST_TMP_VALOR="
rem Branch tem que ser main (58). Primeira vez SEM commits:
rem rev-parse --abbrev-ref HEAD devolve "HEAD" (branch ainda nao
rem nasceu) e o script recusava a propria branch main recem-criada.
rem symbolic-ref le o nome da branch mesmo sem commit; fallback
rem main so quando ainda nao ha commit (HEAD destacado COM commit
rem nao vira main em silencio: cai no erro abaixo).
set "BRANCH_ATUAL="
for /f "delims=" %%B in ('git symbolic-ref --short HEAD 2^>nul') do set "BRANCH_ATUAL=%%B"
set "SEM_COMMITS=0"
git rev-parse --verify -q HEAD >nul 2>nul
if errorlevel 1 set "SEM_COMMITS=1"
if not defined BRANCH_ATUAL if "!SEM_COMMITS!"=="1" set "BRANCH_ATUAL=main"
if "!SEM_COMMITS!"=="1" if not "!BRANCH_ATUAL!"=="main" (
  rem Sem commit nenhum, apontar o HEAD p/ main nao perde nada:
  rem .git antigo nascido como master ja nasce na main no
  rem primeiro commit, sem exigir checkout manual.
  git symbolic-ref HEAD refs/heads/main
  if errorlevel 1 (
    echo [ERRO] Nao consegui apontar a branch inicial p/ main.
    pause & exit /b 1
  )
  echo Branch inicial "!BRANCH_ATUAL!" sem commits: ajustada p/ main.
  set "BRANCH_ATUAL=main"
)
if not "!BRANCH_ATUAL!"=="main" (
  if not defined BRANCH_ATUAL set "BRANCH_ATUAL=(destacado, sem branch)"
  echo [ERRO] Branch atual e "!BRANCH_ATUAL!", nao main. Troque p/ main
  echo        ^(git checkout -b main^) e rode de novo.
  pause & exit /b 1
)
rem Guardas (item 7): allowlist de arquivos publicaveis +
rem varredura de conteudo suspeito ANTES de adicionar; o add e
rem explicito, nunca add geral levando o que estiver na pasta.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo adicionar-publicaveis
if errorlevel 1 ( pause & exit /b 1 )
git diff --cached --quiet
if errorlevel 1 (
  git commit -m "FST: servidor + app com atualizacao automatica"
  if errorlevel 1 (
    echo [ERRO] O commit falhou. Nada foi enviado.
    pause & exit /b 1
  )
) else (
  echo Nada novo para commitar ^(codigo ja commitado^).
)
rem Remote: se ja existe apontando p/ outro lugar, nao troca em silencio
set "REMOTE_ATUAL="
for /f "delims=" %%U in ('git remote get-url origin 2^>nul') do set "REMOTE_ATUAL=%%U"
if defined REMOTE_ATUAL if /i not "!REMOTE_ATUAL!"=="!REPO_URL!" (
  call :mascara_url "!REMOTE_ATUAL!"
  echo [AVISO] Remote origin atual: !URL_MASCARADA!
  echo         Vou trocar para:     !REPO_URL!
)
rem Pushurls conferidas ANTES de apagar o remote (23): o
rem "git remote remove" apaga fetch E pushurls; conferir depois
rem era teatro (a pushurl nova sempre batia) e uma pushurl
rem customizada (espelho/outro repo) sumia em silencio. Pushurl
rem existente diferente da informada PARA aqui, sem apagar nada:
rem quem decide o destino do push e o dono, nao este script.
rem --all: com varias pushurls o git empurra p/ TODAS.
set "PUSH_URL_ERRADA="
for /f "delims=" %%U in ('git remote get-url --push --all origin 2^>nul') do (
  set "PUSH_URL_TMP=%%U"
  if /i "!PUSH_URL_TMP:~-4!"==".git" set "PUSH_URL_TMP=!PUSH_URL_TMP:~0,-4!"
  if /i not "!PUSH_URL_TMP!"=="!REPO_URL!" set "PUSH_URL_ERRADA=%%U"
)
set "PUSH_URL_TMP="
if defined PUSH_URL_ERRADA (
  echo [ERRO] O origin ja tem URL de push diferente da informada:
  call :mascara_url "!PUSH_URL_ERRADA!"
  echo        !URL_MASCARADA!
  echo        Nada foi apagado nem enviado. Se essa pushurl e
  echo        intencional ^(espelho^), ajuste na mao com:
  echo        git remote set-url --push origin !REPO_URL!
  echo        e rode este arquivo de novo. Confira: git remote -v
  pause & exit /b 1
)
git remote remove origin >nul 2>nul
git remote add origin "!REPO_URL!"
if errorlevel 1 ( echo [ERRO] Nao consegui configurar o remote origin. & pause & exit /b 1 )
rem Conferencia final da pushurl recriada (item 31).
set "PUSH_URL_OK=0"
set "PUSH_URL_ERRADA="
for /f "delims=" %%U in ('git remote get-url --push --all origin 2^>nul') do (
  if /i "%%U"=="!REPO_URL!" ( set "PUSH_URL_OK=1" ) else ( set "PUSH_URL_ERRADA=%%U" )
)
if defined PUSH_URL_ERRADA (
  call :mascara_url "!PUSH_URL_ERRADA!"
  echo [ERRO] Uma URL de push do origin ^(!URL_MASCARADA!^) nao e a informada.
  echo        Confira com: git remote -v
  pause & exit /b 1
)
if "!PUSH_URL_OK!"=="0" (
  echo [ERRO] O origin nao tem URL de push conferivel.
  echo        Confira com: git remote -v
  pause & exit /b 1
)
rem Repo ja tinha commits (ex.: link publicado)? Sincroniza sem
rem perder nada antes do push, em vez de falhar para sempre.
git ls-remote --exit-code origin refs/heads/main >nul 2>nul
if not errorlevel 1 (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo sincronizar-origin
  if errorlevel 1 ( pause & exit /b 1 )
)
echo.
echo Enviando o codigo... o navegador pode abrir para voce
echo entrar na sua conta do GitHub (login oficial, sem senha aqui).
git push -u origin main
if errorlevel 1 (
  echo [ERRO] O envio falhou. Confira a URL e o login e rode de novo.
  pause & exit /b 1
)

rem --- copia a chave privada p/ a area de transferencia (9/85) ---
rem NUNCA abrir a chave no Bloco de Notas nem mostrar na tela.
rem Copia com os formatos de EXCLUSAO do Windows (historico Win+V,
rem nuvem e monitores de clipboard nao recebem a chave) e caminho
rem por variavel de ambiente (apostrofo no caminho nao quebra o
rem PowerShell). Um vigia oculto limpa em 2 min se a chave ainda
rem estiver la, mesmo se esta janela for fechada no meio.
set "FST_CHAVE_ARQUIVO=%CHAVE_DIR%\updater.key"
rem Trim seguro p/ arquivo vazio (PS 5.1: -Raw vazio = $null e
rem .Trim() derruba): chave vazia falha alto, nao copia vazio.
powershell -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; $bruto=Get-Content -LiteralPath $env:FST_CHAVE_ARQUIVO -Raw; if (-not $bruto -or -not $bruto.Trim()) { exit 1 }; $chave=$bruto.Trim(); $obj=New-Object System.Windows.Forms.DataObject; $obj.SetData([System.Windows.Forms.DataFormats]::UnicodeText,$chave); foreach($fmt in 'ExcludeClipboardContentFromMonitorProcessing','CanIncludeInClipboardHistory','CanUploadToCloudClipboard'){ $ms=New-Object System.IO.MemoryStream; $ms.Write([BitConverter]::GetBytes([int]0),0,4); $obj.SetData($fmt,$ms) }; [System.Windows.Forms.Clipboard]::SetDataObject($obj,$true)"
if errorlevel 1 (
  echo [AVISO] Copia protegida falhou; usando copia comum.
  echo         Depois, limpe tambem o historico Win+V.
  type "%CHAVE_DIR%\updater.key" | clip
)
rem Confere o que ficou na area (item 29): anunciar "JA ESTA
rem COPIADA" sem conferir fazia colar outra coisa no secret.
powershell -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; try { $bruto=Get-Content -LiteralPath $env:FST_CHAVE_ARQUIVO -Raw; $chave=if ($bruto) { $bruto.Trim() } else { '' }; if ($chave -and [System.Windows.Forms.Clipboard]::GetText().Trim() -eq $chave) { exit 0 } else { exit 1 } } catch { exit 1 }"
if errorlevel 1 (
  echo [AVISO] A area de transferencia nao confere com a chave; tentando copia comum...
  type "%CHAVE_DIR%\updater.key" | clip
  powershell -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; try { $bruto=Get-Content -LiteralPath $env:FST_CHAVE_ARQUIVO -Raw; $chave=if ($bruto) { $bruto.Trim() } else { '' }; if ($chave -and [System.Windows.Forms.Clipboard]::GetText().Trim() -eq $chave) { exit 0 } else { exit 1 } } catch { exit 1 }"
)
if errorlevel 1 (
  echo [ERRO] Nao consegui copiar a chave para a area de transferencia ^(conferido^).
  echo Rode manualmente, sem abrir o arquivo:  type "%CHAVE_DIR%\updater.key" ^| clip
  pause & exit /b 1
)
start "" powershell -NoProfile -STA -WindowStyle Hidden -Command "Start-Sleep -Seconds 120; Add-Type -AssemblyName System.Windows.Forms; try { $bruto=Get-Content -LiteralPath $env:FST_CHAVE_ARQUIVO -Raw; $chave=if ($bruto) { $bruto.Trim() } else { '' }; if ($chave -and [System.Windows.Forms.Clipboard]::GetText().Trim() -eq $chave) { [System.Windows.Forms.Clipboard]::Clear() } } catch {}"

echo.
echo ==================================================
echo   ULTIMO PASSO (uma vez, no site do GitHub):
echo   A chave privada JA ESTA COPIADA (area de transferencia).
echo   Cole em ate 2 minutos: depois disso ela e limpa sozinha
echo   por seguranca. Se limpar antes, rode este script de novo.
echo   Ela nao vai abrir na tela: nao abra o arquivo da chave
echo   nem tire print dele.
echo   1. Na pagina que vai abrir: New repository secret
echo   2. Nome: TAURI_SIGNING_PRIVATE_KEY
echo      Valor: aperte Ctrl+V para colar a chave e salve
echo   3. Outro secret: TAURI_SIGNING_PRIVATE_KEY_PASSWORD
echo      Valor: a senha que voce escolheu para a chave
echo   4. SO DEPOIS de salvar os dois, volte aqui e aperte
echo      uma tecla: este script limpa a area de transferencia.
echo   Depois disso, publicar = rodar PUBLICAR-ATUALIZACAO.bat
echo ==================================================
start "" "!REPO_URL!/settings/secrets/actions"
pause

rem --- limpa a chave, SO se ela ainda estiver na area (9) ---
rem (nao apaga outra coisa que voce tenha copiado depois)
powershell -NoProfile -STA -Command "Add-Type -AssemblyName System.Windows.Forms; try { $bruto=Get-Content -LiteralPath $env:FST_CHAVE_ARQUIVO -Raw; $chave=if ($bruto) { $bruto.Trim() } else { '' }; if ($chave -and [System.Windows.Forms.Clipboard]::GetText().Trim() -eq $chave) { [System.Windows.Forms.Clipboard]::Clear(); 'limpa' } else { 'ja nao estava la' } } catch { exit 1 }"
if errorlevel 1 echo [AVISO] Nao confirmei a limpeza; o vigia limpa em ate 2 min se a chave ainda estiver la.
set "FST_CHAVE_ARQUIVO="
echo Se o historico da area de transferencia (Win+V) estiver
echo ligado, abra o Win+V e confira/limpe o historico tambem.
pause
rem Fim do fluxo principal (pos-2.30.1 item 23): sem este exit o
rem script caia dentro da sub-rotina abaixo apos o pause final.
exit /b 0

rem --- sub-rotina: mascara credencial de URL p/ tela (item 14) ---
:mascara_url
set "FST_TMP_URL=%~1"
set "URL_MASCARADA=(url oculta)"
for /f "delims=" %%M in ('powershell -NoProfile -Command "$u=$env:FST_TMP_URL -replace '([a-z][a-z0-9+.-]*://)[^/@\s]+@','$1***@'; $u -replace '([?&](token|access_token|password|senha|secret|key)=)[^&#\s]+','$1***'"') do set "URL_MASCARADA=%%M"
set "FST_TMP_URL="
goto :eof
