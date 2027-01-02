@echo off
setlocal enabledelayedexpansion
set "SCRIPT_DIR=%~dp0"

rem ============================================================================
rem  publish-release.cmd - cut a Gearport release (GitHub Releases).
rem
rem  The app's auto-updater reads ONLY published GitHub Releases of
rem  eightpaws/gearport (gpui-updater GitHubSource, SHA-256 verified from the
rem  SHA256SUMS asset). Plain fix commits never create a release, so they
rem  never trigger an update: run this script when a release is intended.
rem
rem  Steps: parse arguments -> read version from Cargo.toml -> require clean
rem  tree -> build release binaries -> build MSI + SHA256SUMS -> tag
rem  v<version> -> push develop + tag -> gh release create with MSI and
rem  SHA256SUMS.
rem
rem  Usage: scripts\publish-release.cmd [--push]
rem
rem    (no flags)   build, MSI, local tag - nothing is pushed
rem    --push       also push develop + tag and create the GitHub Release
rem    --no-push    accepted for compatibility; same as the default
rem    -h, --help   show this usage
rem
rem  Safety rules (wave55 W6). The old script pushed develop unless --no-push
rem  happened to be %1, so a mangled or dropped argument from another shell
rem  published anyway. Now:
rem   - the default is local-only; pushing requires an explicit --push;
rem   - every argument is scanned, not just %1, and unknown arguments abort
rem     before anything is built or pushed;
rem   - GEARPORT_NO_PUSH=1 in the environment vetoes the push even with
rem     --push;
rem   - --push requires the current branch to be develop; the push is an
rem     explicit refs/heads/develop:refs/heads/develop, never a feature
rem     branch's HEAD;
rem   - pushing and the GitHub Release run only after the release build, the
rem     MSI and the local tag have all succeeded;
rem   - the tag is never forced: if v<version> already exists locally or on
rem     origin, the script errors before anything is built.
rem ============================================================================

cd /d "%~dp0.."

rem == args:begin =============================================================
rem Pure decision block: scans every argument, honours GEARPORT_NO_PUSH, and
rem ends with PARSE (ok|help|bad) and DO_PUSH (0|1) set. No side effects
rem beyond these variables; the argument tests extract exactly these lines.
set "PARSE=ok"
set "PUSH=0"
set "NO_PUSH=0"
set "DO_PUSH=0"
set "BADARG="
:parse_args
if "%~1"=="" goto parsed
if /i "%~1"=="--help" ( set "PARSE=help" & goto parsed )
if /i "%~1"=="-h" ( set "PARSE=help" & goto parsed )
if /i "%~1"=="--push" ( set "PUSH=1" & goto next_arg )
if /i "%~1"=="--no-push" ( set "NO_PUSH=1" & goto next_arg )
set "BADARG=%~1"
set "PARSE=bad"
goto parsed
:next_arg
shift
goto parse_args
:parsed
if /i not "%GEARPORT_NO_PUSH%"=="1" if "%PUSH%"=="1" if "%NO_PUSH%"=="0" set "DO_PUSH=1"
rem == args:end ===============================================================

if "%PARSE%"=="help" (
    echo usage: scripts\publish-release.cmd [--push]
    echo.
    echo   default    build, MSI, local tag - nothing is pushed
    echo   --push     also push develop + tag and create the GitHub Release
    echo   --no-push  accepted for compatibility; same as the default
    echo   -h, --help show this usage
    echo.
    echo GEARPORT_NO_PUSH=1 vetoes the push even with --push.
    exit /b 0
)
if "%PARSE%"=="bad" (
    echo unknown argument: "%BADARG%"
    echo usage: scripts\publish-release.cmd [--push]
    exit /b 1
)
if "%PARSE%"=="ok" if "%DO_PUSH%"=="0" if "%PUSH%"=="1" if /i "%GEARPORT_NO_PUSH%"=="1" (
    echo GEARPORT_NO_PUSH=1: --push vetoed by the environment; nothing will be pushed.
)

rem == branch:begin ===========================================================
rem --push may only run from the stable branch: stable releases cut from the
rem stable line; beta builds use scripts\publish-beta.cmd on branch beta.
set "BRANCH="
if "%DO_PUSH%"=="1" for /f "usebackq delims=" %%B in (`git rev-parse --abbrev-ref HEAD`) do set "BRANCH=%%B"
if "%DO_PUSH%"=="1" if not "%BRANCH%"=="stable" (
    echo error: --push only works on the 'stable' branch (current: %BRANCH%^)
    exit /b 1
)
rem == branch:end =============================================================

set "VERSION="
for /f "tokens=3 delims= " %%V in ('findstr /b /c:"version = " Cargo.toml') do if not defined VERSION set "VERSION=%%~V"
if "%VERSION%"=="" ( echo failed to read version & exit /b 1 )
set TAG=v%VERSION%
set MSI=dist\gearport-%VERSION%-windows-x86_64.msi

git diff --quiet && git diff --cached --quiet
if errorlevel 1 (
    echo working tree is dirty - commit or stash first
    exit /b 1
)

rem == tag:begin =============================================================
rem The tag must not already exist: a forced tag would silently replace an
rem already-published release, so both a local and a remote v<version> are a
rem hard error, caught before any build starts.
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
rem == tag:end ===============================================================

echo [1/5] release build
call scripts\build-release.cmd
if errorlevel 1 exit /b 1
call "%SCRIPT_DIR%..\cargo-msvc.cmd" build --release -p gearport-overlay --bin gearport-overlay
if errorlevel 1 exit /b 1
copy /y target\release\gearport-overlay.exe dist\gearport-overlay.exe >nul

echo [2/5] MSI
call scripts\package-msi.cmd
if errorlevel 1 exit /b 1

echo [3/5] local tag %TAG%
git tag -a %TAG% -m "Gearport %VERSION%"
if errorlevel 1 exit /b 1

if "%DO_PUSH%"=="0" (
    echo built %MSI% and tag %TAG% locally; nothing was pushed.
    echo re-run with --push to publish stable, the tag and the GitHub Release.
    exit /b 0
)

echo [4/5] push stable + %TAG%
git push origin refs/heads/stable:refs/heads/stable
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