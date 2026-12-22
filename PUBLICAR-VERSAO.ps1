# Auxiliar do PUBLICAR-ATUALIZACAO.bat / COMPILAR-APP.bat.
# A logica mora no PUBLICAR-VERSAO.mjs (Node, ja e dependencia do
# desktop): o leitor de JSON do PowerShell 5.1 recusava
# package-lock.json valido e a publicacao parava. Este arquivo so
# repassa a chamada, mantendo a interface antiga dos .bat.
param(
  [Parameter(Mandatory = $true)][string]$Modo,
  [string]$Versao = ''
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$node = Get-Command node -ErrorAction SilentlyContinue
if (-not $node) {
  Write-Host '[ERRO] Node nao encontrado no PATH. Instale o Node (nodejs.org) e tente de novo; nada foi publicado.'
  exit 1
}
& node (Join-Path $PSScriptRoot 'PUBLICAR-VERSAO.mjs') $Modo $Versao
exit $LASTEXITCODE
