@echo off
setlocal enabledelayedexpansion
rem ============================================================================
rem  demo-dry-run.cmd - WP0 demo dry-run for this worktree's branch.
rem
rem  Builds the gearport CLI from THIS checkout (never the main tree) through
rem  D:\work\gearport\cargo-msvc.cmd (VsDevCmd + RUSTUP_TOOLCHAIN=stable-x86_64-
rem  pc-windows-msvc), then runs the read-only demo surface:
rem
rem    openlogi devices --json          (devinfo-contract: serials suppressed)
rem    openlogi receiver slots --json   (receiver pairing slots, read-only)
rem    openlogi migrate detect --json   (read-only probe, no secret values)
rem    openlogi migrate plan --json     (read-only plan, G HUB settings.db)
rem    openlogi migrate plan --source lgs --json (read-only plan, LGS dir)
rem    openlogi list                    (finders: the device-discovery surface)
rem
rem  The "finders" step is the discovery surface: openlogi list reads the
rem  running agent's inventory when one responds, otherwise enumerates the
rem  host directly; read-only, exit codes 0 (found) / 2 (nothing found).
rem
rem  Everything lands in docs\reports\demo-dry-run.log: the command line, its
rem  exit code, and stdout/stderr. Only --json read paths run: apply/write
rem  paths are deliberately absent. The commands themselves are secret-free
rem  by design (migrate-contract).
rem
rem  Masking: before a command's output reaches the log it passes through a
rem  PowerShell filter (:step below) that redacts private host data:
rem    - Windows user paths  C:\Users\<name>\...  -> C:\Users\[MASKED]\...
rem    - receiver serials    (SN, vid=...) in list -> [MASKED]
rem    - camera USB paths    id=USB\...           -> id=[MASKED]
rem  The mask is deterministic: a re-run of this script overwrites the log
rem  with masked output, never with the private values. This replaces the
rem  previous manual post-hoc sanitization (demo-review.md, finding 1).
rem
rem  Exit codes follow the migrate-contract: 0 = found/built, 2 = nothing
rem  installed / settings.db missing. Both are successful dry-runs; anything
rem  else fails the script.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set EXE=target\debug\openlogi.exe
set LOG=docs\reports\demo-dry-run.log

echo [1/7] building openlogi (this worktree, MSVC toolchain)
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
call :step "devices --json"                   || set FAIL=1
call :step "receiver slots --json"            || set FAIL=1
call :step "migrate detect --json"            || set FAIL=1
call :step "migrate plan --json"              || set FAIL=1
call :step "migrate plan --source lgs --json" || set FAIL=1
call :step "list"                             || set FAIL=1

echo.
if "%FAIL%"=="1" (
    echo demo-dry-run FAILED: at least one command is outside its contract,
    echo see %LOG%.
    exit /b 1
)
echo demo-dry-run OK: build green, all commands within contract, see %LOG%.
exit /b 0

:step
rem %1 = command words for %EXE% (quoted). Runs it, masks the output, logs it.
echo [%n%/7] %EXE% %~1
>> "%LOG%" echo ----- [%~1] -----
"%EXE%" %~1 > "%LOG%.tmp" 2>&1
set RC=!ERRORLEVEL!
powershell -NoProfile -Command "$t=[IO.File]::ReadAllText('%LOG%.tmp'); $t=$t -replace '([A-Za-z]:\\\\+Users\\\\+)[^\\\\\x22\x0d\x0a]+', '$1[MASKED]'; $t=$t -replace '(\w*Receiver \()[^,()]+(, )', '$1[MASKED]$2'; $t=$t -replace '(^|[^A-Za-z0-9_])id=[^)\r\n]+', '$1id=[MASKED]'; [IO.File]::AppendAllText('%LOG%', $t, (New-Object System.Text.UTF8Encoding($false)))"
del "%LOG%.tmp"
echo   exit code: !RC!  (allowed: 0 2)
>> "%LOG%" echo exit: !RC!  (allowed: 0 2)
>> "%LOG%" echo.
if not "!RC!"=="0" if not "!RC!"=="2" exit /b 2
set /a n+=1
exit /b 0