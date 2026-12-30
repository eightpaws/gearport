# gate-0.1.1.md - local 0.1.1 test gate (wave56 / N7; renamed in wave58 / w8)

Date: 2026-12-30. Worktree: D:\work\gearport-wt\w6, branch wave56/gate-script.
The script was renamed from `gate-0.1.0.cmd` in wave 58 (w8); the steps and
behavior are unchanged.

## What it is

scripts/gate-0.1.1.cmd runs the cargo test suites backing the 0.1.1 release
surface, plus the WXS installer check when scripts/check-wxs-0.1.1.ps1 is
present (it is optional; the gate skips that step when the file is absent).
A full run takes over 15 minutes, so pass --only <package> for a single-package
verification run.

## Commands (each through D:\work\gearport\cargo-msvc.cmd)

1. cargo test -p gearport-ipc -p gearport-agent-core -p gearport-agent
   -p gearport-guard -p gearport-migrate -p gearport-cli
2. cargo test -p gearport-desktop --lib
3. cargo test -p gearport-ui
4. powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-wxs-0.1.1.ps1
   (skipped when the file is absent)

Behavior: every step runs even after a failure; the script prints a per-step
PASS/FAIL/SKIP summary; exit 0 only when every executed step passed, exit 1
when any executed step failed, exit 2 on a usage error. Each cargo step runs in
its own `cmd /c` child process (the VsDevCmd wrapper overflows the command
line after a few `call`s in one session - same constraint as ci-check.cmd).
Builds always target this checkout: the script cds to its own repo root
(%~dp0..) before anything runs.

## Usage

    cd /d <worktree root>
    scripts\gate-0.1.1.cmd                 full gate
    scripts\gate-0.1.1.cmd --only PKG      single-package test (verification)
    scripts\gate-0.1.1.cmd --help          usage and command list

## Validation performed in the wave56 worktree (under the old name gate-0.1.0.cmd)

- `gate-0.1.0.cmd --help` ran, exit code 0, command list printed.
- `gate-0.1.0.cmd --only gearport-migrate` ran the single-package
  path end to end through the wrapper: 5 tests passed, summary printed
  R1 PASS / R2-R4 SKIP, exit code 0.
- Unknown argument handling returns exit 2 with a usage hint (checked).
These runs predate the wave58 rename; the renamed script executes the
same steps.

## Not covered here

fmt and clippy, and the wider workspace tier, live in scripts/ci-check.cmd
and docs/reports/wave56-gate-initial.md (wave56 N4); this file is the 0.1.1
test gate only. macOS/Linux tiers are out of scope (Windows host).