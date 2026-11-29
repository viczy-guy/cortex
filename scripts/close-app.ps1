# For machines nobody is looking at (CI): close the app the way a test can,
# by force, and wait for its webview processes to go. Until they do (up to a
# minute on a runner) the app cannot be opened again: they hold its data
# folder. The updater never meets this: there the app closes itself first.
Get-Process cortex-app -ErrorAction SilentlyContinue | Stop-Process -Force
$waited = 0
while (@(Get-Process msedgewebview2 -ErrorAction SilentlyContinue).Count -gt 0 -and $waited -lt 120) {
  Start-Sleep 5
  $waited += 5
}
"closed; webview processes gone after about $waited s (left: $(@(Get-Process msedgewebview2 -ErrorAction SilentlyContinue).Count))"
