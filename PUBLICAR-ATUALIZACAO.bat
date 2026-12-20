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
powershell -NoProfile -Command "$c=Get-Content 'desktop\src-tauri\tauri.conf.json' -Raw | ConvertFrom-Json; Write-Host ('Versao atual: ' + $c.version)"
set /p "VERSAO=Nova versao (ex.: 2.0.1): "
if not defined VERSAO ( echo Sem versao, cancelando. & pause & exit /b 1 )

powershell -NoProfile -Command "$v='%VERSAO%'; $f='desktop\src-tauri\tauri.conf.json'; $c=Get-Content $f -Raw; $c=$c -replace '\"version\": \"[0-9.]+\"',('\"version\": \"'+$v+'\"'); [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false)); $f='desktop\package.json'; $c=Get-Content $f -Raw; $c=$c -replace '\"version\": \"[0-9.]+\"',('\"version\": \"'+$v+'\"'); [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false)); $f='desktop\src-tauri\Cargo.toml'; $c=Get-Content $f -Raw; $c=$c -replace '(?m)^version = \"[0-9.]+\"',('version = \"'+$v+'\"'); [IO.File]::WriteAllText((Resolve-Path $f), $c, (New-Object Text.UTF8Encoding $false))"
if errorlevel 1 ( echo [ERRO] Nao consegui gravar a versao. & pause & exit /b 1 )

git add -A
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
