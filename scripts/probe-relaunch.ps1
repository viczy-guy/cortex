# Probe for #85 (never merged): how soon after the app was closed by force can
# it be opened again? Tries every 8 s for a minute and a half and prints what
# it sees each time; fails if the app never stayed up.
#
#   probe-relaunch.ps1 -Exe <path to cortex-app.exe>
param([Parameter(Mandatory)][string]$Exe)

function Webviews { @(Get-Process msedgewebview2 -ErrorAction SilentlyContinue).Count }
"before: cortex-app running: $(@(Get-Process cortex-app -ErrorAction SilentlyContinue).Count); webview processes: $(Webviews)"
Get-Process cortex-app -ErrorAction SilentlyContinue | Stop-Process -Force
$up = $false
for ($try = 0; $try -lt 12 -and -not $up; $try++) {
  $app = Start-Process -PassThru -FilePath $Exe -RedirectStandardError "relaunch-$try.txt"
  Start-Sleep 6
  $up = -not $app.HasExited
  $said = "$(Get-Content "relaunch-$try.txt" -Raw)" -replace '\s+', ' '
  "try $try, $($try * 8) s after the close: app up = $up; webview processes: $(Webviews); it said: $said"
  if (-not $up) { Start-Sleep 2 }
}
Get-Process cortex-app -ErrorAction SilentlyContinue | Stop-Process -Force
if (-not $up) { "::error::the app never stayed up"; exit 1 }
