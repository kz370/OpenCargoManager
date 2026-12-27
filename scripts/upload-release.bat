@echo off
setlocal EnableExtensions
cd /d "%~dp0.."

rem Publish a GitHub release from the files scripts\build-installer.bat put in release\<version>\:
rem   OpenCargoManager-<version>-setup.exe
rem   OpenCargoManager-<version>-portable-win-x64.zip  (OpenCargoManager.exe + ocm.exe + *.dll)
rem   OpenCargoManager-<version>-SHA256SUMS.txt
rem
rem Usage: scripts\upload-release.bat [tag] [mode]
rem Modes: full = binaries + release notes, notes-only = release notes only,
rem full-force-tag = full, plus move tag onto local main and force-push it.

set "APPNAME=OpenCargoManager"
set "DISTROOT=release"
set "TAG=%~1"
set "MODE=%~2"
if "%MODE%"=="" call :ask_mode || exit /b 1
if /i "%MODE%"=="1" set "MODE=full"
if /i "%MODE%"=="2" set "MODE=notes-only"
if /i "%MODE%"=="3" set "MODE=full-force-tag"
if /i "%MODE%"=="notes" set "MODE=notes-only"
if /i "%MODE%"=="full" goto :mode_ok
if /i "%MODE%"=="notes-only" goto :mode_ok
if /i "%MODE%"=="full-force-tag" goto :mode_ok
echo Unknown mode "%MODE%". Use full, notes-only or full-force-tag.
exit /b 1

:mode_ok
if not "%TAG%"=="" goto :have_tag

set "DIST="
for /f "delims=" %%D in ('dir /b /a-d /o-d /ad "%DISTROOT%\*" 2^>nul') do (
  if not defined DIST if exist "%DISTROOT%\%%D\%APPNAME%-*-setup.exe" (
    set "DIST=%DISTROOT%\%%D"
    set "VERSION=%%D"
  )
)
if not defined DIST (
  echo No %DISTROOT%\<version>\%APPNAME%-*-setup.exe found and no tag given.
  echo Run scripts\build-installer.bat first.
  exit /b 1
)
set "SETUP=%APPNAME%-%VERSION%-setup.exe"
set "TAG=v%VERSION%"
goto :tag_ready

:have_tag
set "VERSION=%TAG%"
if /i "%VERSION:~0,1%"=="v" set "VERSION=%VERSION:~1%"
set "VERSION=%VERSION: =%"
set "VERSION=%VERSION:"=%"
set "TAG=v%VERSION%"
set "DIST=%DISTROOT%\%VERSION%"
set "SETUP=%APPNAME%-%VERSION%-setup.exe"
if /i "%MODE%"=="notes-only" goto :tag_ready
if not exist "%DIST%\%SETUP%" (
  echo No %DIST%\%SETUP% found.
  echo Run scripts\build-installer.bat first.
  exit /b 1
)

:tag_ready
echo Using tag %TAG% (version %VERSION%, mode %MODE%)

set "SETUPPATH=%DIST%\%SETUP%"
set "ZIP=%APPNAME%-%VERSION%-portable-win-x64.zip"
set "ZIPPATH=%TEMP%\%ZIP%"
set "STAGE=%TEMP%\ocm-portable"
set "SUMS=%APPNAME%-%VERSION%-SHA256SUMS.txt"
set "SUMSPATH=%DIST%\%SUMS%"
set "MAIN_EXE=%APPNAME%.exe"
set "CLI_EXE=ocm.exe"

where gh >nul 2>&1 || (echo GitHub CLI "gh" not found. & exit /b 1)
where git >nul 2>&1 || (echo git not found. & exit /b 1)

if /i "%MODE%"=="notes-only" goto :push_it
if not exist "%SETUPPATH%" (echo Missing %SETUPPATH% - run scripts\build-installer.bat first. & exit /b 1)
if not exist "%DIST%\%MAIN_EXE%" (echo Missing %DIST%\%MAIN_EXE% - run scripts\build-installer.bat first. & exit /b 1)
if not exist "%DIST%\%CLI_EXE%" (echo Missing %DIST%\%CLI_EXE% - run scripts\build-installer.bat first. & exit /b 1)

:push_it
echo Pushing HEAD...
git push origin HEAD || (echo Push failed. & exit /b 1)

if /i not "%MODE%"=="full-force-tag" goto :no_force_tag
echo Re-pointing %TAG% at main and force-pushing the tag...
git tag -f "%TAG%" main || (echo git tag -f failed. & exit /b 1)
git push origin "%TAG%" --force || (echo Force-push of %TAG% failed. & exit /b 1)
:no_force_tag

if /i "%MODE%"=="notes-only" goto :notes_only

echo Zipping portable version...
if exist "%STAGE%" rmdir /s /q "%STAGE%"
mkdir "%STAGE%" || (echo Could not create %STAGE%. & exit /b 1)
copy /y "%DIST%\%MAIN_EXE%" "%STAGE%\" >nul || (echo Could not copy %MAIN_EXE%. & exit /b 1)
copy /y "%DIST%\%CLI_EXE%" "%STAGE%\" >nul || (echo Could not copy %CLI_EXE%. & exit /b 1)
for %%d in ("%DIST%\*.dll") do copy /y "%%~d" "%STAGE%\" >nul || (echo Could not copy %%~nxd. & exit /b 1)
if exist "%ZIPPATH%" del /f /q "%ZIPPATH%"
powershell -NoProfile -Command "Compress-Archive -Path (Join-Path $env:STAGE '*') -DestinationPath $env:ZIPPATH -Force" || (echo Zip failed. & exit /b 1)
rmdir /s /q "%STAGE%"

echo Writing %SUMS%...
if exist "%SUMSPATH%" del /f /q "%SUMSPATH%"
for %%f in ("%SETUPPATH%" "%ZIPPATH%") do call :sum_one "%%~f" "%SUMSPATH%" || (echo Checksum failed. & exit /b 1)

:notes_only
set "NOTES=release-notes\%TAG%.md"
gh release view "%TAG%" >nul 2>&1
if errorlevel 1 (
  echo Release %TAG% not found - creating it...
  if exist "%NOTES%" (
    gh release create "%TAG%" --title "%TAG%" --notes-file "%NOTES%" || (echo Create failed. & exit /b 1)
  ) else (
    gh release create "%TAG%" --title "%TAG%" --generate-notes || (echo Create failed. & exit /b 1)
  )
) else (
  echo Release %TAG% exists - updating it.
  if exist "%NOTES%" (
    gh release edit "%TAG%" --notes-file "%NOTES%" || (echo Notes update failed. & exit /b 1)
  )
)

if /i "%MODE%"=="notes-only" goto :notes_done
gh release upload "%TAG%" "%SETUPPATH%" "%ZIPPATH%" "%SUMSPATH%" --clobber || (echo Upload failed. & exit /b 1)

del /f /q "%ZIPPATH%" >nul 2>&1
echo Done. Uploaded %SETUP%, %ZIP% and %SUMS% to %TAG%.
endlocal & exit /b 0

:notes_done
echo Done. Updated notes for %TAG% - no binaries uploaded.
endlocal & exit /b 0

:ask_mode
echo Select upload mode:
echo   1 - full: binaries + release notes
echo   2 - notes-only: release notes only
echo   3 - full-force-tag: binaries + notes, tag re-pointed at main ^(force^)
set "CHOICE="
set /p "CHOICE=Enter 1, 2 or 3 [1]: "
if "%CHOICE%"=="" set "CHOICE=1"
if "%CHOICE%"=="1" set "MODE=full" & exit /b 0
if "%CHOICE%"=="2" set "MODE=notes-only" & exit /b 0
if "%CHOICE%"=="3" set "MODE=full-force-tag" & exit /b 0
if /i "%CHOICE%"=="full" set "MODE=full" & exit /b 0
if /i "%CHOICE%"=="notes-only" set "MODE=notes-only" & exit /b 0
if /i "%CHOICE%"=="full-force-tag" set "MODE=full-force-tag" & exit /b 0
echo Invalid choice. & exit /b 1

:sum_one
set "SH="
for /f "skip=1 delims=" %%h in ('certutil -hashfile "%~1" SHA256 2^>nul') do if not defined SH set "SH=%%h"
if not defined SH exit /b 1
>> "%~2" echo %SH%  %~nx1
set "SH="
exit /b 0
