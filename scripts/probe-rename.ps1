# Probe for #85 (never merged): after the "Ferlo" installer ran over an install
# of "Cortex" 0.10.0, is there one install, under the new name, with what the
# old one saved? Prints every check and fails if any did not hold.
#
#   probe-rename.ps1 -Installer nsis|msi [-AfterLaunch]
#
# -AfterLaunch also checks "open at login", which the .msi leaves for the app
# to refresh on its first launch.
param(
  [Parameter(Mandatory)][ValidateSet('nsis', 'msi')][string]$Installer,
  [switch]$AfterLaunch
)

$failed = $false
function Check([bool]$ok, [string]$what) {
  if ($ok) { "ok    $what" } else { "::error::$what"; $script:failed = $true }
}

$data = "$env:LOCALAPPDATA\Cortex"
$uninstall = 'Microsoft\Windows\CurrentVersion\Uninstall'
$listed = Get-ItemProperty "HKCU:\Software\$uninstall\*", "HKLM:\SOFTWARE\$uninstall\*", "HKLM:\SOFTWARE\WOW6432Node\$uninstall\*" -ErrorAction SilentlyContinue |
  Where-Object { $_.DisplayName -in 'Cortex', 'Ferlo' }
"Installed apps: " + (($listed | ForEach-Object { "$($_.DisplayName) $($_.DisplayVersion)" }) -join ', ')
Check (@($listed).Count -eq 1 -and $listed.DisplayName -eq 'Ferlo') 'the installed apps list one app, Ferlo'

if ($Installer -eq 'nsis') {
  $old = "$env:LOCALAPPDATA\Cortex"; $new = "$env:LOCALAPPDATA\Ferlo"
  $menus = @([Environment]::GetFolderPath('Programs'))
} else {
  $old = "$env:ProgramFiles\Cortex"; $new = "$env:ProgramFiles\Ferlo"
  $menus = @([Environment]::GetFolderPath('CommonPrograms'), [Environment]::GetFolderPath('Programs'))
}
Check (Test-Path "$new\cortex-app.exe") "the app is in $new"
Check (-not (Test-Path "$old\cortex-app.exe")) "the old app is gone from $old"
Check (-not (Test-Path "$old\uninstall.exe")) 'the old uninstaller is gone'

$links = Get-ChildItem $menus -Recurse -Filter *.lnk -ErrorAction SilentlyContinue
"Start menu: " + (($links | Where-Object { $_.Name -match 'Cortex|Ferlo' } | ForEach-Object FullName) -join ', ')
Check ([bool]($links | Where-Object Name -eq 'Ferlo.lnk')) 'the Start menu has Ferlo'
Check (-not ($links | Where-Object Name -eq 'Cortex.lnk')) 'the Start menu has no Cortex'
$shell = New-Object -ComObject WScript.Shell
foreach ($link in $links | Where-Object Name -eq 'Ferlo.lnk') {
  $target = $shell.CreateShortcut($link.FullName).TargetPath
  Check ($target -eq "$new\cortex-app.exe") "the shortcut opens the new app: $target"
}

foreach ($file in 'prefs.json', 'rules.json', 'bin\cortex-hook.exe') {
  Check (Test-Path "$data\$file") "what the app saved is still there: $file"
}

$run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).Cortex
"Open at login: $run"
if ($Installer -eq 'nsis' -or $AfterLaunch) {
  Check ($run -eq "`"$new\cortex-app.exe`" --autostart") 'open at login starts the new app'
} else {
  Check ([bool]$run) 'open at login is still on (the app refreshes its path on launch)'
}

if ($failed) { exit 1 }
