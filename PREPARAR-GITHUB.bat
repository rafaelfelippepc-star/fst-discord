@echo off
chcp 65001 >nul
title FST - preparar GitHub (uma unica vez)
cd /d "%~dp0"
setlocal EnableDelayedExpansion

echo ==================================================
echo   FST no GitHub + atualizacao automatica do app
echo   Rode UMA vez. Depois, publicar e so rodar o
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

rem --- chave de assinatura das atualizacoes (fora do repositorio) ---
set "CHAVE_DIR=%USERPROFILE%\.fst"
if not exist "%CHAVE_DIR%" mkdir "%CHAVE_DIR%"
if not exist "%CHAVE_DIR%\updater.key" (
  echo.
  echo Gerando a chave de assinatura das atualizacoes...
  echo Ela vai pedir uma SENHA para a chave: escolha uma e guarde.
  echo Sem essa chave/senha, ninguem recebe atualizacao depois.
  pushd desktop
  if not exist node_modules call npm install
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
powershell -NoProfile -Command "$url='%REPO_URL%'.TrimEnd('/'); if($url -notmatch 'github\.com[/:]([^/]+)/([^/.]+)'){exit 1}; $pub=(Get-Content -Encoding utf8 '%CHAVE_DIR%\updater.key.pub' -Raw).Trim(); $f='desktop\src-tauri\tauri.conf.json'; $c=Get-Content -Encoding utf8 $f -Raw; $c=$c -replace '__CHAVE_PUBLICA__',$pub; $c=$c -replace '__USUARIO__',$Matches[1]; $c=$c -replace '__REPO__',$Matches[2]; [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false))"
if errorlevel 1 (
  echo [ERRO] Nao consegui ler usuario/repo da URL ou gravar a chave.
  pause & exit /b 1
)
echo Chave publica e endereco do GitHub gravados no app.

rem --- primeiro envio do codigo ---
if not exist .git git init -b main
git config user.name >nul 2>nul || git config user.name "Rafael"
git config user.email >nul 2>nul || set /p "EMAIL=Seu e-mail do GitHub: "
if defined EMAIL git config user.email "!EMAIL!"
git add -A
git commit -m "FST: servidor + app com atualizacao automatica" >nul 2>nul
git remote remove origin >nul 2>nul
git remote add origin "%REPO_URL%"
echo.
echo Enviando o codigo... o navegador pode abrir para voce
echo entrar na sua conta do GitHub (login oficial, sem senha aqui).
git push -u origin main
if errorlevel 1 (
  echo [ERRO] O envio falhou. Confira a URL e o login e rode de novo.
  pause & exit /b 1
)

echo.
echo ==================================================
echo   ULTIMO PASSO (uma vez, no site do GitHub):
echo   1. Abra seu repositorio > Settings > Secrets and
echo      variables > Actions > New repository secret
echo   2. Nome: TAURI_SIGNING_PRIVATE_KEY
echo      Valor: todo o conteudo do arquivo que vai abrir
echo      no Bloco de Notas (copie tudo, cole, salve)
echo   3. Outro secret: TAURI_SIGNING_PRIVATE_KEY_PASSWORD
echo      Valor: a senha que voce escolheu para a chave
echo   Depois disso, publicar = rodar PUBLICAR-ATUALIZACAO.bat
echo ==================================================
start "" notepad "%CHAVE_DIR%\updater.key"
start "" "%REPO_URL%/settings/secrets/actions"
pause
