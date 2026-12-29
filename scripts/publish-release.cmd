@echo off
setlocal enabledelayedexpansion

rem ============================================================================
rem  publish-release.cmd - cut a Gearport release (GitHub Releases).
rem
rem  The app's auto-updater reads ONLY published GitHub Releases of
rem  eightpaws/gearport (gpui-updater GitHubSource, SHA-256 verified from the
rem  SHA256SUMS asset). Plain fix commits never create a release, so they
rem  never trigger an update: run this script when a release is intended.
rem
rem  Steps: read version from Cargo.toml -> require clean tree -> build
rem  release binaries -> build MSI + SHA256SUMS -> tag v<version> -> push
rem  develop + tag -> gh release create with MSI and SHA256SUMS.
rem
rem  Usage: scripts\publish-release.cmd [--no-push]
rem  --no-push builds and creates the local tag only.
rem ============================================================================

cd /d "%~dp0.."

set "VERSION="
for /f "tokens=3 delims= " %%V in ('findstr /b /c:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%~V"
if "%VERSION%"=="" ( echo failed to read version & exit /b 1 )
set TAG=v%VERSION%
set MSI=dist\gearport-%VERSION%-windows-x86_64.msi

if "%~1"=="--no-push" ( set NOPUSH=1 ) else ( set NOPUSH=0 )

git diff --quiet && git diff --cached --quiet
if errorlevel 1 (
    echo working tree is dirty - commit or stash first
    exit /b 1
)

echo [1/5] release build
call scripts\build-release.cmd
if errorlevel 1 exit /b 1
call D:\work\gearport\cargo-msvc.cmd build --release -p openlogi-overlay --bin openlogi-overlay
if errorlevel 1 exit /b 1
copy /y target\release\openlogi-overlay.exe dist\openlogi-overlay.exe >nul

echo [2/5] MSI
call scripts\package-msi.cmd
if errorlevel 1 exit /b 1

echo [3/5] local tag %TAG%
git tag -f -a %TAG% -m "Gearport %VERSION%"
if errorlevel 1 exit /b 1

if "%NOPUSH%"=="1" (
    echo --no-push: built %MSI%, tag %TAG% created locally; not pushed
    exit /b 0
)

echo [4/5] push develop + %TAG%
git push origin HEAD:develop
if errorlevel 1 exit /b 1
git push origin %TAG%
if errorlevel 1 exit /b 1

echo [5/5] GitHub Release
set GH=gh
if exist "%ProgramFiles%\GitHub CLI\gh.exe" set GH="%ProgramFiles%\GitHub CLI\gh.exe"
%GH% release create %TAG% "%MSI%" dist\SHA256SUMS --repo eightpaws/gearport --title "Gearport %VERSION%" --notes "Gearport %VERSION%. Windows installer (per-user MSI) and SHA256SUMS for the built-in auto-updater."
if errorlevel 1 exit /b 1
echo published %TAG%
exit /b 0
