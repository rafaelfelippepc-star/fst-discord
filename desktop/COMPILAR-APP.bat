@echo off
chcp 65001 >nul
title FST - compilar aplicativo de PC
cd /d "%~dp0"
setlocal EnableDelayedExpansion
rem PowerShell ausente (pos-2.29.0 item 29): sem ele, checagem
rem via powershell devolvia 9009 e era lida como resultado real
rem (senha curta/dono igual/health). Erro honesto ja no inicio.
rem CARGO_TARGET_DIR herdado (item 16): compilava p/ outra pasta
rem e executava o binario VELHO de target\release.
if defined CARGO_TARGET_DIR echo [AVISO] CARGO_TARGET_DIR do ambiente ignorado ^(build e execucao sempre em target\release daqui^).
set "CARGO_TARGET_DIR="
where powershell >nul 2>nul
if errorlevel 1 (
  echo [ERRO] O PowerShell nao foi encontrado neste Windows.
  echo        Ele e necessario p/ este script funcionar direito.
  pause
  exit /b 1
)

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
echo !NODE_VERSAO!| findstr /R "^v[2-9][0-9][0-9]*\." >nul
if errorlevel 1 (
  echo [ERRO] Node !NODE_VERSAO! encontrado, mas o app compila com Node 20 ou mais novo.
  echo Instale o Node 20 ou mais novo em https://nodejs.org e clique de novo.
  pause
  exit /b 1
)
rem Arquitetura (item 39): instalador e x64; em ARM64/x86 o
rem build/NSIS nao gera o mesmo instalador - avisa antes.
if /i not "%PROCESSOR_ARCHITECTURE%"=="AMD64" if /i not "%PROCESSOR_ARCHITEW6432%"=="AMD64" (
  echo [AVISO] Windows %PROCESSOR_ARCHITECTURE%: este script gera
  echo         instalador x64 ^(AMD64^). Neste PC ele pode falhar ou
  echo         gerar instalador que nao e o distribuido.
  set "CONTINUA_ARQ="
  set /p "CONTINUA_ARQ=Compilar assim mesmo? Digite S: "
  if /i not "!CONTINUA_ARQ!"=="S" if /i not "!CONTINUA_ARQ!"=="SIM" ( echo Cancelado. & pause & exit /b 1 )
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
rem Mesma versao ja instalada (item 28, 2.38.0): compilar e
rem instalar por cima a MESMA versao que ja esta neste PC nao
rem faz o app receber essa versao pela atualizacao automatica
rem de novo -- o updater so instala versao MAIOR. Quem compila
rem p/ testar a atualizacao precisa saber disso antes, nao
rem depois de esperar o aviso que nunca vem.
set "VERSAO_CONF="
set "VERSAO_INSTALADA="
for /f "tokens=1,2 delims=|" %%A in ('powershell -NoProfile -Command "$v=(Get-Content -Raw 'src-tauri\tauri.conf.json' | ConvertFrom-Json).version; $i=''; foreach ($h in 'HKCU:','HKLM:') { $k=Get-ChildItem ($h + '\Software\Microsoft\Windows\CurrentVersion\Uninstall') -ErrorAction SilentlyContinue | ForEach-Object { Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue } | Where-Object { $_.DisplayName -eq 'FST' } | Select-Object -First 1; if ($k) { $i=$k.DisplayVersion; break } }; Write-Output ($v + '|' + $i)"') do (set "VERSAO_CONF=%%A" & set "VERSAO_INSTALADA=%%B")
if defined VERSAO_INSTALADA if "!VERSAO_INSTALADA!"=="!VERSAO_CONF!" (
  echo.
  echo [AVISO] A versao !VERSAO_CONF! ja esta instalada neste PC.
  echo Instalar este instalador por cima NAO faz o app receber
  echo a versao !VERSAO_CONF! pela atualizacao automatica de novo:
  echo ela so instala versao MAIOR que a instalada.
  set "CONTINUA_MESMA="
  set /p "CONTINUA_MESMA=Compilar assim mesmo? Digite S: "
  if /i not "!CONTINUA_MESMA!"=="S" if /i not "!CONTINUA_MESMA!"=="SIM" ( echo Cancelado. & pause & exit /b 1 )
)
echo.
echo Passo 1 de 2: baixando a ferramenta de build ^(so na primeira vez^)...
rem npm ci: exatamente o package-lock.json (nada de versao flutuante)
if not exist package-lock.json (
  echo [ERRO] package-lock.json nao encontrado. Baixe o pacote completo de novo.
  pause
  exit /b 1
)
rem Cache por hash do lock (item 39): npm ci a cada compilacao
rem baixava/apagava tudo de novo. Se o package-lock nao mudou e
rem a CLI esta no lugar, reusa node_modules.
rem Auto-cura: hash batendo nao prova node_modules inteiro
rem (instalacao interrompida, antivirus apagou arquivo, copia
rem parcial). Reusa SO se a CLI do Tauri responde de verdade;
rem faltando/quebrado = npm ci de novo, sem o usuario apagar
rem pasta na mao. O carimbo so e gravado apos a CLI responder.
set "LOCK_HASH="
for /f "delims=" %%H in ('powershell -NoProfile -Command "(Get-FileHash 'package-lock.json' -Algorithm SHA256).Hash"') do set "LOCK_HASH=%%H"
set "LOCK_CACHE="
if exist "node_modules\.fst-lock-hash" for /f "delims=" %%H in (node_modules\.fst-lock-hash) do set "LOCK_CACHE=%%H"
set "REUSA_DEPS=0"
rem Pos-2.28.0 item 32: carimbo + "tauri --version responde" era
rem prova fraca (copia parcial com carimbo plantado reusava deps
rem quebradas/trocadas). Reuso agora exige TUDO: carimbo do lock,
rem versao instalada da CLI = versao do lock/package.json, pacote
rem da plataforma presente na mesma versao, shim .bin apontando
rem p/ @tauri-apps/cli, arvore valida no npm ls e --version
rem dizendo a versao esperada. Qualquer duvida = npm ci de novo.
if defined LOCK_HASH if "!LOCK_HASH!"=="!LOCK_CACHE!" if exist "node_modules\.bin\tauri.cmd" if exist "node_modules\@tauri-apps\cli\package.json" (
  rem call (item 31): node como shim .bat sem call nao voltava.
  call node -e "const fs=require('fs');const lock=require('./package-lock.json');const pkg=require('./package.json');const cli=require('./node_modules/@tauri-apps/cli/package.json');const esperada=lock.packages['node_modules/@tauri-apps/cli'].version;const plat='cli-win32-'+process.arch+'-msvc';let platV='';try{platV=require('./node_modules/@tauri-apps/'+plat+'/package.json').version}catch{}const shim=fs.readFileSync('node_modules/.bin/tauri.cmd','utf8');process.exit(cli.version===esperada&&pkg.devDependencies['@tauri-apps/cli']===esperada&&platV===esperada&&shim.includes('@tauri-apps')?0:1)"
  if not errorlevel 1 (
    call npm ls --depth=0 --ignore-scripts >nul 2>nul
    if not errorlevel 1 (
      set "CLI_VERSAO="
      for /f "delims=" %%V in ('node -p "require('./package-lock.json').packages['node_modules/@tauri-apps/cli'].version"') do set "CLI_VERSAO=%%V"
      call "node_modules\.bin\tauri.cmd" --version 2>nul | findstr /C:"!CLI_VERSAO!" >nul
      if not errorlevel 1 set "REUSA_DEPS=1"
    )
  )
)
if "!REUSA_DEPS!"=="1" (
  echo Dependencias ja instaladas e conferidas p/ este package-lock ^(cache^): pulando npm ci.
) else (
  if exist node_modules echo node_modules faltando, quebrado ou de outro package-lock: reinstalando com npm ci...
  call npm ci --ignore-scripts --fetch-timeout=120000 --fetch-retries=2
  if errorlevel 1 (
    echo.
    echo [ERRO] O npm ci falhou. Copie as mensagens acima e mande
    echo para corrigirmos.
    pause
    exit /b 1
  )
  if not exist "node_modules\.bin\tauri.cmd" (
    echo.
    echo [ERRO] npm ci terminou mas a CLI do Tauri nao apareceu em
    echo        node_modules\.bin\tauri.cmd. Apague a pasta
    echo        node_modules e clique neste arquivo de novo.
    pause
    exit /b 1
  )
  call "node_modules\.bin\tauri.cmd" --version >nul 2>nul
  if errorlevel 1 (
    echo.
    echo [ERRO] A CLI do Tauri foi instalada mas nao responde
    echo        ^(tauri --version falhou^). Apague a pasta
    echo        node_modules e clique neste arquivo de novo.
    pause
    exit /b 1
  )
  if defined LOCK_HASH echo !LOCK_HASH!> "node_modules\.fst-lock-hash"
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
rem Marcador unico desta compilacao (item 40): nome fixo no TEMP
rem era disputado por compilacao concorrente/outro usuario.
rem Pos-2.28.0 item 32: !RANDOM! tem 15 bits e New-Item -Force
rem aceitava arquivo/link pre-plantado (timestamp forjado fazia
rem instalador velho parecer novo). Agora: nome com GUID,
rem criacao EXCLUSIVA (CreateNew, sem seguir pre-plantado) e o
rem caminho volta do PowerShell; falha = nao compila no escuro.
set "MARCA_INICIO="
for /f "delims=" %%M in ('powershell -NoProfile -Command "$p=Join-Path $env:TEMP ('fst-compilar-inicio-'+[Guid]::NewGuid().ToString('N')+'.tmp'); $f=[IO.File]::Open($p,[IO.FileMode]::CreateNew); $f.Close(); $p"') do set "MARCA_INICIO=%%M"
if not defined MARCA_INICIO (
  echo [ERRO] Nao consegui criar o marcador temporario da compilacao.
  pause
  exit /b 1
)
if not exist "!MARCA_INICIO!" (
  echo [ERRO] Marcador temporario da compilacao nao apareceu.
  pause
  exit /b 1
)
call npm run build -- --no-sign --bundles nsis -- --locked
if errorlevel 1 (
  del "!MARCA_INICIO!" >nul 2>nul
  echo.
  echo [ERRO] A compilacao falhou. Copie a mensagem de erro inteira
  echo e mande para corrigirmos.
  pause
  exit /b 1
)

rem PRONTO so depois de conferir o instalador novo (item 39):
rem anunciar antes escondia instalador velho/ausente.
for /f "delims=" %%V in ('powershell -NoProfile -Command "(Get-Content -Raw 'src-tauri\tauri.conf.json' | ConvertFrom-Json).version"') do set "VERSAO_APP=%%V"
set "INSTALADOR=src-tauri\target\release\bundle\nsis\FST_!VERSAO_APP!_x64-setup.exe"
if not exist "!INSTALADOR!" (
  del "!MARCA_INICIO!" >nul 2>nul
  echo [ERRO] O instalador da versao !VERSAO_APP! nao apareceu:
  echo        !INSTALADOR!
  echo        Instalador de versao velha na pasta nao vale.
  pause
  exit /b 1
)
set "FST_INSTALADOR=!INSTALADOR!"
powershell -NoProfile -Command "if ((Get-Item -LiteralPath $env:FST_INSTALADOR).LastWriteTime -lt (Get-Item -LiteralPath $env:MARCA_INICIO).LastWriteTime) { exit 1 }"
set "FST_INSTALADOR="
if errorlevel 1 (
  del "!MARCA_INICIO!" >nul 2>nul
  echo [ERRO] O instalador !INSTALADOR! e anterior a esta compilacao
  echo        ^(sobra de build velho^). Apague a pasta bundle\nsis e rode de novo.
  pause
  exit /b 1
)
del "!MARCA_INICIO!" >nul 2>nul
echo.
echo ==================================================
echo   PRONTO! Instalador gerado e conferido:
echo   !INSTALADOR!
echo   Abra a pasta, rode o .exe de instalacao e o app FST
echo   aparece no menu Iniciar.
echo   Nota: instalar a mesma versao por cima nao dispara a
echo   atualizacao automatica dela de novo ^(so versao maior
echo   atualiza^).
echo ==================================================
start "" "src-tauri\target\release\bundle\nsis"
pause
exit /b 0
