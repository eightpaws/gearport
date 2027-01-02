# wave66 review w15: release scripts at 0.1.2 after the revert - gate, acceptance, check-wxs, publish/tag guards

Stream w15, read-only audit of the release surface after commit 43de885d ("revert:
return version and scripts to 0.1.2, withdraw accidental 0.1.5"). Base: branch
wave66/w15 at ce45ba3b (= develop). No source file was edited; this report is the
only artifact. Evidence commands were run against this checkout on the audit date;
results are quoted inline.

## Verdict

The revert is faithful and complete: no stale 0.1.5 reference, no false-PASS path,
and every tag/publish guard intact. Three P2 findings remain (one stale script-name
pointer in a live script header, one unanchored version match in the acceptance
script, cosmetic rename residue in its process arrays). None blocks anything today.

## What was verified, with real results

### 1. Version state is uniformly 0.1.2

- Root `Cargo.toml:49` is the only line starting with `version = `: `0.1.2`.
  All three consumers that parse it (`scripts/build-release.cmd:135`,
  `scripts/package-msi.cmd:21`, `scripts/publish-release.cmd:101`) therefore
  resolve VERSION=0.1.2 and TAG=v0.1.2.
- Workspace dependency pins for gearport-hidpp, gearport-device-registry,
  gearport-fixture, gearport-async-hid all read `version = "0.1.2"`;
  `crates/gearport-async-hid/Cargo.toml` keeps its own explicit `0.1.2`.
- `Cargo.lock`: every gearport-* package is 0.1.2 (checked via grep over the
  lock). The remaining "0.1.5" strings in the lock are external dependencies
  (android_system_properties, foldhash, futf, loop9, ...) - legitimate.

### 2. The revert restored the scripts byte-for-byte (modulo line endings)

`git diff --stat --ignore-cr-at-eol 51160f53~1 HEAD -- scripts/` prints nothing:
the post-revert `gate-0.1.2.cmd`, `acceptance-0.1.2.ps1` and `check-wxs-0.1.2.ps1`
are content-identical to their pre-bump state; the raw diff shows only a CR/LF flip.
No half-renamed leftovers: `git grep` for `gate-0.1.5`, `acceptance-0.1.5`,
`check-wxs-0.1.5`, `0.1.5.cmd`, `0.1.5.ps1` across tracked files returns empty.

### 3. Script names and internal references agree

- `scripts/gate-0.1.2.cmd:40` calls `scripts\check-wxs-0.1.2.ps1`; the file exists.
- `scripts/acceptance-0.1.2.ps1:46` defaults `-Version "0.1.2"`; help/examples use
  the same name and version.
- Report docs carry the rename history correctly: the revert fixed the wave65
  section of `docs/reports/wxs-check.md` back from 0.1.5 to 0.1.2; older sections
  keep their original historical wording (append-style log, intentional).
- No workflow (`ci.yml`, `windows-x64.yml`, ...) references any versioned script
  name or a 0.1.x literal (`grep -rn "0\.1\.[0-9]" .github/workflows/` is empty).

### 4. Live runs on this head

- `powershell -NoProfile -ExecutionPolicy Bypass -File scripts\check-wxs-0.1.2.ps1`
  -> 13 PASS lines, `RESULT: PASS`, RC=0. The wxs namespace checked by the script
  (v4) matches `packaging/windows/Gearport.wxs`; no version literal is baked into
  the wxs (ProductVersion arrives via `-d Version=%VERSION%`).
- `cargo-msvc.cmd test -p xtask release` -> `test result: ok. 106 passed; 0 failed`
  (covers ReleaseTag parsing / build-version rules behind `release version`,
  next-beta naming, checkout_version_bump refusing when a release tag exists,
  stamp_version rollback paths). Tree stayed clean afterwards (`git status`
  empty). The `--locked` error lines inside the output are fixture stderr from
  passing negative-path tests, not suite failures.
- `acceptance-0.1.2.ps1` was NOT executed: it launches and kills real app
  processes on the owner's machine; live acceptance stays the owner's step per
  docs/reports/acceptance-0.1.2.md. Audit below is static.

### 5. Publish/tag guards

`scripts/publish-release.cmd` against the current state:

- Tag squatting is blocked: v0.1.2 exists both locally (`git tag -l`) and on
  origin (`git ls-remote --tags origin` shows v0.1.0-v0.1.4 plus the legacy
  ladder documented in wave64-review-release.md). The script checks the local tag
  (`publish-release.cmd:116-120`) and the remote tag (`:121-126`) before any
  build, so running it today aborts with "tag already exists" - there is no path
  that moves or re-creates an immutable published tag.
- Clean-tree gate at `:106-110`; `--push` restricted to the develop branch
  (`:92-97`); push vetoed by `GEARPORT_NO_PUSH=1` (`:66`, `:85-87`); default run
  is local-only; unknown arguments abort before side effects (`:53-64`).
- This matches the fork policy documented at `docs/DEVELOPMENT.md:903` ("Gearport
  0.1.x: manual release tags"): release-plz does not run here, publish-release.cmd
  is the sanctioned cut path.

### 6. Published state matches the scripts

`gh release view v0.1.2 --repo eightpaws/gearport` -> assets exactly
`gearport-0.1.2-windows-x86_64.msi` + `SHA256SUMS`, the pair produced by
`package-msi.cmd` (MSI name pattern and single-line SHA256SUMS writer at
`package-msi.cmd:55`) and uploaded by `publish-release.cmd:159`. CHANGELOG top
section is marked "(не выпущено)" (ce45ba3b), so no doc claims the post-0.1.2
wave work is released.

## Findings

### P2-1: stale script pointer in a live script header

`scripts/package-msi.cmd:8` tells the operator to "run
scripts\package-release-0.1.0.cmd"; that file does not exist (the current name is
`scripts\package-release.cmd`; the 0.1.0-era name survives only in old 0.2-*
report docs). Comment-only, but it is a wrong reference inside the active
Windows release chain. Fix: point at `scripts\package-release.cmd`.

### P2-2: acceptance version check is an unanchored substring match

`scripts/acceptance-0.1.2.ps1:162`: `$cliOut -match [regex]::Escape($Version)`.
A CLI reporting e.g. `0.1.20` or `10.1.2` would still contain `0.1.2` and PASS
the check - a latent false PASS if the ladder ever reaches two-digit minors or
patch levels. Low practical risk today, but this script is the acceptance gate;
an anchored/token match (for example require the version as a whole word, or
compare exact trimmed output tokens) closes it.

### P2-3: rename residue - duplicated entries in acceptance arrays

`scripts/acceptance-0.1.2.ps1` lists "Gearport" twice in the process arrays
(`:125-126`, `:170-171`, `:264-265`) and "Gearport.exe" twice among exe candidates
(`:144`); `$p2` fetched at `:228` is never used. Harmless at runtime (a duplicate
Get-Process/Stop-Process entry is a no-op the second time), cosmetic only, but it
reads like a botched find/replace and invites "did I miss a name?" doubts during
live acceptance. Pre-existing before the bump; not introduced by the revert.

## Observations (not scored)

- `.github/workflows/release.yml:7-9` carries `tags-ignore: ["v*"]` ("upstream
  release pipeline must not run on our v* tags"), while `prerelease.yml` comments
  and the `release-plz.toml` header still describe tag pushes feeding release.yml.
  On this fork prerelease.yml is inert anyway (it demands an open release-plz PR,
  which the fork does not create), so this is comment-level drift in dormant
  automation, not a live defect. Worth aligning the comments when release
  automation is revisited.
- `docs/DEVELOPMENT.md:908` uses tag `v0.1.1` as its example ("creates the tag
  v0.1.1 locally"); harmless illustration, slightly stale against 0.1.2.
- `gate-0.1.2.cmd` can print "GATE OK" with R4=SKIP when the WXS script is
  absent (`:82-87`, `:104`, `:110`). Documented as optional and the file is in
  tree, so real runs execute it; noted only for completeness.
- Under `ErrorActionPreference = 'Stop'`, `acceptance-0.1.2.ps1:204` (and `:225`)
  would throw instead of recording a FAIL row if the launched app exits between
  Start-Process and Get-Process. Narrow race; the marker waits afterwards mostly
  cover it.

## No gaps found in

- Version consistency across Cargo.toml / Cargo.lock / workspace pins / async-hid.
- Revert fidelity of scripts/ and the rename history in docs/reports/.
- Stale-name or 0.1.5 references anywhere in tracked files (workflows included).
- Tag-overwrite protection, dirty-tree protection, push vetoes in
  publish-release.cmd.
- check-wxs correctness (namespace match, UpgradeCode pins, single-GUI-file rule)
  - confirmed by an actual PASS run at this head.
- xtask release version/tag logic - 106 unit tests green at this head.

## Unresolved items

None blocking. The three P2 fixes touch scripts owned outside this review stream
(reviewer role is read-only on source); they are left to whoever next owns
scripts/ or to a follow-up stream.