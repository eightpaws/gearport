# WXS 0.1.1 validation

- Date: 2026-12-30
- Script: scripts/check-wxs-0.1.1.ps1 (formerly check-wxs-0.1.0.ps1;
  renamed in wave 58, w8) - Windows PowerShell 5.1, UTF-8 BOM
- Target: packaging/windows/Gearport.wxs (branch wave56/wxs-check, base 8e0da322)

## How to run

    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-wxs-0.1.1.ps1 [-WxsPath <path-to-wxs>]

Default target is packaging/windows/Gearport.wxs resolved relative to the script.
Prints one PASS/FAIL line per check plus RESULT, exits 1 on any FAIL.

## Checks and results on the current WXS (all PASS, exit 0)

Verified 2026-12-30 against `D:\work\gearport\packaging\windows\Gearport.wxs`
(script run under its pre-rename name; steps unchanged by the wave58 rename):

1. MainExecutable component exists.
2. MainExecutable Name="Gearport.exe", Source="$(var.ExeFile)" (the build supplies the desktop exe; CI passes signed-exe\Gearport.exe, package-msi.cmd passes gearport-desktop.exe).
3. AgentExecutable component exists, Name="gearport-agent.exe".
4. OverlayExecutable component exists, Name="gearport-overlay.exe".
5. Shortcut Target="[INSTALLFOLDER]Gearport.exe".
6. MajorUpgrade exists with AllowDowngrades="yes".
7. MajorUpgrade has no AllowSameVersionUpgrades and no DowngradeErrorMessage (WIX0035 conflict).
8. UpgradeCode unchanged for both architectures:
   - x64: 981D0C70-179E-4EE8-8F1E-0EB6877EAE94
   - arm64: 2A989A66-36FE-4999-ACE2-3E79AE02D12A
   One UpgradeCode per architecture, fixed forever (Windows Installer treats x64 and arm64 as the same 64-bit family), see the WXS comment block.
9. No legacy File Name="Gearport.exe" in any component.

## Negative check

A copy of the WXS with AllowDowngrades="no" produced FAIL on the
AllowDowngrades check, RESULT: FAIL, exit 1. The exit-1 contract works.

## 0.1.2 (wave62 / w14)

The script is renamed `scripts\check-wxs-0.1.2.ps1` (wave 62, w12);
checks and exit codes are unchanged. Re-run against the current
`packaging\windows\Gearport.wxs` as part of the 0.1.2 gate:

    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-wxs-0.1.2.ps1

Expected: all 9 checks PASS, exit 0. UpgradeCode stays
981D0C70-179E-4EE8-8F1E-0EB6877EAE94 (x64) / 2A989A66-36FE-4999-ACE2-3E79AE02D12A
(arm64) - fixed forever, one per architecture. `gate-0.1.2.cmd` runs
this step automatically when the script is present.

## 0.1.2 (wave65)

Renamed to `scripts\check-wxs-0.1.2.ps1` for the 0.1.2 release prep
(wave 65); checks, output and exit codes unchanged. The release gate is
now `scripts\gate-0.1.2.cmd`, which runs this script as step [4/4] when
it is present:

    powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-wxs-0.1.2.ps1

UpgradeCodes unchanged (x64 981D0C70-179E-4EE8-8F1E-0EB6877EAE94 /
arm64 2A989A66-36FE-4999-ACE2-3E79AE02D12A, fixed forever).