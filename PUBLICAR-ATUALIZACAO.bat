@echo off
chcp 65001 >nul
title FST - publicar atualizacao do app
cd /d "%~dp0"
setlocal EnableDelayedExpansion
set "GIT_TERMINAL_PROMPT=0"

echo ==================================================
echo   Publicar nova versao do app FST
echo   O GitHub compila, assina e publica sozinho;
echo   quem tem o app recebe ao abrir.
echo ==================================================
echo.
rem Repara/migra o tauri.conf.json ANTES de ler a versao (a
rem migracao antiga podia ter cortado o arquivo; ver ps1).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo reparar
if errorlevel 1 ( pause & exit /b 1 )
powershell -NoProfile -Command "$c=Get-Content -Encoding utf8 'desktop\src-tauri\tauri.conf.json' -Raw | ConvertFrom-Json; Write-Host ('Versao atual: ' + $c.version)"
set /p "VERSAO=Nova versao (ex.: 2.0.1): "
if not defined VERSAO ( echo Sem versao, cancelando. & pause & exit /b 1 )

rem Valida o formato X.Y.Z numerico antes de mexer em qualquer arquivo
rem (a versao entra em comandos e na tag; formato errado para aqui).
echo !VERSAO!| findstr /R "^[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*$" >nul
if errorlevel 1 (
  echo [ERRO] Versao invalida: "!VERSAO!"
  echo Use o formato X.Y.Z numerico, por exemplo: 2.0.1
  pause
  exit /b 1
)

rem Etapa D (58): branch, remote, versao CRESCENTE, tag local e
rem remota e arquivo perigoso sao conferidos ANTES de mexer em
rem qualquer arquivo (antes o git add -A podia levar o que nao devia
rem e erro parcial passava batido).
set "BRANCH_ATUAL="
for /f "delims=" %%B in ('git rev-parse --abbrev-ref HEAD 2^>nul') do set "BRANCH_ATUAL=%%B"
if not "!BRANCH_ATUAL!"=="main" (
  echo [ERRO] Branch atual e "!BRANCH_ATUAL!", nao main. Publicacao
  echo        so sai da main; troque de branch e rode de novo.
  pause
  exit /b 1
)
set "REMOTE_URL="
for /f "delims=" %%U in ('git remote get-url origin 2^>nul') do set "REMOTE_URL=%%U"
if not defined REMOTE_URL (
  echo [ERRO] Remote origin nao configurado. Rode o PREPARAR-GITHUB.bat.
  pause
  exit /b 1
)
echo !REMOTE_URL! | findstr /I /C:"github.com" >nul
if errorlevel 1 (
  echo [ERRO] O remote origin nao e do GitHub: !REMOTE_URL!
  echo        Confira com: git remote -v
  pause
  exit /b 1
)
findstr /C:"__USUARIO__" desktop\src-tauri\tauri.conf.json >nul 2>nul
if not errorlevel 1 (
  echo [ERRO] O app ainda nao foi preparado p/ o GitHub ^(endereco de
  echo        atualizacao com __USUARIO__^). Rode o PREPARAR-GITHUB.bat.
  pause
  exit /b 1
)
powershell -NoProfile -Command "$atual=(Get-Content -Encoding utf8 'desktop\src-tauri\tauri.conf.json' -Raw | ConvertFrom-Json).version; if ([version]'%VERSAO%' -le [version]$atual) { Write-Host ('[ERRO] Versao %VERSAO% nao e maior que a atual ' + $atual + '. Escolha um numero maior.'); exit 1 }"
if errorlevel 1 (
  pause
  exit /b 1
)

rem A tag ja existe? (publicar de novo a mesma versao nao funciona)
git tag -l "v%VERSAO%" | findstr /C:"v%VERSAO%" >nul 2>nul
if not errorlevel 1 (
  echo [ERRO] A tag v%VERSAO% ja existe - essa versao ja foi publicada.
  echo Escolha um numero maior.
  pause
  exit /b 1
)
git ls-remote --tags origin "refs/tags/v%VERSAO%" 2>nul | findstr /C:"v%VERSAO%" >nul
if not errorlevel 1 (
  echo [ERRO] A tag v%VERSAO% ja existe NO GITHUB. Escolha numero maior.
  pause
  exit /b 1
)

rem Arquivo perigoso ja rastreado/staged ou solto na pasta que o
rem git add -A levaria junto: para ANTES de gravar a versao.
powershell -NoProfile -Command "$padrao='(?i)(^|/)(ligar[^/]*\.(bat|cmd)|data\.json.*|.*\.corrompido-.*|fst-backup.*\.json|backup.*\.json|.*\.key(\.pub)?|.*\.pem|\.env.*|.*\.tmp|uploads/.*|ferramentas/.*)$'; $bad=@(git ls-files --cached) + @(git ls-files --others --exclude-standard) | Where-Object { $_ -match $padrao }; if ($bad) { Write-Host '[ERRO] Arquivo perigoso seria publicado:'; $bad | ForEach-Object { Write-Host ('  ' + $_) }; Write-Host 'Tire do git/pasta (ou ajuste o .gitignore) e publique de novo.'; exit 1 }"
if errorlevel 1 (
  pause
  exit /b 1
)

echo.
echo Arquivos alterados que entrarao no commit ^(git status resumido^):
git status --short
if errorlevel 1 (
  echo [ERRO] O git status falhou - esta pasta e o repositorio do FST?
  pause
  exit /b 1
)
echo ^(alem disso, a versao %VERSAO% sera gravada nos arquivos do app^)
echo.
set "CONFIRMA="
set /p "CONFIRMA=Publicar a v%VERSAO% (commit + tag + push)? Digite S para confirmar: "
set "CONFIRMADO=0"
if /i "!CONFIRMA!"=="S" set "CONFIRMADO=1"
if /i "!CONFIRMA!"=="SIM" set "CONFIRMADO=1"
if "!CONFIRMADO!"=="0" (
  echo Cancelado. Nada foi alterado nem enviado.
  pause
  exit /b 0
)
echo.

rem Grava a versao nos arquivos + locks e migra o tauri.conf
rem (windows vazio, janela nasce em codigo) pelo script auxiliar,
rem que balanceia colchetes, repara arquivo cortado pela migracao
rem antiga e confere JSON/chave do updater antes de publicar.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo versao -Versao %VERSAO%
if errorlevel 1 ( echo [ERRO] Nao consegui gravar a versao/migrar. Nada foi enviado. & pause & exit /b 1 )

rem Trava (item 35): arquivo perigoso rastreado/staged para a
rem publicacao - LIGAR (senhas), data.json, backup, chave, .env
powershell -NoProfile -Command "$bad = git ls-files --cached | Where-Object { $_ -match '(?i)(^|/)(ligar[^/]*\.(bat|cmd)|data\.json.*|.*\.corrompido-.*|fst-backup.*\.json|.*\.key(\.pub)?|\.env.*|.*\.tmp)$' }; if ($bad) { Write-Host '[ERRO] Arquivo perigoso no repositorio/staged:'; $bad | ForEach-Object { Write-Host ('  ' + $_) }; Write-Host 'Tire do git (git rm --cached <arquivo>) e publique de novo.'; exit 1 }"
if errorlevel 1 ( pause & exit /b 1 )
git add -A
if errorlevel 1 ( echo [ERRO] git add falhou. Nada foi enviado. & pause & exit /b 1 )
powershell -NoProfile -Command "$bad = git diff --cached --name-only | Where-Object { $_ -match '(?i)(^|/)(ligar[^/]*\.(bat|cmd)|data\.json.*|.*\.corrompido-.*|fst-backup.*\.json|backup.*\.json|.*\.key(\.pub)?|.*\.pem|\.env.*|.*\.tmp|uploads/.*|ferramentas/.*)$' }; if ($bad) { Write-Host '[ERRO] Arquivo perigoso entrou no commit:'; $bad | ForEach-Object { Write-Host ('  ' + $_) }; git reset -q; Write-Host 'Commit desfeito (arquivos intactos no PC).'; exit 1 }"
if errorlevel 1 ( pause & exit /b 1 )
git diff --cached --quiet
if not errorlevel 1 (
  echo [ERRO] Nada para commitar ^(versao ja gravada e commitada?^).
  echo        Se a tag v%VERSAO% ainda nao existe, confira o git status.
  pause & exit /b 1
)
git commit -m "FST app v%VERSAO%"
if errorlevel 1 (
  echo [ERRO] O commit falhou. Nada foi enviado nem marcado.
  pause & exit /b 1
)
git tag v%VERSAO%
if errorlevel 1 (
  echo [ERRO] Nao consegui criar a tag v%VERSAO% ^(commit local feito,
  echo        nada enviado^). Resolva e crie a tag na mao: git tag v%VERSAO%
  pause & exit /b 1
)
git push origin main
if errorlevel 1 (
  echo [ERRO] O push da main falhou ^(commit e tag locais feitos, nada
  echo        no GitHub^). Confira login/internet e rode: git push origin main
  echo        depois: git push origin v%VERSAO%
  pause & exit /b 1
)
git push origin v%VERSAO%
if errorlevel 1 (
  echo [ERRO] A main subiu, mas a tag v%VERSAO% nao. A release so sai
  echo        com a tag: rode de novo apenas: git push origin v%VERSAO%
  pause & exit /b 1
)
echo.
echo ==================================================
echo   Enviado! O GitHub esta compilando a v%VERSAO%.
echo   Acompanhe na aba Actions do repositorio; em alguns
echo   minutos a release aparece e os apps atualizam
echo   sozinhos ao abrir.
echo ==================================================
pause
