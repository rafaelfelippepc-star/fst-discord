# Auxiliar dos .bat de publicacao/preparacao/compilacao.
# A logica mora no PUBLICAR-VERSAO.mjs (Node, ja e dependencia do
# desktop): o leitor de JSON do PowerShell 5.1 recusava
# package-lock.json valido e a publicacao parava. Este arquivo so
# repassa a chamada, mantendo a interface antiga dos .bat
# (-Modo X -Versao Y) e aceitando argumentos extras (-Argumentos).
param(
  [Parameter(Mandatory = $true)][string]$Modo,
  [string]$Versao = '',
  [string]$Argumento2 = '',
  [string[]]$Argumentos = @()
)
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
$node = Get-Command node -ErrorAction SilentlyContinue
if (-not $node) {
  Write-Host '[ERRO] Node nao encontrado no PATH. Instale o Node (nodejs.org) e tente de novo; nada foi publicado.'
  exit 1
}
$nodeVersao = (& node -v 2>$null)
if ($nodeVersao -notmatch '^v(2[0-9]|[3-9][0-9]|[1-9][0-9][0-9]+)\.') {
  Write-Host "[ERRO] Node $nodeVersao encontrado, mas a publicacao precisa de Node 20 ou mais novo. Nada foi publicado."
  exit 1
}
$extras = @()
if ($Versao) { $extras += $Versao }
if ($Argumento2) { $extras += $Argumento2 }
if ($Argumentos) { $extras += $Argumentos }
& node (Join-Path $PSScriptRoot 'PUBLICAR-VERSAO.mjs') $Modo @extras
exit $LASTEXITCODE
