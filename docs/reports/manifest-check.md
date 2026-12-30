# Release manifest check (wave56 / N11)

Date: 2026-12-30 · Stream: w11 (review-local3) · Branch: wave56/manifest-check

## What added

- `scripts/check-release-manifest.ps1` - pure reader/verifier over a staged
  `dist\` directory. Touches nothing else and writes nothing.
- This report.

## What the script checks

Given `-Dist <dir>` (defaults to `<repo>\dist`) and optionally `-Version <v>`
(defaults to the `version:` field of `dist\MANIFEST.txt`):

1. `dist\MANIFEST.txt` exists and carries a version field; when `-Version`
   is given it must match the manifest.
2. The four staged binaries the MSI packages are present, with their install
   names per `packaging\windows\Gearport.wxs`:
   - `gearport-desktop.exe` -> `Gearport.exe`
   - `gearport-agent.exe` -> `gearport-agent.exe`
   - `gearport-overlay.exe` -> `gearport-overlay.exe`
   - `gearport.exe` -> `bin\gearport.exe` (PATH entry)
3. Every `name size sha256` record in `MANIFEST.txt` matches the file on
   disk by size and SHA-256 (`Get-FileHash`).
4. The MSI is named `gearport-<version>-windows-x86_64.msi` and exists.
   When missing, the script reports `expected-not-built` and lists other
   `gearport-*.msi` files found in `dist\`, so a stale version on disk is
   obvious.
5. `SHA256SUMS` exists, lists the MSI, and every `<sha256>  <file>` line
   matches the file on disk.

Exit codes: 0 = all pass, 1 = any FAIL, 2 = check could not run (no dist
directory, no version to check).

## Not covered (honest scope)

- MSI internal layout (component names, folder tree, UpgradeCode): that is
  `scripts\check-wxs-0.1.1.ps1` (w9) territory.
- Installed-version checks on a live machine: that is
  `scripts\acceptance-0.1.1.ps1` territory.
- The overlay binary is staged by `publish-release.cmd` after
  `build-release.cmd` and is not in `MANIFEST.txt` records; it is only
  existence-checked, not hash-verified against the manifest.

## Verification log (historical: wave56 runs against the then-current 0.1.0 dist)

Syntax check (PowerShell parser, no execution):

    SYNTAX OK

Success path - current dist (main tree, version 0.1.0):

    powershell -ExecutionPolicy Bypass -File scripts\check-release-manifest.ps1 `
        -Dist D:\work\gearport\dist -Version 0.1.0

    PASS  manifest:version             version 0.1.0
    PASS  binary:gearport-desktop.exe  present (44643840 bytes), installs as Gearport.exe
    PASS  binary:gearport-agent.exe    present (25127424 bytes), installs as gearport-agent.exe
    PASS  binary:gearport-overlay.exe  present (14359040 bytes), installs as gearport-overlay.exe
    PASS  binary:gearport.exe          present (14407680 bytes), installs as bin\gearport.exe
    PASS  record:gearport.exe          size and sha256 match (14407680 bytes)
    PASS  record:gearport-agent.exe    size and sha256 match (25127424 bytes)
    PASS  record:gearport-desktop.exe  size and sha256 match (44643840 bytes)
    PASS  record:manifest              3 artifact records verified
    PASS  msi                          gearport-0.1.0-windows-x86_64.msi present
    PASS  sums:gearport-0.1.0-windows-x86_64.msi hash matches
    PASS  sha256sums                   all 1 listed files match dist\

    RESULT: 12 PASS, 0 FAIL   (exit 0)

Failure path - same dist, requested 0.1.0 (expected-not-built reporting and
exit code):

    RESULT: 10 PASS, 3 FAIL   (exit 1)

    FAIL  manifest:version   manifest says 0.1.0, requested 0.1.0
    FAIL  msi                expected-not-built: gearport-0.1.0-windows-x86_64.msi missing;
                             dist\ contains: gearport-0.1.0-... .msi, gearport-0.1.0-... .msi, ...
    FAIL  sha256sums         gearport-0.1.0-windows-x86_64.msi is not listed

Precondition path - missing dist directory:

    RESULT: check could not run   (exit 2)

Note: `target\release\` is not built in this worktree (dev builds live in
the main tree), so no fresh release build could be staged here; the success
path above runs against the actual 0.1.0 artifacts in `D:\work\gearport\dist`
(commit b337a4bc), which is exactly what "handle -Version 0.1.0 on current
dist" asks for.

## Usage for the owner

    :: default: validate this repo's dist\ against its own manifest
    powershell -ExecutionPolicy Bypass -File scripts\check-release-manifest.ps1

    :: target a specific dist directory and/or version
    powershell -ExecutionPolicy Bypass -File scripts\check-release-manifest.ps1 -Dist D:\work\gearport\dist -Version 0.1.1

## 0.1.2 (wave62 / w14)

The script itself is not versioned and was NOT renamed by wave 62 (w12
renamed only gate/acceptance/check-wxs scripts); it is version-parameterised
via `-Version`. For the 0.1.2 release, after `scripts\build-release.cmd`
and `package-release.cmd` stage `dist\`:

    powershell -ExecutionPolicy Bypass -File scripts\check-release-manifest.ps1 -Version 0.1.2

Expect: PASS on manifest version `0.1.2`, the four staged binaries, all
`MANIFEST.txt` records by size/SHA-256, `gearport-0.1.2-windows-x86_64.msi`
present, `SHA256SUMS` matching. A stale `dist\` (previous 0.1.x) must
report `expected-not-built` for the 0.1.2 MSI and exit 1 - do not publish
on that result.