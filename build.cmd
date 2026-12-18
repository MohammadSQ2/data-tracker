@echo off
setlocal
rem Build Data Tracker (Tauri v2 / Rust) - Release x64
rem Requires: MSVC toolset + Windows SDK (installed), Rust stable msvc, WebView2 runtime.

call "C:\Program Files\Microsoft Visual Studio\18\Enterprise\Common7\Tools\VsDevCmd.bat" -arch=amd64 -host_arch=amd64 >nul
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

cd /d "%~dp0"
cargo build --release
if errorlevel 1 exit /b 1

echo.
echo Built: %~dp0target\release\glasswire-rs.exe
endlocal
