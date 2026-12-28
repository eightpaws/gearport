#!/usr/bin/env python3
"""Smoke-test that openlogi-desktop.exe starts up without crashing.

Regression guard for the startup stack overflow (0xC00000FD) caused by the
embedded i18n catalog initializer exceeding Windows' 1 MiB main-thread stack.

Usage:
    python crates/openlogi-desktop/scripts/smoke-launch.py [path-to-exe] [alive-seconds]

Exit codes:
    0  process stayed alive for the window (GUI running) or exited cleanly
    1  process crashed (stack overflow / non-zero exit)
"""

import os
import subprocess
import sys
import time

DEFAULT_EXE = r"target\debug\openlogi-desktop.exe"
STACK_OVERFLOW = 0xC00000FD


def main() -> int:
    exe = sys.argv[1] if len(sys.argv) > 1 else os.path.join(
        os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", DEFAULT_EXE
    )
    exe = os.path.abspath(exe)
    alive_seconds = float(sys.argv[2]) if len(sys.argv) > 2 else 5.0
    if not os.path.isfile(exe):
        print(f"FAIL: executable not found: {exe}")
        return 1

    creationflags = 0x08000000 if os.name == "nt" else 0  # CREATE_NO_WINDOW
    proc = subprocess.Popen(
        [exe],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        creationflags=creationflags,
        env=dict(os.environ),
    )
    try:
        out, err = proc.communicate(timeout=alive_seconds)
        code = proc.returncode & 0xFFFFFFFF
        text = (err or b"").decode("utf-8", "replace")
        print(f"process exited early with code 0x{code:08X}")
        if err:
            print(text[:2000])
        if code == STACK_OVERFLOW or "overflowed its stack" in text or code != 0:
            print("FAIL: desktop crashed on startup")
            return 1
        print("PASS: exited cleanly before timeout")
        return 0
    except subprocess.TimeoutExpired:
        proc.kill()
        proc.communicate()
        print(f"PASS: process stayed alive for {alive_seconds:.0f}s (no startup crash)")
        return 0


if __name__ == "__main__":
    sys.exit(main())
