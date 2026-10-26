$ErrorActionPreference = "Stop"

$log = Join-Path $env:APPDATA "com.chaptune.app\logs\chaptune.log"
if (-not (Test-Path $log)) {
    Write-Host "Log not found: $log"
    Write-Host "Run run-diagnostics.cmd first, then perform the account test."
    exit 1
}

$lines = Get-Content $log | Select-String 'event="diag_api_|event="diag_media_'
if (-not $lines) {
    Write-Host "No diagnostic records found."
    Write-Host "Make sure the app was started with run-diagnostics.cmd."
    exit 0
}

Write-Host "Recent diagnostic records (no Cookie values or signed URLs):"
Write-Host "-------------------------------------------------------------"
$lines | Select-Object -Last 120 | ForEach-Object { $_.Line }
Write-Host "-------------------------------------------------------------"
Write-Host "Copy the lines above when reporting. Do not paste Cookie/SESSDATA."
