@echo off
chcp 65001 >nul
title FST - Discord caseiro (modo link HTTPS)
cd /d "%~dp0"
setlocal EnableDelayedExpansion
rem git nunca pede credencial no meio da ligacao (travaria a janela)
set "GIT_TERMINAL_PROMPT=0"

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
  if not defined FST_SENHA (
    echo [ERRO] Nao consegui gerar senha forte ^(PowerShell/RNG indisponivel^).
    echo        Nao vou expor o servidor na internet com senha fraca
    echo        previsivel. Defina uma voce mesmo no seu atalho fora
    echo        do repositorio ^(FST_SENHA^) e clique de novo.
    pause
    exit /b 1
  )
  set "SENHA_GERADA=1"
)

rem Senha de dono: opcional, nunca gerada sozinha.
if not defined FST_DONO_SENHA (
  echo Senha de DONO ^(poderes de moderacao^): nao definida - opcional.
  rem Etapa D (57): leitura OCULTA via PowerShell SecureString -
  rem a senha de dono nao aparece na tela/print enquanto digita.
  set "DONO_TMP="
  for /f "delims=" %%S in ('powershell -NoProfile -Command "$s=Read-Host 'Quer definir senha de dono agora? Digite (oculto) e Enter (ou so Enter para pular)' -AsSecureString; [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($s))"') do set "DONO_TMP=%%S"
  if defined DONO_TMP (
    set "FST_DONO_SENHA=!DONO_TMP!"
    set "DONO_TMP="
    echo Senha de dono definida para esta ligacao ^(nao mande para os amigos^).
  ) else (
    echo Sem dono nesta ligacao. Para fixar, defina FST_DONO_SENHA
    echo no seu atalho FORA do repositorio ^(nunca commite a senha^).
  )
  echo.
)

echo Compilando o servidor ^(na primeira vez demora alguns minutos^)...
cargo build --release --locked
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

rem Link velho nao vale nesta ligacao (56): limpa o arquivo local ja
rem (o servidor nao libera host antigo - item 7); o publicado e
rem trocado quando o tunel sobe ou limpo se ele falhar.
type nul > link-atual.txt

rem --- sobe o servidor (mesma janela: fechar encerra tudo) ---
echo Subindo o servidor...
set "SERVIDOR_PID="
rem Sobe com o start nativo do cmd (sem PowerShell Start-Process, que
rem travava nesta maquina) e a saida vai para arquivos de log.
start "FST servidor" /min /b target\release\fst.exe > ferramentas\servidor.log 2> ferramentas\servidor-erro.log
echo Servidor iniciando, aguardando responder...

rem Espera o servidor responder no /api/health (ate ~60s) e so
rem entao anuncia "no ar" (64). O PID e o DONO DA PORTA cujo
rem executavel e exatamente o nosso fst.exe (56) - nunca "primeiro
rem processo chamado fst", que podia ser outro e ser morto no lugar.
set "SERVIDOR_OK=0"
for /L %%i in (1,1,30) do (
  if "!SERVIDOR_OK!"=="0" (
    curl -fs --max-time 2 -o nul "http://127.0.0.1:%PORTA%/api/health" && set "SERVIDOR_OK=1"
    if "!SERVIDOR_OK!"=="0" timeout /t 1 /nobreak >nul
  )
)
set "SERVIDOR_PID="
for /f "delims=" %%P in ('powershell -NoProfile -Command "$exe=(Resolve-Path 'target\release\fst.exe').Path; $c=Get-NetTCPConnection -LocalPort %PORTA% -State Listen -ErrorAction SilentlyContinue | Select-Object -First 1; if ($c) { $proc=Get-Process -Id $c.OwningProcess -ErrorAction SilentlyContinue; if ($proc -and $proc.Path -eq $exe) { $proc.Id } }"') do set "SERVIDOR_PID=%%P"
if "!SERVIDOR_OK!"=="0" (
  echo [ERRO] O servidor nao respondeu em 127.0.0.1:%PORTA% ^(porta ocupada?^).
  echo Ultimas linhas do erro dele ^(ferramentas\servidor-erro.log^):
  powershell -NoProfile -Command "Get-Content 'ferramentas\servidor-erro.log' -Tail 15 -ErrorAction SilentlyContinue"
  if defined SERVIDOR_PID taskkill /PID !SERVIDOR_PID! /T /F >nul 2>nul
  pause
  exit /b 1
)
if not defined SERVIDOR_PID (
  echo [ERRO] Algo responde na porta %PORTA%, mas nao e o nosso
  echo        target\release\fst.exe. Nao vou matar processo alheio;
  echo        feche o outro programa ou use set FST_PORT=3001 antes.
  pause
  exit /b 1
)
echo Servidor no ar em http://localhost:%PORTA% ^(para voce, PID !SERVIDOR_PID!, confirmado^).

rem --- sobe o tunel HTTPS ---
set "LINK="
set "TUNEL_PID="
if "!TUNEL_OK!"=="1" (
  if exist "ferramentas\cloudflared.log" del "ferramentas\cloudflared.log"
  if exist "ferramentas\cloudflared-erro.log" del "ferramentas\cloudflared-erro.log"
  start "FST tunel" /min /b ferramentas\cloudflared.exe tunnel --url http://127.0.0.1:%PORTA% --no-autoupdate > ferramentas\cloudflared.log 2> ferramentas\cloudflared-erro.log
  timeout /t 1 /nobreak >nul
  rem PID do tunel: executavel exato + linha de comando desta porta,
  rem o mais novo (56) - nunca o primeiro cloudflared qualquer.
  for /f "delims=" %%P in ('powershell -NoProfile -Command "$exe=(Resolve-Path 'ferramentas\cloudflared.exe').Path; Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'cloudflared.exe' -and $_.ExecutablePath -eq $exe -and $_.CommandLine -like '*tunnel --url http://127.0.0.1:%PORTA%*' } | Sort-Object CreationDate -Descending | Select-Object -First 1 -ExpandProperty ProcessId"') do set "TUNEL_PID=%%P"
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
rem --- publica o link atual (ou limpa o velho) com guardas (56) ---
rem O arquivo local e sempre gravado: o servidor libera o host EXATO
rem dele (item 7). Publicar exige branch main, nenhum commit local
rem alheio na frente do origin/main (push nao leva commit anterior
rem junto), commit SO do link-atual.txt e push HEAD:main.
if defined LINK (
  > link-atual.txt echo !LINK!
  rem Confirma o link por fora antes de anunciar (64)
  set "LINK_OK=0"
  for /L %%i in (1,1,15) do (
    if "!LINK_OK!"=="0" (
      curl -fs --max-time 3 -o nul "!LINK!/api/health" && set "LINK_OK=1"
      if "!LINK_OK!"=="0" timeout /t 1 /nobreak >nul
    )
  )
  if "!LINK_OK!"=="0" echo [AVISO] Link gerado, mas ainda nao confirmou por fora; pode ser propagacao do tunel.
  call :publica_link
) else (
  type nul > link-atual.txt
  call :publica_link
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
      type nul > link-atual.txt
      call :publica_link
    )
  )
)
timeout /t 2 /nobreak >nul
goto supervisiona

:servidor_caiu
echo [ERRO] O servidor encerrou. Fechando o tunel tambem.
rem So mata o tunel se o PID ainda for o nosso cloudflared (56:
rem PID reutilizado por outro programa nunca e morto)
if defined TUNEL_PID (
  powershell -NoProfile -Command "$exe=(Resolve-Path 'ferramentas\cloudflared.exe').Path; $p=Get-Process -Id !TUNEL_PID! -ErrorAction SilentlyContinue; if ($p -and $p.Path -eq $exe) { exit 0 } else { exit 1 }"
  if not errorlevel 1 taskkill /PID !TUNEL_PID! /T /F >nul 2>nul
)
type nul > link-atual.txt
call :publica_link
echo FST encerrado. O link parou de funcionar.
pause
exit /b 1

rem --- sub-rotina: publica link-atual.txt com guardas (56) ---
:publica_link
where git >nul 2>nul
if errorlevel 1 goto :eof
if not exist ".git" goto :eof
set "BRANCH_ATUAL="
for /f "delims=" %%B in ('git rev-parse --abbrev-ref HEAD 2^>nul') do set "BRANCH_ATUAL=%%B"
if not "!BRANCH_ATUAL!"=="main" (
  echo [AVISO] Branch atual e "!BRANCH_ATUAL!" ^(nao main^): link gravado local, nao publicado.
  goto :eof
)
git fetch -q origin main >nul 2>nul
if errorlevel 1 (
  echo [AVISO] Sem contato com o GitHub: link gravado local, nao publicado.
  goto :eof
)
set "NA_FRENTE="
for /f "delims=" %%N in ('git rev-list --count origin/main..HEAD 2^>nul') do set "NA_FRENTE=%%N"
if not "!NA_FRENTE!"=="0" (
  echo [AVISO] Ha !NA_FRENTE! commit^(s^) local^(is^) nao publicado^(s^): NAO vou
  echo         dar push ^(levaria commit alheio junto^). Publique voce
  echo         ou passe o link na mao desta vez.
  goto :eof
)
git add -- link-atual.txt >nul 2>nul
git diff --cached --quiet -- link-atual.txt
if not errorlevel 1 goto :eof
git commit --only -q -m "link atual do servidor" -- link-atual.txt >nul 2>nul
if errorlevel 1 (
  echo [AVISO] Nao consegui commitar o link; amigos colam o link na mao.
  goto :eof
)
set "ARQUIVOS_COMMIT="
for /f "delims=" %%A in ('git diff-tree --no-commit-id --name-only -r HEAD') do set "ARQUIVOS_COMMIT=!ARQUIVOS_COMMIT! %%A"
if not "!ARQUIVOS_COMMIT!"==" link-atual.txt" (
  echo [AVISO] Commit do link veio com arquivo a mais^(!ARQUIVOS_COMMIT!^): nao publicado.
  goto :eof
)
git push -q origin HEAD:main >nul 2>nul
if errorlevel 1 (
  echo [AVISO] Nao consegui publicar o link no GitHub - os amigos
  echo         com o app vao precisar colar o link na mao desta vez.
) else (
  echo Link publicado/limpo no GitHub: quem tem o app detecta sozinho.
)
goto :eof
