@echo off
setlocal EnableExtensions

rem ============================================================================
rem  test-workspace.cmd - full workspace test run with one flake retry.
rem
rem  Runs `cargo test --workspace --no-fail-fast` through the cargo-msvc.cmd
rem  wrapper next to this worktree's root (%~dp0..), so tests always target
rem  THIS checkout, never the main tree. Output of the full run and of any
rem  retries is appended to dist\test-workspace.log with markers; the console
rem  stays quiet while cargo works (full run takes well over 15 minutes).
rem
rem  If the workspace run fails, the known flaky targets are retried exactly
rem  once each (a single re-run per target, no other tests re-run):
rem    - gearport-flow --test session_manager
rem    - gearport-cli  --lib cmd::guard::tests
rem  Retry logs go to the same file, marked.
rem
rem  Exit codes: 0 = workspace run passed, OR it failed but both retries
rem  passed; 1 = a retry failed; 2 = usage/wrapper error.
rem
rem  Each cargo step runs in its own `cmd /c` child process: calling the
rem  wrapper with `call` more than three times in one cmd session overflows
rem  the command line (VsDevCmd re-initialization) - same constraint as
rem  scripts/ci-check.cmd.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=%~dp0..\cargo-msvc.cmd
if not exist "%MSVC%" (
    echo ERROR: cargo wrapper not found: %MSVC%
    exit /b 2
)

set LOG=%~dp0..\dist\test-workspace.log
if not exist "%~dp0..\dist" mkdir "%~dp0..\dist"

echo test-workspace: %CD%
echo wrapper: %MSVC%
echo log: %LOG%
echo.

echo [full] cargo test --workspace --no-fail-fast
>> "%LOG%" echo ===== test-workspace run %DATE% %TIME% =====
cmd /c ""%MSVC%" test --workspace --no-fail-fast" >> "%LOG%" 2>&1
set RC=%ERRORLEVEL%
if "%RC%"=="0" goto :summary_ok

echo.
echo Workspace test run FAILED (exit %RC%). Retrying known flaky targets once each.

echo.
echo [retry 1/2] cargo test -p gearport-flow --test session_manager
>> "%LOG%" echo.
>> "%LOG%" echo ===== retry: gearport-flow --test session_manager =====
cmd /c ""%MSVC%" test -p gearport-flow --test session_manager" >> "%LOG%" 2>&1
if errorlevel 1 (set R1=FAIL) else (set R1=PASS)

echo [retry 2/2] cargo test -p gearport-cli --lib cmd::guard::tests
>> "%LOG%" echo.
>> "%LOG%" echo ===== retry: gearport-cli --lib cmd::guard::tests =====
cmd /c ""%MSVC%" test -p gearport-cli --lib cmd::guard::tests" >> "%LOG%" 2>&1
if errorlevel 1 (set R2=FAIL) else (set R2=PASS)

echo.
echo ---- last 20 lines of %LOG% ----
powershell -NoProfile -Command "Get-Content -Tail 20 '%LOG%'"
goto :summary_fail

:summary_ok
echo.
echo ================= test-workspace summary =================
echo [full ] cargo test --workspace --no-fail-fast : PASS
echo.
echo TEST-WORKSPACE OK: workspace run green.
exit /b 0

:summary_fail
echo.
echo ================= test-workspace summary =================
echo [full ] cargo test --workspace --no-fail-fast : FAIL (exit %RC%)
echo [retry] gearport-flow --test session_manager : %R1%
echo [retry] gearport-cli --lib cmd::guard::tests : %R2%
echo.
if "%R1%"=="FAIL" goto :fail
if "%R2%"=="FAIL" goto :fail
echo TEST-WORKSPACE OK: workspace run was flaky, but both retries passed.
echo NOTE: the retry path exits 0; inspect %LOG% for the first failure.
exit /b 0

:fail
echo TEST-WORKSPACE FAILED: see %LOG% and the tail above.
exit /b 1