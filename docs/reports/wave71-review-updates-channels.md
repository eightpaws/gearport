# wave71 review: updates-channels - defects at 0.1.2-beta.4

Read-only review at HEAD `29fd6bc2` (branch `wave71/w6`). Scope: the
updates-channels theme end to end - the `UpdateChannel` model
(`crates/gearport-core/src/update_feed.rs`), the desktop updater wiring
(`platform/updater.rs`, `ui/version.rs`, `windows/settings/updates.rs`,
`windows/update_consent.rs`, `state/settings.rs`, `services/diagnostics.rs`),
the CLI status surface (`crates/gearport-cli/src/cmd/mcp.rs`), the feed
publishing pipeline (`xtask/src/support/update_feed.rs`,
`xtask/src/commands/release/{channels,appcast,latest_json}.rs`,
`xtask/src/support/release_tag.rs`), the workflows (`release.yml`,
`prerelease.yml`, `build.yml`) and the locale copy. No code was modified.

Verdict: the channel decision itself is well owned (one `followed()`, one
recording slot, guarded by tests and two ast-grep owner rules), but the
publishing pipeline and the user-facing copy have drifted from it. Five
findings below: one P1, four P2.

## R1 (P1): feed release-page links name a different repository than everything else

`release_page_url` bakes the changelog/release-notes URL into every published
feed:

- `xtask/src/support/update_feed.rs:122-125` formats
  `https://github.com/AprilNEA/Gearport/releases/tag/{tag}`.
- It is consumed by the manifest (`commands/release/latest_json.rs:111`,
  `release_url`) and by every appcast item link
  (`commands/release/appcast.rs:113, 271-272`), so it lands in the Sparkle
  update window and in `channels/*/latest.json` for every release.
- The test pins the same spelling: `xtask/src/support/update_feed/tests.rs:13-16`
  and `xtask/src/commands/release/appcast/tests.rs:134`.

Every other place in the repo identifies the publishing repository as
`eightpaws/gearport`:

- `Cargo.toml:58` `repository = "https://github.com/eightpaws/gearport"`;
- `crates/gearport-core/src/brand.rs:21-25` (`REPO_URL`, `HELP_URL`,
  `RELEASES_URL`) and `brand.rs:266-270` (`release_tag_url`, used for the
  running-build link);
- the desktop engine default `UPDATE_REPO` in
  `crates/gearport-desktop/src/platform/updater.rs:78-86`;
- the git remotes: `origin` is `eightpaws/gearport` (where `release.yml`
  publishes and where `prerelease.yml:119-130` creates the tags), `upstream`
  is `AprilNEA/OpenLogi` - a different project name again, so
  `AprilNEA/Gearport` matches neither remote.

Impact: the "release notes"/changelog link shown to users in update dialogs
points at a repository that is not where the releases are published (almost
certainly a 404 or the wrong project). This is also exactly the
single-source-of-truth violation AGENTS.md warns about: the repository
identity has two owners that disagree, and xtask did not consume
`gearport_core::brand` even though it already depends on the crate
(`latest_json.rs:12` imports `brand::APP_ID`). Fix direction: derive
`release_page_url` from `brand::REPO_URL` (or whatever the maintainers
declare canonical) and update the two pinned tests; if `AprilNEA/Gearport`
is genuinely canonical, the brand constants, `UPDATE_REPO` and `Cargo.toml`
are the ones that must move - both cannot stay as they are.

## R2 (P2): engine asset patterns hardcode `windows` on every OS

`update_asset_patterns` (`crates/gearport-desktop/src/platform/updater.rs:268-277`)
returns the substrings `gearport`, `windows`, the host arch and the format
extension. The format half is OS-aware (`release_format`,
`updater.rs:285-293`: `dmg` on macOS, `msi` on Windows, `tar.gz` elsewhere),
but the OS marker is the literal `"windows"` regardless of platform. The
patterns are documented and tested as substrings a matching asset must
contain (`updater.rs:695-704` asserts every pattern occurs in the release
MSI name), so on Linux and on the macOS no-Sparkle fallback path the pattern
set demands an artifact name containing both the platform's own marker and
`windows`: nothing published can match, and an engine check there can never
resolve an asset.

This contradicts the module contract, which lists the built-in engine as
serving "Windows, Linux, an unbundled `cargo run`"
(`updater.rs:14-16`), and the existence of the `tar.gz` branch implies Linux
engine downloads were intended. The counter-evidence is
`xtask/src/commands/release/latest_json.rs:80-82`, which says Linux installs
update through the distro package manager and deliberately keeps `.deb`/`.rpm`
out of the manifest - so either Linux in-app updating is out of scope (then
the doc line, the `tar.gz` branch and the misleading pattern are wrong) or it
is in scope (then the hardcoded `windows` breaks it). Reconcile one way or
the other; the current state ships contradictory claims in the same module.

## R3 (P2): user-facing copy and core docs say a channel change applies at the next launch; the code applies it within the launch

The implemented contract is immediate application: the module doc promises
"A channel picked in Settings -> Updates applies within this launch at once"
(`platform/updater.rs:43-47`), `switch_channel` records the pick and re-checks
right away (`updater.rs:359-377`), and the test
`a_switched_channel_applies_this_launch_without_rewriting_the_setting`
(`updater.rs:742-825`, asserts at 792-801) pins that a bare commit does not
move the running updater but the switch does, with diagnostics following.

Two places still tell the old story:

- `crates/gearport-core/src/config/settings.rs:207-212`: "The updater reads
  it once per launch, so a change applies after a restart."
- The Settings description string, carrying the same claim in all 24 locale
  catalogs, e.g. `crates/gearport-ui/locales/en.toml:649`: "A change applies
  the next time Gearport starts." (also be/cs/da/de/el/es/fi/fr/it/ja/ko/nb/
  nl/pl/pt-BR/pt-PT/ru/sv/tr/uk/zh-CN/zh-HK/zh-TW).

Impact: on every engine-backed install (Windows, Linux, dev runs) users are
told to restart for a change that already took effect and already triggered a
re-check; the copy also hides the one case where the statement is true (under
Sparkle the appcast tag filter is fixed at load, `updater.rs:44-47, 364-368`).
Fix direction: reword the description and the field doc to match the switch
behavior, ideally noting the Sparkle caveat; the locale fix touches 24 files,
so it deserves its own focused change per the i18n rules.

## R4 (P2): diagnostics comment claims the opposite of what the code and its own test do

`crates/gearport-desktop/src/services/diagnostics.rs:40-41` states: "A
channel picked since then applies at the next launch, so the report does not
name it." But `collect` fills the field from `channel_in_use`
(`diagnostics.rs:23-27`), which reads the recorded slot first
(`updater.rs:133-136`), i.e. it *does* name a mid-launch pick - and the test
at `updater.rs:798-801` asserts exactly that: "the report follows the channel
actually in use". A future reader trusting the comment would "fix" correct
behavior or miss a real regression. Delete or rewrite the stale sentence.

## R5 (P2): `update_feed` module doc overclaims; `manifest_url` has no production consumer

The core module doc says the host layout exists because "The app reads the
built-in engine's manifest from it ... so the URL an installed app reads and
the feed xtask writes for that URL cannot drift apart"
(`crates/gearport-core/src/update_feed.rs:1-9`). In the current tree no
production code calls `UpdateChannel::manifest_url` (defined at
`update_feed.rs:83-88`; the only references are its own unit tests). The
built-in engine fetches through `GitHubSource::new(owner, repo)` against the
Releases API (`updater.rs:247-253`), completely independent of
`GEARPORT_UPDATE_BASE_URL`; the base URL steering is real only for the
Sparkle feed stamped into `Info.plist` (`xtask macos package`, verified by
`build.yml:356`) and for the host shown in the consent dialog
(`update_consent.rs:64`, `updater.rs:152-154`).

Consequences: (a) the drift-prevention guarantee in the doc is aspirational -
xtask and the app agree on layout constants but not on a single fetch path;
(b) an operator pointing `GEARPORT_UPDATE_BASE_URL` at a mirror moves Sparkle
and the consent text while engine-based installs keep querying GitHub, which
nothing surfaces to the user. Either wire the engine to the manifest URL (and
say so), or drop `manifest_url`/trim the doc claim and state plainly that the
base URL governs Sparkle and the consent disclosure only.

## Observations (not scored)

- `update_repo` (`updater.rs:84-86`) silently falls back to the default fork
  when `GEARPORT_UPDATE_REPO` has no `/`; a typo'd build-time variable ships
  a working-looking but wrong-repository binary with no warning. A
  `compile_error!`/panic on malformed input would fail loudly at build time.
- The version stamp label derives its channel from the running version only
  (`ui/version.rs:33-37`, `followed(None, version)`), while the popover
  segment and the hero message use the followed/in-use channel
  (`version.rs:105-106`, `settings/updates.rs:142, 217`). On a stable build
  with Beta picked, the corner stamp reads "(stable)" next to a highlighted
  Beta segment. Defensible as "which build is this", but the mixed signal is
  worth a deliberate decision.
- `write_files` (`xtask/src/commands/release/channels.rs:470-508`) has a
  short window between `remove_dir` and `rename` where `output_dir` does not
  exist; irrelevant for a CI-local step, noted for completeness.

## What held up well

- One decision owner for the channel (`UpdateChannel::followed`), consumed by
  desktop, CLI MCP status (`cmd/mcp.rs:443-450`) and diagnostics; the
  atomic slot codec reserves its sentinel and round-trips under test
  (`updater.rs:88-117, 829-835`), with test-process serialization for the
  global slot (`updater.rs:507-513`).
- Verification posture is strong and tested: checksum-required policy refuses
  checksum-less releases and forged sums without touching the install target
  (`updater.rs:954-1032`), minisign is additive but load-bearing when a key
  is embedded (`updater.rs:1063-1107`), and the `.minisig` pattern-collision
  hazard is documented rather than ignored (`updater.rs:241-246`).
- Offer-only default with opt-in auto-install, once-per-version guard and
  dismissal interplay all decided in one testable function
  (`updater.rs:452-461`) with direct tests.
- Feed composition recomputes from records every run, skips half-uploaded
  records, cross-checks builds across architectures, and warns on the
  Sparkle-vs-engine ordering divergence instead of hiding it
  (`channels.rs:18-38, 195-236, 343-375`).
- Two ast-grep owner guards exist for the layout and the segment styling
  (`crates/gearport-core/.ast-grep/rules/core-update-feed-layout-owner.yml`,
  `crates/gearport-desktop/.ast-grep/rules/gui-segment-owner.yml`).

## Suggested guidance changes

None required. If R1 lands, consider an ast-grep rule forbidding the
`github.com/<org>/...` release-URL literals outside `gearport_core::brand`,
per the guard workflow, so the identity cannot drift a third time.