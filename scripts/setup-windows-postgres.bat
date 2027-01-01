@echo off
setlocal
REM Counts -- Turnkey Windows PostgreSQL Server Launcher
REM Right-click and choose "Run as administrator" (or double-click to auto-elevate).

net session >nul 2>&1
if %errorlevel% neq 0 (
    echo Requesting Administrator privileges...
    powershell -NoProfile -ExecutionPolicy Bypass -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
    exit /b
)

echo Launching Counts Windows PostgreSQL Setup...
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0setup-windows-postgres.ps1" %*
echo.
pause
