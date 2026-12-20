# Run by the installer (which already has administrator rights): registers the task that lets
# New UI update itself later without asking Windows for permission each time.
$ErrorActionPreference = 'Stop'
$script = Join-Path $PSScriptRoot 'newui-update.ps1'
$action = New-ScheduledTaskAction -Execute 'powershell.exe' `
  -Argument "-NoProfile -NonInteractive -WindowStyle Hidden -ExecutionPolicy Bypass -File `"$script`""
$principal = New-ScheduledTaskPrincipal -UserId "$env:USERDOMAIN\$env:USERNAME" -LogonType Interactive -RunLevel Highest
$settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries `
  -ExecutionTimeLimit (New-TimeSpan -Minutes 30) -MultipleInstances IgnoreNew
Register-ScheduledTask -TaskName 'NewUI Updater' -Action $action -Principal $principal `
  -Settings $settings -Description 'Installs New UI updates from its GitHub release.' -Force | Out-Null
