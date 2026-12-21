@echo off
chcp 65001 >nul
title FST - tirar o LIGAR-FST.bat do GitHub
cd /d "%~dp0"
setlocal

echo ==================================================
echo   Tirar o LIGAR-FST.bat do repositorio publico
echo   O arquivo CONTINUA no seu PC, so sai do GitHub.
echo   ATENCAO: o historico antigo continua no GitHub,
echo   por isso trocar as senhas e o passo principal.
echo ==================================================
echo.

git rev-parse --is-inside-work-tree >nul 2>nul
if errorlevel 1 (
  echo [ERRO] Esta pasta nao e o repositorio do FST.
  echo Coloque este arquivo na pasta fst-discord-v2 e rode de novo.
  pause
  exit /b 1
)

git ls-files -- "LIGAR*.bat" "LIGAR*.cmd" "ligar*.bat" "ligar*.cmd" | findstr . >nul
if errorlevel 1 (
  echo Nenhum arquivo LIGAR esta no GitHub. Nada a fazer.
  pause
  exit /b 0
)

echo Arquivos que sairao do GitHub ^(ficam no seu PC^):
git ls-files -- "LIGAR*.bat" "LIGAR*.cmd" "ligar*.bat" "ligar*.cmd"
echo.
set "CONFIRMA="
set /p "CONFIRMA=Confirmar a remocao do GitHub (commit + push)? Digite S: "
if /i not "%CONFIRMA%"=="S" if /i not "%CONFIRMA%"=="SIM" (
  echo Cancelado. Nada foi alterado.
  pause
  exit /b 0
)

rem Se ja houver algo preparado para commit, para para nao misturar.
git diff --cached --name-only | findstr . >nul
if not errorlevel 1 (
  echo [ERRO] Ja ha arquivos preparados para outro commit:
  git diff --cached --name-only
  echo Publique ou desfaca isso antes de rodar a limpeza.
  pause
  exit /b 1
)

git rm --cached --ignore-unmatch -- "LIGAR*.bat" "LIGAR*.cmd" "ligar*.bat" "ligar*.cmd"
if errorlevel 1 (
  echo [ERRO] Nao consegui tirar do indice do git.
  pause
  exit /b 1
)

git commit -m "Remove atalho local com senhas do repositorio"
if errorlevel 1 (
  echo [ERRO] O commit falhou. Nada foi enviado.
  pause
  exit /b 1
)

git push origin main
if errorlevel 1 (
  echo [ERRO] O push falhou. Confira o login do GitHub e rode: git push origin main
  pause
  exit /b 1
)

echo.
echo ==================================================
echo   Pronto: o LIGAR-FST.bat saiu da pagina do GitHub
echo   e continua funcionando no seu PC.
echo   Lembre: o historico antigo ainda guarda a versao
echo   velha - as senhas novas e que protegem o FST.
echo ==================================================
pause
