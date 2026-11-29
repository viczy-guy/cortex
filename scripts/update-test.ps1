# Update test of an installed Ferlo on Windows, for machines nobody is looking
# at (CI): after this build's installer ran over an install of the last
# release, the way the updater runs it, is there ONE install, with what the
# old one saved? Prints every check and fails if any did not hold.
#
#   scripts/update-test.ps1 -Installer nsis|msi [-Started]
#
# The app was called Cortex up to 0.10 and the installers know an install by
# the product's name: without `src-tauri/windows/` the update leaves two apps
# (#85). Its data folder keeps the old name.
#
# -Started: the installer was asked to start the app, as the updater asks. The
# app must then be running from the install folder and answer through the
# relay the old install left, with the rule saved before; and "open at login",
# which the .msi leaves for the app to refresh on launch, must point at it.
param(
  [Parameter(Mandatory)][ValidateSet('nsis', 'msi')][string]$Installer,
  [switch]$Started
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
  $places = 'Programs', 'Desktop'
} else {
  $old = "$env:ProgramFiles\Cortex"; $new = "$env:ProgramFiles\Ferlo"
  $places = 'CommonPrograms', 'Programs', 'CommonDesktopDirectory', 'Desktop'
}
Check (Test-Path "$new\cortex-app.exe") "the app is in $new"
# What the Task Manager and "Open with" show for the running app.
$named = (Get-Item "$new\cortex-app.exe" -ErrorAction SilentlyContinue).VersionInfo
Check ($named.FileDescription -eq 'Ferlo' -and $named.ProductName -eq 'Ferlo') "the app's file says Ferlo: $($named.FileDescription), $($named.ProductName)"
Check (-not (Test-Path "$old\cortex-app.exe")) "no app is left in $old"
Check (-not (Test-Path "$old\uninstall.exe")) "no uninstaller is left in $old"
# The setup's old folder stays: the app's data lives in it.
if ($Installer -eq 'msi') { Check (-not (Test-Path $old)) "the old install folder is gone: $old" }

# The old install was a silent one, which puts a shortcut on the desktop too.
$links = Get-ChildItem ($places | ForEach-Object { [Environment]::GetFolderPath($_) }) -Recurse -Filter *.lnk -ErrorAction SilentlyContinue |
  Where-Object { $_.Name -match 'Cortex|Ferlo' }
"Shortcuts: " + (($links | ForEach-Object FullName) -join ', ')
Check ([bool]($links | Where-Object { $_.Name -eq 'Ferlo.lnk' -and $_.FullName -match 'Start Menu' })) 'the Start menu has Ferlo'
Check ([bool]($links | Where-Object { $_.Name -eq 'Ferlo.lnk' -and $_.FullName -match 'Desktop' })) 'the desktop has Ferlo, as the old install had its shortcut there'
Check (-not ($links | Where-Object Name -match 'Cortex')) 'no shortcut is left under the old name'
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
if ($Started) {
  $deadline = (Get-Date).AddSeconds(45)
  do {
    Start-Sleep 2
    $app = Get-Process cortex-app -ErrorAction SilentlyContinue | Where-Object Path -eq "$new\cortex-app.exe"
  } until ($app -or (Get-Date) -gt $deadline)
  Check ([bool]$app) 'the installer started the new app'
  $relay = "$data\bin\cortex-hook.exe"
  # The app copies its relay and opens its pipe a moment after it starts.
  $answer = ''
  for ($try = 0; $try -lt 15 -and "$answer" -notmatch '"behavior":"allow"'; $try++) {
    Start-Sleep 2
    if (-not (Test-Path $relay)) { continue }
    '{"hook_event_name":"SessionStart","session_id":"probe"}' | & $relay | Out-Null
    $answer = '{"hook_event_name":"PermissionRequest","session_id":"probe","tool_name":"Bash","tool_input":{"command":"cargo test"}}' | & $relay
  }
  Check ("$answer" -match '"behavior":"allow"') "the app answers through the relay, with the rule saved before: $answer"
  Start-Sleep 5
  Check ([bool](Get-Process cortex-app -ErrorAction SilentlyContinue)) 'the app is still running'
  $run = (Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run' -ErrorAction SilentlyContinue).Cortex
  "Open at login, after the launch: $run"
}
if ($Installer -eq 'nsis' -or $Started) {
  Check ($run -eq "`"$new\cortex-app.exe`" --autostart") 'open at login starts the new app'
} else {
  Check ([bool]$run) 'open at login is still on (the app refreshes its path on launch)'
}

if ($failed) { exit 1 }
