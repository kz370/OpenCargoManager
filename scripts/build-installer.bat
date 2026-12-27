@echo off
setlocal EnableExtensions
rem Build the OpenCargoManager frontend, desktop executable, CLI, and Inno Setup installer.
rem Usage: scripts\build-installer.bat [full|inno]  (no arg = ask).

set "ROOT=%~dp0..\"
set "APPNAME=OpenCargoManager"
set "CARGO_PKG=open-cargo-manager"
set "CARGO_BIN=ocm"
set "CLI_PKG=ocm-cli"
set "CLI_BIN=ocmc"
set "UI=%ROOT%app"
set "TARGET=%ROOT%target\release"
set "EXE=%TARGET%\%CARGO_BIN%.exe"
set "CLI_EXE=%TARGET%\%CLI_BIN%.exe"
set "DISTROOT=%ROOT%release"

set "VERSION="
for /f "tokens=2 delims==" %%v in ('findstr /b /c:"version = " "%ROOT%Cargo.toml"') do if not defined VERSION set "VERSION=%%~v"
set "VERSION=%VERSION: =%"
set "VERSION=%VERSION:"=%"
if not defined VERSION set "VERSION=0.1.0"

set "DIST=%DISTROOT%\%VERSION%"
set "STAGED=%DIST%\%CARGO_BIN%.exe"
set "STAGED_CLI=%DIST%\%CLI_BIN%.exe"

echo.
echo === %APPNAME% %VERSION% ===
echo.

set "MODE=%~1"
if "%MODE%"=="" call :ask_mode || goto :fail
if /i "%MODE%"=="1" set "MODE=full"
if /i "%MODE%"=="2" set "MODE=inno"
if /i "%MODE%"=="full" goto :mode_ok
if /i "%MODE%"=="inno" goto :mode_ok
echo Unknown mode "%MODE%". Use full or inno.
goto :fail

:mode_ok
if /i "%MODE%"=="inno" goto :inno_only

echo [0/4] Checking tools...
where cargo >nul 2>nul
if errorlevel 1 (
  echo [x] Problem: cargo not found. Install Rust from https://rustup.rs.
  goto :fail
)
where node >nul 2>nul
if errorlevel 1 (
  echo [x] Problem: node not found. Install Node.js LTS from https://nodejs.org.
  goto :fail
)
where pnpm >nul 2>nul
if errorlevel 1 (
  echo [x] Problem: pnpm not found. Enable it via corepack or npm i -g pnpm.
  goto :fail
)
if not exist "%UI%\package.json" (
  echo [x] Problem: app\package.json missing. Run from a full repo checkout.
  goto :fail
)
call :app_running
if not errorlevel 1 (
  echo [x] Problem: %APPNAME% is running - check the system tray.
  echo     Fix: right-click the tray icon, Quit, then run this again.
  goto :fail
)
echo       tools ok (cargo, node, pnpm).

set /a JOBS=%NUMBER_OF_PROCESSORS% / 2
if %JOBS% LSS 1 set JOBS=1
if defined BUILD_JOBS set JOBS=%BUILD_JOBS%

echo [1/4] Building frontend...
pushd "%UI%"
call pnpm install
if errorlevel 1 (
  popd
  echo [x] Problem: pnpm install failed.
  goto :fail
)
call pnpm build
if errorlevel 1 (
  popd
  echo [x] Problem: frontend build failed.
  goto :fail
)
popd
if not exist "%UI%\dist\index.html" (
  echo [x] Problem: app\dist\index.html missing after build.
  goto :fail
)

echo [2/4] Building release executables (%JOBS% build jobs)...
pushd "%ROOT%"
cargo build -p %CARGO_PKG% --release --features custom-protocol --jobs %JOBS%
set "BUILD_ERR=%ERRORLEVEL%"
if "%BUILD_ERR%"=="0" (
  cargo build -p %CLI_PKG% --release --jobs %JOBS%
  set "BUILD_ERR=%ERRORLEVEL%"
)
popd
if not "%BUILD_ERR%"=="0" (
  echo [x] Problem: cargo build failed.
  goto :fail
)
if not exist "%EXE%" (
  echo [x] Problem: %CARGO_BIN%.exe missing from target\release.
  goto :fail
)
if not exist "%CLI_EXE%" (
  echo [x] Problem: %CLI_BIN%.exe missing from target\release.
  goto :fail
)

:stage_and_pack
call :app_running
if not errorlevel 1 (
  echo [x] Problem: %APPNAME% is running - check the system tray.
  echo     Fix: right-click the tray icon, Quit, then run this again.
  goto :fail
)
if not exist "%DIST%" mkdir "%DIST%"
call :copy_retry "%EXE%" "%STAGED%" || goto :fail
call :copy_retry "%CLI_EXE%" "%STAGED_CLI%" || goto :fail
for %%d in ("%TARGET%\*.dll") do if exist "%%~d" (
  call :copy_retry "%%~d" "%DIST%\%%~nxd" || goto :fail
)
echo       portable exe: "%STAGED%"

echo [3/4] Looking for Inno Setup...
set "ISCC="
for %%p in ("%ProgramFiles%\Inno Setup 7\ISCC.exe" "%ProgramFiles(x86)%\Inno Setup 7\ISCC.exe" "%ProgramFiles%\Inno Setup 6\ISCC.exe" "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" "%LocalAppData%\Programs\Inno Setup 7\ISCC.exe" "%LocalAppData%\Programs\Inno Setup 6\ISCC.exe") do (
  if not defined ISCC if exist "%%~p" set "ISCC=%%~p"
)
if not defined ISCC for /f "delims=" %%p in ('where iscc 2^>nul') do if not defined ISCC set "ISCC=%%p"
if not defined ISCC (
  echo [!] Inno Setup not found, so no setup file was made.
  echo     Install it from https://jrsoftware.org/isdl.php and run this again.
  goto :verify
)

echo [4/4] Creating installer...
"%ISCC%" /Q "/DAppVersion=%VERSION%" "/DSourceExe=%STAGED%" "/DLibDir=%DIST%" "/DOutputDir=%DIST%" "%ROOT%installer\open-cargo-manager.iss"
if errorlevel 1 (
  echo [x] Problem: Inno Setup failed.
  goto :fail
)

:verify
set "SETUP=%DIST%\%APPNAME%-%VERSION%-setup.exe"
set "PORTABLE=%DIST%\%APPNAME%-%VERSION%-portable-win-x64.zip"
if not exist "%STAGED%" (echo [x] Missing "%STAGED%" & goto :fail)
if not exist "%STAGED_CLI%" (echo [x] Missing "%STAGED_CLI%" & goto :fail)
if defined ISCC if not exist "%SETUP%" (echo [x] Missing "%SETUP%" & goto :fail)

echo [+] Creating portable archive...
powershell -NoProfile -Command "$p=Join-Path $env:TEMP 'ocm-portable'; if (Test-Path $p) { Remove-Item $p -Recurse -Force }; New-Item -ItemType Directory -Force -Path $p | Out-Null; Copy-Item '%STAGED%','%STAGED_CLI%' -Destination $p -Force; Get-ChildItem '%DIST%\*.dll' -ErrorAction SilentlyContinue | Copy-Item -Destination $p -Force; if (Test-Path '%PORTABLE%') { Remove-Item '%PORTABLE%' -Force }; Compress-Archive -Path \"$p\*\" -DestinationPath '%PORTABLE%' -CompressionLevel Optimal"
if errorlevel 1 (
  echo [x] Problem: could not create portable zip.
  goto :fail
)

echo.
echo       Artifacts:
for %%f in ("%STAGED%" "%STAGED_CLI%" "%PORTABLE%") do if exist "%%~f" echo       %%~nxf - %%~zf bytes
if exist "%SETUP%" for %%f in ("%SETUP%") do echo       %%~nxf - %%~zf bytes
echo.
echo       SHA-256:
for %%f in ("%STAGED%" "%STAGED_CLI%" "%PORTABLE%") do if exist "%%~f" call :show_hash "%%~f"
if exist "%SETUP%" call :show_hash "%SETUP%"
echo.
echo === Done: %APPNAME% %VERSION% ===
echo     Run:       "%STAGED%"
echo     Portable:  "%PORTABLE%"
if exist "%SETUP%" echo     Installer: "%SETUP%"
echo     Publish:   scripts\upload-release.bat v%VERSION%
echo.
exit /b 0

:inno_only
echo [inno] Skipping rebuild - staging prebuilt exes from target\release...
goto :stage_and_pack

:ask_mode
echo Select build mode:
echo   1 - full: rebuild UI + exes + installer
echo   2 - inno: installer only from prebuilt exes
set "CHOICE="
set /p "CHOICE=Enter 1 or 2 [1]: "
if "%CHOICE%"=="" set "CHOICE=1"
if "%CHOICE%"=="1" set "MODE=full" & exit /b 0
if "%CHOICE%"=="2" set "MODE=inno" & exit /b 0
if /i "%CHOICE%"=="full" set "MODE=full" & exit /b 0
if /i "%CHOICE%"=="inno" set "MODE=inno" & exit /b 0
echo Invalid choice. & exit /b 1

:show_hash
set "SH_HASH="
for /f "skip=1 delims=" %%h in ('certutil -hashfile "%~1" SHA256 2^>nul') do if not defined SH_HASH set "SH_HASH=%%h"
if defined SH_HASH (echo       %SH_HASH%  %~nx1) else (echo       hash failed for %~nx1)
set "SH_HASH="
exit /b 0

:app_running
for %%n in ("%APPNAME%.exe" "%CARGO_BIN%.exe") do (
  tasklist /FI "IMAGENAME eq %%~n" 2>nul | find /I "%%~n" >nul
  if not errorlevel 1 exit /b 0
)
exit /b 1

:copy_retry
set "CR_SRC=%~1"
set "CR_DST=%~2"
for /l %%r in (1,1,4) do (
  copy /y "%CR_SRC%" "%CR_DST%" >nul 2>&1
  if not errorlevel 1 exit /b 0
  if "%%r"=="4" (
    echo [x] Problem: could not write "%CR_DST%".
    echo     Cause: file locked - app still running or antivirus hold.
    exit /b 1
  )
  ping -n 4 127.0.0.1 >nul 2>&1
)
exit /b 1

:fail
echo.
exit /b 1
