# Release verification — wave23/w4

Date: 2026-12-28 (RTZ 2, UTC+03)
Tree: `D:\work\gearport-wt\w4`, branch `wave23/w4`, HEAD `2c41568d`
Toolchain: cargo 1.101.0 (6b5fa4792 2026-12-16), MSVC, via `D:\work\gearport\cargo-msvc.cmd`

## Build

`scripts\build-release.cmd` → exit 0.

- Step 1/4: `cargo build --release -p gearport-cli -p gearport-desktop` — Finished in 8m 25s
  (release, workspace `lto=fat`, `codegen-units=1`). Non-fatal warnings only
  (unused code in gearport-desktop; unused dependency `gearport-permissions` in its
  Cargo.toml).
- Step 2/4: artifacts staged to `dist\` (stale `.exe` removed first).
- Step 3/4: built-in smoke of the staged `gearport-desktop.exe` — process alive after 8 s,
  terminated. OK.
- Step 4/4: `dist\MANIFEST.txt` written.

Prior `dist\` content (commit `f05adf59`, wave21/w4) was replaced by this build;
the manifest now vouches for `2c41568d (wave23/w4)`.

## Artifact verification (independent recompute)

SHA-256 recomputed with Python `hashlib` on both the staged copies
(`dist\`) and the build outputs (`target\release\`); all four match the manifest
(exact size and digest, case-insensitive):

| Artifact | Size (bytes) | SHA-256 |
|---|---|---|
| gearport.exe | 13 170 688 | `721E880B907174BB1D7AA918CC7473F0807F0BB88310B393DDE4F2E948F7AC1B` |
| gearport-desktop.exe | 43 094 528 | `D2F3A065179F3C89568B83F154FE424FEAE18205C399AE23681082583BD1AA28` |

## MANIFEST privacy check

`dist\MANIFEST.txt` contains no hostname, no checkout/absolute paths, no username —
only generation time, commit/branch, version, toolchain, profile, and per-artifact
name/size/SHA-256. Programmatic check (hostname substring + `[A-Z]:[\/]` paths +
checkout-name patterns): CLEAN.

## Smoke test (smoke-launch.py)

```
python crates/gearport-desktop/scripts/smoke-launch.py D:\work\gearport-wt\w4\dist\gearport-desktop.exe 8
PASS: process stayed alive for 8s (no startup crash)   (exit 0)
```

Startup regression guard (previously 0xC00000FD stack overflow) confirmed on the
release build.

## Verdict

Release artifacts in `dist\` are current for commit `2c41568d (wave23/w4)`,
manifest hashes independently verified, manifest carries no host-identifying
data, and the shipped GUI binary launches without a startup crash.
