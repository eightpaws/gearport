@echo off
setlocal enabledelayedexpansion
rem ============================================================================
rem  demo-dry-run.cmd - demo dry-run for this worktree's branch (0.3 surface).
rem
rem  Builds the openlogi CLI from THIS checkout (never the main tree) through
rem  D:\work\gearport\cargo-msvc.cmd (VsDevCmd + RUSTUP_TOOLCHAIN=stable-x86_64-
rem  pc-windows-msvc), then runs the read-only 0.3 demo surface:
rem
rem    openlogi light list                 (0.3: standalone-light discovery -
rem                                      the light "detect" surface; a light
rem                                      must be plugged in to be found,
rem                                      otherwise: "No supported standalone
rem                                      lights found.", exit 0)
rem    openlogi diag legacy --fixture ...  (0.3: read-only decode of the
rem                                      reviewed G710+ records.json corpus;
rem                                      never touches a device. "legacy
rem                                      detect" itself exists as this
rem                                      fixture replay path.)
rem    openlogi guard status --json        (read-only policy status; no
rem                                      --confirm anywhere, nothing written)
rem    openlogi mic list --json            (capture endpoints JSON,
rem                                      schema_version/count/private_suppressed;
rem                                      private names/ids suppressed by default)
rem    openlogi battery health             (honest Unknown when no reading)
rem    openlogi help g502x                 (advice lookup, offline, JSON base)
rem
rem  Everything lands in docs\reports\demo-dry-run.log: the command line, its
rem  exit code, and stdout/stderr. Only read paths run: apply/write paths are
rem  deliberately absent (guard status never writes; light list only reads).
rem  The commands themselves are secret-free by design.
rem
rem  Each step has its own allowed exit codes; the script fails if any step
rem  returns an unexpected code (a clap usage error is exit 2 and must not be
rem  mistaken for "nothing installed" on a read step here).
rem
rem  Masking: before a command's output reaches the log it passes through a
rem  PowerShell filter (:step below) that redacts private host data:
rem    - Windows user paths  C:\Users\<name>\...  -> C:\Users\[MASKED]\...
rem    - camera USB paths    id=USB\...           -> id=[MASKED]
rem  A post-run check fails the script if any unmasked user path survived the
rem  redaction, so the log can never leak the host account name.
rem
rem  Exit codes: 0 = success for every step here (all read-only, inventoried
rem  hardware present or absent is reported honestly); anything else fails
rem  the script.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set EXE=target\debug\openlogi.exe
set LOG=docs\reports\demo-dry-run.log
set TOTAL=7

echo [1/%TOTAL%] building openlogi (this worktree, MSVC toolchain)
call "%MSVC%" build -p openlogi --bin openlogi
if errorlevel 1 (
    echo demo-dry-run FAILED: build step is red.
    exit /b 1
)

> "%LOG%" echo ===== demo-dry-run %date% %time% =====
>> "%LOG%" echo worktree: %CD%
>> "%LOG%" echo 0.3 read-only dry-run; no write path invoked.
for /f %%i in ('git rev-parse --short HEAD') do >> "%LOG%" echo commit: %%i
>> "%LOG%" echo.

set FAIL=0
set n=2
call :step "0"    "light list"                                               || set FAIL=1
call :step "0"    "diag legacy --fixture fixtures\raw-hid\g710-001\records.json" || set FAIL=1
call :step "0"    "guard status --json"                                      || set FAIL=1
call :step "0"    "mic list --json"                                          || set FAIL=1
call :step "0"    "battery health"                                           || set FAIL=1
call :step "0"    "help g502x"                                               || set FAIL=1

rem  0.3 contract checks: mic list --json must mask private fields, and no
rem  unmasked user path may survive in the log.
powershell -NoProfile -Command "$t=[IO.File]::ReadAllText('%LOG%'); if ($t -notmatch '\"private_suppressed\"\s*:\s*true') { Write-Host 'mic list --json: private_suppressed missing'; exit 1 }; if ($t -match 'Users\\[^\\\x5B\x22\x0d\x0a]') { Write-Host 'LEAK: unmasked Windows user path in log'; exit 1 }"
if errorlevel 1 (
    >> "%LOG%" echo ERROR: 0.3 contract check failed - mic private_suppressed / log leak scan
    set FAIL=1
)

echo.
if "%FAIL%"=="1" (
    echo demo-dry-run FAILED: at least one command is outside its contract,
    echo see %LOG%.
    exit /b 1
)
echo demo-dry-run OK: build green, all commands within contract, see %LOG%.
exit /b 0

:step
rem %1 = allowed exit codes, %2 = command words for %EXE%.
set ALLOWED=%~1
set CMDLINE=%~2
echo [!n!/%TOTAL%] %EXE% %CMDLINE%
>> "%LOG%" echo ----- [%CMDLINE%] -----
"%EXE%" %CMDLINE% > "%LOG%.tmp" 2>&1
set RC=!ERRORLEVEL!
powershell -NoProfile -Command "$t=[IO.File]::ReadAllText('%LOG%.tmp'); $t=$t -replace '([A-Za-z]:\\\\+Users\\\\+)[^\\\\\x22\x0d\x0a]+', '$1[MASKED]'; $t=$t -replace '(\w*Receiver \()[^,()]+(, )', '$1[MASKED]$2'; $t=$t -replace '(^|[^A-Za-z0-9_])id=[^)\r\n]+', '$1id=[MASKED]'; [IO.File]::AppendAllText('%LOG%', $t, (New-Object System.Text.UTF8Encoding($false)))"
del "%LOG%.tmp"
echo   exit code: !RC!  (allowed: %ALLOWED%)
>> "%LOG%" echo exit: !RC!  (allowed: %ALLOWED%)
>> "%LOG%" echo.
set OKCODE=0
for %%a in (%ALLOWED%) do if "%%a"=="!RC!" set OKCODE=1
set /a n+=1
if "!OKCODE!"=="1" exit /b 0
exit /b 2