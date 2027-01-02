@echo off
setlocal

rem ============================================================================
rem  gate-0.1.2.cmd - local 0.1.2 test gate for this worktree (Windows/MSVC).
rem
rem  Runs the cargo test suites that back the 0.1.2 release surface, then the
rem  WXS installer check when present. Every cargo step runs through the
rem  cargo-msvc.cmd wrapper next to this checkout (%~dp0..\cargo-msvc.cmd,
rem  same resolution as scripts/test-workspace.cmd); the wrapper sets
rem  VsDevCmd + RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc. It does not
rem  set its own directory, so this script cds to the worktree root
rem  (%~dp0..) - tests always target THIS checkout, never the main tree.
rem
rem  Each step runs in its own `cmd /c` child process: calling the wrapper with
rem  `call` more than three times in one cmd session overflows the command line
rem  (VsDevCmd re-initialization). Same constraint as scripts/ci-check.cmd.
rem
rem  Full run takes over 15 minutes. Use `--only <package>` to validate the
rem  script quickly on a single package.
rem
rem  Steps (all run even after a failure; summary and exit code follow):
rem    [1/4] cargo test -p gearport-ipc -p gearport-agent-core -p gearport-agent
rem          -p gearport-guard -p gearport-migrate -p gearport-cli
rem    [2/4] cargo test -p gearport-desktop --lib
rem    [3/4] cargo test -p gearport-ui
rem    [4/4] powershell -File scripts\check-wxs-0.1.2.ps1 (skipped when absent)
rem
rem  Exit codes: 0 = every executed step passed; 1 = at least one step failed;
rem  2 = usage error.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=%~dp0..\cargo-msvc.cmd
if not exist "%MSVC%" (
    echo ERROR: cargo wrapper not found: %MSVC%
    exit /b 2
)
set WXS=scripts\check-wxs-0.1.2.ps1

set R1=PASS
set R2=PASS
set R3=PASS
set R4=SKIP

:args
set "ONLY="
if "%~1"=="" goto :run
if /i "%~1"=="--help" goto :help
if /i "%~1"=="-h" goto :help
if /i "%~1"=="--only" (
    if "%~2"=="" (
        echo ERROR: --only requires a package name, e.g. %~nx0 --only gearport-ipc
        exit /b 2
    )
    set "ONLY=%~2"
)
if /i not "%~1"=="--only" (
    echo ERROR: unknown argument: %~1
    echo Run %~nx0 --help for usage.
    exit /b 2
)

:run
echo gate-0.1.2 local test gate
echo worktree: %CD%
echo toolchain: %MSVC%
echo.

if not "%ONLY%"=="" goto :only

echo [1/4] cargo test -p gearport-ipc -p gearport-agent-core -p gearport-agent -p gearport-guard -p gearport-migrate -p gearport-cli
cmd /c ""%MSVC%" test -p gearport-ipc -p gearport-agent-core -p gearport-agent -p gearport-guard -p gearport-migrate -p gearport-cli" || set R1=FAIL

echo [2/4] cargo test -p gearport-desktop --lib
cmd /c ""%MSVC%" test -p gearport-desktop --lib" || set R2=FAIL

echo [3/4] cargo test -p gearport-ui
cmd /c ""%MSVC%" test -p gearport-ui" || set R3=FAIL

echo [4/4] WXS installer check %WXS%
if exist "%WXS%" (
    cmd /c "powershell -NoProfile -ExecutionPolicy Bypass -File %WXS%" || set R4=FAIL
) else (
    echo   SKIP: %WXS% not present, installer check skipped
)

goto :summary

:only
echo [only] cargo test -p %ONLY%   ^(verification mode, single package^)
set R2=SKIP
set R3=SKIP
set R4=SKIP
cmd /c ""%MSVC%" test -p %ONLY%" || set R1=FAIL

:summary
echo.
echo =================== gate-0.1.2 summary ===================
echo [R1 %R1%] test gearport-ipc gearport-agent-core gearport-agent gearport-guard gearport-migrate gearport-cli
echo [R2 %R2%] test gearport-desktop --lib
echo [R3 %R3%] test gearport-ui
echo [R4 %R4%] check-wxs-0.1.2.ps1 (optional)
echo.
if "%R1%"=="FAIL" goto :fail
if "%R2%"=="FAIL" goto :fail
if "%R3%"=="FAIL" goto :fail
if "%R4%"=="FAIL" goto :fail
echo GATE OK: all executed steps passed.
exit /b 0

:fail
echo GATE FAILED: at least one step is red, see output above.
exit /b 1

:help
echo gate-0.1.2.cmd - local 0.1.2 test gate (Windows, MSVC toolchain)
echo.
echo Usage:
echo   scripts\gate-0.1.2.cmd             full gate, all steps below
echo   scripts\gate-0.1.2.cmd --only PKG  single-package test, verification mode
echo   scripts\gate-0.1.2.cmd --help      this text
echo.
echo Full gate, each step through %MSVC%:
echo   [1/4] cargo test -p gearport-ipc -p gearport-agent-core -p gearport-agent
echo         -p gearport-guard -p gearport-migrate -p gearport-cli
echo   [2/4] cargo test -p gearport-desktop --lib
echo   [3/4] cargo test -p gearport-ui
echo   [4/4] powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-wxs-0.1.2.ps1
echo         (skipped when the file is absent)
echo.
echo Full run takes over 15 minutes. Steps run even after a failure; the
echo summary lists PASS/FAIL/SKIP per step; the exit code is non-zero when
echo any executed step failed.
exit /b 0