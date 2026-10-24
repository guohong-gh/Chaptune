@echo off
setlocal
cd /d "%~dp0"
echo Chaptune P-09 test credential input
echo.
echo This writes the test SESSDATA to Windows Credential Manager.
echo The input is hidden and the value is never printed.
echo Use a disposable test account, not your main account.
echo.
target\release\auth-probe.exe write
echo.
target\release\auth-probe.exe status
echo.
echo Expected status: present. If absent, the write failed; do not paste SESSDATA here.
pause
