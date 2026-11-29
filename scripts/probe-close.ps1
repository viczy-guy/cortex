# Probe for #85 (never merged): close the app and wait for its webview
# processes to go. Closed by force, the app cannot be opened again while they
# live, which takes up to a minute on these machines, whatever its name
# (the control job shows it with the published 0.10.0).
Get-Process cortex-app -ErrorAction SilentlyContinue | Stop-Process -Force
$waited = 0
while (@(Get-Process msedgewebview2 -ErrorAction SilentlyContinue).Count -gt 0 -and $waited -lt 120) {
  Start-Sleep 5
  $waited += 5
}
"closed; webview processes gone after about $waited s (left: $(@(Get-Process msedgewebview2 -ErrorAction SilentlyContinue).Count))"
