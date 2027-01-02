@echo off
setlocal enabledelayedexpansion
set "SCRIPT_DIR=%~dp0"

rem publish-beta.cmd - cut a beta build from the beta branch.
rem
rem Two release lines: stable (branch stable, tags vX.Y.Z, no prerelease)
rem and beta (branch beta, tags vX.Y.Z-beta.N, GitHub prerelease). The app's
rem updater offers the newest release of the selected channel: stable ignores
rem prereleases, beta includes them. Builds are numbered: N is the next free
rem beta build number for the workspace version (v0.1.2-beta.1, ...).
rem
rem Usage: scripts\publish-beta.cmd [--push]   (run on branch beta)

cd /d "%~dp0.."
set "PUSH=0"
set "BADARG="
:args
if "%~1"=="" goto args_done
if /i "%~1"=="--push" ( set "PUSH=1" & shift & goto args )
set "BADARG=%~1"
goto args_done
:args_done
if not "%BADARG%"=="" (
    echo error: unknown argument %BADARG%
    echo usage: scripts\publish-beta.cmd [--push]
    exit /b 1
)

set "BRANCH="
for /f "usebackq delims=" %%B in (`git rev-parse --abbrev-ref HEAD`) do set "BRANCH=%%B"
if not "%BRANCH%"=="beta" (
    echo error: publish-beta.cmd runs on branch beta ^(current: %BRANCH%^)
    exit /b 1
)

git diff --quiet && git diff --cached --quiet
if errorlevel 1 (
    echo working tree is dirty - commit or stash first
    exit /b 1
)

set "VERSION="
for /f "tokens=3 delims= " %%V in ('findstr /b /c:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%~V"
if "%VERSION%"=="" ( echo failed to read version & exit /b 1 )

set "BUILD="
for /f "usebackq delims=" %%N in (`powershell -NoProfile -ExecutionPolicy Bypass -File scripts\next-beta-build.ps1 -Version %VERSION%`) do set "BUILD=%%N"
if "%BUILD%"=="" ( echo failed to compute beta build number & exit /b 1 )
set "BETA_VERSION=%VERSION%-beta.%BUILD%"
set "TAG=v%BETA_VERSION%"
set "MSI=dist\gearport-%BETA_VERSION%-windows-x86_64.msi"

git rev-parse -q --verify "refs/tags/%TAG%" >nul 2>&1
if not errorlevel 1 (
    echo error: tag %TAG% already exists locally - refusing to move it
    exit /b 1
)
set "REMOTE_TAG="
for /f "usebackq delims=" %%T in (`git ls-remote --tags origin "refs/tags/%TAG%"`) do set "REMOTE_TAG=%%T"
if defined REMOTE_TAG (
    echo error: tag %TAG% already exists on origin - refusing to move it
    exit /b 1
)

echo [1/5] stamp workspace version %BETA_VERSION% and build
call "%SCRIPT_DIR%..\cargo-msvc.cmd" run -q -p xtask -- release stamp-version --version %BETA_VERSION%
if errorlevel 1 exit /b 1
call scripts\build-release.cmd
if errorlevel 1 (
    git checkout -- .
    exit /b 1
)
call "%SCRIPT_DIR%..\cargo-msvc.cmd" build --release -p gearport-overlay --bin gearport-overlay
if errorlevel 1 (
    git checkout -- .
    exit /b 1
)
copy /y target\release\gearport-overlay.exe dist\gearport-overlay.exe >nul

echo [2/5] MSI
call scripts\package-msi.cmd
if errorlevel 1 (
    git checkout -- .
    exit /b 1
)
git checkout -- .
if errorlevel 1 exit /b 1

if not exist "%MSI%" (
    echo error: MSI was not built: %MSI%
    exit /b 1
)

echo [3/5] local beta tag %TAG%
git tag -a %TAG% -m "Gearport %BETA_VERSION% (beta build %BUILD%)"
if errorlevel 1 exit /b 1

if "%PUSH%"=="0" (
    echo built %MSI% and tag %TAG% locally; nothing was pushed.
    echo re-run with --push to publish beta and the GitHub prerelease.
    exit /b 0
)

echo [4/5] push beta + %TAG%
git push origin refs/heads/beta:refs/heads/beta
if errorlevel 1 exit /b 1
git push origin %TAG%
if errorlevel 1 exit /b 1

echo [5/5] GitHub prerelease
set GH=gh
if exist "%ProgramFiles%\GitHub CLI\gh.exe" set GH="%ProgramFiles%\GitHub CLI\gh.exe"
%GH% release create %TAG% "%MSI%" dist\SHA256SUMS --repo eightpaws/gearport --prerelease --title "Gearport %BETA_VERSION% (beta build %BUILD%)" --notes "Beta build %BUILD% of Gearport %VERSION%, Windows x64. Install with the beta channel selected in Settings - Updates; the stable channel continues to follow stable releases only."
if errorlevel 1 exit /b 1
echo published beta %TAG% build %BUILD%
exit /b 0
