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
# Modo restringir-acl-chave (pos-2.34.1 item 5): logica so daqui
# (PowerShell/ACL do Windows, sem Node). O icacls antigo removia
# so SIDs amplos (Everyone/Users/...): ACE explicita de OUTRO
# usuario local especifico pre-existente sobrevivia e a
# conferencia (so SIDs amplos) nao detectava — esse usuario
# continuava lendo a chave privada. Agora: heranca cortada,
# TODA ACE removida exceto Allow deste usuario/SYSTEM (que e
# regravado FullControl logo abaixo) e conferencia final
# fail-closed relendo o Get-Acl (ACE de terceiro, ilegivel,
# herdada ou Deny que sobrar = erro, nada segue). Dono
# terceiro tambem barra: dono pode retomar o DACL quando
# quiser, entao preservar dono alheio manteria a chave
# legivel p/ ele. Administrators so vale como DONO (pasta
# criada elevada): ACE de Administrators nao fica — Allow
# alargava p/ qualquer admin local e Deny de Administrators
# (pos-2.35.0 item 26) sobrevivia a limpeza antiga e negava
# o acesso efetivo de quem e admin (grupo deny-only no token
# filtrado do UAC ainda casa com Deny), com a conferencia
# antiga aprovando so por ver o Allow presente. Tirar Deny +
# Allow de Administrators juntos nao amplia nada: admin sem
# ACE continua sem acesso (fora o implicito de dono).
if ($Modo -eq 'restringir-acl-chave') {
  $caminhos = @()
  if ($Versao) { $caminhos += $Versao }
  if ($Argumento2) { $caminhos += $Argumento2 }
  if ($Argumentos) { $caminhos += $Argumentos }
  $caminhos = @($caminhos | Where-Object { $_ })
  if ($caminhos.Count -eq 0) {
    Write-Host '[ERRO] restringir-acl-chave sem caminho.'
    exit 1
  }
  try {
    $meuSid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
    # Donos aceitos (Administrators incluso, pasta elevada);
    # ACE aceita so deste usuario + SYSTEM (item 26).
    $donosPermitidos = @($meuSid, 'S-1-5-18', 'S-1-5-32-544')
    $acesPermitidas = @($meuSid, 'S-1-5-18')
    foreach ($caminho in $caminhos) {
      $item = Get-Item -LiteralPath $caminho -Force -ErrorAction Stop
      $acl = Get-Acl -LiteralPath $caminho -ErrorAction Stop
      $donoSid = ''
      try {
        $donoSid = $acl.Owner.Translate(
          [Security.Principal.SecurityIdentifier]).Value
      } catch { $donoSid = '' }
      if (-not $donoSid -or $donosPermitidos -notcontains $donoSid) {
        throw ("dono de $caminho e outro usuario ($donoSid); " +
          'nao preservo acesso de terceiro a chave. Apague a ' +
          'pasta/arquivo (com backup da chave, se for a sua) ' +
          'ou tome posse e rode de novo.')
      }
      $acl.SetAccessRuleProtection($true, $false)
      foreach ($regra in @($acl.Access)) {
        $sid = ''
        try {
          $sid = $regra.IdentityReference.Translate(
            [Security.Principal.SecurityIdentifier]).Value
        } catch { $sid = '' }
        # So fica Allow deste usuario/SYSTEM (regravado abaixo);
        # Deny de qualquer um sai, inclusive Administrators
        # (item 26: Deny do grupo negava o dono admin e a
        # conferencia nao media acesso efetivo).
        $remover = (-not $sid) -or
          ($acesPermitidas -notcontains $sid) -or
          ($regra.AccessControlType -eq 'Deny')
        if ($remover) { [void]$acl.RemoveAccessRuleSpecific($regra) }
      }
      $heranca = 'None'
      if ($item.PSIsContainer) {
        $heranca = 'ContainerInherit,ObjectInherit'
      }
      foreach ($sid in @($meuSid, 'S-1-5-18')) {
        $nova = New-Object Security.AccessControl.FileSystemAccessRule(
          (New-Object Security.Principal.SecurityIdentifier($sid)),
          'FullControl', $heranca, 'None', 'Allow')
        $acl.SetAccessRule($nova)
      }
      Set-Acl -LiteralPath $caminho -AclObject $acl -ErrorAction Stop
      # Conferencia fail-closed do acesso EFETIVO (item 26):
      # rele do disco e exige heranca protegida, nenhuma ACE
      # herdada/de terceiro/ilegivel, NENHUM Deny (Deny de
      # grupo do usuario nega mesmo com Allow presente) e
      # Allow FullControl de verdade p/ este usuario + SYSTEM
      # valendo neste objeto (sem InheritOnly) e, em pasta,
      # herdavel p/ subpasta/arquivo (a chave dentro dela).
      $conferida = Get-Acl -LiteralPath $caminho -ErrorAction Stop
      if (-not $conferida.AreAccessRulesProtected) {
        throw "heranca continua ativa em $caminho"
      }
      $completo = [int][Security.AccessControl.FileSystemRights]::FullControl
      $somenteHerdar = [int][Security.AccessControl.PropagationFlags]::InheritOnly
      $herdaPasta = [int][Security.AccessControl.InheritanceFlags]::ContainerInherit
      $herdaArquivo = [int][Security.AccessControl.InheritanceFlags]::ObjectInherit
      $efetivos = @()
      foreach ($regra in @($conferida.Access)) {
        if ($regra.IsInherited) {
          throw "ACE herdada sobrou em $caminho"
        }
        $sid = ''
        try {
          $sid = $regra.IdentityReference.Translate(
            [Security.Principal.SecurityIdentifier]).Value
        } catch { $sid = '' }
        if (-not $sid -or $acesPermitidas -notcontains $sid) {
          throw "ACE de terceiro ($sid) sobrou em $caminho"
        }
        if ($regra.AccessControlType -eq 'Deny') {
          throw "Deny ($sid) sobrou em $caminho e negaria o acesso efetivo"
        }
        $direitos = [int]$regra.FileSystemRights
        $propagacao = [int]$regra.PropagationFlags
        $herancaAce = [int]$regra.InheritanceFlags
        if (($direitos -band $completo) -eq $completo -and
            ($propagacao -band $somenteHerdar) -eq 0 -and
            (-not $item.PSIsContainer -or
              (($herancaAce -band $herdaPasta) -ne 0 -and
               ($herancaAce -band $herdaArquivo) -ne 0))) {
          $efetivos += $sid
        }
      }
      if ($efetivos -notcontains $meuSid -or
          $efetivos -notcontains 'S-1-5-18') {
        throw "acesso efetivo (FullControl) deste usuario/SYSTEM nao confirmado em $caminho"
      }
    }
    exit 0
  } catch {
    Write-Host "[ERRO] ACL da chave: $($_.Exception.Message)"
    exit 1
  }
}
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
