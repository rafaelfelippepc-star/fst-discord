@echo off
chcp 65001 >nul
title FST - preparar GitHub
cd /d "%~dp0"
setlocal EnableDelayedExpansion
set "GIT_TERMINAL_PROMPT=0"
rem Rede travada nao pendura ls-remote/fetch/push p/ sempre (30)
set "GIT_HTTP_LOW_SPEED_LIMIT=1"
set "GIT_HTTP_LOW_SPEED_TIME=20"

echo ==================================================
echo   FST no GitHub + atualizacao automatica do app
echo   Rode uma vez (rodar de novo atualiza repo/chave).
echo   PUBLICAR-ATUALIZACAO.bat
echo ==================================================
echo.
echo Antes: crie um repositorio VAZIO e PUBLICO no github.com
echo (botao New, nome ex.: fst-discord, sem README).
echo Publico e necessario para os amigos baixarem/atualizarem
echo sem conta. O codigo fica visivel; senhas NAO vao para la.
echo.
set /p "REPO_URL=Cole a URL do repositorio (https://github.com/voce/fst-discord): "
if not defined REPO_URL ( echo Sem URL, cancelando. & pause & exit /b 1 )
rem Etapa D (58): URL conferida antes de qualquer passo
echo !REPO_URL! | findstr /R /I "^https://github.com/[^/][^/]*/[^/][^/]*$" >nul
if errorlevel 1 (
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
echo !NODE_VERSAO!| findstr /R "^v[2-9][0-9]\." >nul
if errorlevel 1 (
  echo [ERRO] Node !NODE_VERSAO! encontrado, mas o app usa Node 20 ou mais novo.
  echo Instale o Node 20 ou mais novo em https://nodejs.org e rode de novo.
  pause & exit /b 1
)

rem --- chave de assinatura das atualizacoes (fora do repositorio) ---
set "CHAVE_DIR=%USERPROFILE%\.fst"
if not exist "%CHAVE_DIR%" mkdir "%CHAVE_DIR%"
if not exist "%CHAVE_DIR%\updater.key" (
  echo.
  echo Gerando a chave de assinatura das atualizacoes...
  echo Ela vai pedir uma SENHA para a chave: escolha uma e guarde.
  echo Sem essa chave/senha, ninguem recebe atualizacao depois.
  pushd desktop
  if not exist node_modules (
    rem npm ci: exatamente o package-lock.json (item 84)
    call npm ci --fetch-timeout=120000 --fetch-retries=2
    if errorlevel 1 (
      echo [ERRO] Nao consegui instalar as dependencias do app.
      popd
      pause & exit /b 1
    )
  )
  call npm run tauri signer generate -- -w "%CHAVE_DIR%\updater.key"
  popd
  if not exist "%CHAVE_DIR%\updater.key" (
    echo [ERRO] A chave nao foi gerada. Veja as mensagens acima.
    pause & exit /b 1
  )
) else (
  echo Chave de assinatura ja existe em %CHAVE_DIR%\updater.key - reusando.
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
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo preparar-github -Versao "%REPO_URL%" -Argumento2 "%CHAVE_DIR%\updater.key.pub"
if errorlevel 1 (
  echo [ERRO] Nao consegui gravar/conferir chave publica e endereco.
  echo        Nada foi enviado ao GitHub.
  pause & exit /b 1
)

rem --- primeiro envio do codigo ---
if not exist .git git init -b main
git config user.name >nul 2>nul || git config user.name "Rafael"
git config user.email >nul 2>nul || set /p "EMAIL=Seu e-mail do GitHub: "
if defined EMAIL git config user.email "!EMAIL!"
rem Branch tem que ser main (58)
set "BRANCH_ATUAL="
for /f "delims=" %%B in ('git rev-parse --abbrev-ref HEAD 2^>nul') do set "BRANCH_ATUAL=%%B"
if not "!BRANCH_ATUAL!"=="main" (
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
if defined REMOTE_ATUAL if /i not "!REMOTE_ATUAL!"=="%REPO_URL%" (
  echo [AVISO] Remote origin atual: !REMOTE_ATUAL!
  echo         Vou trocar para:     %REPO_URL%
)
git remote remove origin >nul 2>nul
git remote add origin "%REPO_URL%"
if errorlevel 1 ( echo [ERRO] Nao consegui configurar o remote origin. & pause & exit /b 1 )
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

rem --- copia a chave privada p/ a area de transferencia (item 85) ---
rem NUNCA abrir a chave no Bloco de Notas nem mostrar na tela: ela
rem vazaria em print/compartilhamento. O caminho e so colar no secret
rem do GitHub e limpar a area de transferencia logo depois.
powershell -NoProfile -Command "Set-Clipboard -Value ((Get-Content -LiteralPath '%CHAVE_DIR%\updater.key' -Raw).Trim())"
if errorlevel 1 type "%CHAVE_DIR%\updater.key" | clip
if errorlevel 1 (
  echo [ERRO] Nao consegui copiar a chave para a area de transferencia.
  echo Rode manualmente, sem abrir o arquivo:  type "%CHAVE_DIR%\updater.key" ^| clip
  pause & exit /b 1
)

echo.
echo ==================================================
echo   ULTIMO PASSO (uma vez, no site do GitHub):
echo   A chave privada JA ESTA COPIADA (area de transferencia).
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
start "" "%REPO_URL%/settings/secrets/actions"
pause

rem --- limpa a chave da area de transferencia ---
powershell -NoProfile -Command "Set-Clipboard -Value 'limpo'"
if errorlevel 1 echo limpo| clip
echo Area de transferencia limpa.
echo Se o historico da area de transferencia (Win+V) estiver
echo ligado, abra o Win+V e limpe o historico tambem.
pause
