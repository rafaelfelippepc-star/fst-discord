@echo off
chcp 65001 >nul
title FST - publicar atualizacao do app
cd /d "%~dp0"
setlocal EnableDelayedExpansion

echo ==================================================
echo   Publicar nova versao do app FST
echo   O GitHub compila, assina e publica sozinho;
echo   quem tem o app recebe ao abrir.
echo ==================================================
echo.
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

rem A tag ja existe? (publicar de novo a mesma versao nao funciona)
git tag -l "v%VERSAO%" | findstr /C:"v%VERSAO%" >nul 2>nul
if not errorlevel 1 (
  echo [ERRO] A tag v%VERSAO% ja existe - essa versao ja foi publicada.
  echo Escolha um numero maior.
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

powershell -NoProfile -Command "$v='%VERSAO%'; $f='desktop\src-tauri\tauri.conf.json'; $c=Get-Content -Encoding utf8 $f -Raw; $c=$c -replace '\"version\": \"[0-9.]+\"',('\"version\": \"'+$v+'\"'); [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false)); $f='desktop\package.json'; $c=Get-Content -Encoding utf8 $f -Raw; $c=$c -replace '\"version\": \"[0-9.]+\"',('\"version\": \"'+$v+'\"'); [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false)); $f='Cargo.toml'; $c=Get-Content -Encoding utf8 $f -Raw; $c=$c -replace '(?m)^version = \"[0-9.]+\"',('version = \"'+$v+'\"'); [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false)); $f='desktop\src-tauri\Cargo.toml'; $c=Get-Content -Encoding utf8 $f -Raw; $c=$c -replace '(?m)^version = \"[0-9.]+\"',('version = \"'+$v+'\"'); [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false))"
if errorlevel 1 ( echo [ERRO] Nao consegui gravar a versao. & pause & exit /b 1 )

rem Trava (item 35): arquivo perigoso rastreado/staged para a
rem publicacao - LIGAR (senhas), data.json, backup, chave, .env
powershell -NoProfile -Command "$bad = git ls-files --cached | Where-Object { $_ -match '(?i)(^|/)(ligar[^/]*\.(bat|cmd)|data\.json.*|.*\.corrompido-.*|fst-backup.*\.json|.*\.key(\.pub)?|\.env.*|.*\.tmp)$' }; if ($bad) { Write-Host '[ERRO] Arquivo perigoso no repositorio/staged:'; $bad | ForEach-Object { Write-Host ('  ' + $_) }; Write-Host 'Tire do git (git rm --cached <arquivo>) e publique de novo.'; exit 1 }"
if errorlevel 1 ( pause & exit /b 1 )
git add -A
powershell -NoProfile -Command "$bad = git diff --cached --name-only | Where-Object { $_ -match '(?i)(^|/)(ligar[^/]*\.(bat|cmd)|data\.json.*|.*\.corrompido-.*|fst-backup.*\.json|.*\.key(\.pub)?|\.env.*|.*\.tmp)$' }; if ($bad) { Write-Host '[ERRO] Arquivo perigoso entrou no commit:'; $bad | ForEach-Object { Write-Host ('  ' + $_) }; git reset -q; Write-Host 'Commit desfeito (arquivos intactos no PC).'; exit 1 }"
if errorlevel 1 ( pause & exit /b 1 )
git commit -m "FST app v%VERSAO%"
git tag v%VERSAO%
git push origin main
git push origin v%VERSAO%
if errorlevel 1 (
  echo [ERRO] O envio falhou. Confira o login do GitHub e tente de novo.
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
