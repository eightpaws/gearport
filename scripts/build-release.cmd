@echo off
setlocal enabledelayedexpansion

rem ============================================================================
rem  build-release.cmd - release build of the shipping binaries, staged to
rem  dist\ with a SHA-256 manifest.
rem
rem  Builds through this checkout's own cargo-msvc.cmd (VsDevCmd +
rem  RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc), resolved relative to
rem  the script directory so the script works from any worktree. That
rem  wrapper does not set its own directory, so this script cds to the
rem  worktree root (%~dp0..) first: the release always lays down THIS
rem  checkout, never the main tree - same rule as scripts\ci-check.cmd and
rem  scripts\demo-dry-run.cmd. The toolchain line in the manifest comes from
rem  the wrapper's own `cargo --version`, so it is read, not restated.
rem
rem  Two artifacts, one per requested package:
rem    gearport.exe           gearport-cli, bin `gearport`
rem    gearport-desktop.exe   gearport-desktop, the GPUI settings app
rem
rem  dist\MANIFEST.txt records, per artifact, its byte size and SHA-256, so a
rem  copied binary can be checked back against the tree it came from. The
rem  build is refused if target\release was never created here: the wrapper
rem  then built somewhere else, and a manifest that vouched for the wrong
rem  checkout would be worse than no manifest.
rem
rem  The manifest carries no machine-local data (hostname, checkout paths):
rem  it is meant to travel with the binaries outward, not disclose the build
rem  host (wave19-review MEDIUM-1).
rem
rem  The smoke test runs the staged GUI under GEARPORT_PROFILE=dev from a
rem  bare scratch copy, so a running installed Gearport (production profile,
rem  its own lock directory) can never end it (wave55 W6).
rem
rem  dist\ is build output, not source, and stays out of git.
rem
rem  Exit codes: 0 = released artifacts staged and smoke-tested,
rem  1 = build, staging, or smoke test failed.
rem ============================================================================

set "SCRIPT_DIR=%~dp0"
cd /d "%SCRIPT_DIR%.."

set "MSVC=%SCRIPT_DIR%..\cargo-msvc.cmd"
set RELEASE_DIR=target\release
set DIST=dist
set MANIFEST=%DIST%\MANIFEST.txt
set FAIL=0

echo [1/4] cargo build --release -p gearport-cli -p gearport-desktop -p gearport-agent
echo       in %CD%
call "%MSVC%" build --release -p gearport-cli -p gearport-desktop -p gearport-agent
if errorlevel 1 (
    echo build-release FAILED: cargo build --release is red.
    exit /b 1
)
if not exist "%RELEASE_DIR%\" (
    echo build-release FAILED: %CD%\%RELEASE_DIR% was not created.
    echo The wrapper built a different checkout; refusing a wrong manifest.
    exit /b 1
)

echo [2/4] staging artifacts in %DIST%\
if not exist "%DIST%" mkdir "%DIST%"
rem Stale staged binaries are removed first: the manifest must only vouch for
rem what THIS build produced.
del /q "%DIST%\*.exe" >nul 2>&1
for %%N in (gearport gearport-desktop gearport-agent) do (
    if exist "%RELEASE_DIR%\%%N.exe" (
        copy /y "%RELEASE_DIR%\%%N.exe" "%DIST%\" >nul
        echo       staged %%N.exe
    ) else (
        echo build-release FAILED: expected %RELEASE_DIR%\%%N.exe is missing.
        set FAIL=1
    )
)
if "!FAIL!"=="1" exit /b 1

echo [3/4] smoke test: gearport-desktop.exe (start, wait 8 s, must stay alive)
rem The release GUI binary must not ship untested: wave 18 saw a stack
rem overflow on a plain launch (72h-H-w1). The smoke must also survive an
rem installed Gearport that is already running (wave55 W6). Two isolations
rem make that true:
rem   - GEARPORT_PROFILE=dev moves the GUI's single-instance lock and config
rem     under ~/.config/gearport-dev, away from the production app's
rem     ~/.config/gearport, so the running installed Gearport cannot end the
rem     smoke;
rem   - the staged exe is copied to a bare scratch directory, so the GUI
rem     finds no gearport-agent.exe beside it and cannot spawn a dev agent
rem     that would contend with the installed one.
rem Only the smoke process is terminated; nothing else on the system is
rem touched.
set "SMOKE_EXE=%CD%\%DIST%\gearport-desktop.exe"
if not exist "%SMOKE_EXE%" (
    echo build-release FAILED: %SMOKE_EXE% is missing.
    exit /b 1
)
tasklist /nh /fi "imagename eq gearport-desktop.exe" 2>nul | findstr /i "gearport-desktop" >nul
if not errorlevel 1 (
    echo build-release FAILED: gearport-desktop.exe is already running;
    echo another instance would hold the single-instance lock the smoke needs.
    exit /b 1
)
set "SMOKE_DIR=%TEMP%\gearport-smoke"
if exist "%SMOKE_DIR%" rmdir /s /q "%SMOKE_DIR%"
mkdir "%SMOKE_DIR%" >nul
copy /y "%SMOKE_EXE%" "%SMOKE_DIR%\" >nul
if errorlevel 1 (
    echo build-release FAILED: cannot stage the smoke copy in %SMOKE_DIR%.
    exit /b 1
)
set "SMOKE_RUN=%SMOKE_DIR%\gearport-desktop.exe"
set "SMOKE=undefined"
for /f "usebackq tokens=* delims=" %%S in (`powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; $env:GEARPORT_PROFILE='dev'; $p = Start-Process -FilePath $env:SMOKE_RUN -PassThru; if ($p.WaitForExit(8000)) { Write-Output ('CRASHED code=' + $p.ExitCode) } else { Write-Output 'ALIVE' }; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue"`) do set "SMOKE=%%S"
rmdir /s /q "%SMOKE_DIR%" >nul 2>&1
if not "!SMOKE!"=="ALIVE" (
    echo build-release FAILED: smoke test: !SMOKE!
    exit /b 1
)
echo       smoke OK: process alive after 8 s under the dev profile, terminated.

echo [4/4] writing %MANIFEST%
set "STAMP=unknown"
for /f "usebackq tokens=* delims=" %%T in (`powershell -NoProfile -NoLogo -Command "Get-Date -Format 'yyyy-MM-dd HH:mm:ss'"`) do set "STAMP=%%T"
set "COMMIT=unknown"
for /f "usebackq tokens=* delims=" %%C in (`git rev-parse --short HEAD`) do set "COMMIT=%%C"
set "BRANCH=unknown"
for /f "usebackq tokens=* delims=" %%B in (`git rev-parse --abbrev-ref HEAD`) do set "BRANCH=%%B"
rem Backticked commands inside for /f need usebackq; without it the quoted
rem wrapper path fails to launch and the manifest loses its toolchain line
rem (wave55 W6: the tokens=3 spelling regressed away from the proven one).
set "TOOLCHAIN=unknown"
for /f "usebackq tokens=* delims=" %%T in (`"%MSVC%" --version`) do set "TOOLCHAIN=%%T"
set "VERSION=n/a"
for /f "tokens=3 delims= " %%V in ('findstr /b /c:"version = " Cargo.toml') do set "VERSION=%%~V"

> "%MANIFEST%" echo Gearport release manifest
>> "%MANIFEST%" echo generated: %STAMP%
>> "%MANIFEST%" echo commit:    %COMMIT%  (%BRANCH%)
>> "%MANIFEST%" echo version:   %VERSION%
>> "%MANIFEST%" echo toolchain: %TOOLCHAIN%
>> "%MANIFEST%" echo profile:   release (workspace lto=fat, codegen-units=1)
>> "%MANIFEST%" echo built:     -p gearport-cli -p gearport-desktop -p gearport-agent
>> "%MANIFEST%" echo (no host/checkout paths: the manifest travels with the binaries)
>> "%MANIFEST%" echo(
>> "%MANIFEST%" echo format: name size_bytes sha256
>> "%MANIFEST%" echo(

for %%F in ("%DIST%\*.exe") do call :record "%%~fF"
if "!FAIL!"=="1" exit /b 1

>> "%MANIFEST%" echo(
>> "%MANIFEST%" echo sha256 computed with PowerShell Get-FileHash ^(SHA256^).
>> "%MANIFEST%" echo sizes are bytes.
>> "%MANIFEST%" echo dist\ is build output; rebuild with scripts\build-release.cmd.

type "%MANIFEST%"
echo.
echo build-release OK: artifacts staged in %DIST%\, manifest in %MANIFEST%.
exit /b 0

rem ---------------------------------------------------------------------------
rem :record <absolute path to an artifact> - appends "name size_bytes sha256".
rem The path is handed to PowerShell through the AF environment variable,
rem never interpolated into its command line: a path containing an apostrophe
rem or quote used to break the hash and exit 0 anyway (wave19-review
rem MEDIUM-1). A failed hash now fails the release.
rem ---------------------------------------------------------------------------
:record
set "AF=%~1"
set "SIZE=?"
set "NAME=%~nx1"
for %%F in ("!AF!") do set "SIZE=%%~zF"
set "HASH=?"
for /f "usebackq tokens=* delims=" %%H in (`powershell -NoProfile -NoLogo -Command "(Get-FileHash -LiteralPath $env:AF -Algorithm SHA256).Hash"`) do set "HASH=%%H"
if "!HASH!"=="?" (
    echo build-release FAILED: cannot hash !AF!.
    set "FAIL=1"
) else (
    >> "%MANIFEST%" echo !NAME! !SIZE! !HASH!
)
exit /b 0