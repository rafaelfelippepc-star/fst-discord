@echo off
chcp 65001 >nul
title FST - publicar atualizacao do app
cd /d "%~dp0"
setlocal EnableDelayedExpansion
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
set "GIT_TERMINAL_PROMPT=0"
rem Rede travada nao pendura ls-remote/fetch/push p/ sempre (30)
set "GIT_HTTP_LOW_SPEED_LIMIT=1"
set "GIT_HTTP_LOW_SPEED_TIME=20"
rem Ambiente Git herdado neutralizado (item 22): GIT_DIR e cia.
rem apontavam git/publicar p/ outro repo; GIT_PROXY_COMMAND e
rem GIT_SSH_COMMAND executam programa herdado; autor/committer
rem do ambiente furavam a identidade da config. Tudo fora aqui
rem (identidade legitima vem da config do git).
for %%V in (GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE GIT_OBJECT_DIRECTORY GIT_ALTERNATE_OBJECT_DIRECTORIES GIT_COMMON_DIR GIT_NAMESPACE GIT_PREFIX GIT_CEILING_DIRECTORIES GIT_DISCOVERY_ACROSS_FILESYSTEM GIT_CONFIG GIT_CONFIG_GLOBAL GIT_CONFIG_SYSTEM GIT_CONFIG_COUNT GIT_CONFIG_PARAMETERS GIT_PROXY_COMMAND GIT_SSH GIT_SSH_COMMAND GIT_SSH_VARIANT GIT_ASKPASS SSH_ASKPASS GIT_EXTERNAL_DIFF GIT_PAGER PAGER GIT_EDITOR GIT_SEQUENCE_EDITOR GIT_MERGE_AUTOEDIT GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_AUTHOR_DATE GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_COMMITTER_DATE GIT_SSL_NO_VERIFY GIT_SSL_CERT GIT_SSL_KEY GIT_SSL_CAINFO GIT_EXEC_PATH GIT_TEMPLATE_DIR GIT_TRACE GIT_TRACE_PACKET GIT_TRACE_CURL GIT_CURL_VERBOSE) do set "%%V="

echo ==================================================
echo   Publicar nova versao do app FST
echo   O GitHub compila, assina e publica sozinho;
echo   quem tem o app recebe ao abrir.
echo ==================================================
echo.
rem Repara/migra o tauri.conf.json (windows vazio, so NSIS) sem
rem tocar na chave/endereco do updater, e confere a chave de
rem verdade: placeholder/vazia/invalida para aqui (item 4).
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo reparar
if errorlevel 1 ( pause & exit /b 1 )
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo validar-updater
if errorlevel 1 ( pause & exit /b 1 )
powershell -NoProfile -Command "$c=Get-Content -Encoding utf8 'desktop\src-tauri\tauri.conf.json' -Raw | ConvertFrom-Json; Write-Host ('Versao atual: ' + $c.version)"
echo Se uma publicacao anterior parou ANTES do push, digite a
echo MESMA versao de novo: ela retoma de onde parou, sem duplicar.
echo Se o push ja chegou ^(tag ja existe no GitHub^), rodar de novo
echo NAO retoma: release falhada se retoma na aba Actions ^(Re-run
echo jobs ou Run workflow com a tag^); codigo novo = numero maior.
rem Limpa antes do set /p (22): Enter sozinho mantem o valor
rem herdado do ambiente e publicava a versao errada em silencio.
set "VERSAO="
set /p "VERSAO=Nova versao (ex.: 2.19.3): "
if not defined VERSAO ( echo Sem versao, cancelando. & pause & exit /b 1 )

rem findstr nao entende alternancia/grupo: aqui so digitos e pontos
rem (barra injecao no -Versao); zero a esquerda quem recusa e o
rem PUBLICAR-VERSAO.mjs no conferir-publicacao, com a mesma msg.
set "VERSAO=!VERSAO: =!"
echo !VERSAO!| findstr /R "^[0-9][0-9]*\.[0-9][0-9]*\.[0-9][0-9]*$" >nul
if errorlevel 1 (
  echo [ERRO] Versao invalida: "!VERSAO!"
  echo Use o formato X.Y.Z numerico, por exemplo: 2.19.3
  pause
  exit /b 1
)

rem Conferencia completa ANTES de confirmar (itens 7/49): branch,
rem remoto exato do updater, versao crescente ou retomada, tag no
rem GitHub, atraso/divergencia (link publicado), allowlist de
rem arquivos + varredura de segredo. A logica e do
rem PUBLICAR-VERSAO.mjs (testavel), nao deste .bat.
echo.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo conferir-publicacao -Versao %VERSAO%
if errorlevel 1 ( pause & exit /b 1 )
echo.
git status --short
echo.
set "CONFIRMA="
set /p "CONFIRMA=Publicar a v%VERSAO% (commit + tag + push)? Digite S para confirmar: "
set "CONFIRMADO=0"
if /i "!CONFIRMA!"=="S" set "CONFIRMADO=1"
if /i "!CONFIRMA!"=="SIM" set "CONFIRMADO=1"
if "!CONFIRMADO!"=="0" (
  echo Cancelado. Nada foi enviado. ^(O reparo do tauri.conf,
  echo se houve, ficou so neste PC.^)
  pause
  exit /b 0
)
echo.
rem Publica retomavel ANTES do push: grava a versao, commit so de
rem arquivo publicavel, confere a arvore do commit, tag e push
rem atomico main+tag. Falha antes do push: mesma versao de novo.
rem Push ja chegou (tag no GitHub): nao retoma por aqui; Actions
rem Re-run jobs / workflow_dispatch com a tag, ou numero maior.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0PUBLICAR-VERSAO.ps1" -Modo publicar -Versao %VERSAO%
if errorlevel 1 ( pause & exit /b 1 )
echo.
echo ==================================================
echo   Enviado! Acompanhe na aba Actions do repositorio.
echo   A release so vira a mais nova quando estiver
echo   completa e assinada; os apps atualizam ao abrir.
echo ==================================================
pause
exit /b 0
