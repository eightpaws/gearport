@echo off
setlocal enabledelayedexpansion

rem ============================================================================
rem  build-release.cmd - release build of the shipping binaries, staged to
rem  dist\ with a SHA-256 manifest.
rem
rem  Builds through D:\work\gearport\cargo-msvc.cmd (VsDevCmd +
rem  RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc). That wrapper does not
rem  set its own directory, so this script cds to the worktree root
rem  (%~dp0..) first: the release always lays down THIS checkout, never the
rem  main tree - same rule as scripts\ci-check.cmd and
rem  scripts\demo-dry-run.cmd. The toolchain line in the manifest comes from
rem  the wrapper's own `cargo --version`, so it is read, not restated.
rem
rem  Two artifacts, one per requested package:
rem    gearport.exe           openlogi-cli, bin `gearport`
rem    openlogi-desktop.exe   openlogi-desktop, the GPUI settings app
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
rem  dist\ is build output, not source, and stays out of git.
rem
rem  Exit codes: 0 = released artifacts staged and smoke-tested,
rem  1 = build, staging, or smoke test failed.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set RELEASE_DIR=target\release
set DIST=dist
set MANIFEST=%DIST%\MANIFEST.txt
set FAIL=0

echo [1/4] cargo build --release -p openlogi-cli -p openlogi-desktop -p openlogi-agent
echo       in %CD%
call "%MSVC%" build --release -p openlogi-cli -p openlogi-desktop -p openlogi-agent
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
for %%N in (gearport openlogi-desktop openlogi-agent) do (
    if exist "%RELEASE_DIR%\%%N.exe" (
        copy /y "%RELEASE_DIR%\%%N.exe" "%DIST%\" >nul
        echo       staged %%N.exe
    ) else (
        echo build-release FAILED: expected %RELEASE_DIR%\%%N.exe is missing.
        set FAIL=1
    )
)
if "!FAIL!"=="1" exit /b 1

echo [3/4] smoke test: openlogi-desktop.exe (start, wait 8 s, must stay alive)
rem The release GUI binary must not ship untested: wave 18 saw a stack
rem overflow on a plain launch (72h-H-w1). Start the STAGED copy, give it
rem 8 seconds, fail if the process died. Only our own smoke process is
rem terminated afterwards; nothing on the system is touched otherwise.
set "SMOKE_EXE=%CD%\%DIST%\openlogi-desktop.exe"
tasklist /nh /fi "imagename eq openlogi-desktop.exe" 2>nul | findstr /i "openlogi-desktop" >nul
if not errorlevel 1 (
    echo build-release FAILED: openlogi-desktop.exe is already running;
    echo the single-instance guard would make the smoke exit immediately.
    exit /b 1
)
set "SMOKE=undefined"
for /f "usebackq tokens=* delims=" %%S in (`powershell -NoProfile -NoLogo -Command "$ErrorActionPreference='Stop'; $p = Start-Process -FilePath $env:SMOKE_EXE -PassThru; if ($p.WaitForExit(8000)) { Write-Output ('CRASHED code=' + $p.ExitCode) } else { Write-Output 'ALIVE' }; Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue"`) do set "SMOKE=%%S"
if not "!SMOKE!"=="ALIVE" (
    echo build-release FAILED: smoke test: !SMOKE!
    exit /b 1
)
echo       smoke OK: process alive after 8 s, terminated.

echo [4/4] writing %MANIFEST%
set "STAMP=unknown"
for /f "usebackq tokens=* delims=" %%T in (`powershell -NoProfile -NoLogo -Command "Get-Date -Format 'yyyy-MM-dd HH:mm:ss'"`) do set "STAMP=%%T"
set "COMMIT=unknown"
for /f "usebackq tokens=* delims=" %%C in (`git rev-parse --short HEAD`) do set "COMMIT=%%C"
set "BRANCH=unknown"
for /f "usebackq tokens=* delims=" %%B in (`git rev-parse --abbrev-ref HEAD`) do set "BRANCH=%%B"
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
>> "%MANIFEST%" echo built:     -p openlogi-cli -p openlogi-desktop -p openlogi-agent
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