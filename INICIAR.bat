@echo off
chcp 65001 >nul
title FST - Fracos e sem talento (Discord caseiro)
cd /d "%~dp0"

echo ==================================================
echo   FST - Discord caseiro v2
echo ==================================================
echo.

where cargo >nul 2>nul
if errorlevel 1 (
  if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
  ) else (
    echo [ERRO] O Rust ^(cargo^) nao foi encontrado neste PC.
    echo.
    echo Instale o Rust uma unica vez:
    echo   1. Abra https://rustup.rs
    echo   2. Baixe e rode o rustup-init.exe
    echo   3. Aperte Enter nas opcoes padrao e espere terminar
    echo   4. Feche esta janela e clique no INICIAR.bat de novo
    echo.
    pause
    exit /b 1
  )
)

rem Rede local explicita (2.9.3): este atalho e o modo casa/LAN.
rem HTTP puro na rede local - so em rede de confianca e com senha.
if not defined FST_LAN set "FST_LAN=1"
if not defined FST_BIND echo [AVISO] Rede local ABERTA neste modo ^(amigos no Wi-Fi/cabo entram pelo IP local, HTTP puro^). Para amigos de fora, use o INICIAR-COM-LINK.bat ^(HTTPS, rede local fechada^).
echo.
echo Compilando e iniciando o servidor...
echo Na primeira vez demora alguns minutos. Nas proximas, abre rapido.
echo.
echo Quando aparecer "FST - Fracos e sem talento", abra:
echo   Voce:           http://localhost:3000
echo   Amigos na rede: http://SEU-IP-LOCAL:3000
echo.
echo Deixe esta janela ABERTA enquanto estiver usando.
echo Para encerrar o servidor: feche esta janela ou aperte Ctrl+C.
echo.

rem Abre o navegador so quando o servidor responder (na 1a vez compila antes)
start "" /min cmd /c "for /L %%i in (1,1,240) do (curl -s -o nul http://localhost:3000 && (start http://localhost:3000 & exit) || timeout /t 3 >nul)"
cargo run --release

echo.
echo O servidor foi encerrado.
pause
