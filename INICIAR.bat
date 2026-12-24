@echo off
chcp 65001 >nul
title FST - Fracos e sem talento (Discord caseiro)
cd /d "%~dp0"
setlocal EnableDelayedExpansion
rem FST_PORT vazia/so-espacos (item 21, irmao das senhas):
rem "if not defined" nao dispara e a validacao recusava a subida
rem sem explicar. Vazia/so-espacos = nao definida: avisa e vale
rem o padrao 3000 (igual ao INICIAR-COM-LINK.bat). Espacos nas
rem bordas de um numero sao aparados pelo :apara.
if defined FST_PORT (
  call :apara FST_PORT
  if not defined FST_PORT echo [AVISO] FST_PORT estava definida mas vazia/so-espacos; ignorando ^(vale 3000^).
)
if not defined FST_PORT set "FST_PORT=3000"
echo !FST_PORT!| findstr /R "^[0-9][0-9]*$" >nul
if errorlevel 1 ( echo [ERRO] FST_PORT invalida: "!FST_PORT!" ^(numero 1-65535^). & pause & exit /b 1 )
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

echo ==================================================
echo   FST - Discord caseiro v2
echo ==================================================
echo.

rem PowerShell ausente (pos-2.29.0 item 29): sem ele, checagem
rem via powershell devolvia 9009 e era lida como resultado real
rem (senha curta/dono igual/health). Erro honesto ja no inicio.
where powershell >nul 2>nul
if errorlevel 1 (
  echo [ERRO] O PowerShell nao foi encontrado neste Windows.
  echo        Ele e necessario p/ este script funcionar direito.
  pause
  exit /b 1
)

rem Trava de instancia (item 7): segunda ligacao na mesma porta
rem avisa e sai com pause, sem tocar servidor/link da primeira.
call :pega_trava_ligacao %FST_PORT%
if not defined TRAVA_OK (
  if defined TRAVA_ERRO (
    echo [ERRO] Nao consegui criar a trava de ligacao em ferramentas\.
    echo        Sem trava, duas ligacoes na mesma porta se
    echo        atropelam: nao subo. Confira permissao/disco.
  ) else (
    echo [ERRO] Ja tem uma ligacao do FST na porta %FST_PORT% ^(outra
    echo        janela aberta, compilando ou no ar^). Nao vou tocar
    echo        no servidor nem no link dela. Feche a outra ligacao
    echo        ou defina outra porta antes: set FST_PORT=3001
    echo        Se nao tem FST aberto, aguarde alguns segundos e
    echo        tente de novo; se insistir, apague a pasta
    echo        ferramentas\fst-ligacao-%FST_PORT%.lock e clique de novo.
  )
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
rem CARGO_TARGET_DIR herdado (item 16): compilava p/ outra pasta
rem e executava o binario VELHO de target\release.
if defined CARGO_TARGET_DIR echo [AVISO] CARGO_TARGET_DIR do ambiente ignorado ^(build e execucao sempre em target\release daqui^).
set "CARGO_TARGET_DIR="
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
    call :libera_trava_ligacao
    pause
    exit /b 1
  )
)

where curl >nul 2>nul
if errorlevel 1 (
  echo [ERRO] O curl nao foi encontrado ^(vem no Windows 10/11^).
  echo        Ele confirma o servidor antes de abrir o navegador.
  call :libera_trava_ligacao
  pause
  exit /b 1
)
rem Trust proxy herdado nunca vale aqui (26): cliente da LAN
rem forjaria X-Forwarded-For e furaria rate-limit/IP.
if defined FST_TRUST_PROXY echo [AVISO] FST_TRUST_PROXY do ambiente ignorado neste modo (so vale no kit nuvem atras do Caddy).
set "FST_TRUST_PROXY="
rem Rede local explicita (2.9.3): este atalho e o modo casa/LAN.
rem HTTP puro na rede local - so em rede de confianca e com senha.
if not defined FST_LAN set "FST_LAN=1"
rem Pos-2.28.0 item 25: quem manda no bind e FST_BIND herdado
rem (o servidor prefere ele ao FST_LAN). Anunciar LAN aberta com
rem FST_BIND=127.0.0.1 herdado mandava amigo tentar IP que nao
rem escuta; FST_BIND=0.0.0.0 com FST_LAN=0 escondia LAN aberta.
rem Trim igual ao servidor (pos-2.29.0 item 17): ele apara
rem espacos de FST_BIND/FST_LAN antes de decidir o bind; sem
rem aparar aqui, " 127.0.0.1 " anunciava LAN aberta (fechada de
rem verdade) e " 0.0.0.0 " escondia LAN aberta.
rem FST_BIND/FST_LAN so com espacos (pos-2.30.1 item 17): o
rem apara esvazia a variavel e a LAN fechava em silencio neste
rem modo (o .sh quebrava a subida). Espaco so = nao definida:
rem avisa e vale o padrao (FST_LAN=1 / sem FST_BIND), igual ao
rem iniciar.sh.
set "FST_BIND_ESPACOS="
if defined FST_BIND (
  call :apara FST_BIND
  if not defined FST_BIND set "FST_BIND_ESPACOS=1"
)
if defined FST_BIND_ESPACOS echo [AVISO] FST_BIND so tinha espacos; ignorando ^(vale o FST_LAN deste modo^).
set "FST_BIND_ESPACOS="
set "FST_LAN_ESPACOS="
if defined FST_LAN (
  call :apara FST_LAN
  if not defined FST_LAN set "FST_LAN_ESPACOS=1"
)
if defined FST_LAN_ESPACOS (
  echo [AVISO] FST_LAN so tinha espacos; ignorando ^(vale o padrao deste modo: rede local aberta^).
  set "FST_LAN=1"
)
set "FST_LAN_ESPACOS="
set "LAN_ABERTA=0"
set "LAN_ENDERECO=SEU-IP-LOCAL"
if defined FST_BIND (
  if "!FST_BIND!"=="0.0.0.0" set "LAN_ABERTA=1"
  if "!FST_BIND!"=="::" set "LAN_ABERTA=1"
  if "!LAN_ABERTA!"=="0" if not "!FST_BIND!"=="127.0.0.1" if not "!FST_BIND!"=="::1" (
    set "LAN_ABERTA=1"
    set "LAN_ENDERECO=!FST_BIND!"
  )
) else (
  if /i "!FST_LAN!"=="1" set "LAN_ABERTA=1"
  if /i "!FST_LAN!"=="true" set "LAN_ABERTA=1"
  if /i "!FST_LAN!"=="sim" set "LAN_ABERTA=1"
  if /i "!FST_LAN!"=="yes" set "LAN_ABERTA=1"
)
rem URL LAN IPv6 com colchetes (item 24): endereco especifico
rem tipo fe80::1 sem colchetes nao e URL valida p/ colar.
if "!LAN_ABERTA!"=="1" if defined FST_BIND if "!LAN_ENDERECO!"=="!FST_BIND!" (
  echo !FST_BIND!| findstr /C:":" >nul
  if not errorlevel 1 if not "!LAN_ENDERECO:~0,1!"=="[" set "LAN_ENDERECO=[!LAN_ENDERECO!]"
)
rem Health/navegador no endereco que ESCUTA (pos-2.34.1 item
rem 12): FST_BIND=::1 ou IP especifico da LAN nao escuta em
rem 127.0.0.1/localhost — o health antigo nunca respondia e o
rem navegador nunca abria (servidor saudavel). Mapeamento pelo
rem PowerShell com IPAddress.TryParse (so IP de verdade entra
rem na URL; bind invalido o servidor recusa e vale loopback):
rem 0.0.0.0 -> 127.0.0.1, :: -> [::1], ::1 -> [::1], IP
rem especifico -> ele mesmo (IPv6 entre colchetes).
set "HEALTH_HOST=127.0.0.1"
if defined FST_BIND for /f "delims=" %%H in ('powershell -NoProfile -Command "$ip=$null; if ([Net.IPAddress]::TryParse($env:FST_BIND, [ref]$ip)) { if ($ip.Equals([Net.IPAddress]::Any)) { '127.0.0.1' } elseif ($ip.Equals([Net.IPAddress]::IPv6Any)) { '[::1]' } elseif ($ip.AddressFamily -eq 'InterNetworkV6') { '[' + $ip.ToString() + ']' } else { $ip.ToString() } }"') do set "HEALTH_HOST=%%H"
if "!LAN_ABERTA!"=="1" echo [AVISO] Rede local ABERTA neste modo ^(amigos no Wi-Fi/cabo entram pelo IP local, HTTP puro^). Para amigos de fora, use o INICIAR-COM-LINK.bat ^(HTTPS, rede local fechada^).
if defined FST_BIND if "!LAN_ABERTA!"=="0" echo [AVISO] FST_BIND=!FST_BIND! herdado do ambiente: rede local FECHADA ^(so este PC^), mesmo neste modo. Apague FST_BIND p/ abrir a LAN.
rem Senha da LAN (64): sem FST_SENHA, qualquer um no Wi-Fi entra so
rem com apelido. Oferece definir OCULTA; Enter pula com aviso.
if not defined FST_SENHA (
  set "SENHA_TMP="
  rem Prefixo OK: + delims= (SO delims, por ultimo): senha comecando
  rem com ;/espaco nao some e nada trunca no meio. "delims= eol="
  rem fazia o cmd tratar " eol=" como delimitadores e cortava a
  rem senha no primeiro espaco/e/o/l/= (auditoria pos-2.21.2, grave).
  rem Captura em sub-rotina SEM delayed expansion (item 8): com ela
  rem ligada, senha com !...! era expandida na substituicao do %%S
  rem e truncava em silencio (o par !nome! virava o valor da
  rem variavel, ou nada). Ver :ler_senha_lan no fim do arquivo.
  call :ler_senha_lan
  if not defined SENHA_TMP (
    echo [ERRO] Nao consegui ler a senha ^(PowerShell indisponivel^).
    call :libera_trava_ligacao
    pause
    exit /b 1
  )
  set "SENHA_TMP=!SENHA_TMP:~3!"
  rem So-espacos digitado = vazio (item 26): passava daqui e o
  rem servidor recusava a subida DEPOIS de compilar. Senha com
  rem espacos internos/de borda e de verdade nao e aparada.
  if defined SENHA_TMP (
    powershell -NoProfile -Command "if ($env:SENHA_TMP.Trim().Length -eq 0) { exit 1 } else { exit 0 }"
    if errorlevel 1 (
      echo [AVISO] Senha so tinha espacos; vale como sem senha.
      set "SENHA_TMP="
    )
  )
  if defined SENHA_TMP (
    set "FST_SENHA=!SENHA_TMP!"
    set "SENHA_TMP="
    echo Senha definida para esta ligacao ^(amigos da rede digitam ao entrar^).
  ) else (
    echo [AVISO] Sem senha: qualquer pessoa na sua rede local entra so com apelido.
  )
)
rem Porta ocupada? (64: respeita FST_PORT em tudo, nada de 3000 fixo)
netstat -ano | findstr /C:":%FST_PORT% " | findstr /C:"LISTENING" >nul 2>nul
if not errorlevel 1 (
  echo [ERRO] A porta %FST_PORT% ja esta ocupada - provavelmente ja tem um FST
  echo        ^(ou outro programa^) aberto. Feche o outro e clique de novo,
  echo        ou defina outra porta antes: set FST_PORT=3001
  call :libera_trava_ligacao
  pause
  exit /b 1
)
echo.
echo Compilando e iniciando o servidor na porta %FST_PORT%...
echo Na primeira vez demora alguns minutos. Nas proximas, abre rapido.
echo.
echo   Voce:           http://!HEALTH_HOST!:%FST_PORT%
if "!LAN_ABERTA!"=="1" echo   Amigos na rede: http://!LAN_ENDERECO!:%FST_PORT%
echo.
echo Deixe esta janela ABERTA enquanto estiver usando.
echo Para encerrar o servidor: feche esta janela ou aperte Ctrl+C.
echo.

rem Dono igual ao servidor e barrado (14), sem ecoar senhas
if defined FST_DONO_SENHA if defined FST_SENHA (
  powershell -NoProfile -Command "if ($env:FST_DONO_SENHA -ceq $env:FST_SENHA) { exit 1 } else { exit 0 }"
  if errorlevel 1 (
    echo [ERRO] A senha de dono nao pode ser igual a senha do servidor.
    call :libera_trava_ligacao
    pause
    exit /b 1
  )
)
rem Senha curta (32): avisa sem bloquear, igual aos outros modos;
rem aqui nao avisava nada (LAN em HTTP puro).
if defined FST_SENHA (
  powershell -NoProfile -Command "if ($env:FST_SENHA.Length -lt 12) { exit 1 }"
  if errorlevel 1 echo [AVISO] A senha do servidor tem menos de 12 caracteres ^(rede local em HTTP puro^). Considere uma senha longa.
)
if defined FST_DONO_SENHA (
  powershell -NoProfile -Command "if ($env:FST_DONO_SENHA.Length -lt 12) { exit 1 }"
  if errorlevel 1 echo [AVISO] A senha de DONO tem menos de 12 caracteres ^(poderes de moderacao^). Considere uma senha longa e diferente da do servidor.
)
rem Compila e roda o exe DIRETO (32): cargo run era um processo
rem no meio — Ctrl+C/fechar a janela podia matar o cargo e deixar
rem o fst.exe orfao segurando a porta.
rem Cargo SEM as senhas no ambiente (item 13): build script/
rem proc-macro herdava FST_SENHA/FST_DONO_SENHA. Sub-rotina
rem com setlocal apaga so p/ o filho; o servidor recebe as
rem senhas deste ambiente.
call :cargo_sem_senha
if errorlevel 1 (
  echo [ERRO] A compilacao falhou. Veja as mensagens acima.
  call :libera_trava_ligacao
  pause
  exit /b 1
)
rem Abre o navegador so quando o /api/health responder (64), com
rem teto curto: servidor ja compilado sobe em segundos; vigia
rem longo abria o navegador p/ outro servico que pegasse a porta
rem depois (32). Health EXATO de verdade (pos-2.34.1 item 35):
rem o findstr antigo (^..status...ok..$) tinha os pontos SEM
rem escapar — cada ponto casava qualquer caractere e um corpo
rem parecido de outro servico abria o navegador. Agora o corpo
rem inteiro e comparado com -ceq, igual ao INICIAR-COM-LINK.bat,
rem no endereco do bind (item 12). --noproxy: health local
rem nunca vai pelo proxy do ambiente.
rem 2.40.4: navegador so com FST_ABRIR_NAVEGADOR=1 (o cliente
rem e o app de PC; abrir aba junto so sobrava janela).
if not "%FST_ABRIR_NAVEGADOR%"=="1" goto sem_navegador_inicio
start "" /min powershell -NoProfile -Command "for ($i=0; $i -lt 30; $i++) { try { $c=& curl.exe -q -fs --noproxy '*' --connect-timeout 2 --max-time 2 'http://!HEALTH_HOST!:%FST_PORT%/api/health' 2>$null; if ($LASTEXITCODE -eq 0 -and ([string]$c).Trim() -ceq ('{' + [char]34 + 'status' + [char]34 + ':' + [char]34 + 'ok' + [char]34 + '}')) { Start-Process 'http://!HEALTH_HOST!:%FST_PORT%'; break } } catch { }; Start-Sleep -Seconds 2 }"
:sem_navegador_inicio
target\release\fst.exe
set "CODIGO_SAIDA=%ERRORLEVEL%"

echo.
echo O servidor foi encerrado (codigo %CODIGO_SAIDA%).
call :libera_trava_ligacao
pause
exit /b %CODIGO_SAIDA%

rem --- sub-rotina: cargo sem as senhas no ambiente (item 13) ---
:cargo_sem_senha
setlocal
set "FST_SENHA="
set "FST_DONO_SENHA="
rem call (item 31): shim .bat do cargo sem call nao voltava.
call cargo build --release --locked
set "CARGO_CODIGO=%ERRORLEVEL%"
endlocal & exit /b %CARGO_CODIGO%

rem --- sub-rotina: le a senha da LAN oculta p/ SENHA_TMP (item 8) ---
rem Delayed expansion DESLIGADA so nesta captura: o %%S com !...! na
rem senha nao e expandido. A devolucao usa o truque classico
rem endlocal & set "%VAR%": a linha e lida ainda com delayed
rem desligada, entao ! e % da senha sobrevivem inteiros.
:ler_senha_lan
setlocal DisableDelayedExpansion
for /f "delims=" %%S in ('powershell -NoProfile -Command "$s=Read-Host 'Senha do servidor na rede local (oculto; Enter = sem senha)' -AsSecureString; 'OK:' + [Runtime.InteropServices.Marshal]::PtrToStringAuto([Runtime.InteropServices.Marshal]::SecureStringToBSTR($s))"') do set "SENHA_TMP=%%S"
if not defined SENHA_TMP ( endlocal & exit /b 1 )
endlocal & set "SENHA_TMP=%SENHA_TMP%"
exit /b 0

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

rem --- sub-rotina: apara espacos das bordas de %1 (item 17) ---
:apara
set "APARA_TMP=!%~1!"
:apara_ini
if "!APARA_TMP:~0,1!"==" " ( set "APARA_TMP=!APARA_TMP:~1!" & goto apara_ini )
if "!APARA_TMP:~0,1!"=="	" ( set "APARA_TMP=!APARA_TMP:~1!" & goto apara_ini )
:apara_fim
if "!APARA_TMP:~-1!"==" " ( set "APARA_TMP=!APARA_TMP:~0,-1!" & goto apara_fim )
if "!APARA_TMP:~-1!"=="	" ( set "APARA_TMP=!APARA_TMP:~0,-1!" & goto apara_fim )
set "%~1=!APARA_TMP!"
set "APARA_TMP="
goto :eof
