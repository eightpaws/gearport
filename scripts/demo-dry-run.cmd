@echo off
setlocal enabledelayedexpansion
rem ============================================================================
rem  demo-dry-run.cmd - demo dry-run for this worktree's branch (0.2 surface).
rem
rem  Builds the openlogi CLI from THIS checkout (never the main tree) through
rem  D:\work\gearport\cargo-msvc.cmd (VsDevCmd + RUSTUP_TOOLCHAIN=stable-x86_64-
rem  pc-windows-msvc), then runs the read-only demo surface:
rem
rem    openlogi devices --json          (devinfo-contract: serials suppressed)
rem    openlogi receiver slots --json   (receiver pairing slots, read-only;
rem                                      0.2.1: problems[] + hint per skipped
rem                                      receiver and a document-wide hint)
rem    openlogi migrate detect --json   (read-only probe, no secret values)
rem    openlogi migrate plan --json     (read-only plan, G HUB settings.db)
rem    openlogi migrate plan --source lgs --json (read-only plan, LGS dir)
rem    openlogi migrate live --plan ... --dir ... --json
rem                                     (0.2: refusal without --confirm,
rem                                      exit 2, no directory or file created)
rem    openlogi guard status --json     (0.2: read-only policy status; status
rem                                      has no --dry-run flag - it never writes)
rem    openlogi guard apply --json      (0.2: dry-run by default, writes only
rem                                      with --confirm, which is never passed)
rem    openlogi battery health --json   (0.2: health read, honest Unknown)
rem    openlogi help g502x              (0.2: device advice lookup, offline)
rem    openlogi mic list --json        (0.2.1: capture endpoints JSON,
rem                                      schema_version/count/private_suppressed;
rem                                      private names/ids suppressed by default)
rem    openlogi list                    (finders: the device-discovery surface)
rem
rem  The "finders" step is the discovery surface: openlogi list reads the
rem  running agent's inventory when one responds, otherwise enumerates the
rem  host directly; read-only, exit codes 0 (found) / 2 (nothing found).
rem
rem  Everything lands in docs\reports\demo-dry-run.log: the command line, its
rem  exit code, and stdout/stderr. Only read paths run: apply/write paths are
rem  deliberately absent (guard apply / migrate live run WITHOUT --confirm).
rem  The commands themselves are secret-free by design (migrate-contract).
rem
rem  Each step has its own allowed exit codes; the script fails if any step
rem  returns an unexpected code (a clap usage error is exit 2 and must not be
rem  mistaken for "nothing installed" on a 0/2 step).
rem
rem  Masking: before a command's output reaches the log it passes through a
rem  PowerShell filter (:step below) that redacts private host data:
rem    - Windows user paths  C:\Users\<name>\...  -> C:\Users\[MASKED]\...
rem    - receiver serials    (SN, vid=...) in list -> [MASKED]
rem    - camera USB paths    id=USB\...           -> id=[MASKED]
rem  The mask is deterministic: a re-run of this script overwrites the log
rem  with masked output, never with the private values.
rem
rem  Exit codes follow the migrate-contract: 0 = found/built, 2 = nothing
rem  installed / settings.db missing / refused without --confirm. Both are
rem  successful dry-runs; anything else fails the script.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set EXE=target\debug\openlogi.exe
set LOG=docs\reports\demo-dry-run.log
set TOTAL=13

echo [1/%TOTAL%] building openlogi (this worktree, MSVC toolchain)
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
set n=2
call :step "0 2"  "devices --json"                          || set FAIL=1
call :step "0 2"  "receiver slots --json"                   || set FAIL=1
call :step "0 2"  "migrate detect --json"                   || set FAIL=1
call :step "0 2"  "migrate plan --json"                     || set FAIL=1
call :step "0 2"  "migrate plan --source lgs --json"        || set FAIL=1
call :step "2"    "migrate live --plan docs\reports\demo-plan.json --dir docs\reports\demo-live-dry-run --json" || set FAIL=1
call :step "0"    "guard status --json"                     || set FAIL=1
call :step "0"    "guard apply --json"                      || set FAIL=1
call :step "0"    "battery health --json"                   || set FAIL=1
call :step "0"    "help g502x"                              || set FAIL=1
call :step "0"    "mic list --json"                          || set FAIL=1
call :step "0 2"  "list"                                    || set FAIL=1

rem  0.2.1 contract checks: receiver slots JSON must carry the hint field
rem  (null when no problems) and mic list --json must mask private fields.
powershell -NoProfile -Command "$t=[IO.File]::ReadAllText('%LOG%'); if ($t -notmatch '\"hint\"\s*:') { Write-Host 'receiver slots: hint field missing'; exit 1 }; if ($t -notmatch '\"private_suppressed\"\s*:\s*true') { Write-Host 'mic list --json: private_suppressed missing'; exit 1 }"
if errorlevel 1 (
    >> "%LOG%" echo ERROR: 0.2.1 JSON contract check failed - receiver slots hint / mic private_suppressed
    set FAIL=1
)

rem  The live dry-run refusal must leave no directory behind.
if exist "docs\reports\demo-live-dry-run" (
    >> "%LOG%" echo ERROR: migrate live created docs\reports\demo-live-dry-run without --confirm
    echo demo-dry-run FAILED: migrate live created a directory without --confirm.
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
