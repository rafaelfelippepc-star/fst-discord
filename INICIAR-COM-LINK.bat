@echo off
chcp 65001 >nul
title FST - Discord caseiro (modo link HTTPS)
cd /d "%~dp0"
setlocal EnableDelayedExpansion
rem git nunca pede credencial no meio da ligacao (travaria a janela)
set "GIT_TERMINAL_PROMPT=0"
rem Rede travada nao pendura fetch/push do link p/ sempre (30)
set "GIT_HTTP_LOW_SPEED_LIMIT=1"
set "GIT_HTTP_LOW_SPEED_TIME=20"
rem Ambiente Git herdado neutralizado (item 22): GIT_DIR e cia.
rem apontavam git/publicar p/ outro repo; GIT_PROXY_COMMAND e
rem GIT_SSH_COMMAND executam programa herdado; autor/committer
rem do ambiente furavam a identidade da config. Tudo fora aqui
rem (identidade legitima vem da config do git).
for %%V in (GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_COMMON_DIR GIT_NAMESPACE GIT_PREFIX GIT_CEILING_DIRECTORIES GIT_DISCOVERY_ACROSS_FILESYSTEM GIT_CONFIG GIT_CONFIG_GLOBAL GIT_CONFIG_SYSTEM GIT_CONFIG_COUNT GIT_CONFIG_PARAMETERS GIT_PROXY_COMMAND GIT_SSH GIT_SSH_COMMAND GIT_SSH_VARIANT GIT_ASKPASS SSH_ASKPASS GIT_EXTERNAL_DIFF GIT_PAGER PAGER GIT_EDITOR GIT_SEQUENCE_EDITOR GIT_MERGE_AUTOEDIT GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_AUTHOR_DATE GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_COMMITTER_DATE GIT_SSL_NO_VERIFY GIT_SSL_CERT GIT_SSL_KEY GIT_SSL_CAINFO GIT_EXEC_PATH GIT_TEMPLATE_DIR GIT_TRACE GIT_TRACE_PACKET GIT_TRACE_CURL GIT_CURL_VERBOSE) do set "%%V="

rem ============================================================
rem  FST - MODO LINK: servidor + tunel HTTPS em 1 clique
rem  Sobe o FST e um tunel HTTPS da Cloudflare (cloudflared,
rem  quick tunnel, sem conta) e mostra o link https + senha
rem  prontos para mandar aos amigos. Ctrl+C ou fechar esta
rem  janela encerra servidor e tunel juntos (mesma janela).
rem  Senha: neste modo ela e EXIGIDA. Se FST_SENHA nao estiver
rem  definida, uma senha forte e legivel (6 palavras de uma lista
rem  de 128 + numero de 4 digitos (~55 bits),
rem  sorteados com o RNG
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
rem Diagnostico (pos-2.30.2): se fechar rapido apos o banner, o
rem passo onde parou fica na tela e em
rem ferramentas\ligar-diagnostico.log. O wrapper chama este
rem mesmo arquivo; erro fatal do trecho interno volta p/ ca,
rem mostra o codigo e SEGURA a janela com pause (nunca fecha
rem em silencio). Saida normal longa nao pausa de novo.
if not exist "ferramentas" mkdir "ferramentas"
rem tasklist/taskkill pelo caminho FIXO do Windows (pos-2.34.1
rem item 34): nome solto segue a ordem de busca do cmd (pasta
rem atual primeiro — um tasklist.exe plantado aqui rodaria no
rem lugar do sistema) e %SystemRoot% vem do ambiente, forjavel
rem por quem lancou o .bat. Caminho absoluto conhecido
rem primeiro; SystemRoot so como reserva p/ Windows fora do C:.
set "TASKLIST_EXE=C:\Windows\System32\tasklist.exe"
if not exist "!TASKLIST_EXE!" set "TASKLIST_EXE=%SystemRoot%\System32\tasklist.exe"
set "TASKKILL_EXE=C:\Windows\System32\taskkill.exe"
if not exist "!TASKKILL_EXE!" set "TASKKILL_EXE=%SystemRoot%\System32\taskkill.exe"
rem Teto do diagnostico (item 31): o log so crescia a cada
rem ligacao. Acima de 1 MB gira p/ .1 (um so, sobrescreve).
powershell -NoProfile -Command "try { $f=Get-Item 'ferramentas\ligar-diagnostico.log' -ErrorAction Stop; if ($f.Length -gt 1048576) { Move-Item -LiteralPath $f.FullName -Destination 'ferramentas\ligar-diagnostico.log.1' -Force } } catch { }"
if not defined FST_LIGAR_WRAPPER (
  set "FST_LIGAR_WRAPPER=1"
  set "LIGAR_INICIO=0"
  for /f "delims=" %%T in ('powershell -NoProfile -Command "[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()"') do set "LIGAR_INICIO=%%T"
  echo [%DATE% %TIME%] inicio wrapper>> "ferramentas\ligar-diagnostico.log"
  call "%~f0" %*
  set "LIGAR_COD=!errorlevel!"
  set "LIGAR_FIM=!LIGAR_INICIO!"
  for /f "delims=" %%T in ('powershell -NoProfile -Command "[DateTimeOffset]::UtcNow.ToUnixTimeSeconds()"') do set "LIGAR_FIM=%%T"
  set /a LIGAR_DUR=!LIGAR_FIM!-!LIGAR_INICIO!
  echo [%DATE% %TIME%] fim wrapper codigo=!LIGAR_COD! duracao=!LIGAR_DUR!s>> "ferramentas\ligar-diagnostico.log"
  if !LIGAR_DUR! LSS 0 set "LIGAR_DUR=0"
  if !LIGAR_DUR! LSS 90 (
    echo.
    echo [ERRO] O FST parou logo no comeco ^(codigo !LIGAR_COD!, !LIGAR_DUR!s^).
    echo        O ultimo [passo] acima e onde parou. Log:
    echo        ferramentas\ligar-diagnostico.log
    echo        Mande um print desta janela.
    pause
  )
  exit /b !LIGAR_COD!
)
echo [passo 1/6] conferindo PowerShell, Rust e curl...
echo [%DATE% %TIME%] passo 1 powershell/rust/curl>> "ferramentas\ligar-diagnostico.log"

rem PowerShell ausente (pos-2.29.0 item 29): sem ele, cada
rem checagem via powershell devolvia 9009 e o script lia como
rem "senha curta"/"dono igual"/health nunca ok. Erro honesto ja.
where powershell >nul 2>nul
if errorlevel 1 (
  echo [ERRO] O PowerShell nao foi encontrado neste Windows.
  echo        Ele e necessario p/ senha, tunel e vigia do link.
  pause
  exit /b 1
)
rem Senha definida mas VAZIA/so-espacos (item 8): "if not defined"
rem nao dispara p/ variavel vazia herdada e o servidor recusa a
rem subida. Vazia/so-espacos = nao definida (gera/oferece de novo),
rem igual aos .sh. Senha de verdade nao e aparada nem alterada:
rem so some se for SO espaco/tab. Conferencia no PowerShell pelo
rem ambiente, sem ecoar a senha.
if defined FST_SENHA (
  powershell -NoProfile -Command "if ($env:FST_SENHA.Trim().Length -eq 0) { exit 1 } else { exit 0 }"
  if errorlevel 1 (
    echo [AVISO] FST_SENHA estava definida mas vazia/so-espacos; ignorando ^(vale como nao definida^).
    set FST_SENHA=
  )
)
if defined FST_DONO_SENHA (
  powershell -NoProfile -Command "if ($env:FST_DONO_SENHA.Trim().Length -eq 0) { exit 1 } else { exit 0 }"
  if errorlevel 1 (
    echo [AVISO] FST_DONO_SENHA estava definida mas vazia/so-espacos; ignorando ^(vale como nao definida^).
    set FST_DONO_SENHA=
  )
)
if defined FST_PORT (
  powershell -NoProfile -Command "if ($env:FST_PORT.Trim().Length -eq 0) { exit 1 } else { exit 0 }"
  if errorlevel 1 (
    echo [AVISO] FST_PORT estava definida mas vazia/so-espacos; ignorando ^(vale 3000^).
    set "FST_PORT="
  )
)
rem CARGO_TARGET_DIR herdado (item 16): compilava p/ outra pasta
rem e o script executava o fst.exe VELHO de target\release.
if defined CARGO_TARGET_DIR echo [AVISO] CARGO_TARGET_DIR do ambiente ignorado ^(build e execucao sempre em target\release daqui^).
set "CARGO_TARGET_DIR="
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
rem curl e quem confirma servidor/link (item 40): sem ele a
rem subida anunciava no escuro ou falhava sem explicar.
where curl >nul 2>nul
if errorlevel 1 (
  echo [ERRO] O curl nao foi encontrado ^(vem no Windows 10/11^).
  echo        Atualize o Windows ou instale o curl e clique de novo.
  pause
  exit /b 1
)

echo [passo 2/6] conferindo a porta...
echo [%DATE% %TIME%] passo 2 porta>> "ferramentas\ligar-diagnostico.log"
if not defined FST_PORT set "FST_PORT=3000"
rem Porta validada (47): so numero 1-65535, senao netstat/curl/
rem cloudflared receberiam texto qualquer.
echo !FST_PORT!| findstr /R "^[0-9][0-9]*$" >nul
if errorlevel 1 (
  echo [ERRO] FST_PORT invalida: "!FST_PORT!" ^(use um numero, ex.: 3000^).
  pause
  exit /b 1
)
rem Porta sem octal/overflow: tira zeros a esquerda (03000 = 3000,
rem 08 nao quebra) e recusa mais de 5 digitos ANTES do set /a
rem (numero gigante transbordava o 32 bits e podia cair na faixa).
set "PORTA_TMP=!FST_PORT!"
:porta_zeros
if "!PORTA_TMP:~0,1!"=="0" if not "!PORTA_TMP:~1!"=="" ( set "PORTA_TMP=!PORTA_TMP:~1!" & goto porta_zeros )
if not "!PORTA_TMP:~5!"=="" ( echo [ERRO] FST_PORT fora da faixa 1-65535. & pause & exit /b 1 )
set /a PORTA_NUM=!PORTA_TMP! 2>nul
if !PORTA_NUM! LSS 1 ( echo [ERRO] FST_PORT fora da faixa 1-65535. & pause & exit /b 1 )
if !PORTA_NUM! GTR 65535 ( echo [ERRO] FST_PORT fora da faixa 1-65535. & pause & exit /b 1 )
set "FST_PORT=!PORTA_NUM!"
rem Modo link: servidor SO em loopback (2.9.3, item 31) - a LAN nao
rem alcanca por HTTP puro contornando o tunel HTTPS.
set "FST_BIND=127.0.0.1"
set "FST_LAN="
rem Trust proxy herdado do ambiente NUNCA vale aqui (26): com ele,
rem cliente do tunel forja X-Forwarded-For e fura rate-limit/IP.
if defined FST_TRUST_PROXY echo [AVISO] FST_TRUST_PROXY do ambiente ignorado neste modo (so vale no kit nuvem atras do Caddy).
set "FST_TRUST_PROXY="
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

rem Trava de instancia (item 7): segunda ligacao na mesma porta
rem avisa e sai com pause, sem tocar servidor/link da primeira.
call :pega_trava_ligacao %PORTA%
if not defined TRAVA_OK (
  if defined TRAVA_ERRO (
    echo [ERRO] Nao consegui criar a trava de ligacao em ferramentas\.
    echo        Sem trava, duas ligacoes na mesma porta se
    echo        atropelam: nao subo. Confira permissao/disco.
  ) else (
    echo [ERRO] Ja tem uma ligacao do FST na porta %PORTA% ^(outra
    echo        janela aberta, compilando ou no ar^). Nao vou tocar
    echo        no servidor nem no link dela. Feche a outra ligacao
    echo        ou defina outra porta antes: set FST_PORT=3001
    echo        Se nao tem FST aberto, aguarde alguns segundos e
    echo        tente de novo; se insistir, apague a pasta
    echo        ferramentas\fst-ligacao-%PORTA%.lock e clique de novo.
  )
  pause
  exit /b 1
)

rem Link da ligacao anterior + vigia de SUBIDA (pos-2.29.0
rem item 18): antes o vigia so subia depois de publicar o link;
rem fechar a janela durante senha/compilacao/download/health/
rem tunel deixava servidor/tunel orfaos e o link anterior (ou o
rem novo ja publicado) apontando p/ nada. O vigia de subida
rem observa pai/heartbeat desde ja e limpa tudo se a janela
rem fechar; o vigia principal assume no fim e este e encerrado.
echo [passo 3/6] preparando vigia de subida...
echo [%DATE% %TIME%] passo 3 vigia subida>> "ferramentas\ligar-diagnostico.log"
set "LINK_ANTERIOR="
if exist link-atual.txt for /f "delims=" %%L in (link-atual.txt) do set "LINK_ANTERIOR=%%L"
rem Link anterior so vale no formato de tunel conhecido (item
rem 27): arquivo editado/adulterado com aspas quebrava a linha
rem do vigia de subida (-LinkEsperado "!LINK_ANTERIOR!" dentro
rem do for /f) e o vigia nao subia sem erro visivel. Fora do
rem formato = descartado com aviso, nunca interpolado cru.
if defined LINK_ANTERIOR (
  powershell -NoProfile -Command "if ($env:LINK_ANTERIOR -match '^https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com$' -or $env:LINK_ANTERIOR -match '^https://[a-z0-9-]+\.(ngrok-free\.app|ngrok\.app|ngrok\.io)$') { exit 0 } else { exit 1 }"
  if errorlevel 1 (
    echo [AVISO] link-atual.txt nao tinha um link de tunel valido; ignorando o link anterior.
    set "LINK_ANTERIOR="
  )
)
type nul > link-atual.txt
if not exist "ferramentas" mkdir "ferramentas"
rem Sufixo de log sem colisao (item 29): GUID curto no lugar de
rem !RANDOM!-!RANDOM! (30 bits colidiam entre ligacoes).
set "LOG_SUFIXO="
for /f "delims=" %%G in ('powershell -NoProfile -Command "[Guid]::NewGuid().ToString('N').Substring(0,12)"') do set "LOG_SUFIXO=%%G"
if not defined LOG_SUFIXO set "LOG_SUFIXO=!RANDOM!-!RANDOM!-!RANDOM!"
set "PAI_PID="
set "PAI_CRIADO="
rem PAI_PID e o cmd que roda este .bat (pai do powershell da
rem captura), NAO o avo (explorer/terminal, item 4): fechar a
rem janela mata o cmd na hora e o vigia limpa em segundos;
rem com o avo, ele seguia vivo e a limpeza esperava o limiar
rem de heartbeat (ate ~30 min na subida). Cmd /k que fica
rem aberto apos o .bat e coberto pelo heartbeat+filho do vigia.
rem Captura SEM CIM/WMI (2.40.15): a consulta antiga
rem travam por minutos quando o servico WMI engasga, e o for /f
rem espera sem timeout - ligacao presa no passo 3/6 em 28/12.
rem Toolhelp32 (kernel32) le pai/filho direto, sem servico.
for /f "tokens=1,2 delims=;" %%P in ('powershell -NoProfile -Command "Add-Type -TypeDefinition 'using System;using System.Runtime.InteropServices;public static class FstPai{[DllImport(\"kernel32.dll\")]static extern IntPtr CreateToolhelp32Snapshot(uint f,uint p);[DllImport(\"kernel32.dll\")]static extern bool Process32First(IntPtr s,ref E e);[DllImport(\"kernel32.dll\")]static extern bool Process32Next(IntPtr s,ref E e);[DllImport(\"kernel32.dll\")]static extern bool CloseHandle(IntPtr h);[StructLayout(LayoutKind.Sequential,CharSet=CharSet.Unicode)]public struct E{public uint dwSize;public uint cntUsage;public uint th32ProcessID;public IntPtr th32DefaultHeapID;public uint th32ModuleID;public uint cntThreads;public uint th32ParentProcessID;public int pcPriClassBase;public uint dwFlags;[MarshalAs(UnmanagedType.ByValTStr,SizeConst=260)]public string szExeFile;}public static uint Pai(uint pid){IntPtr s=CreateToolhelp32Snapshot(2,0);if(s==new IntPtr(-1))return 0;try{E e=new E();e.dwSize=(uint)Marshal.SizeOf(e);if(Process32First(s,ref e)){do{if(e.th32ProcessID==pid)return e.th32ParentProcessID;}while(Process32Next(s,ref e));}return 0;}finally{CloseHandle(s);}}}'; $pai=[FstPai]::Pai([uint32]$PID); $proc=Get-Process -Id $pai -ErrorAction SilentlyContinue; if ($proc) { $ticks=''; try { $ticks=$proc.StartTime.Ticks } catch { }; \"$pai;$ticks\" }"') do ( set "PAI_PID=%%P" & set "PAI_CRIADO=%%Q" )
set "HEARTBEAT=ferramentas\fst-vigia-heartbeat-!LOG_SUFIXO!.txt"
rem Token desta ligacao (pos-2.34.1 item 6): o sufixo GUID vira
rem o token gravado no marcador da porta ANTES do vigia subir.
rem Vigia orfao da ligacao anterior (saida de erro + relancar
rem na hora) ve o token trocado e nao mata o servidor/tunel
rem novos por executavel+porta nem limpa o link novo.
echo !LOG_SUFIXO!> "ferramentas\ligacao-atual-%PORTA%.txt"
rem Marcador conferido relendo (pos-2.35.0 item 27): se a
rem gravacao falhar (pasta somente-leitura, arquivo travado),
rem o marcador fica com o token da ligacao ANTERIOR e os
rem papeis invertem — o vigia NOVO se comporta como orfao
rem (nao mata servidor/tunel nem limpa o link ao fechar) e o
rem vigia antigo continua se achando dono. Seguir com aviso
rem era subir sem limpeza garantida: sem marcador gravado e
rem relido igual ao token, nao subo nada (fail-closed, antes
rem do vigia/servidor/tunel; a trava e liberada).
set "MARCADOR_LIDO="
if exist "ferramentas\ligacao-atual-%PORTA%.txt" for /f "delims=" %%M in (ferramentas\ligacao-atual-%PORTA%.txt) do set "MARCADOR_LIDO=%%M"
if not "!MARCADOR_LIDO!"=="!LOG_SUFIXO!" (
  echo [ERRO] Nao consegui gravar o marcador da ligacao em ferramentas\ligacao-atual-%PORTA%.txt
  echo        Sem ele o vigia nao sabe que esta ligacao e a atual e fechar a janela
  echo        nao limparia servidor/tunel/link. Confira permissao/disco da pasta
  echo        ferramentas e clique de novo. Nada foi subido.
  call :libera_trava_ligacao
  pause
  exit /b 1
)
set "MARCADOR_LIDO="
echo vivo !PAI_PID! !LOG_SUFIXO!> "!HEARTBEAT!"
if errorlevel 1 echo [AVISO] Nao consegui gravar o heartbeat do vigia em !HEARTBEAT! ^(disco/permissao^); fechar a janela pode nao limpar o link.
rem PID do pai SANEADO (2.40.14): em 28/12 o -PaiPid chegou
rem sem valor utilizavel e o PowerShell recusou o parametro
rem inteiro ("Falta um argumento para o parametro PaiPid"),
rem matando o vigia nas duas tentativas. So digitos entram;
rem captura vazia/suja vira 0 e o vigia sobe degradado pelo
rem heartbeat, nunca morto na largada. Valor no log p/ prova.
set "PAI_PID_ARG=0"
if defined PAI_PID (
  powershell -NoProfile -Command "$n=0; if ([int]::TryParse($env:PAI_PID, [ref]$n) -and $n -gt 0) { exit 0 } else { exit 1 }"
  if not errorlevel 1 set "PAI_PID_ARG=!PAI_PID!"
)
echo [%DATE% %TIME%] vigia subida paiPidArg=!PAI_PID_ARG!>> "ferramentas\ligar-diagnostico.log"
set "VIGIA_SUBIDA_PID="
rem Lancamento do vigia (2.31.1): o .bat chama o PUBLICAR-LINK.ps1
rem direto com -IniciarVigia e ele se relanca escondido e imprime
rem o PID. Antes era Start-Process -ArgumentList com aspas
rem escapadas dentro de -Command dentro de for /f: o vigia
rem nao subia (argumento chegava com aspas literais / -File nao
rem achava o script) e o erro ficava escondido na janela oculta.
for /f "delims=" %%P in ('powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-LINK.ps1" -Modo vigia -IniciarVigia -Subida -PaiPid "!PAI_PID_ARG!" -PaiCriado "!PAI_CRIADO!" -LinkEsperado "!LINK_ANTERIOR!" -Heartbeat "%~dp0!HEARTBEAT!" -Log "%~dp0ferramentas\vigia-!LOG_SUFIXO!.log" -TokenLigacao "!LOG_SUFIXO!" -MarcadorLigacao "%~dp0ferramentas\ligacao-atual-%PORTA%.txt" -Porta "%PORTA%" 2^>^>"ferramentas\vigia-lancar-!LOG_SUFIXO!.log"') do set "VIGIA_SUBIDA_PID=%%P"
if defined VIGIA_SUBIDA_PID for /f "delims=" %%C in ('powershell -NoProfile -Command "try { (Get-Process -Id !VIGIA_SUBIDA_PID! -ErrorAction Stop).StartTime.Ticks } catch { }"') do set "VIGIA_SUBIDA_CRIADO=%%C"

rem Senha do servidor: exigida neste modo; gera uma forte e legivel se nao
rem houver: 6 palavras de uma lista de 128 + numero de 4 digitos
rem (128^6 x 9000 = ~55 bits de entropia), sorteados com o RNG
rem criptografico do .NET (RandomNumberGenerator), nao com Get-Random.
echo vivo !PAI_PID! !LOG_SUFIXO!> "!HEARTBEAT!"
echo [passo 4/6] conferindo as senhas...
echo [%DATE% %TIME%] passo 4 senhas>> "ferramentas\ligar-diagnostico.log"
set "SENHA_GERADA=0"
if not defined FST_SENHA (
  for /f "delims=" %%S in ('powershell -NoProfile -Command "$p=@('gato','lobo','raposa','coruja','tigre','panda','falcao','urso','cervo','lontra','zebra','girafa','macaco','coelho','tartaruga','pinguim','baleia','golfinho','polvo','caranguejo','borboleta','abelha','formiga','aranha','cavalo','vaca','porco','galinha','pato','cisne','aguia','corvo','rio','mar','lago','cachoeira','montanha','vale','floresta','deserto','praia','ilha','vulcao','geleira','nuvem','chuva','vento','trovao','relampago','estrela','lua','sol','cometa','planeta','galaxia','aurora','pedra','cristal','diamante','rubi','esmeralda','safira','perola','ouro','prata','cobre','ferro','madeira','bambu','palha','algodao','linho','cafe','cacau','canela','baunilha','limao','laranja','morango','banana','manga','abacaxi','uva','pera','maca','pessego','ameixa','kiwi','mel','acucar','sal','pimenta','alho','cebola','tomate','cenoura','barco','trem','aviao','bicicleta','foguete','balao','ponte','farol','castelo','cabana','torre','jardim','parque','praca','rua','avenida','livro','mapa','chave','sino','tambor','violao','piano','flauta','danca','festa','jogo','sonho','viagem','tesouro','magia','arco'); $rng=[Security.Cryptography.RandomNumberGenerator]::Create(); $w=1..6 | ForEach-Object { $b=New-Object byte[] 2; $rng.GetBytes($b); $p[[BitConverter]::ToUInt16($b,0) %% $p.Count] }; do { $b=New-Object byte[] 4; $rng.GetBytes($b); $n=[BitConverter]::ToUInt32($b,0) } while ($n -ge 4294950000); '{0}-{1}' -f ($w -join '-'),(1000 + ($n %% 9000))"') do set "FST_SENHA=%%S"
  if not defined FST_SENHA (
    echo [ERRO] Nao consegui gerar senha forte ^(PowerShell/RNG indisponivel^).
    echo        Nao vou expor o servidor na internet com senha fraca
    echo        previsivel. Defina uma voce mesmo no seu atalho fora
    echo        do repositorio ^(FST_SENHA^) e clique de novo.
    call :libera_trava_ligacao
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
  rem Prefixo OK: + delims= (SO delims, por ultimo): senha comecando
  rem com ; ou espaco nao some na captura do for /f (47) e nada
  rem trunca no meio ("delims= eol=" cortava no 1o espaco/e/o/l/=,
  rem auditoria pos-2.21.2 grave); digitou-mas-perdeu vira erro,
  rem nunca "segue sem dono" em silencio.
  rem Captura em sub-rotina SEM delayed expansion (item 8): senha
  rem de dono com !...! truncava na substituicao do %%S com ela
  rem ligada. Ver :ler_senha_dono no fim do arquivo.
  call :ler_senha_dono
  if not defined DONO_TMP (
    echo [ERRO] Nao consegui ler a senha de dono ^(PowerShell indisponivel^).
    echo        Nao vou seguir sem dono em silencio: defina
    echo        FST_DONO_SENHA no seu atalho ou rode de novo.
    call :libera_trava_ligacao
    pause
    exit /b 1
  )
  set "DONO_TMP=!DONO_TMP:~3!"
  rem So-espacos digitado = vazio (item 26): passava daqui e o
  rem servidor recusava a subida DEPOIS de compilar. Senha com
  rem espacos internos/de borda e de verdade nao e aparada.
  if defined DONO_TMP (
    powershell -NoProfile -Command "if ($env:DONO_TMP.Trim().Length -eq 0) { exit 1 } else { exit 0 }"
    if errorlevel 1 (
      echo [AVISO] Senha de dono so tinha espacos; vale como sem dono.
      set "DONO_TMP="
    )
  )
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

rem Senha de dono igual a do servidor e barrada (14): quem tem a
rem dos amigos viraria dono. Comparacao no PowerShell, sem ecoar.
if defined FST_DONO_SENHA (
  powershell -NoProfile -Command "if ($env:FST_DONO_SENHA -ceq $env:FST_SENHA) { exit 1 } else { exit 0 }"
  if errorlevel 1 (
    echo [ERRO] A senha de dono nao pode ser igual a senha do servidor.
    echo        Escolha uma senha de dono diferente e clique de novo.
    call :libera_trava_ligacao
    pause
    exit /b 1
  )
)

rem Senha fraca definida na mao (30): o link e publico na internet;
rem avisa sem ecoar a senha e sem bloquear (a escolha e do dono).
powershell -NoProfile -Command "if ($env:FST_SENHA.Length -lt 12) { exit 1 }"
if errorlevel 1 echo [AVISO] A senha do servidor tem menos de 12 caracteres e o link fica publico na internet. Considere uma senha longa ^(ou apague FST_SENHA p/ gerar uma forte a cada ligacao^).
if defined FST_DONO_SENHA (
  powershell -NoProfile -Command "if ($env:FST_DONO_SENHA.Length -lt 12) { exit 1 }"
  if errorlevel 1 echo [AVISO] A senha de DONO tem menos de 12 caracteres ^(poderes de moderacao^). Considere uma senha longa e diferente da do servidor.
)

echo vivo !PAI_PID! !LOG_SUFIXO!> "!HEARTBEAT!"
echo [passo 5/6] compilando...
echo [%DATE% %TIME%] passo 5 compilando>> "ferramentas\ligar-diagnostico.log"
echo Compilando o servidor ^(na primeira vez demora alguns minutos^)...
rem Cargo SEM as senhas no ambiente (item 13): build script/
rem proc-macro de dependencia herdava FST_SENHA/FST_DONO_SENHA.
rem Sub-rotina com setlocal apaga so p/ o filho; o servidor
rem continua recebendo as senhas deste ambiente.
call :cargo_sem_senha
if errorlevel 1 (
  echo [ERRO] A compilacao falhou. Veja as mensagens acima.
  call :libera_trava_ligacao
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
rem Arquitetura (30): o asset fixado e windows-amd64. Em ARM64/x86
rem ele nao roda; servidor local sobe sem tunel, com aviso claro.
set "TUNEL_ARQ_OK=1"
if /i not "%PROCESSOR_ARCHITECTURE%"=="AMD64" if /i not "%PROCESSOR_ARCHITEW6432%"=="AMD64" set "TUNEL_ARQ_OK=0"
set "CF_VERSAO=2026.12.2"
set "CF_SHA256=6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264"
if not exist "ferramentas" mkdir "ferramentas"
rem Teto dos logs (item 25): cada ligacao cria logs/heartbeat com
rem sufixo unico e nada apagava — ferramentas\ crescia p/ sempre.
rem Velho (>7 dias) ou grande e nao-recente (>5 MB e >1 dia) sai;
rem log de ligacao concorrente viva e recente e fica (arquivo
rem aberto nem apaga no Windows, o SilentlyContinue cobre).
powershell -NoProfile -Command "Get-ChildItem 'ferramentas' -File -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^(cloudflared|servidor|vigia|fst-vigia-heartbeat)-.*\.(log|txt)$' -and ($_.LastWriteTime -lt (Get-Date).AddDays(-7) -or ($_.Length -gt 5MB -and $_.LastWriteTime -lt (Get-Date).AddDays(-1))) } | Remove-Item -Force -ErrorAction SilentlyContinue"
set "TUNEL_OK=1"
if "!TUNEL_ARQ_OK!"=="0" (
  echo [AVISO] Windows %PROCESSOR_ARCHITECTURE%: cloudflared fixado e amd64,
  echo         entao o tunel nao abre neste PC. Servidor LOCAL sobe mesmo assim.
  set "TUNEL_OK=0"
)
rem Tunel orfao de ligacao anterior (mesmo exe) encerrado ANTES de
rem baixar/mover o binario (6/30): move por cima de exe em uso
rem falhava e o hash final barrava o tunel sem explicar.
rem So o tunel DESTA porta (item 15): o padrao generico matava o
rem tunel de outra ligacao concorrente em outra porta.
if exist "ferramentas\cloudflared.exe" powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('ferramentas\cloudflared.exe'); Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'cloudflared.exe' -and $_.ExecutablePath -eq $exe -and $_.CommandLine -like '*tunnel --url http://127.0.0.1:%PORTA% *' } | ForEach-Object { $pr=Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue; if ($pr) { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue } }"
set "CF_HASH_ATUAL="
if exist "ferramentas\cloudflared.exe" (
  for /f "delims=" %%H in ('powershell -NoProfile -Command "(Get-FileHash 'ferramentas\cloudflared.exe' -Algorithm SHA256).Hash.ToLower()"') do set "CF_HASH_ATUAL=%%H"
)
if "!TUNEL_OK!"=="0" (
  rem sem tunel neste PC (arquitetura): nao baixa nem confere
) else if "!CF_HASH_ATUAL!"=="!CF_SHA256!" (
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
  powershell -NoProfile -Command "try { Invoke-WebRequest -Uri $env:CF_URL -OutFile 'ferramentas\cloudflared.exe.tmp' -UseBasicParsing -TimeoutSec 120 } catch { exit 1 }"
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
    if errorlevel 1 (
      set "TUNEL_OK=0"
      echo [ERRO] Baixei e conferi o cloudflared, mas nao consegui
      echo        gravar em ferramentas\cloudflared.exe ^(em uso/disco^).
    ) else (
      echo cloudflared !CF_VERSAO! baixado e conferido ^(SHA-256 ok^):
      call :cloudflared_versao_sem_senha
    )
  ) else (
    if exist "ferramentas\cloudflared.exe.tmp" del "ferramentas\cloudflared.exe.tmp"
    echo [AVISO] Sem cloudflared conferido ^(sem internet ou hash nao bateu^).
    echo         O servidor LOCAL vai subir mesmo assim, sem o link.
  )
)

rem LINK_ANTERIOR ja lido e arquivo local ja limpo no inicio
rem (vigia de subida, item 18); o publicado e trocado quando o
rem tunel sobe ou limpo se ele falhar.
echo vivo !PAI_PID! !LOG_SUFIXO!> "!HEARTBEAT!"

rem --- sobe o servidor (mesma janela: fechar encerra tudo) ---
echo Subindo o servidor...
set "SERVIDOR_PID="
set "SERVIDOR_CRIADO="
rem Foto dos fst.exe ja abertos: se a subida falhar, so os NOVOS
rem (desta ligacao) sao encerrados; orfao nosso nao fica (6).
set "FST_PIDS_ANTES= "
for /f "delims=" %%P in ('powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('target\release\fst.exe'); Get-CimInstance Win32_Process -Filter \"Name='fst.exe'\" | Where-Object { $_.ExecutablePath -eq $exe } | ForEach-Object { $_.ProcessId }"') do set "FST_PIDS_ANTES=!FST_PIDS_ANTES!%%P "
rem Sobe com o start nativo do cmd (sem PowerShell Start-Process, que
rem travava nesta maquina) e a saida vai para arquivos de log.
start "FST servidor" /min /b target\release\fst.exe > "ferramentas\servidor-!LOG_SUFIXO!.log" 2> "ferramentas\servidor-erro-!LOG_SUFIXO!.log"
echo Servidor iniciando, aguardando responder...

rem Espera o servidor responder no /api/health (ate ~60s) e so
rem entao anuncia "no ar" (64). O PID e o DONO DA PORTA cujo
rem executavel e exatamente o nosso fst.exe (56) - nunca "primeiro
rem processo chamado fst", que podia ser outro e ser morto no lugar.
set "SERVIDOR_OK=0"
for /L %%i in (1,1,30) do (
  if "!SERVIDOR_OK!"=="0" (
    rem Health EXATO (32): corpo inteiro {"status":"ok"}, nao
    rem substring; --noproxy: loopback nunca pelo proxy herdado.
    set "HEALTH_TMP="
    for /f "delims=" %%H in ('curl -q -fs --noproxy "*" --max-time 2 "http://127.0.0.1:%PORTA%/api/health" 2^>nul') do set "HEALTH_TMP=%%H"
    if defined HEALTH_TMP (
      powershell -NoProfile -Command "$e='{' + [char]34 + 'status' + [char]34 + ':' + [char]34 + 'ok' + [char]34 + '}'; if ($env:HEALTH_TMP.Trim() -ceq $e) { exit 0 } else { exit 1 }"
      if not errorlevel 1 set "SERVIDOR_OK=1"
    )
    set "HEALTH_TMP="
    echo vivo !PAI_PID! !LOG_SUFIXO!> "!HEARTBEAT!"
    if "!SERVIDOR_OK!"=="0" timeout /t 1 /nobreak >nul
  )
)
set "SERVIDOR_PID="
rem Itera TODOS os listeners (item 29): o primeiro podia ser
rem IPv6 de outro programa e o nosso ficava sem PID.
for /f "delims=" %%P in ('powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('target\release\fst.exe'); Get-NetTCPConnection -LocalPort %PORTA% -State Listen -ErrorAction SilentlyContinue | ForEach-Object { $proc=Get-Process -Id $_.OwningProcess -ErrorAction SilentlyContinue; if ($proc -and $proc.Path -eq $exe) { $proc.Id } } | Select-Object -First 1"') do set "SERVIDOR_PID=%%P"
if "!SERVIDOR_OK!"=="0" (
  echo [ERRO] O servidor nao respondeu em 127.0.0.1:%PORTA% ^(porta ocupada?^).
  echo Ultimas linhas do erro dele ^(ferramentas\servidor-erro-!LOG_SUFIXO!.log^):
  powershell -NoProfile -Command "Get-Content 'ferramentas\servidor-erro-!LOG_SUFIXO!.log' -Tail 15 -ErrorAction SilentlyContinue"
  if defined SERVIDOR_PID (
    "!TASKKILL_EXE!" /PID !SERVIDOR_PID! /T >nul 2>nul
    timeout /t 2 /nobreak >nul
    "!TASKKILL_EXE!" /PID !SERVIDOR_PID! /T /F >nul 2>nul
  )
  call :mata_fst_novos
  set "LINK="
  set "LINK_ESPERADO=!LINK_ANTERIOR!"
  if defined LINK_ANTERIOR call :publica_link
  call :libera_trava_ligacao
  pause
  exit /b 1
)
if not defined SERVIDOR_PID (
  echo [ERRO] Algo responde na porta %PORTA%, mas nao e o nosso
  echo        target\release\fst.exe. Nao vou matar processo alheio;
  echo        feche o outro programa ou use set FST_PORT=3001 antes.
  rem O nosso, se subiu sem ser o dono da porta, nao fica orfao (6)
  call :mata_fst_novos
  set "LINK="
  set "LINK_ESPERADO=!LINK_ANTERIOR!"
  if defined LINK_ANTERIOR call :publica_link
  call :libera_trava_ligacao
  pause
  exit /b 1
)
for /f "delims=" %%C in ('powershell -NoProfile -Command "try { (Get-Process -Id !SERVIDOR_PID! -ErrorAction Stop).StartTime.Ticks } catch { }"') do set "SERVIDOR_CRIADO=%%C"
echo Servidor no ar em http://localhost:%PORTA% ^(para voce, PID !SERVIDOR_PID!, confirmado^).

rem --- sobe o tunel HTTPS ---
set "LINK="
set "LINK_OK=0"
set "LINK_PUBLICADO=0"
set "LINK_ESPERADO=!LINK_ANTERIOR!"
set "TUNEL_PID="
if "!TUNEL_OK!"=="1" (
  rem Re-hash IMEDIATAMENTE antes de rodar (10): binario trocado
  rem depois da conferencia inicial nao roda.
  set "CF_HASH_FINAL="
  for /f "delims=" %%H in ('powershell -NoProfile -Command "(Get-FileHash 'ferramentas\cloudflared.exe' -Algorithm SHA256).Hash.ToLower()"') do set "CF_HASH_FINAL=%%H"
  if not "!CF_HASH_FINAL!"=="!CF_SHA256!" (
    echo [ERRO] O cloudflared mudou depois da conferencia ^(SHA-256 nao
    echo        confere^): NAO vou rodar o tunel. Apague
    echo        ferramentas\cloudflared.exe e clique de novo p/ baixar
    echo        a versao fixada conferida.
    set "TUNEL_OK=0"
  )
)
if "!TUNEL_OK!"=="1" (
  rem Tunel orfao de ligacao anterior (mesmo exe+porta) e encerrado
  rem antes, p/ o PID novo nao ser confundido com o velho (46).
  powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('ferramentas\cloudflared.exe'); Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'cloudflared.exe' -and $_.ExecutablePath -eq $exe -and $_.CommandLine -like '*tunnel --url http://127.0.0.1:%PORTA% *' } | ForEach-Object { $pr=Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue; if ($pr) { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue } }"
  rem Log unico desta ligacao (item 15): outra ligacao nao
  rem trunca/le o log do tunel alheio.
  rem Tunel SEM as senhas no ambiente (item 13): o cloudflared
  rem nao precisa delas e ficava com as duas a sessao inteira.
  call :sobe_tunel_sem_senha
  rem PID do tunel: executavel exato + linha de comando desta porta,
  rem o mais novo (56) - nunca o primeiro cloudflared qualquer.
  rem Tenta por ate ~10s (6): 1s so as vezes nao achava e o tunel
  rem ficava orfao, fora da supervisao e do vigia.
  for /L %%i in (1,1,10) do (
    if not defined TUNEL_PID (
      for /f "delims=" %%P in ('powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('ferramentas\cloudflared.exe'); Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'cloudflared.exe' -and $_.ExecutablePath -eq $exe -and $_.CommandLine -like '*tunnel --url http://127.0.0.1:%PORTA% *' } | Sort-Object CreationDate -Descending | Select-Object -First 1 -ExpandProperty ProcessId"') do set "TUNEL_PID=%%P"
      if not defined TUNEL_PID timeout /t 1 /nobreak >nul
    )
  )
  set "TUNEL_CRIADO="
  if defined TUNEL_PID for /f "delims=" %%C in ('powershell -NoProfile -Command "try { (Get-Process -Id !TUNEL_PID! -ErrorAction Stop).StartTime.Ticks } catch { }"') do set "TUNEL_CRIADO=%%C"
  echo Abrindo o tunel HTTPS ^(pode levar alguns segundos^)...
  for /L %%i in (1,1,45) do (
    if not defined LINK (
      for /f "delims=" %%U in ('powershell -NoProfile -Command "$m = Select-String -Path 'ferramentas\cloudflared-!LOG_SUFIXO!.log','ferramentas\cloudflared-erro-!LOG_SUFIXO!.log' -Pattern 'https://[a-z]+(-[a-z]+){2,}\.trycloudflare\.com' -ErrorAction SilentlyContinue | Select-Object -First 1; if ($m) { $m.Matches[0].Value }"') do set "LINK=%%U"
      echo vivo !PAI_PID! !LOG_SUFIXO!> "!HEARTBEAT!"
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
  echo   Detalhes do tunel em: ferramentas\cloudflared-erro-!LOG_SUFIXO!.log
)
rem --- publica o link atual (ou limpa o velho) ---
rem O arquivo local e sempre gravado: o servidor libera o host EXATO
rem dele. Publicar e commit isolado sobre o origin/main (item 8):
rem nao exige branch/atraso limpo e nunca leva commit alheio.
if defined LINK (
  rem Confirma o link por fora antes de anunciar (64)
  for /L %%i in (1,1,15) do (
    if "!LINK_OK!"=="0" (
      rem Health EXATO + sem proxy (32): o link nao vaza p/ proxy
      rem do ambiente nem confirma por corpo parecido.
      set "HEALTH_TMP="
      for /f "delims=" %%H in ('curl -q -fs --noproxy "*" --max-time 3 "!LINK!/api/health" 2^>nul') do set "HEALTH_TMP=%%H"
      if defined HEALTH_TMP (
        powershell -NoProfile -Command "$e='{' + [char]34 + 'status' + [char]34 + ':' + [char]34 + 'ok' + [char]34 + '}'; if ($env:HEALTH_TMP.Trim() -ceq $e) { exit 0 } else { exit 1 }"
        if not errorlevel 1 set "LINK_OK=1"
      )
      set "HEALTH_TMP="
      if "!LINK_OK!"=="0" timeout /t 1 /nobreak >nul
    )
  )
  if "!LINK_OK!"=="0" echo [AVISO] Link gerado, mas ainda nao confirmou por fora; pode ser propagacao do tunel.
  call :publica_link
) else (
  call :publica_link
)

echo ==================================================
echo Deixe esta janela ABERTA. Encerrar tudo: Ctrl+C ou fechar a janela.
echo.

rem Vigia (9/46): fechar esta janela/Ctrl+C ou o servidor morrer
rem limpa o link publicado e encerra orfaos, mesmo que este .bat
rem nao consiga rodar a limpeza.
rem PAI_PID/HEARTBEAT ja definidos no inicio (vigia de subida,
rem item 18). Heartbeat com o PID do pai (item 29) e falha de
rem escrita avisada, nao silenciosa.
echo vivo !PAI_PID! !LOG_SUFIXO!> "!HEARTBEAT!"
if errorlevel 1 echo [AVISO] Nao consegui gravar o heartbeat do vigia; fechar a janela pode nao limpar o link.
set "TUNEL_PID_ARG=0"
if defined TUNEL_PID (
  powershell -NoProfile -Command "$n=0; if ([int]::TryParse($env:TUNEL_PID, [ref]$n) -and $n -gt 0) { exit 0 } else { exit 1 }"
  if not errorlevel 1 set "TUNEL_PID_ARG=!TUNEL_PID!"
)
set "LINK_VIGIA=!LINK!"
if not defined LINK_VIGIA set "LINK_VIGIA=!LINK_ANTERIOR!"
rem Vigia principal CONFERIDO (item 29): captura o PID, espera
rem e confere vivo; morreu na largada, tenta mais uma vez e
rem avisa (antes era start cego: vigia morto = orfao + link).
set "VIGIA_PID="
call :sobe_vigia
call :pid_vivo !VIGIA_PID!
if errorlevel 1 (
  echo [AVISO] O vigia do link nao subiu; tentando de novo...
  call :sobe_vigia
  call :pid_vivo !VIGIA_PID!
  if errorlevel 1 (
    echo [AVISO] Vigia do link nao subiu: fechar esta janela pode deixar o link publicado e processos orfaos. Encerre com Ctrl+C e confira o link.
    if exist "ferramentas\vigia-!LOG_SUFIXO!.log" (
      echo Ultimas linhas do log do vigia ^(ferramentas\vigia-!LOG_SUFIXO!.log^):
      powershell -NoProfile -Command "Get-Content 'ferramentas\vigia-!LOG_SUFIXO!.log' -Tail 10 -ErrorAction SilentlyContinue"
    )
    if exist "ferramentas\vigia-!LOG_SUFIXO!.log.erro" (
      echo Ultimas linhas do erro do vigia ^(ferramentas\vigia-!LOG_SUFIXO!.log.erro^):
      powershell -NoProfile -Command "Get-Content 'ferramentas\vigia-!LOG_SUFIXO!.log.erro' -Tail 10 -ErrorAction SilentlyContinue"
    )
    if exist "ferramentas\vigia-lancar-!LOG_SUFIXO!.log" (
      echo Ultimas linhas do lancamento do vigia ^(ferramentas\vigia-lancar-!LOG_SUFIXO!.log^):
      powershell -NoProfile -Command "Get-Content 'ferramentas\vigia-lancar-!LOG_SUFIXO!.log' -Tail 10 -ErrorAction SilentlyContinue"
    )
  )
)
rem Vigia de subida cumprido: encerra (conferindo PID+criacao)
rem p/ nao vazar e agir numa ligacao futura (item 18).
rem Encerrar o vigia de subida e sub-rotina FORA de bloco (2.31.1):
rem a linha PowerShell antiga ficava dentro do if (...) com aspas
rem escapadas; o cmd desligava as aspas na aspa escapada e o
rem fecha-parentese dos Ticks fechava o bloco no meio e o resto da
rem linha vazava como comando do cmd ("foi inesperado").
if defined VIGIA_SUBIDA_PID call :mata_vigia_subida

rem 2.40.4: o cliente e o app de PC; navegador so se pedir
rem explicitamente (FST_ABRIR_NAVEGADOR=1), senao sobra aba.
if "%FST_ABRIR_NAVEGADOR%"=="1" start "" "http://localhost:%PORTA%"

rem --- supervisiona: servidor morreu = encerra o tunel junto ---
set "TUNEL_AVISADO=0"
set "LINK_RETRY=0"
set "HEARTBEAT_N=0"
set "TUNEL_BUSCA=0"
set "CONFERE_PID_N=0"
set "LOG_N=0"
set "LINK_SAUDE_N=0"
set "LINK_MORTO_N=0"
set "LINK_MORTO_AVISADO=0"
set "LINK_CONFIRMADO=0"
if "!LINK_OK!"=="1" set "LINK_CONFIRMADO=1"
:supervisiona
"!TASKLIST_EXE!" /FI "PID eq %SERVIDOR_PID%" 2>nul | findstr /R /C:" %SERVIDOR_PID% " >nul
if errorlevel 1 goto servidor_caiu
rem PID reutilizado (item 15): tasklist so ve o numero; a cada
rem ~10s confere executavel exato + instante de criacao do
rem servidor e do tunel. PID de outro programa = caiu.
set /a CONFERE_PID_N+=1
if !CONFERE_PID_N! GEQ 5 (
  set "CONFERE_PID_N=0"
  rem Sem zerar LOG_N aqui (pos-2.30.1 item 16): o reset dentro
  rem deste bloco de 5 ciclos impedia LOG_N de chegar ao limiar
  rem 15 e o aviso de log >20 MB era inalcancavel.
  call :pid_nosso %SERVIDOR_PID% "target\release\fst.exe" "!SERVIDOR_CRIADO!"
  if errorlevel 1 goto servidor_caiu
  if defined TUNEL_PID (
    call :pid_nosso !TUNEL_PID! "ferramentas\cloudflared.exe" "!TUNEL_CRIADO!"
    if errorlevel 1 (
      rem Guarda do tunel (item 7, igual a do vigia): PID existe
      rem com o caminho EXATO mas ticks divergente nao condena o
      rem link vivo (formato pode divergir); quem decide e o
      rem health. Caminho de outro programa = PID reutilizado.
      call :pid_caminho_exato !TUNEL_PID! "ferramentas\cloudflared.exe"
      if errorlevel 1 (
        set "TUNEL_NAO_CONFIRMADO="
        set "TUNEL_PID_REUSADO=1"
      ) else (
        set "TUNEL_NAO_CONFIRMADO=1"
      )
    ) else (
      set "TUNEL_NAO_CONFIRMADO="
    )
  )
)
set /a HEARTBEAT_N+=1
if !HEARTBEAT_N! GEQ 5 (
  set "HEARTBEAT_N=0"
  echo vivo !PAI_PID! !LOG_SUFIXO!> "!HEARTBEAT!"
  if errorlevel 1 if not defined HEARTBEAT_AVISADO (
    set "HEARTBEAT_AVISADO=1"
    echo [AVISO] Nao consigo renovar o heartbeat do vigia ^(disco/permissao^); o vigia pode limpar o link achando que a janela fechou.
  )
)
rem Teto de log na sessao (item 29): arquivo aberto pelo filho
rem nao gira no Windows; confere tamanho a cada ~30s e avisa
rem uma vez acima de 20 MB (nao mata o filho p/ girar).
set /a LOG_N+=1
if !LOG_N! GEQ 15 (
  set "LOG_N=0"
  if not defined LOG_AVISADO (
    powershell -NoProfile -Command "if (Get-ChildItem 'ferramentas\servidor-!LOG_SUFIXO!.log','ferramentas\servidor-erro-!LOG_SUFIXO!.log','ferramentas\cloudflared-!LOG_SUFIXO!.log','ferramentas\cloudflared-erro-!LOG_SUFIXO!.log' -ErrorAction SilentlyContinue | Where-Object { $_.Length -gt 20MB }) { exit 1 } else { exit 0 }"
    if errorlevel 1 (
      set "LOG_AVISADO=1"
      echo [AVISO] Um log desta ligacao passou de 20 MB em ferramentas\. Ele nao gira com o processo aberto; ao encerrar, a limpeza de logs velhos remove.
    )
  )
)
rem Tunel sem PID (item 9): a busca inicial pode nao achar (subida
rem lenta) e o tunel ficava orfao, fora da supervisao/vigia, sem
rem detectar queda. Redescobre a cada ~10s ate achar.
if not defined TUNEL_PID if "!TUNEL_OK!"=="1" (
  set /a TUNEL_BUSCA+=1
  if !TUNEL_BUSCA! GEQ 5 (
    set "TUNEL_BUSCA=0"
    call :descobre_tunel
  )
)
if defined TUNEL_PID (
  "!TASKLIST_EXE!" /FI "PID eq !TUNEL_PID!" 2>nul | findstr /R /C:" !TUNEL_PID! " >nul
  if errorlevel 1 set "TUNEL_CAIU_AGORA=1"
  if defined TUNEL_PID_REUSADO set "TUNEL_CAIU_AGORA=1"
  if defined TUNEL_CAIU_AGORA (
    set "TUNEL_CAIU_AGORA="
    set "TUNEL_PID_REUSADO="
    if "!TUNEL_AVISADO!"=="0" (
      set "TUNEL_AVISADO=1"
      echo [AVISO] O tunel caiu - o link parou, mas o servidor local
      echo         continua em http://localhost:%PORTA%. Ctrl+C encerra.
      set "LINK_ANTIGO=!LINK!"
      set "LINK="
      call :publica_link
      if errorlevel 1 set "LINK=!LINK_ANTIGO!"
    ) else if defined LINK (
      rem Limpar falhou antes: tenta de novo a cada ~30s, sem
      rem martelar o git a cada ciclo (link velho nao fica, item 6)
      set /a LINK_RETRY+=1
      if !LINK_RETRY! GEQ 15 (
        set "LINK_RETRY=0"
        set "LINK_ANTIGO=!LINK!"
        set "LINK="
        call :publica_link
        if errorlevel 1 set "LINK=!LINK_ANTIGO!"
      )
    )
  )
)
rem Link morto sem PID do tunel (pos-2.30.1 item 18): tunel que
rem morre sem o PID ter sido descoberto nao era detectado e o
rem link morto ficava publicado ate fechar a janela. A cada
rem ~30s confere o health EXATO do link; falhas seguidas com
rem PID desconhecido = avisa e limpa o publicado (3 falhas se
rem o link ja confirmou um dia, 6 se nunca confirmou - folga p/
rem propagacao). Com PID conhecido e vivo, so avisa uma vez:
rem o processo pode estar reconectando e limpar o link ai
rem derrubaria o endereco que volta sozinho.
if defined LINK (
  set /a LINK_SAUDE_N+=1
  if !LINK_SAUDE_N! GEQ 15 (
    set "LINK_SAUDE_N=0"
    set "LINK_VIVO="
    set "HEALTH_TMP="
    for /f "delims=" %%H in ('curl -q -fs --noproxy "*" --max-time 3 "!LINK!/api/health" 2^>nul') do set "HEALTH_TMP=%%H"
    if defined HEALTH_TMP (
      powershell -NoProfile -Command "$e='{' + [char]34 + 'status' + [char]34 + ':' + [char]34 + 'ok' + [char]34 + '}'; if ($env:HEALTH_TMP.Trim() -ceq $e) { exit 0 } else { exit 1 }"
      if not errorlevel 1 set "LINK_VIVO=1"
    )
    set "HEALTH_TMP="
    if defined LINK_VIVO (
      set "LINK_MORTO_N=0"
      set "LINK_MORTO_AVISADO=0"
      set "LINK_CONFIRMADO=1"
    ) else (
      rem 2.40.13: classifica a falha (curl 6 = DNS nao resolveu
      rem AQUI; 7/28 = nao conectou/timeout). Em 27-28/12 o link
      rem "nao respondia" com tunel vivo e servidor local ok: sem
      rem o tipo da falha nao da p/ saber se e DNS local (link
      rem pode funcionar p/ os amigos) ou tunel morto de verdade.
      curl -q -s --noproxy "*" --max-time 3 -o nul "!LINK!/api/health" 2>nul
      set "LINK_CURL_ERRO=!errorlevel!"
      set /a LINK_MORTO_N+=1
      set "LINK_MORTO_LIMITE=6"
      if "!LINK_CONFIRMADO!"=="1" set "LINK_MORTO_LIMITE=3"
      if !LINK_MORTO_N! GEQ !LINK_MORTO_LIMITE! (
        rem Tunel nao confirmado (item 7): health falhando
        rem repetido limpa, igual tunel sem PID; confirmado vivo
        rem so avisa (pode estar reconectando).
        set "TUNEL_CONFIRMADO_VIVO="
        if defined TUNEL_PID if not defined TUNEL_NAO_CONFIRMADO set "TUNEL_CONFIRMADO_VIVO=1"
        if defined TUNEL_CONFIRMADO_VIVO (
          if "!LINK_MORTO_AVISADO!"=="0" (
            set "LINK_MORTO_AVISADO=1"
            if "!LINK_CURL_ERRO!"=="6" (
              echo [AVISO] O link nao resolve no DNS DESTE PC ha varias
              echo         conferencias, mas o tunel segue vivo: pode ser
              echo         propagacao/DNS da operadora e o link pode
              echo         funcionar para os amigos. Servidor local em
              echo         http://localhost:%PORTA%.
            ) else (
              echo [AVISO] O link nao responde ha varias conferencias
              echo         ^(erro curl !LINK_CURL_ERRO!^), mas o processo
              echo         do tunel segue vivo ^(pode estar
              echo         reconectando^). Servidor local continua em
              echo         http://localhost:%PORTA%.
            )
          )
          set "LINK_MORTO_N=0"
        ) else (
          set "TUNEL_AVISADO=1"
          echo [AVISO] O link nao responde e o tunel nao foi encontrado:
          echo         o link morreu. Limpando o link publicado; o
          echo         servidor local continua em http://localhost:%PORTA%.
          echo         Ctrl+C encerra; clique de novo p/ um link novo.
          set "LINK_ANTIGO=!LINK!"
          set "LINK="
          call :publica_link
          if errorlevel 1 set "LINK=!LINK_ANTIGO!"
          rem Limpeza falhou: zera p/ tentar de novo so apos
          rem outro ciclo de falhas, sem martelar o git.
          set "LINK_MORTO_N=0"
        )
      )
    )
    set "LINK_VIVO="
  )
)
rem Publicacao inicial que falhou tenta de novo a cada ~30s (6)
if defined LINK if "!LINK_PUBLICADO!"=="0" if "!TUNEL_AVISADO!"=="0" (
  set /a LINK_RETRY+=1
  if !LINK_RETRY! GEQ 15 (
    set "LINK_RETRY=0"
    call :publica_link
  )
)
timeout /t 2 /nobreak >nul
goto supervisiona

:servidor_caiu
echo [ERRO] O servidor encerrou. Fechando o tunel tambem.
rem So mata o tunel se o PID ainda for o nosso cloudflared (56:
rem PID reutilizado por outro programa nunca e morto)
if defined TUNEL_PID (
  powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('ferramentas\cloudflared.exe'); $p=Get-Process -Id !TUNEL_PID! -ErrorAction SilentlyContinue; if ($p -and $p.Path -eq $exe) { exit 0 } else { exit 1 }"
  if not errorlevel 1 (
    "!TASKKILL_EXE!" /PID !TUNEL_PID! /T >nul 2>nul
    timeout /t 2 /nobreak >nul
    "!TASKKILL_EXE!" /PID !TUNEL_PID! /T /F >nul 2>nul
  )
) else if "!TUNEL_OK!"=="1" (
  rem Sem PID conhecido (item 9): encerra o orfao pelo executavel
  rem exato + linha de comando desta porta, nunca cloudflared alheio.
  powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('ferramentas\cloudflared.exe'); Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'cloudflared.exe' -and $_.ExecutablePath -eq $exe -and $_.CommandLine -like '*tunnel --url http://127.0.0.1:%PORTA% *' } | ForEach-Object { $pr=Get-Process -Id $_.ProcessId -ErrorAction SilentlyContinue; if ($pr) { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue } }"
)
set "LINK="
call :publica_link
echo FST encerrado. O link parou de funcionar.
call :libera_trava_ligacao
pause
exit /b 1

rem --- sub-rotina: trava de instancia por porta (item 7) ---
rem Duas ligacoes ao mesmo tempo na mesma porta passavam juntas
rem pela conferencia de porta ocupada (servidor compilando ainda
rem nao escuta): uma ligava e a outra adotava o servidor alheio
rem (health ok, senha errada), publicava link p/ ele e ao fechar
rem matava o servidor da primeira. A trava (pasta criada com
rem mkdir, atomico) e pega ANTES de senha/compilacao/link: a
rem segunda avisa, pausa e sai sem tocar em servidor/link.
rem Dono = este cmd (PID + instante de criacao + token): janela
rem fechada a forca deixa trava velha, reclamada se o dono
rem morreu, o PID foi reutilizado ou o cmd ficou ocioso no
rem terminal com a porta livre (2.40.1, ver conferencia abaixo).
:pega_trava_ligacao
set "TRAVA_OK="
set "TRAVA_ERRO="
set "TRAVA_DIR=ferramentas\fst-ligacao-%~1.lock"
set "TRAVA_DIR_DONO=%TRAVA_DIR%\dono.txt"
if not exist "ferramentas" mkdir "ferramentas" 2>nul
set "TRAVA_DONO="
for /f "tokens=1,2,3 delims=;" %%P in ('powershell -NoProfile -Command "$pai=(Get-CimInstance Win32_Process -Filter \"ProcessId=$PID\").ParentProcessId; $proc=Get-Process -Id $pai -ErrorAction SilentlyContinue; if ($proc) { $ticks=''; try { $ticks=$proc.StartTime.Ticks } catch { $ticks=0 }; \"$pai;$ticks;\" + [Guid]::NewGuid().ToString('N') }"') do set "TRAVA_DONO=%%P;%%Q;%%R"
if defined TRAVA_DONO goto trava_dono_ok
set "TRAVA_ERRO=1"
goto :eof
:trava_dono_ok
set "TRAVA_TENT=0"
:trava_tenta
set /a TRAVA_TENT+=1
mkdir "%TRAVA_DIR%" 2>nul
if not errorlevel 1 goto trava_pegou
rem Ocupada ou velha? (2.40.1) Sem bloco parentizado nem salto
rem em bloco (2.40.2: fechava a janela sem pausa ao
rem relancar com lock presente). PowerShell simplificado:
rem sem pipe, sem paren fora de aspas, sem sequencia quote-paren.
set "TRAVA_ESTADO="
set "TRAVA_PORTA=%~1"
for /f "delims=" %%E in ('powershell -NoProfile -Command "try { $idade=((Get-Date)-(Get-Item $env:TRAVA_DIR -ErrorAction Stop).LastWriteTime).TotalSeconds; $ouvindo=[bool](Get-NetTCPConnection -LocalPort ([int]$env:TRAVA_PORTA) -State Listen -ErrorAction SilentlyContinue); $d=$null; try { $d=(Get-Content -Raw $env:TRAVA_DIR_DONO -ErrorAction Stop).Trim().Split([char]59) } catch { }; $pidDono=0; $pidOk=$d -and $d.Count -ge 2 -and [int]::TryParse($d[0],[ref]$pidDono); if (-not $pidOk) { if (-not $ouvindo -and $idade -gt 15) { 'velha' } else { 'ocupada' }; return }; $f='ProcessId='+$d[0]; $p=Get-CimInstance Win32_Process -Filter $f -ErrorAction SilentlyContinue; if (-not $p) { 'velha'; return }; if ($p.Name -ne 'cmd.exe') { 'velha'; return }; if ($d[1] -and $d[1] -ne '0') { $atual=''; try { $atual=(Get-Process -Id $pidDono -ErrorAction Stop).StartTime.Ticks.ToString() } catch { }; if ($atual -and $atual -ne $d[1]) { 'velha'; return } }; if ($ouvindo -or $idade -le 15) { 'ocupada'; return }; $excluir=@{}; $cur=[int]$PID; while ($cur -gt 0 -and -not $excluir.ContainsKey($cur)) { $excluir[$cur]=$true; $fc='ProcessId='+$cur; $pr=Get-CimInstance Win32_Process -Filter $fc -ErrorAction SilentlyContinue; if (-not $pr) { break }; $cur=[int]$pr.ParentProcessId }; $ff='ParentProcessId='+$d[0]; for ($i=0; $i -lt 2; $i++) { $trabalhando=$false; foreach ($filho in @(Get-CimInstance Win32_Process -Filter $ff -ErrorAction SilentlyContinue)) { if (-not $excluir.ContainsKey([int]$filho.ProcessId) -and $filho.Name -ne 'conhost.exe' -and $filho.Name -ne 'OpenConsole.exe') { $trabalhando=$true } }; if ($trabalhando) { 'ocupada'; return }; if ($i -eq 0) { Start-Sleep -Seconds 3 } }; 'velha' } catch { 'ocupada' }"') do set "TRAVA_ESTADO=%%E"
echo [%DATE% %TIME%] trava tentativa=!TRAVA_TENT! estado=!TRAVA_ESTADO!>> "ferramentas\ligar-diagnostico.log"
if not "!TRAVA_ESTADO!"=="velha" goto :eof
if !TRAVA_TENT! GEQ 6 goto :eof
set "TRAVA_VELHA=fst-ligacao-%~1.lock.velha-!RANDOM!-!RANDOM!"
ren "%TRAVA_DIR%" "!TRAVA_VELHA!" 2>nul
if errorlevel 1 goto trava_espera
rmdir /s /q "ferramentas\!TRAVA_VELHA!" 2>nul
echo [AVISO] Trava de uma ligacao anterior liberada ^(porta livre, sem FST rodando^).
goto trava_tenta
:trava_espera
rem ren pode falhar com antivirus varrendo a pasta: espera e
rem confere de novo, em vez de desistir na primeira.
timeout /t 1 /nobreak >nul
goto trava_tenta
:trava_pegou
>"%TRAVA_DIR%\dono.txt" echo !TRAVA_DONO!
if not errorlevel 1 goto trava_ok
rmdir /s /q "%TRAVA_DIR%" 2>nul
set "TRAVA_ERRO=1"
goto :eof
:trava_ok
set "TRAVA_OK=1"
goto :eof

rem --- sub-rotina: libera a trava se ela ainda e nossa ---
:libera_trava_ligacao
if not defined TRAVA_OK goto :eof
set "TRAVA_OK="
set "TRAVA_ATUAL="
if exist "%TRAVA_DIR%\dono.txt" for /f "delims=" %%D in ('type "%TRAVA_DIR%\dono.txt"') do set "TRAVA_ATUAL=%%D"
if "!TRAVA_ATUAL!"=="!TRAVA_DONO!" rmdir /s /q "%TRAVA_DIR%" 2>nul
goto :eof

rem --- sub-rotina: sobe o vigia principal e captura o PID ---
rem (2.30.1: na 2.30.0 este corpo caiu DENTRO do bloco de erro
rem da subida, sem o rotulo :sobe_vigia e com :publica_link
rem duplicado - call p/ rotulo inexistente encerra o .bat na
rem hora e a janela fechava sem mensagem, derrubando o FST.)
:sobe_vigia
rem 2.40.13: o lancamento ja confirma o filho vivo com sinal
rem no log (e tenta janela minimizada se o escondido morrer);
rem o erro padrao do lancador fica em vigia-lancar-*.log em
rem vez de sumir, e so linha numerica vira PID (aviso capturado
rem pelo for /f nao pode virar "PID" de texto).
set "VIGIA_PID="
rem Recomputa os PIDs saneados aqui (2.40.14): nao confia em
rem variavel setada la atras; qualquer PID vazio/sujo vira 0
rem e o vigia sobe degradado em vez de morrer no parametro.
set "PAI_PID_ARG=0"
if defined PAI_PID (
  powershell -NoProfile -Command "$n=0; if ([int]::TryParse($env:PAI_PID, [ref]$n) -and $n -gt 0) { exit 0 } else { exit 1 }"
  if not errorlevel 1 set "PAI_PID_ARG=!PAI_PID!"
)
set "SERVIDOR_PID_ARG=0"
if defined SERVIDOR_PID (
  powershell -NoProfile -Command "$n=0; if ([int]::TryParse($env:SERVIDOR_PID, [ref]$n) -and $n -gt 0) { exit 0 } else { exit 1 }"
  if not errorlevel 1 set "SERVIDOR_PID_ARG=!SERVIDOR_PID!"
)
set "TUNEL_PID_ARG=0"
if defined TUNEL_PID (
  powershell -NoProfile -Command "$n=0; if ([int]::TryParse($env:TUNEL_PID, [ref]$n) -and $n -gt 0) { exit 0 } else { exit 1 }"
  if not errorlevel 1 set "TUNEL_PID_ARG=!TUNEL_PID!"
)
echo [%DATE% %TIME%] vigia principal paiPidArg=!PAI_PID_ARG! servidorPidArg=!SERVIDOR_PID_ARG! tunelPidArg=!TUNEL_PID_ARG!>> "ferramentas\ligar-diagnostico.log"
for /f "delims=" %%P in ('powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-LINK.ps1" -Modo vigia -IniciarVigia -PaiPid "!PAI_PID_ARG!" -PaiCriado "!PAI_CRIADO!" -ServidorPid "!SERVIDOR_PID_ARG!" -TunelPid "!TUNEL_PID_ARG!" -ServidorCriado "!SERVIDOR_CRIADO!" -TunelCriado "!TUNEL_CRIADO!" -LinkEsperado "!LINK_VIGIA!" -Heartbeat "%~dp0!HEARTBEAT!" -Log "%~dp0ferramentas\vigia-!LOG_SUFIXO!.log" -TokenLigacao "!LOG_SUFIXO!" -MarcadorLigacao "%~dp0ferramentas\ligacao-atual-%PORTA%.txt" -Porta "%PORTA%" 2^>^>"ferramentas\vigia-lancar-!LOG_SUFIXO!.log"') do set "VIGIA_PID=%%P"
powershell -NoProfile -Command "$n=0; if ([int]::TryParse($env:VIGIA_PID, [ref]$n) -and $n -gt 0) { exit 0 } else { exit 1 }"
if errorlevel 1 set "VIGIA_PID="
goto :eof

rem --- sub-rotina: PID %1 ainda vivo? ---
:pid_vivo
if "%~1"=="" exit /b 1
powershell -NoProfile -Command "$n=0; if ([int]::TryParse('%~1', [ref]$n) -and (Get-Process -Id $n -ErrorAction SilentlyContinue)) { exit 0 } else { exit 1 }"
goto :eof

rem --- sub-rotina: encerra o vigia de subida (PID+criacao) ---
rem Sem aspas escapadas e fora de bloco (2.31.1, ver acima).
:mata_vigia_subida
powershell -NoProfile -Command "try { $p=Get-Process -Id !VIGIA_SUBIDA_PID! -ErrorAction Stop; $ticks=''; try { $ticks=$p.StartTime.Ticks.ToString() } catch { }; if ($p.ProcessName -eq 'powershell' -and ('!VIGIA_SUBIDA_CRIADO!' -eq '' -or $ticks -eq '' -or $ticks -eq '!VIGIA_SUBIDA_CRIADO!')) { Stop-Process -Id !VIGIA_SUBIDA_PID! -Force -ErrorAction SilentlyContinue } } catch { }"
set "VIGIA_SUBIDA_PID="
goto :eof

rem --- sub-rotina: publica/limpa o link (commit isolado, item 8) ---
rem A logica e do PUBLICAR-LINK.ps1: nao toca HEAD/indice/arquivos,
rem funciona atras/divergido do origin e nunca leva commit alheio.
:publica_link
rem LINK_PUBLICADO/LINK_ESPERADO: limpar so apaga o link DESTA
rem ligacao (compare-e-limpa no PUBLICAR-LINK.ps1, item 5/6).
if defined LINK (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-LINK.ps1" -Modo publicar -Link "!LINK!"
  if errorlevel 1 (
    set "LINK_PUBLICADO=0"
    exit /b 1
  )
  set "LINK_PUBLICADO=1"
  set "LINK_ESPERADO=!LINK!"
  exit /b 0
) else (
  powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-LINK.ps1" -Modo publicar -Link "" -LinkEsperado "!LINK_ESPERADO!"
  if errorlevel 1 exit /b 1
  set "LINK_PUBLICADO=0"
  set "LINK_ESPERADO="
  exit /b 0
)

rem Redescobre o PID do tunel (item 9): executavel exato + linha
rem de comando desta porta, o mais novo.
:descobre_tunel
for /f "delims=" %%P in ('powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('ferramentas\cloudflared.exe'); Get-CimInstance Win32_Process | Where-Object { $_.Name -eq 'cloudflared.exe' -and $_.ExecutablePath -eq $exe -and $_.CommandLine -like '*tunnel --url http://127.0.0.1:%PORTA% *' } | Sort-Object CreationDate -Descending | Select-Object -First 1 -ExpandProperty ProcessId"') do set "TUNEL_PID=%%P"
if defined TUNEL_PID for /f "delims=" %%C in ('powershell -NoProfile -Command "try { (Get-Process -Id !TUNEL_PID! -ErrorAction Stop).StartTime.Ticks } catch { }"') do set "TUNEL_CRIADO=%%C"
goto :eof

rem PID ainda e o nosso processo? %1=PID %2=exe relativo
rem %3=instante de criacao (Ticks, pode ser vazio).
:pid_nosso
powershell -NoProfile -Command "try { $exe=[IO.Path]::GetFullPath('%~2'); $p=Get-Process -Id %~1 -ErrorAction SilentlyContinue; $ticks=''; if ($p) { try { $ticks=$p.StartTime.Ticks.ToString() } catch { } }; if ($p -and $p.Path -eq $exe -and ('%~3' -eq '' -or $ticks -eq '' -or $ticks -eq '%~3')) { exit 0 } else { exit 1 } } catch { exit 1 }"
goto :eof

rem PID existe e e exatamente este exe? %1=PID %2=exe relativo.
rem Sem conferir ticks: e a guarda "existe mas nao confirmou"
rem do tunel (item 7). Path ilegivel nao condena sozinho.
:pid_caminho_exato
powershell -NoProfile -Command "try { $exe=[IO.Path]::GetFullPath('%~2'); $p=Get-Process -Id %~1 -ErrorAction SilentlyContinue; if (-not $p) { exit 1 }; $caminho=''; try { $caminho=$p.Path } catch { }; if (-not $caminho -or $caminho -eq $exe) { exit 0 } else { exit 1 } } catch { exit 1 }"
goto :eof

rem Encerra fst.exe desta ligacao (nao estavam na foto inicial)
:mata_fst_novos
for /f "delims=" %%P in ('powershell -NoProfile -Command "$exe=[IO.Path]::GetFullPath('target\release\fst.exe'); Get-CimInstance Win32_Process -Filter \"Name='fst.exe'\" | Where-Object { $_.ExecutablePath -eq $exe } | ForEach-Object { $_.ProcessId }"') do (
  echo !FST_PIDS_ANTES! | findstr /C:" %%P " >nul
  if errorlevel 1 (
    rem Gracioso antes de forcar (item 29)
    "!TASKKILL_EXE!" /PID %%P /T >nul 2>nul
    timeout /t 2 /nobreak >nul
    "!TASKKILL_EXE!" /PID %%P /T /F >nul 2>nul
  )
)
goto :eof

rem --- sub-rotinas: filhos sem as senhas no ambiente (item 13) ---
rem setlocal apaga so dentro da sub-rotina; quem chama mantem
rem FST_SENHA/FST_DONO_SENHA p/ o servidor. O codigo de saida
rem atravessa o endlocal pela expansao %VAR% da mesma linha.
:cargo_sem_senha
setlocal
set "FST_SENHA="
set "FST_DONO_SENHA="
rem call (item 31): cargo como shim .bat no PATH sem call
rem transferia o controle e nunca voltava p/ este script.
call cargo build --release --locked
set "CARGO_CODIGO=%ERRORLEVEL%"
endlocal & exit /b %CARGO_CODIGO%

:cloudflared_versao_sem_senha
setlocal
set "FST_SENHA="
set "FST_DONO_SENHA="
"ferramentas\cloudflared.exe" --version
endlocal
goto :eof

:sobe_tunel_sem_senha
setlocal
set "FST_SENHA="
set "FST_DONO_SENHA="
start "FST tunel" /min /b ferramentas\cloudflared.exe tunnel --url http://127.0.0.1:%PORTA% --no-autoupdate > "ferramentas\cloudflared-!LOG_SUFIXO!.log" 2> "ferramentas\cloudflared-erro-!LOG_SUFIXO!.log"
endlocal
goto :eof

rem --- sub-rotina: le a senha de dono oculta p/ DONO_TMP (item 8) ---
rem Delayed expansion DESLIGADA so nesta captura: o %%S com !...! na
rem senha nao e expandido. A devolucao usa o truque classico
rem endlocal & set "%VAR%": a linha e lida ainda com delayed
rem desligada, entao ! e % da senha sobrevivem inteiros.
:ler_senha_dono
setlocal DisableDelayedExpansion
for /f "delims=" %%S in ('powershell -NoProfile -Command "$s=Read-Host 'Quer definir senha de dono agora? Digite (oculto) e Enter (ou so Enter para pular)' -AsSecureString; 'OK:' + [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($s))"') do set "DONO_TMP=%%S"
if not defined DONO_TMP ( endlocal & exit /b 1 )
endlocal & set "DONO_TMP=%DONO_TMP%"
exit /b 0
