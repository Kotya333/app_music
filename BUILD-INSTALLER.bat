<<<<<<< HEAD
@echo off
cd /d "%~dp0"
title YMR - Build installer
echo ==========================================
echo   YMR installer build (NSIS)
echo ==========================================
echo.
echo [1/3] Installing dependencies (npm install)...
call npm install
if errorlevel 1 goto fail
echo.
echo [2/3] Building app and installer (npx tauri build)...
echo       First build may take several minutes.
echo       Tauri will download NSIS automatically.
call npx tauri build
if errorlevel 1 goto fail
echo.
echo [3/3] Done!
echo.
echo Installer is here:
echo   %~dp0src-tauri\target\release\bundle\nsis\
echo.
echo Portable exe is here:
echo   %~dp0src-tauri\target\release\YMR.exe
echo.
pause
exit /b 0

:fail
echo.
echo BUILD FAILED. Copy the last lines above and send them.
pause
exit /b 1
=======
@echo off
cd /d "%~dp0"
title YMR - Build installer
echo ==========================================
echo   YMR installer build (NSIS)
echo ==========================================
echo.
echo [1/3] Installing dependencies (npm install)...
call npm install
if errorlevel 1 goto fail
echo.
echo [2/3] Building app and installer (npx tauri build)...
echo       First build may take several minutes.
echo       Tauri will download NSIS automatically.
call npx tauri build
if errorlevel 1 goto fail
echo.
echo [3/3] Done!
echo.
echo Installer is here:
echo   %~dp0src-tauri\target\release\bundle\nsis\
echo.
echo Portable exe is here:
echo   %~dp0src-tauri\target\release\YMR.exe
echo.
pause
exit /b 0

:fail
echo.
echo BUILD FAILED. Copy the last lines above and send them.
pause
exit /b 1
>>>>>>> 780b492f248cd72bfe7110a5e0504eba3e987893
