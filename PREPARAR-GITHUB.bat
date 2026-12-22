@echo off
chcp 65001 >nul
title FST - preparar GitHub (uma unica vez)
cd /d "%~dp0"
setlocal EnableDelayedExpansion
set "GIT_TERMINAL_PROMPT=0"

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
    if exist package-lock.json (call npm ci) else (call npm install)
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
powershell -NoProfile -Command "$url='%REPO_URL%'.TrimEnd('/'); if($url -notmatch 'github\.com[/:]([^/]+)/([^/.]+)'){exit 1}; $pub=(Get-Content -Encoding utf8 '%CHAVE_DIR%\updater.key.pub' -Raw).Trim(); $f='desktop\src-tauri\tauri.conf.json'; $c=Get-Content -Encoding utf8 $f -Raw; $c=$c -replace '__CHAVE_PUBLICA__',$pub; $c=$c -replace '__USUARIO__',$Matches[1]; $c=$c -replace '__REPO__',$Matches[2]; [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false))"
if errorlevel 1 (
  echo [ERRO] Nao consegui ler usuario/repo da URL ou gravar a chave.
  pause & exit /b 1
)
findstr /C:"__CHAVE_PUBLICA__" /C:"__USUARIO__" /C:"__REPO__" desktop\src-tauri\tauri.conf.json >nul 2>nul
if not errorlevel 1 (
  echo [ERRO] Sobrou placeholder no tauri.conf.json - a chave/URL nao
  echo        foram gravadas. Confira %CHAVE_DIR%\updater.key.pub e a URL.
  pause & exit /b 1
)
echo Chave publica e endereco do GitHub gravados no app.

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
rem Trava de arquivo perigoso ANTES do git add -A (58): o primeiro
rem envio e justamente onde LIGAR/data.json/chave vazariam.
powershell -NoProfile -Command "$padrao='(?i)(^|/)(ligar[^/]*\.(bat|cmd)|data\.json.*|.*\.corrompido-.*|fst-backup.*\.json|backup.*\.json|.*\.key(\.pub)?|.*\.pem|\.env.*|.*\.tmp|uploads/.*|ferramentas/.*)$'; $bad=@(git ls-files --cached) + @(git ls-files --others --exclude-standard) | Where-Object { $_ -match $padrao }; if ($bad) { Write-Host '[ERRO] Arquivo perigoso seria enviado ao GitHub publico:'; $bad | ForEach-Object { Write-Host ('  ' + $_) }; Write-Host 'Tire do git/pasta (ou ajuste o .gitignore) e rode de novo.'; exit 1 }"
if errorlevel 1 ( pause & exit /b 1 )
git add -A
if errorlevel 1 ( echo [ERRO] git add falhou. Nada foi enviado. & pause & exit /b 1 )
powershell -NoProfile -Command "$bad = git diff --cached --name-only | Where-Object { $_ -match '(?i)(^|/)(ligar[^/]*\.(bat|cmd)|data\.json.*|.*\.corrompido-.*|fst-backup.*\.json|backup.*\.json|.*\.key(\.pub)?|.*\.pem|\.env.*|.*\.tmp|uploads/.*|ferramentas/.*)$' }; if ($bad) { Write-Host '[ERRO] Arquivo perigoso entrou no commit:'; $bad | ForEach-Object { Write-Host ('  ' + $_) }; git reset -q; exit 1 }"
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
