@echo off
setlocal
set "APP=%~dp0..\target\release\chaptune.exe"
if not exist "%APP%" (
  echo Release app not found: %APP%
  echo Build it first with: npm run tauri build -- --no-bundle
  pause
  exit /b 1
)
start "" "%APP%" --diagnostics
echo Diagnostics mode enabled. Run the account test, then close the app.
echo Double-click show-diagnostics.cmd to see the report.
