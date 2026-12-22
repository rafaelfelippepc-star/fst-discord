@echo off
chcp 65001 >nul
title FST - compilar aplicativo de PC
cd /d "%~dp0"
setlocal EnableDelayedExpansion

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

rem Node 20 ou mais novo (engines do package.json): o CI usa 24,
rem mas publicar/compilar local nao exige essa versao exata.
for /f "delims=" %%V in ('node -v 2^>nul') do set "NODE_VERSAO=%%V"
echo !NODE_VERSAO!| findstr /R "^v[2-9][0-9]\." >nul
if errorlevel 1 (
  echo [ERRO] Node !NODE_VERSAO! encontrado, mas o app compila com Node 20 ou mais novo.
  echo Instale o Node 20 ou mais novo em https://nodejs.org e clique de novo.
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
rem Placeholder do updater (79): instalador compilado assim NUNCA
rem recebe atualizacao automatica. Avisa e so segue com confirmacao.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0..\PUBLICAR-VERSAO.ps1" -Modo validar-updater
if errorlevel 1 (
  echo.
  echo [AVISO] A chave/endereco de atualizacao ainda nao estao
  echo configurados ^(placeholder^): o instalador gerado aqui NAO
  echo vai receber atualizacao automatica. Rode o PREPARAR-GITHUB.bat
  echo na pasta principal antes de distribuir.
  set "CONTINUA="
  set /p "CONTINUA=Compilar assim mesmo, sem atualizacao automatica? Digite S: "
  if /i not "!CONTINUA!"=="S" if /i not "!CONTINUA!"=="SIM" ( echo Cancelado. & pause & exit /b 1 )
)
echo.
echo Passo 1 de 2: baixando a ferramenta de build ^(so na primeira vez^)...
rem npm ci: exatamente o package-lock.json (nada de versao flutuante)
if not exist package-lock.json (
  echo [ERRO] package-lock.json nao encontrado. Baixe o pacote completo de novo.
  pause
  exit /b 1
)
call npm ci --ignore-scripts --fetch-timeout=120000 --fetch-retries=2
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
rem Marca de tempo + instalador ESPERADO da versao (31): exe de
rem versao velha sobrando na pasta nao prova build novo.
powershell -NoProfile -Command "New-Item -ItemType File -Force -Path (Join-Path $env:TEMP 'fst-compilar-inicio.tmp') | Out-Null"
call npm run build -- --no-sign --bundles nsis -- --locked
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
for /f "delims=" %%V in ('powershell -NoProfile -Command "(Get-Content -Raw 'src-tauri\tauri.conf.json' | ConvertFrom-Json).version"') do set "VERSAO_APP=%%V"
set "INSTALADOR=src-tauri\target\release\bundle\nsis\FST_!VERSAO_APP!_x64-setup.exe"
if not exist "!INSTALADOR!" (
  echo [ERRO] O instalador da versao !VERSAO_APP! nao apareceu:
  echo        !INSTALADOR!
  echo        Instalador de versao velha na pasta nao vale.
  pause
  exit /b 1
)
powershell -NoProfile -Command "if ((Get-Item '!INSTALADOR!').LastWriteTime -lt (Get-Item (Join-Path $env:TEMP 'fst-compilar-inicio.tmp')).LastWriteTime) { exit 1 }"
if errorlevel 1 (
  echo [ERRO] O instalador !INSTALADOR! e anterior a esta compilacao
  echo        ^(sobra de build velho^). Apague a pasta bundle\nsis e rode de novo.
  pause
  exit /b 1
)
echo Instalador conferido: !INSTALADOR!
start "" "src-tauri\target\release\bundle\nsis"
pause
