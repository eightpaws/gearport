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
rem  dist\ is build output, not source, and stays out of git.
rem
rem  Exit codes: 0 = released artifacts staged, 1 = build or staging failed.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set RELEASE_DIR=target\release
set DIST=dist
set MANIFEST=%DIST%\MANIFEST.txt
set FAIL=0

echo [1/3] cargo build --release -p openlogi-cli -p openlogi-desktop
echo       in %CD%
call "%MSVC%" build --release -p openlogi-cli -p openlogi-desktop
if errorlevel 1 (
    echo build-release FAILED: cargo build --release is red.
    exit /b 1
)
if not exist "%RELEASE_DIR%\" (
    echo build-release FAILED: %CD%\%RELEASE_DIR% was not created.
    echo The wrapper built a different checkout; refusing a wrong manifest.
    exit /b 1
)

echo [2/3] staging artifacts in %DIST%\
if not exist "%DIST%" mkdir "%DIST%"
rem Stale staged binaries are removed first: the manifest must only vouch for
rem what THIS build produced.
del /q "%DIST%\*.exe" >nul 2>&1
for %%N in (gearport openlogi-desktop) do (
    if exist "%RELEASE_DIR%\%%N.exe" (
        copy /y "%RELEASE_DIR%\%%N.exe" "%DIST%\" >nul
        echo       staged %%N.exe
    ) else (
        echo build-release FAILED: expected %RELEASE_DIR%\%%N.exe is missing.
        set FAIL=1
    )
)
if "!FAIL!"=="1" exit /b 1

echo [3/3] writing %MANIFEST%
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
>> "%MANIFEST%" echo host:      %COMPUTERNAME%
>> "%MANIFEST%" echo toolchain: %TOOLCHAIN%
>> "%MANIFEST%" echo profile:   release (workspace lto=fat, codegen-units=1)
>> "%MANIFEST%" echo built:     -p openlogi-cli -p openlogi-desktop
>> "%MANIFEST%" echo worktree:  %CD%
>> "%MANIFEST%" echo(
>> "%MANIFEST%" echo format: name size_bytes sha256
>> "%MANIFEST%" echo(

for %%F in ("%DIST%\*.exe") do call :record "%%~fF"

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
rem ---------------------------------------------------------------------------
:record
set "AF=%~1"
set "SIZE=?"
set "NAME=%~nx1"
for %%F in ("%AF%") do set "SIZE=%%~zF"
set "HASH=?"
for /f "usebackq tokens=* delims=" %%H in (`powershell -NoProfile -NoLogo -Command "(Get-FileHash -LiteralPath '%AF%' -Algorithm SHA256).Hash"`) do set "HASH=%%H"
>> "%MANIFEST%" echo %NAME% %SIZE% %HASH%
exit /b 0