@echo off
chcp 65001 >nul
title FST - Discord caseiro (modo link HTTPS)
cd /d "%~dp0"
setlocal EnableDelayedExpansion

rem ============================================================
rem  FST - MODO LINK: servidor + tunel HTTPS em 1 clique
rem  Sobe o FST e um tunel HTTPS da Cloudflare (cloudflared,
rem  quick tunnel, sem conta) e mostra o link https + senha
rem  prontos para mandar aos amigos. Ctrl+C ou fechar esta
rem  janela encerra servidor e tunel juntos (mesma janela).
rem  Senha: neste modo ela e EXIGIDA. Se FST_SENHA nao estiver
rem  definida, uma senha forte e legivel (4 palavras de uma lista
rem  de 128 + numero de 4 digitos, sorteados com o RNG
rem  criptografico do .NET) e gerada so para esta ligacao e
rem  mostrada aqui. FST_DONO_SENHA e opcional e
rem  nunca e gerada sozinha (o script oferece definir).
rem  O cloudflared e de VERSAO FIXA, baixado SOMENTE da origem
rem  oficial (github.com/cloudflare/cloudflared, releases) para
rem  ferramentas\, com SHA-256 conferido antes de rodar (S3).
rem  Se nao conferir, nao roda; o servidor local continua no ar.
rem ============================================================

echo ==================================================
echo   FST - Discord caseiro v2 - MODO LINK (HTTPS)
echo ==================================================
echo.

where cargo >nul 2>nul
if errorlevel 1 (
  if exist "%USERPROFILE%\.cargo\bin\cargo.exe" (
    set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"
  ) else (
    echo [ERRO] O Rust ^(cargo^) nao foi encontrado neste PC.
    echo Instale uma unica vez em https://rustup.rs e clique de novo.
    pause
    exit /b 1
  )
)

if not defined FST_PORT set "FST_PORT=3000"
rem Modo link: servidor SO em loopback (2.9.3, item 31) - a LAN nao
rem alcanca por HTTP puro contornando o tunel HTTPS.
set "FST_BIND=127.0.0.1"
set "FST_LAN="
set "PORTA=%FST_PORT%"

rem Porta ocupada? (ja tem um FST ou outro programa aberto)
netstat -ano | findstr /C:":%PORTA% " | findstr /C:"LISTENING" >nul 2>nul
if not errorlevel 1 (
  echo [ERRO] A porta %PORTA% ja esta ocupada - provavelmente ja tem um FST
  echo        ^(ou outro programa^) aberto. Feche o outro e clique de novo,
  echo        ou defina outra porta antes: set FST_PORT=3001
  pause
  exit /b 1
)

rem Senha do servidor: exigida neste modo; gera uma forte e legivel se nao
rem houver: 4 palavras de uma lista de 128 + numero de 4 digitos
rem (128^4 x 9000 = 2,4 trilhoes de combinacoes), sorteados com o RNG
rem criptografico do .NET (RandomNumberGenerator), nao com Get-Random.
set "SENHA_GERADA=0"
if not defined FST_SENHA (
  for /f "delims=" %%S in ('powershell -NoProfile -Command "$p=@('gato','lobo','raposa','coruja','tigre','panda','falcao','urso','cervo','lontra','zebra','girafa','macaco','coelho','tartaruga','pinguim','baleia','golfinho','polvo','caranguejo','borboleta','abelha','formiga','aranha','cavalo','vaca','porco','galinha','pato','cisne','aguia','corvo','rio','mar','lago','cachoeira','montanha','vale','floresta','deserto','praia','ilha','vulcao','geleira','nuvem','chuva','vento','trovao','relampago','estrela','lua','sol','cometa','planeta','galaxia','aurora','pedra','cristal','diamante','rubi','esmeralda','safira','perola','ouro','prata','cobre','ferro','madeira','bambu','palha','algodao','linho','cafe','cacau','canela','baunilha','limao','laranja','morango','banana','manga','abacaxi','uva','pera','maca','pessego','ameixa','kiwi','mel','acucar','sal','pimenta','alho','cebola','tomate','cenoura','barco','trem','aviao','bicicleta','foguete','balao','ponte','farol','castelo','cabana','torre','jardim','parque','praca','rua','avenida','livro','mapa','chave','sino','tambor','violao','piano','flauta','danca','festa','jogo','sonho','viagem','tesouro','magia','arco'); $b=New-Object byte[] 10; [Security.Cryptography.RandomNumberGenerator]::Create().GetBytes($b); $w=0..3 | ForEach-Object { $p[[BitConverter]::ToUInt16($b,$_*2) %% $p.Count] }; '{0}-{1}' -f ($w -join '-'),(1000 + ([BitConverter]::ToUInt16($b,8) %% 9000))"') do set "FST_SENHA=%%S"
  if not defined FST_SENHA set "FST_SENHA=fst-%RANDOM%-%RANDOM%-%RANDOM%-%RANDOM%"
  set "SENHA_GERADA=1"
)

rem Senha de dono: opcional, nunca gerada sozinha.
if not defined FST_DONO_SENHA (
  echo Senha de DONO ^(poderes de moderacao^): nao definida - opcional.
  set "DONO_TMP="
  set /p "DONO_TMP=Quer definir uma agora? Digite e Enter (ou so Enter para pular): "
  if defined DONO_TMP (
    set "FST_DONO_SENHA=!DONO_TMP!"
    echo Senha de dono definida para esta ligacao ^(nao mande para os amigos^).
  ) else (
    echo Sem dono nesta ligacao. Para fixar, crie um atalho .bat com:
    echo   set FST_DONO_SENHA=suasenha
    echo   call INICIAR-COM-LINK.bat
  )
  echo.
)

echo Compilando o servidor ^(na primeira vez demora alguns minutos^)...
cargo build --release
if errorlevel 1 (
  echo [ERRO] A compilacao falhou. Veja as mensagens acima.
  pause
  exit /b 1
)

rem --- cloudflared oficial, versao FIXA conferida (seguranca S3) ---
rem Nao baixa "latest": baixa a versao fixada abaixo, do endereco
rem oficial, e confere o SHA-256 antes de rodar. Se nao conferir,
rem apaga, avisa e NAO roda (o servidor local sobe mesmo assim).
rem Para atualizar no futuro: troque CF_VERSAO e CF_SHA256 pelos
rem valores da pagina oficial da release nova
rem (github.com/cloudflare/cloudflared/releases, "SHA256 Checksums",
rem linha cloudflared-windows-amd64.exe) - os dois juntos, sempre.
set "CF_VERSAO=2026.12.2"
set "CF_SHA256=6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264"
if not exist "ferramentas" mkdir "ferramentas"
set "TUNEL_OK=1"
set "CF_HASH_ATUAL="
if exist "ferramentas\cloudflared.exe" (
  for /f "delims=" %%H in ('powershell -NoProfile -Command "(Get-FileHash 'ferramentas\cloudflared.exe' -Algorithm SHA256).Hash.ToLower()"') do set "CF_HASH_ATUAL=%%H"
)
if "!CF_HASH_ATUAL!"=="!CF_SHA256!" (
  echo cloudflared !CF_VERSAO! conferido ^(SHA-256 ok^): reusando ferramentas\cloudflared.exe
) else (
  if exist "ferramentas\cloudflared.exe" (
    echo O cloudflared que ja estava aqui nao e a versao fixada !CF_VERSAO!
    echo ^(ou nao confere^): baixando a versao fixada e conferindo...
  ) else (
    echo Baixando o cloudflared oficial !CF_VERSAO! ^(so na primeira vez^) de
    echo   github.com/cloudflare/cloudflared ^(releases^)
  )
  set "CF_URL=https://github.com/cloudflare/cloudflared/releases/download/!CF_VERSAO!/cloudflared-windows-amd64.exe"
  if exist "ferramentas\cloudflared.exe.tmp" del "ferramentas\cloudflared.exe.tmp"
  powershell -NoProfile -Command "try { Invoke-WebRequest -Uri $env:CF_URL -OutFile 'ferramentas\cloudflared.exe.tmp' -UseBasicParsing } catch { exit 1 }"
  if errorlevel 1 set "TUNEL_OK=0"
  if not exist "ferramentas\cloudflared.exe.tmp" set "TUNEL_OK=0"
  set "CF_HASH_BAIXADO="
  if "!TUNEL_OK!"=="1" (
    for /f "delims=" %%H in ('powershell -NoProfile -Command "(Get-FileHash 'ferramentas\cloudflared.exe.tmp' -Algorithm SHA256).Hash.ToLower()"') do set "CF_HASH_BAIXADO=%%H"
  )
  if "!TUNEL_OK!"=="1" if not "!CF_HASH_BAIXADO!"=="!CF_SHA256!" (
    echo [ERRO] O cloudflared baixado NAO conferiu o SHA-256 esperado.
    echo        Esperado: !CF_SHA256!
    echo        Baixado:  !CF_HASH_BAIXADO!
    echo        Apagando o arquivo e NAO rodando o tunel por seguranca.
    set "TUNEL_OK=0"
  )
  if "!TUNEL_OK!"=="1" (
    move /y "ferramentas\cloudflared.exe.tmp" "ferramentas\cloudflared.exe" >nul
    echo cloudflared !CF_VERSAO! baixado e conferido ^(SHA-256 ok^):
    "ferramentas\cloudflared.exe" --version
  ) else (
    if exist "ferramentas\cloudflared.exe.tmp" del "ferramentas\cloudflared.exe.tmp"
    echo [AVISO] Sem cloudflared conferido ^(sem internet ou hash nao bateu^).
    echo         O servidor LOCAL vai subir mesmo assim, sem o link.
  )
)

rem --- sobe o servidor (mesma janela: fechar encerra tudo) ---
echo Subindo o servidor...
set "SERVIDOR_PID="
rem Sobe com o start nativo do cmd (sem PowerShell Start-Process, que
rem travava nesta maquina) e a saida vai para arquivos de log.
start "FST servidor" /min /b target\release\fst.exe > ferramentas\servidor.log 2> ferramentas\servidor-erro.log
timeout /t 1 /nobreak >nul
for /f "delims=" %%P in ('powershell -NoProfile -Command "(Get-Process fst -ErrorAction SilentlyContinue | Select-Object -First 1).Id"') do set "SERVIDOR_PID=%%P"
if not defined SERVIDOR_PID (
  echo [ERRO] Nao consegui iniciar o servidor ^(target\release\fst.exe^).
  echo Ultimas linhas do erro dele ^(ferramentas\servidor-erro.log^):
  powershell -NoProfile -Command "Get-Content 'ferramentas\servidor-erro.log' -Tail 15 -ErrorAction SilentlyContinue"
  pause
  exit /b 1
)
echo Servidor iniciado ^(PID !SERVIDOR_PID!^), aguardando responder...

rem Espera o servidor responder (ate ~60s).
set "SERVIDOR_OK=0"
for /L %%i in (1,1,30) do (
  if "!SERVIDOR_OK!"=="0" (
    curl -s --max-time 2 -o nul "http://127.0.0.1:%PORTA%/" && set "SERVIDOR_OK=1"
    if "!SERVIDOR_OK!"=="0" timeout /t 1 /nobreak >nul
  )
)
tasklist /FI "PID eq %SERVIDOR_PID%" 2>nul | findstr /C:"%SERVIDOR_PID%" >nul
if errorlevel 1 (
  echo [ERRO] O servidor fechou ao iniciar ^(porta %PORTA% ocupada?^).
  echo        Feche o outro programa ou use set FST_PORT=3001 antes.
  pause
  exit /b 1
)
if "!SERVIDOR_OK!"=="0" (
  echo [ERRO] O servidor nao respondeu em 127.0.0.1:%PORTA%.
  echo Ultimas linhas do erro dele ^(ferramentas\servidor-erro.log^):
  powershell -NoProfile -Command "Get-Content 'ferramentas\servidor-erro.log' -Tail 15 -ErrorAction SilentlyContinue"
  if defined SERVIDOR_PID taskkill /PID !SERVIDOR_PID! /T /F >nul 2>nul
  pause
  exit /b 1
)
echo Servidor no ar em http://localhost:%PORTA% ^(para voce^).

rem --- sobe o tunel HTTPS ---
set "LINK="
set "TUNEL_PID="
if "!TUNEL_OK!"=="1" (
  if exist "ferramentas\cloudflared.log" del "ferramentas\cloudflared.log"
  if exist "ferramentas\cloudflared-erro.log" del "ferramentas\cloudflared-erro.log"
  start "FST tunel" /min /b ferramentas\cloudflared.exe tunnel --url http://127.0.0.1:%PORTA% --no-autoupdate > ferramentas\cloudflared.log 2> ferramentas\cloudflared-erro.log
  timeout /t 1 /nobreak >nul
  for /f "delims=" %%P in ('powershell -NoProfile -Command "(Get-Process cloudflared -ErrorAction SilentlyContinue | Select-Object -First 1).Id"') do set "TUNEL_PID=%%P"
  echo Abrindo o tunel HTTPS ^(pode levar alguns segundos^)...
  for /L %%i in (1,1,45) do (
    if not defined LINK (
      for /f "delims=" %%U in ('powershell -NoProfile -Command "$m = Select-String -Path 'ferramentas\cloudflared.log','ferramentas\cloudflared-erro.log' -Pattern 'https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com' -ErrorAction SilentlyContinue | Select-Object -First 1; if ($m) { $m.Matches[0].Value }"') do set "LINK=%%U"
      if not defined LINK timeout /t 1 /nobreak >nul
    )
  )
)

echo.
echo ==================================================
if defined LINK (
  echo   MANDE PARA OS AMIGOS:
  echo.
  echo   Link:  !LINK!
  if "!SENHA_GERADA!"=="1" (
    echo   Senha: !FST_SENHA!
  ) else (
    echo   Senha: a que voce definiu em FST_SENHA
  )
  echo.
  echo   No navegador: abrem o link e digitam a senha.
  echo   No app: ele detecta o link novo sozinho ao abrir.
  echo   O link MUDA a cada vez que voce ligar neste modo.
) else (
  echo   [AVISO] Nao consegui abrir o tunel HTTPS ^(sem internet,
  echo   download falhou ou a Cloudflare nao respondeu^).
  echo   O servidor LOCAL continua no ar para voce:
  echo     http://localhost:%PORTA%
  if "!SENHA_GERADA!"=="1" echo   Senha gerada para esta ligacao: !FST_SENHA!
  echo   Confira sua internet e clique de novo para o link.
  echo   Detalhes do tunel em: ferramentas\cloudflared-erro.log
)
rem --- publica o link atual no GitHub (app dos amigos detecta sozinho) ---
if defined LINK (
  where git >nul 2>nul
  if not errorlevel 1 (
    if exist ".git" (
      > link-atual.txt echo !LINK!
      rem Commit SO do link (item 35): arquivo staged alheio nao
      rem entra neste commit nem vai pro repo publico junto.
      git add -- link-atual.txt >nul 2>nul
      git commit --only -m "link atual do servidor" -- link-atual.txt >nul 2>nul
      git push origin HEAD >nul 2>nul
      if errorlevel 1 (
        echo [AVISO] Nao consegui publicar o link no GitHub - os amigos
        echo         com o app vao precisar colar o link na mao desta vez.
      ) else (
        echo Link publicado: quem tem o app conecta sozinho ao abrir.
      )
    )
  )
)

echo ==================================================
echo Deixe esta janela ABERTA. Encerrar tudo: Ctrl+C ou fechar a janela.
echo.

start "" "http://localhost:%PORTA%"

rem --- supervisiona: servidor morreu = encerra o tunel junto ---
set "TUNEL_AVISADO=0"
:supervisiona
tasklist /FI "PID eq %SERVIDOR_PID%" 2>nul | findstr /C:"%SERVIDOR_PID%" >nul
if errorlevel 1 goto servidor_caiu
if defined TUNEL_PID (
  tasklist /FI "PID eq !TUNEL_PID!" 2>nul | findstr /C:"!TUNEL_PID!" >nul
  if errorlevel 1 (
    if "!TUNEL_AVISADO!"=="0" (
      set "TUNEL_AVISADO=1"
      echo [AVISO] O tunel caiu - o link parou, mas o servidor local
      echo         continua em http://localhost:%PORTA%. Ctrl+C encerra.
    )
  )
)
timeout /t 2 /nobreak >nul
goto supervisiona

:servidor_caiu
echo [ERRO] O servidor encerrou. Fechando o tunel tambem.
if defined TUNEL_PID taskkill /PID !TUNEL_PID! /T /F >nul 2>nul
echo FST encerrado. O link parou de funcionar.
pause
exit /b 1
