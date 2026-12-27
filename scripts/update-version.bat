@echo off
setlocal EnableExtensions
rem ============================================================================
rem OpenCargoManager Version Update Script
rem
rem Updates the version across all project manifests, lockfiles, changelog,
rem release notes, and documentation:
rem   - Cargo.toml ([workspace.package] version)
rem   - app/src-tauri/tauri.conf.json (version)
rem   - app/package.json (version)
rem   - Cargo.lock (ocm-core, ocm-cli, open-cargo-manager)
rem   - CHANGELOG.md (adds [version] section if missing)
rem   - release-notes/v<version>.md (draft template if missing)
rem   - README.md (version badge if present)
rem   - index.html (installer/portable download links if present)
rem
rem Nothing is written unless every expected piece of text is found.
rem
rem Usage:
rem   scripts\update-version.bat [version] [options]
rem   update-version.bat 0.2.0
rem   update-version.bat 0.2.0 -DryRun
rem   update-version.bat 0.2.0 -Unreleased
rem   update-version.bat 0.2.0 -Force
rem   update-version.bat (interactive mode)
rem ============================================================================

set "SCRIPT=%~dp0update-version\update-version.ps1"

if not exist "%SCRIPT%" (
  echo.
  echo [x] Problem: scripts\update-version\update-version.ps1 is missing.
  echo     Cause: incomplete checkout, or the script was moved or renamed.
  echo     Fix: restore scripts\update-version\update-version.ps1 and run this again.
  echo.
  exit /b 1
)

set "PS_CMD="
where pwsh >nul 2>nul
if %errorlevel% equ 0 (
  set "PS_CMD=pwsh"
) else (
  where powershell >nul 2>nul
  if %errorlevel% equ 0 (
    set "PS_CMD=powershell"
  )
)

if not defined PS_CMD (
  echo.
  echo [x] Problem: PowerShell not found on PATH.
  echo     Cause: neither pwsh nor powershell.exe is accessible in PATH.
  echo     Fix: install PowerShell or ensure powershell.exe is on your system PATH.
  echo.
  exit /b 1
)

chcp 65001 >nul

if "%~1"=="/?" goto :show_help
if "%~1"=="-h" goto :show_help
if "%~1"=="--help" goto :show_help
if "%~1"=="help" goto :show_help

"%PS_CMD%" -NoProfile -ExecutionPolicy Bypass -File "%SCRIPT%" %*
exit /b %errorlevel%

:show_help
"%PS_CMD%" -NoProfile -ExecutionPolicy Bypass -File "%SCRIPT%" -Help
exit /b 0
