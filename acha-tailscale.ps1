# Acha o tailscale.exe (busca reserva do INICIAR-COM-LINK.bat).
# Imprime no stdout o primeiro caminho valido; nada se nao achar.
# Arquivo proprio (2.40.25): inline no .bat, as aspas escapadas
# quebravam o parse do cmd ("-replace foi inesperado") e a
# janela fechava sem erro nem pause.
$ErrorActionPreference = 'SilentlyContinue'
$c = @()
foreach ($r in 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*',
               'HKLM:\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\*',
               'HKCU:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*') {
  Get-ItemProperty $r | Where-Object {
    $_.DisplayName -like 'Tailscale*' -and $_.InstallLocation
  } | ForEach-Object { $c += (Join-Path $_.InstallLocation 'tailscale.exe') }
}
$sv = Get-CimInstance Win32_Service -Filter "Name='Tailscale'"
if ($sv -and $sv.PathName) {
  $exe = ($sv.PathName -replace '^"([^"]+)".*', '$1') -replace '^(.*\.exe).*$', '$1'
  $d = Split-Path $exe -Parent
  if ($d) { $c += (Join-Path $d 'tailscale.exe') }
}
Get-CimInstance Win32_Process -Filter "Name='tailscale-ipn.exe' OR Name='tailscaled.exe'" |
  ForEach-Object {
    if ($_.ExecutablePath) {
      $c += (Join-Path (Split-Path $_.ExecutablePath -Parent) 'tailscale.exe')
    }
  }
$g = Get-Command tailscale.exe
if ($g) { $c += $g.Source }
$aqui = (Get-Location).Path + '\'
$c | Where-Object {
  $_ -and (Test-Path -LiteralPath $_) -and
  -not $_.StartsWith($aqui, [StringComparison]::OrdinalIgnoreCase)
} | Select-Object -First 1
exit 0
