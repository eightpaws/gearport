@echo off
setlocal

rem ============================================================================
rem  ci-check.cmd - local CI gate for this worktree's branch (Windows/MSVC).
rem
rem  Mirrors the jobs of .github/workflows/ci.yml that a Windows host can run
rem  (job map: .agents/rules/ci.md), each through D:\work\gearport\cargo-msvc.cmd
rem  (VsDevCmd + RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc). That wrapper
rem  does not set its own directory, so this script cds to the worktree root
rem  (%~dp0..) - builds always target THIS checkout, never the main tree.
rem
rem  Every step runs in its own `cmd /c` child process: calling the wrapper
rem  with `call` more than three times in one cmd session overflows the
rem  command line (VsDevCmd re-initialization) and dies with
rem  "The input line is too long".
rem
rem  Steps, with the same env CI sets globally (RUSTFLAGS=-D warnings,
rem  CARGO_INCREMENTAL=0):
rem    1. fmt     cargo fmt --all -- --check          (CI: rustfmt)
rem    2. check   cargo check --workspace             (CI: MSRV cargo check)
rem    3. test    cargo test -p gearport-core -p gearport-qa
rem              -p gearport-migrate -p gearport-legacy -p gearport-cli
rem    4. clippy  cargo clippy -p <affected>... --all-targets -- -D warnings
rem       affected = workspace packages changed by the branch vs master
rem       (git diff --name-only master...HEAD): gearport-core, gearport-qa,
rem       gearport-migrate, gearport-legacy, gearport-cli, gearport-agent-core,
rem       gearport-desktop, gearport-ui. CI's clippy (windows) lints the whole
rem       workspace natively; this is the affected-package local tier
rem       (.agents/rules/ci.md), with the whole workspace covered by step 2.
rem
rem  Like CI, every job runs regardless of the previous result; the exit code
rem  is non-zero if any step failed.
rem ============================================================================

cd /d "%~dp0.."

set MSVC=D:\work\gearport\cargo-msvc.cmd
set RUSTFLAGS=-D warnings
set CARGO_INCREMENTAL=0

set TEST_PKGS=-p gearport-core -p gearport-qa -p gearport-migrate -p gearport-legacy -p gearport-cli
set CLIPPY_PKGS=-p gearport-core -p gearport-qa -p gearport-migrate -p gearport-legacy -p gearport-cli -p gearport-agent-core -p gearport-desktop -p gearport-ui

set FAIL=0

echo [1/4] cargo fmt --all -- --check
cmd /c ""%MSVC%" fmt --all -- --check" || set FAIL=1

echo [2/4] cargo check --workspace
cmd /c ""%MSVC%" check --workspace" || set FAIL=1

echo [3/4] cargo test %TEST_PKGS%
cmd /c ""%MSVC%" test %TEST_PKGS%" || set FAIL=1

echo [4/4] cargo clippy %CLIPPY_PKGS% --all-targets -- -D warnings
cmd /c ""%MSVC%" clippy %CLIPPY_PKGS% --all-targets -- -D warnings" || set FAIL=1

echo.
if "%FAIL%"=="1" (
    echo CI-CHECK FAILED: at least one step is red, see its output above.
    exit /b 1
)
echo CI-CHECK OK: fmt, check, test, clippy - all green.
exit /b 0
