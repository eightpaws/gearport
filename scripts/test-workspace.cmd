@echo off
setlocal EnableExtensions

rem ============================================================================
rem  test-workspace.cmd - full workspace test run with flake retries.
rem
rem  Runs `cargo test --workspace --no-fail-fast` through the cargo-msvc.cmd
rem  wrapper next to this worktree's root (%~dp0..), so tests always target
rem  THIS checkout, never the main tree. The full run's output is kept
rem  verbatim in dist\test-workspace-full.log; the combined log and of any
rem  retries is appended to dist\test-workspace.log with markers; the console
rem  stays quiet while cargo works (full run takes well over 15 minutes).
rem
rem  If the workspace run fails, the known flaky targets are retried exactly
rem  once each (a single re-run per target, no other tests re-run):
rem    - gearport-flow --test session_manager
rem    - gearport-cli  --lib cmd::guard::tests
rem    - gearport-flow --lib (covers "missing exe / os error 2" link failures)
rem  Retry logs go to the same file, marked.
rem
rem  Exit codes: 0 = workspace run passed, OR it failed but EVERY failed
rem  target named in the full-run log maps to one of the three retries
rem  above AND all three retries passed; 1 = a retry failed, or the log
rem  names a failed target no retry covers; 2 = usage/wrapper error.
rem  When the retry path passes, the console and the log get an explicit
rem  header "FULL RUN HAD FLAKY TARGETS; retried and passed" so CI output
rem  shows the main run failed, but only the known flaky targets did.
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
set FULLLOG=%~dp0..\dist\test-workspace-full.log
if not exist "%~dp0..\dist" mkdir "%~dp0..\dist"
if exist "%FULLLOG%" del "%FULLLOG%"

echo test-workspace: %CD%
echo wrapper: %MSVC%
echo log: %LOG%
echo.

echo [full] cargo test --workspace --no-fail-fast
>> "%LOG%" echo ===== test-workspace run %DATE% %TIME% =====
cmd /c ""%MSVC%" test --workspace --no-fail-fast" > "%FULLLOG%" 2>&1
set RC=%ERRORLEVEL%
type "%FULLLOG%" >> "%LOG%"
if "%RC%"=="0" goto :summary_ok

echo.
echo Workspace test run FAILED (exit %RC%). Retrying known flaky targets once each.

echo.
echo [retry 1/3] cargo test -p gearport-flow --test session_manager
>> "%LOG%" echo.
>> "%LOG%" echo ===== retry: gearport-flow --test session_manager =====
cmd /c ""%MSVC%" test -p gearport-flow --test session_manager" >> "%LOG%" 2>&1
if errorlevel 1 (set R1=FAIL) else (set R1=PASS)

echo [retry 2/3] cargo test -p gearport-cli --lib cmd::guard::tests
>> "%LOG%" echo.
>> "%LOG%" echo ===== retry: gearport-cli --lib cmd::guard::tests =====
cmd /c ""%MSVC%" test -p gearport-cli --lib cmd::guard::tests" >> "%LOG%" 2>&1
if errorlevel 1 (set R2=FAIL) else (set R2=PASS)

echo [retry 3/3] cargo test -p gearport-flow --lib
>> "%LOG%" echo.
>> "%LOG%" echo ===== retry: gearport-flow --lib =====
cmd /c ""%MSVC%" test -p gearport-flow --lib" >> "%LOG%" 2>&1
if errorlevel 1 (set R3=FAIL) else (set R3=PASS)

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
echo [retry] gearport-flow --lib : %R3%
echo.
if "%R1%"=="FAIL" goto :fail
if "%R2%"=="FAIL" goto :fail
if "%R3%"=="FAIL" goto :fail

rem Coverage gate: every failed target the full-run log names must map to one
rem of the three retries above. "to rerun pass `-p PKG --test/--lib ...`"
rem names the failing target directly; an "os error 2" line means a test binary
rem failed to launch, and is attributed to the target whose "Running ..."
rem section it sits in - only the three known flaky exes qualify (session_
rem manager, gearport_flow, gearport_cli); an os error under any other
rem target, or with no section at all, stays uncovered and fails the run.
findstr /c:"to rerun pass" /c:"os error 2" "%FULLLOG%" >nul
if errorlevel 1 goto :fail_unknown
powershell -NoProfile -Command ^
 "$bad = @(); $ctx = '';" ^
 "foreach ($line in (Get-Content -LiteralPath '%FULLLOG%')) {" ^
 "  if ($line -match 'Running .*\(([^()]+)\)') { $ctx = $Matches[1]; continue }" ^
 "  if ($line -match 'to rerun pass') {" ^
 "    if ($line -match 'gearport-flow' -and $line -match 'session_manager') { continue }" ^
 "    if ($line -match 'gearport-cli' -and $line -match 'cmd::guard::tests') { continue }" ^
 "    if ($line -match 'gearport-flow' -and $line -match '--lib') { continue }" ^
 "    $bad += $line; continue" ^
 "  }" ^
 "  if ($line -match 'os error 2') {" ^
 "    if ($ctx -match '(session_manager|gearport_flow|gearport_cli)-[0-9a-zA-Z_]+(\.exe)?$') { continue }" ^
 "    $bad += ('OS ERROR NOT ATTRIBUTED TO A KNOWN FLAKY TARGET: ' + $line);" ^
 "  }" ^
 "};" ^
 "if ($bad.Count -eq 0) { exit 0 };" ^
 "Write-Host 'UNCOVERED FAILED TARGET(S) IN FULL-RUN LOG:';" ^
 "$bad | ForEach-Object { Write-Host ('  ' + $_) }; exit 1"
if errorlevel 1 goto :fail_uncovered
echo.
echo ============================================================
echo  FULL RUN HAD FLAKY TARGETS; retried and passed
echo ============================================================
>> "%LOG%" echo.
>> "%LOG%" echo ===== full run exit %RC%: FULL RUN HAD FLAKY TARGETS; retried and passed =====
echo NOTE: the full run FAILED (exit %RC%), but every failed target is a
echo known flaky one; this header is the authoritative result.
echo Inspect %LOG% for the first failure.
exit /b 0

:fail_uncovered
echo.
echo TEST-WORKSPACE FAILED: the full-run log names failed target(s) that no
echo retry covers (listed above). Fix those or extend the retry list.
exit /b 1

:fail_unknown
echo.
echo TEST-WORKSPACE FAILED: workspace run failed (exit %RC%) but the full-run
echo log names no test target, so no retry can be proven to cover it.
echo See %LOG% and %FULLLOG%.
exit /b 1

:fail
echo TEST-WORKSPACE FAILED: at least one retry failed (see above).
echo See %LOG% and the tail above.
exit /b 1