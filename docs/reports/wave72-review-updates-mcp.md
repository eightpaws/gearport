# wave72 review: updates-channels and MCP fixes - none landed yet at beta head

Read-only review on branch `wave72/w10` at HEAD `e046f6ff`. Scope per
tasks.md: verify that the wave71 findings are closed correctly - R1-R5
(`docs/reports/wave71-review-updates-channels.md`) and F1-F7 (minus F2,
which wave71 scored as an architecture observation; the task line says
"F1-F7", so F2 is listed here too for completeness) from
`docs/reports/wave71-review-mcp-connector.md`.

## Verdict: nothing to close yet - zero of twelve findings are fixed at this head

The fix work lives on the writer branches `wave72/w1` (MCP, task F-list)
and `wave72/w2` (updates-channels, task R-list). At the time of this
review both branches point at `e046f6ff`, the same commit as `beta` and
as every other `wave72/*` branch; neither carries fix commits, and no
uncommitted edits to the relevant files exist in their worktrees. Every
finding below was re-verified directly against the code at this head,
and all twelve remain open exactly as wave71 described them.

This report therefore doubles as the acceptance checklist for the
re-review: each entry states what "closed" must look like when the
writer commits land. No source files were changed and no build gate was
run (nothing compiled differently than at wave71).

## R-findings (updates-channels), owner: wave72/w2

### R1 (P1) feed release-page links name AprilNEA/Gearport - OPEN

- `xtask/src/support/update_feed.rs:122-125` still formats
  `https://github.com/AprilNEA/Gearport/releases/tag/{tag}` for
  `release_page_url`; the pinned tests carry the same spelling
  (`xtask/src/support/update_feed/tests.rs:13-16`,
  `xtask/src/commands/release/appcast/tests.rs:134`,
  `xtask/src/commands/release/channels/tests.rs:22`).
- Meanwhile the canonical identity everywhere else is
  `eightpaws/gearport`: `Cargo.toml:58`, `brand.rs:20-25`
  (`REPO_URL`/`HELP_URL`/`RELEASES_URL`, guarded by the brand test that
  asserts no "AprilNEA" in URLs at `brand.rs:647`), desktop
  `UPDATE_REPO` default (`updater.rs:78-81`).
- Note: `c0b8a4de` (fix(release): numeric MSI ProductVersion, fork repo
  in Linux installer) touched `packaging/linux/install.sh` and
  `scripts/package-msi.cmd` but did not touch the feed link.

Closed means: `release_page_url` derived from the single owner
(`gearport_core::brand`), both pinned tests updated, and per the wave71
suggestion an ast-grep guard keeping `github.com/<org>/...` release-URL
literals out of non-brand code. Other surviving `AprilNEA` references
(found by grep at this head: `gearport-assets/src/http.rs:43` user-agent,
theme/extension metadata URLs, German README badges, docs) are outside
the R1 scope but worth one sweep decision by the maintainer.

### R2 (P2) asset patterns hardcode "windows" on every OS - OPEN

`update_asset_patterns` (`updater.rs:268-277` after this head's drift;
the substrings are `gearport`, the literal `"windows"`, host arch, format
ext) still demands a `windows` marker in the asset name on macOS and
Linux, while `release_format()` is platform-aware (`dmg`/`msi`/`tar.gz`).
The module-contract contradiction wave71 flagged (doc says the engine
serves Windows/Linux/dev runs, pattern set makes Linux resolution
impossible) is unchanged. Closed means either the pattern token becomes
platform-derived or the doc/tar.gz branch is explicitly reconciled to
"Windows-only engine updates"; one owner, one claim.

### R3 (P2) copy says channel change applies at next launch - OPEN

Behavior is still immediate: `switch_channel` records and re-checks right
away (`updater.rs:369-378` and its doc comment). The stale claims survive
in two places:

- `crates/gearport-core/src/config/settings.rs` field doc: "The updater
  reads it once per launch, so a change applies after a restart."
- All 24 locale catalogs still say "A change applies the next time
  Gearport starts" / "Изменение применится при следующем запуске" etc.
  (`crates/gearport-ui/locales/en.toml:649`, ru the same sentence; grep
  confirms the key present in 24 files).

Closed means the field doc and all 24 catalogs reworded (own focused i18n
change per `.agents/rules/i18n.md`), ideally noting the Sparkle caveat
that wave71 documented (`updater.rs:44-47`).

### R4 (P2) diagnostics comment claims the opposite of the code - OPEN

`crates/gearport-desktop/src/services/diagnostics.rs` still carries:
"`update_channel` is the channel this launch's updater follows. A channel
picked since then applies at the next launch, so the report does not name
it." while `collect` fills the field from `channel_in_use`, which reads
the recorded mid-launch slot first. Delete or rewrite the stale sentence;
the existing updater test already pins the correct behavior.

### R5 (P2) update_feed module doc overclaims; manifest_url unused in production - OPEN

The module doc (`crates/gearport-core/src/update_feed.rs:1-9`) still
promises "the app reads the built-in engine's manifest from it ... cannot
drift apart". Grep at this head finds `UpdateChannel::manifest_url`
referenced only by its own unit tests; the engine fetches via
`GitHubSource` against the Releases API independently, and the base URL
still governs only the Sparkle stamp and the consent host. Closed means
either wiring the engine to the manifest URL or trimming the doc claim to
what is true (Sparkle + consent disclosure), per wave71's fix direction.

## F-findings (MCP connector), owner: wave72/w1

All citations are `crates/gearport-cli/src/cmd/mcp.rs` at this head.

### F1 (P2) MAX_LINE_LEN does not bound buffering - OPEN

Line 52-54 comment still claims refusal instead of unbounded buffering,
but the loop still uses plain `input.read_line(&mut line)` (line 73) and
checks `line.len() > MAX_LINE_LEN` only after the whole line is in memory
(line 85). Closed means a capped read (e.g. `take(MAX_LINE_LEN + 1)`),
refusal on cap exceeded, and framing preserved for the remainder; a test
streaming an oversized line without newline would prove it.

### F2 (P2) inventory decision duplicated from cmd/devices.rs - OPEN

`collect_inventory` (line 718 onward) still re-implements the agent-first
fallback inline, with the comment admitting the canonical decision lives
in `cmd/devices.rs collect`. Shape difference persists: `devices --json`
envelope emits `schema_version`, `private_suppressed`, `camera_audio`
(`cmd/devices.rs:334-344`) while the MCP envelope emits only
`source`/`count`/`devices` (line ~707). Consolidation per AGENTS.md
single-source rule is the closure path; the task file lists F2 under
w1's allowed surface, so treat it as in-scope for the re-review.

### F3 (P2) list_devices output shape drifted - OPEN

Same site as F2: no `private_suppressed` marker in the MCP document, and
serial suppression is hand-done by `suppress_serial` inserting
`"serial": null` (line 733) instead of going through the policy owner
`mask_serial`/`with_policy` in `cmd/devices.rs`. Consumers still cannot
tell "withheld by policy" from "no policy applied".

### F4 (P2) synchronous G710 probe stalls the session - OPEN

`tool_g710_status` still calls `gearport_legacy::probe_g710_live()`
directly inside the async session loop (line 649); no `spawn_blocking`,
no timeout anywhere in the module (grep: zero hits). The wave67
recommendation remains unimplemented.

### F5 (P2) write tool has no audit log and no dry-run preview - OPEN

Grep for audit/dry_run/preview in mcp.rs: zero hits. `tool_patch_config`
(performs no logging; refusal is still the bare
`repeat with confirm: true` string with no preview of which keys would
change, lines ~493-497). Spec section 4 requires both for every write
tool.

### F6 (P2) initialize echoes any requested protocolVersion - OPEN

`initialize_result` (lines 217-221) still returns
`requested.unwrap_or(PROTOCOL_VERSION)` verbatim, and the test at line
785 pins the echo of `2025-06-18`. Task asks for strict behavior: echo
only supported revisions, otherwise fall back. Closure also needs the
module comment/doc alignment and, ideally, the spec's protocol-section
note wave71 asked for.

### F7 (P2) get_config exposes full config and filesystem paths - OPEN

`tool_get_config` (lines 476-485) still serializes the entire parsed
config plus the resolved path into the model-visible result. Closure is
the scoping decision wave71 left open: redacted view, app-settings-only
view, or an explicit documentation of why the full dump is intended.

## Checks run

- `git worktree list`, per-branch `git log`/`git status` for
  `wave72/w1..w12`: all writers at `e046f6ff`, no fix commits, no
  uncommitted edits to mcp.rs/updater.rs/update_feed.rs/settings.rs/
  diagnostics.rs/locales in any writer worktree.
- Direct re-read of every cited location above at this head; grep sweeps
  for `AprilNEA`, `manifest_url`, `audit|dry_run|preview`,
  `read_line|MAX_LINE_LEN`, `probe_g710_live|spawn_blocking|timeout`.
- No cargo command was run: no source changed, and the wave71 gates
  (mcp unit tests, updater tests) cover the same untouched code.

## Suggested guidance changes

None new. Wave71's suggestions stand (ast-grep guard for release-URL
literals if R1 lands; inventory/serial-projection ownership note for
F2/F3).