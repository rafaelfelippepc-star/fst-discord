@echo off
chcp 65001 >nul
title FST - compilar aplicativo de PC
cd /d "%~dp0"

echo ==================================================
echo   FST - aplicativo de PC: compilar e gerar instalador
echo ==================================================
echo.

where node >nul 2>nul
if errorlevel 1 (
  echo [FALTA] O Node.js nao esta instalado ^(precisa so para compilar^).
  echo Abrindo a pagina oficial: baixe a versao LTS, instale com
  echo "Avancar" em tudo, depois clique neste arquivo de novo.
  start "" "https://nodejs.org"
  pause
  exit /b 1
)

where cargo >nul 2>nul
if errorlevel 1 (
  if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
  ) else (
    echo [FALTA] O Rust nao foi encontrado. Instale em https://rustup.rs
    pause
    exit /b 1
  )
)

rem Etapa E: janela principal nasce em codigo (item 29); conf
rem antigo declarando janela e migrado p/ "windows": [] sem tocar
rem na chave/endereco do updater ja preenchidos.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0..\PUBLICAR-VERSAO.ps1" -Modo reparar
if errorlevel 1 ( pause & exit /b 1 )
echo.
echo Passo 1 de 2: baixando a ferramenta de build ^(so na primeira vez^)...
rem npm ci: exatamente o package-lock.json (nada de versao flutuante)
if not exist package-lock.json (
  echo [ERRO] package-lock.json nao encontrado. Baixe o pacote completo de novo.
  pause
  exit /b 1
)
call npm ci
if errorlevel 1 (
  echo.
  echo [ERRO] O npm ci falhou. Copie as mensagens acima e mande
  echo para corrigirmos.
  pause
  exit /b 1
)

echo.
echo Passo 2 de 2: compilando o app ^(primeira vez demora alguns minutos^)...
echo Se der erro falando de "linker" ou "MSVC", instale o
echo "Desktop development with C++" do Visual Studio Build Tools:
echo https://visualstudio.microsoft.com/pt-br/visual-cpp-build-tools/
echo.
rem --no-sign: instalador local nao precisa de assinatura; quem assina
rem as atualizacoes e o GitHub, com a chave guardada nos secrets.
call npm run build -- --no-sign --bundles nsis
if errorlevel 1 (
  echo.
  echo [ERRO] A compilacao falhou. Copie a mensagem de erro inteira
  echo e mande para corrigirmos.
  pause
  exit /b 1
)

echo.
echo ==================================================
echo   PRONTO! Instalador gerado em:
echo   src-tauri\target\release\bundle\nsis\
echo   Abra a pasta, rode o .exe de instalacao e o app FST
echo   aparece no menu Iniciar.
echo ==================================================
start "" "src-tauri\target\release\bundle\nsis"
pause
