# New UI updater. Run by the "NewUI Updater" scheduled task, which the installer registers with
# highest privileges, so updates install without the Windows "Yes" prompt.
# It only ever installs the installer published on New UI's own GitHub release.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

$release = 'https://github.com/ninjasam111411/Seelen-UI-edited/releases/download/edited-latest'
# <install folder>\update: only administrators can write there
$installDir = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$dir = Join-Path $installDir 'update'
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$log = Join-Path $dir 'last-update.log'
$done = Join-Path $dir 'done.txt'

try {
  "$(Get-Date -Format s) downloading" | Set-Content $log
  $setup = Join-Path $dir 'Seelen-UI-Edited-Setup.exe'
  Invoke-WebRequest -Uri "$release/Seelen-UI-Edited-Setup.exe" -OutFile $setup -UseBasicParsing
  if ((Get-Item $setup).Length -lt 1MB) { throw 'installer download too small' }
  "$(Get-Date -Format s) installing" | Add-Content $log
  $p = Start-Process -FilePath $setup -ArgumentList '/S', '/UPDATE' -Wait -PassThru
  "$(Get-Date -Format s) installer exit code $($p.ExitCode)" | Add-Content $log
} catch {
  "$(Get-Date -Format s) failed: $_" | Add-Content $log
} finally {
  # tells the waiting helper (not elevated) that it can open New UI again
  Get-Date -Format s | Set-Content $done
}
