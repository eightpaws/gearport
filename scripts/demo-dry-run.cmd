@echo off
setlocal enabledelayedexpansion
rem ============================================================================
rem  demo-dry-run.cmd - WP0 demo dry-run for this worktree's branch.
rem
rem  Builds the gearport CLI from THIS checkout (never the main tree) through
rem  D:\work\gearport\cargo-msvc.cmd (VsDevCmd + RUSTUP_TOOLCHAIN=stable-x86_64-
rem  pc-windows-msvc), then runs the read-only demo surface:
rem
rem    openlogi devices --json        (devinfo-contract: serials suppressed)
rem    openlogi migrate detect --json (read-only probe, no secret values)
rem    openlogi migrate plan --json   (read-only plan, no secret values)
rem
rem  Everything lands in docs\reports\demo-dry-run.log: the command line, its
rem  exit code, and stdout/stderr. Only --json read paths run: apply/write
rem  paths are deliberately absent. The commands themselves are secret-free
rem  by design (migrate-contract).
rem
rem  Exit codes follow the migrate-contract: 0 = found/built, 2 = nothing
rem  installed / settings.db missing. Both are successful dry-runs; anything
rem  else fails the script.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set EXE=target\debug\openlogi.exe
set LOG=docs\reports\demo-dry-run.log

echo [1/4] building openlogi (this worktree, MSVC toolchain)
call "%MSVC%" build -p openlogi --bin openlogi
if errorlevel 1 (
    echo demo-dry-run FAILED: build step is red.
    exit /b 1
)

> "%LOG%" echo ===== demo-dry-run %date% %time% =====
>> "%LOG%" echo worktree: %CD%
>> "%LOG%" echo read-only dry-run; no write path invoked.
for /f %%i in ('git rev-parse --short HEAD') do >> "%LOG%" echo commit: %%i
>> "%LOG%" echo.

set FAIL=0
set n=1
call :step "devices --json"      || set FAIL=1
call :step "migrate detect --json" || set FAIL=1
call :step "migrate plan --json"   || set FAIL=1

echo.
if "%FAIL%"=="1" (
    echo demo-dry-run FAILED: at least one command is outside its contract,
    echo see %LOG%.
    exit /b 1
)
echo demo-dry-run OK: build green, all commands within contract, see %LOG%.
exit /b 0

:step
rem %1 = command words for %EXE% (quoted). Runs it, logs output + exit code.
echo [%n%/4] %EXE% %~1
>> "%LOG%" echo ----- [%~1] -----
"%EXE%" %~1 >> "%LOG%" 2>&1
set RC=!ERRORLEVEL!
echo   exit code: !RC!  (allowed: 0 2)
>> "%LOG%" echo exit: !RC!  (allowed: 0 2)
>> "%LOG%" echo.
if not "!RC!"=="0" if not "!RC!"=="2" exit /b 2
set /a n+=1
exit /b 0
