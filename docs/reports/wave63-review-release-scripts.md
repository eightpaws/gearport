# wave63 review w14: release scripts, release manifest, WXS, version consistency

Stream w14, read-only review of the 0.1.2 release surface: scripts\gate-0.1.2.cmd,
scripts\acceptance-0.1.2.ps1, scripts\check-wxs-0.1.2.ps1, scripts\test-workspace.cmd,
scripts\publish-release.cmd, scripts\build-release.cmd (+ adjacent package-msi.cmd,
package-release.cmd, check-release-manifest.ps1), dist\MANIFEST.txt contract,
packaging\windows\Gearport.wxs, packaging\winget manifests, and version/tag consistency.

Base compared: D:/work/gearport (branch develop, commit 6b3e5048) - identical to this
worktree's HEAD lineage; review ran against this checkout.

## Verification actually run

- `powershell -File scripts\check-wxs-0.1.2.ps1` on this tree: RESULT: PASS, exit 0,
  all 13 checks (output captured during this review).
- XPath probe against packaging\windows\Gearport.wxs showing `//w:File` enumerates 4
  files (GearportExe Name=Gearport.exe among them) while the script's check 6 query
  `//w:Component[@Name="Gearport.exe"]` matches 0 nodes (see P1-2).
- Git evidence: `git tag -l`, `git ls-remote --tags origin` (network, succeeded),
  `git rev-list --count` master vs develop, `git log -1` per tag, remotes
  (origin = github.com/eightpaws/gearport, upstream = AprilNEA/OpenLogi).
- Static reads of every script listed above, Gearport.wxs, ci.yml/build.yml/release.yml/
  prerelease.yml trigger and job structure, crates/gearport-core/src/perf.rs and env.rs,
  crates/gearport-desktop/src/platform/updater.rs (contract cross-checks only).
- No cargo build/test runs: review-only stream, and the findings below do not depend on
  a 15-minute gate execution.

## P1

### P1-1: the next release tag is occupied; manual tagging contradicts AGENTS.md

- Cargo.toml:49 pins workspace version 0.1.2. Tag v0.1.2 already exists and points at
  3971328d, i.e. HEAD~1 of this branch (own release, annotated, also on origin).
- The natural next semver steps are all taken by foreign-lineage tags: v0.1.3 ->
  6e782574 "chore: release v0.1.3 (AprilNEA)" (2026-05-31), v0.1.4 -> dcd38abd
  (aprilnea[bot]), plus v0.2.0, v0.3.0 ... v0.3.4. `git ls-remote --tags origin`
  confirms v0.1.0-v0.1.4 exist on origin too (annotated). None of v0.1.3+/v0.2.0 are
  ancestors of the current develop tip relevant here; they squat the names.
- Consequence: release-plz (which AGENTS.md "Releases" declares the sole owner of
  stable tags, "never hand-create either tag") computing the next patch version from
  0.1.2 lands on occupied v0.1.3; scripts\publish-release.cmd:116-126 correctly
  refuses to move an existing local or remote tag, so the documented release path is
  blocked until a human decides: delete/retract the legacy tags on origin, or jump
  the version above every occupied name.
- Compounding contradiction: scripts\publish-release.cmd:141 hand-creates the tag
  (`git tag -a %TAG%`) and :150-159 pushes develop plus the tag and creates the GitHub
  Release, while AGENTS.md assigns tag creation exclusively to release-plz and to
  prerelease.yml for betas. Two policies, one pipeline; the repo follows the script,
  the guidance says the opposite. Whichever wins, the guidance and the script must be
  reconciled before the next cut.

### P1-2: check-wxs-0.1.2.ps1 check 6 is vacuous - permanent false PASS

- scripts\check-wxs-0.1.2.ps1:89 queries `//w:Component[@Name="Gearport.exe"]` and
  :90 passes when the count is 0, labelled 'No File Name="Gearport.exe"' with the
  comment "old GUI name did not remain in the package".
- In this schema the installed file name lives on `File/@Name`, never on `Component`
  (probe result: `//w:File` returns 4 files, one named Gearport.exe; the Component
  query returns 0 against the very same document). The check therefore can never
  fail, whatever regression happens to the file names - it is the exact CLI-vs-GUI
  name-collision guard described in Gearport.wxs:125-133, and it guards nothing.
- Direct self-contradiction proof from one run: check 1 (:56-61) PASSES asserting
  MainExecutable's File Name IS 'Gearport.exe', while check 6 PASSES asserting no
  such name exists. Both cannot be measuring what their labels say; check 6 measures
  nothing.
- No artifact impact today (the current WXS was independently verified correct: the
  GUI installs as Gearport.exe, the CLI as bin\gearport.exe, one File per name), but
  gate step [4/4] reports PASS for a check that cannot detect the regression it names.
  Fix: query `//w:File[@Name="Gearport.exe"]` and require exactly 1 (the KeyPath GUI
  file), or whatever precise invariant the author intended; keep the label honest.

## P2

### P2-1: gate-0.1.2.cmd hardcodes the main tree's wrapper

- scripts\gate-0.1.2.cmd:34 `set MSVC=D:\work\gearport\cargo-msvc.cmd` couples this
  worktree's gate to the primary checkout's location. Every sibling resolves it
  relative to the script: test-workspace.cmd:37 and build-release.cmd:44 use
  `%~dp0..\cargo-msvc.cmd`. cargo-msvc.cmd is git-tracked at the repo root
  (`git ls-files` confirms), so a worktree-local copy always exists at the same
  commit. Failure mode elsewhere is loud (wrapper missing -> steps FAIL), not green,
  so this is portability/consistency, not false-green - but the gate's own header
  brags "tests always target THIS checkout" while borrowing the main tree's toolchain
  entry point.

### P2-2: gate coverage vs its "0.1.2 release surface" claim

- Steps R1-R3 cover gearport-ipc, agent-core, agent, guard, migrate, cli, desktop
  (--lib), ui. Skipped despite being 0.1.2 headline areas: gearport-core (config
  settings incl. auto_install_updates handling; the SCHEMA_VERSION the migrate
  convert test mirrors), gearport-legacy (the G710 driver layer, heavily unit-tested:
  backlight/control/session/mapping etc.), gearport-device and gearport-hid
  (standalone inventory/hotplug), gearport-hook, gearport-inject, gearport-camera,
  gearport-flow, gearport-qa.
- Mitigation: CI runs workspace-wide tests (ci.yml:324, :367, :392), so the surface
  is not unprotected on push. The finding is that the script presents itself as the
  release-surface gate while omitting two of the four 0.1.2 feature areas; either
  widen R1 or retitle the script honestly.

### P2-3: three scripts parse the version differently

- build-release.cmd:135 keeps the LAST `findstr /b /c:"version = "` match (plain
  `do set`), publish-release.cmd:101 and package-msi.cmd:21 keep the FIRST
  (`if not defined VERSION`). Today Cargo.toml has exactly one matching line (:49),
  so all agree; the moment a second top-level `version = ` line appears, the
  manifest could vouch for a different version than the MSI carries. One owner for
  this decision (e.g. an xtask subcommand) would remove the class.

### P2-4: test-workspace.cmd blesses every "os error 2" line unconditionally

- scripts\test-workspace.cmd:121-122: any log line matching 'os error 2' is skipped
  by the coverage gate and attributed to the gearport-flow flake class. A launch
  failure of some other crate's test harness (missing DLL, AV interference) would be
  waved through as "known flaky" once the three retries pass, exiting 0. The
  authoritative "FULL RUN HAD FLAKY TARGETS; retried and passed" header and the kept
  logs mitigate; tightening the attribution (require the os-error line to sit under
  a gearport-flow target) would close it.

### P2-5: acceptance-0.1.2.ps1 hand-copied process lists and substring version match

- The name list "Gearport", "Gearport" is duplicated verbatim in four places
  (Stop-AppProcesses :125-126, exe candidates :144, stray scan :170-171, leftover
  scan :264-265) - obvious rename residue, harmless today. The deeper issue: these
  lists are hand-maintained copies of install facts owned by Gearport.wxs; a future
  product rename makes acceptance silently stop checking the real processes and stay
  green.
- :162 matches the CLI version with `-match [regex]::Escape($Version)`, a substring
  test: a hypothetical "0.1.20" or "0.1.2-beta.N" output satisfies expected "0.1.2".
  Word-boundary or equality-after-split would be exact.

### P2-6: winget manifest is stale on version and asset naming

- packaging\winget\EightPaws.Gearport.yaml:23 PackageVersion: 0.2.0; :32/:35
  InstallerUrl point at `.../releases/download/v0.2.0/Gearport-v0.2.0-windows-{x64,arm64}.msi`.
  The workspace is 0.1.2; the local pipeline names assets
  `gearport-<version>-windows-x86_64.msi` (package-msi.cmd:28) and the CI leg emits
  `out\Gearport.msi` per arch (build.yml:813). No URL any current producer makes.
  No workflow, script, or doc references the winget files (grep across .github,
  scripts, docs: zero hits), so it is dormant - but committed and misleading; either
  fix it against the real release naming or drop it until winget publishing exists.

### P2-7: beta pipeline assumes master; the trunk is develop

- prerelease.yml header: "Run it from `master`"; AGENTS.md says branches go off
  master. Reality: master is an ancestor of develop and 1020 commits behind
  (`git rev-list --count master..develop` = 1020, reverse = 0); the base tree sits on
  develop; publish-release.cmd:94 correctly demands develop. A beta dispatched per
  the documented procedure would tag a months-old commit. Guidance and workflow
  comments need the branch-name correction (guidance edits belong to maintainers).

### P2-8: WXS comment hygiene

- Em dashes at Gearport.wxs:128, 188, 190, 197, 201 (and .github\workflows\release.yml
  at :15, 106, 107, 113, 169, 236, 252, 322, 396, 481) violate the wave rule "hyphen
  only"; pre-existing, listed for the cleanup pass.
- Gearport.wxs:64 cites "qa-release.md 4.3" - docs\qa-release.md does not exist in
  the tree. :65 contains a garbled sentence ("Later upgrades later versions stay
  normal forward upgrades"). The "0.1.0 is the first Gearport release package"
  framing predates the shipped 0.1.1/0.1.2 although the AllowDowngrades rationale
  (block A installing over an older upstream install) still stands.

### P2-9: orphaned packaging scripts from the pre-bundle era

- package-msi.cmd:8 points at nonexistent `scripts\package-release-0.1.0.cmd`.
- package-release.cmd packages a two-binary world: hardcoded ZIPNAME gearport-0.1.zip
  (:29-ish region), prerequisites only gearport.exe + gearport-desktop.exe, no
  agent/overlay/MANIFEST-aware naming tied to the workspace version. Nothing in the
  0.1.2 flow calls it (publish-release.cmd uses package-msi.cmd directly; the
  portable zip ships from CI). Retire it or bring it to the three-process bundle.

## Informational

- MANIFEST.txt vouches for cli/desktop/agent only; the overlay is staged later by
  publish-release.cmd:134, after build-release wrote the manifest, so it has no hash
  record. Its bytes ship inside the MSI, whose hash SHA256SUMS attests - an unbroken
  chain, but worth knowing when debugging "which build is this".
- Fork releases cut by publish-release.cmd are unsigned: the Authenticode signing
  path lives in tag-gated CI, and release.yml deliberately ignores v* tags
  (release.yml:6-8, header comment). Integrity rests on SHA256SUMS alone. Intentional
  per the script header; docs claiming signed installers would be wrong (flag for
  the docs streams).
- Updater contract aligns: platform/updater.rs defaults to owner/repo
  eightpaws/gearport with checksum file SHA256SUMS (:58-69, :156-160) and a test
  asserts the asset names match the release MSI (:342-344) - matching what
  publish-release.cmd:159 uploads.

## Areas verified clean (no gaps found)

- check-wxs-0.1.2.ps1 checks 1-5: exe names/sources, Start Menu shortcut target,
  MajorUpgrade attribute pair (AllowDowngrades=yes without the conflicting
  attributes), both fixed UpgradeCode GUIDs - executed on this tree, all PASS and
  every value matches Gearport.wxs.
- Gearport.wxs installer semantics: per-user install dir matches the acceptance
  script's expectation (%LOCALAPPDATA%\Programs\Gearport); bin PATH element is
  HKCU-scoped, append, removable on uninstall; the CloseApplication rows are correct
  as authored - verified against the WixToolset Util extension source/docs that the
  mere presence of TerminateProcess (including "0") enables post-timeout termination
  and requires RebootPrompt="no", which the file sets; the headless-agent rationale
  in the comment holds; the ExitDialog launch checkbox conditions are sound.
- build-release.cmd isolation claims hold: the GEARPORT_PROFILE knob exists
  (crates/gearport-core/src/env.rs:12, ast-grep-guarded owner), the smoke runs from
  a bare scratch copy, a pre-check refuses to contend with a running GUI, a failed
  hash fails the release, a wrong-checkout build is refused rather than vouched for
  (:57-61), and the manifest's "lto=fat, codegen-units=1" claim matches Cargo.toml
  [profile.release] (:186-189).
- acceptance-0.1.2.ps1 measurement contracts: perf marks are written as
  "<label> <milliseconds>" (crates/gearport-core/src/perf.rs:71) and the parsers
  match; the required markers exist (first_frame at desktop runtime.rs:108,
  lifecycle_start at agent main.rs:177); perf-smoke.ps1's parameter names match the
  acceptance call site; exit-code discipline and the stray-instance fail-safe are
  coherent.
- check-release-manifest.ps1: strict record regex, size+SHA verification, MSI naming
  convention, and the "MSI must be listed in SHA256SUMS" requirement contain no
  false-green path found; missing artifacts fail rather than skip.
- publish-release.cmd safety block (argument scan with unknown-arg abort,
  GEARPORT_NO_PUSH veto, develop-only push, explicit refspec push, no-force tag
  policy, dirty-tree guard): logic matches its documented rules.
- Schema-12 inside the gate: CONVERT_SCHEMA_VERSION = 12 is asserted in the
  gearport-migrate convert tests (crate is in gate step R1), so the schema bump is
  covered by the local gate even though gearport-core itself is not (see P2-2).

## Unresolved / needs a maintainer decision

- The tag ladder (P1-1): deleting legacy tags on origin vs jumping the version number
  is a release-policy call, not a review fix. Until it is made, neither release-plz
  nor publish-release.cmd can cut the next release cleanly.
- Whether AGENTS.md (release-plz owns tags) or publish-release.cmd (hand-cut tags)
  is the intended future: both cannot be true.