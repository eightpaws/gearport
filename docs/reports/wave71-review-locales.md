# wave71 review: locales theme (Gearport 0.1.2-beta.4 line)

Read-only review of the locale subsystem at HEAD `29fd6bc2` (branch `wave71/w4`,
workspace version `0.1.2` per root `Cargo.toml`; beta tags are cut by
release-plz, per root AGENTS.md). No source was modified; this report is the
only artifact.

Scope: the whole locales theme in current code - `crates/gearport-core/src/locale.rs`
(negotiation), `crates/gearport-ui/locales/*.toml` (24 catalogs), the parity test
(`crates/gearport-ui/tests/catalog_parity.rs`), the three `rust_i18n::i18n!`
expansion sites (desktop/agent/overlay `main.rs`), the per-process activation
paths (desktop `services/i18n.rs` + `state/settings.rs::commit_language`, agent
`server.rs::reload` + trays, overlay `main.rs` streams), the Crowdin pipeline
(`.config/crowdin.yml`, `.github/workflows/crowdin.yml`, both scripts under
`.github/scripts/i18n/`), and the gpui-component interaction surface.

Prior i18n baselines checked, not carried over blindly:
`wave63-review-i18n.md`, `wave64-review-i18n.md`, `wave66-review-i18n.md`
(g710 key parity at an older head).

## Verdict

No P0 and no P1 found. Structural health of the theme is good: catalog parity,
key coverage, and interpolation arguments all verify clean (details below).
Four P2 findings, each with evidence and a concrete failure or maintenance
impact.

## Method and evidence gathered

All scans were run offline against the current head; commands and outputs are
reproducible from this report.

1. Full-catalog parity re-check with a real TOML parser (Python `tomllib`,
   not the parity test's line parser): all 24 catalogs under
   `crates/gearport-ui/locales/` have exactly `en.toml`'s 1271 keys, in the
   same order, with identical `%{...}` placeholder sets per key. No duplicate
   TOML sections, no unbalanced placeholders, no non-string values other than
   the intended `_version = 1` metadata line.
2. Key-coverage scan: extracted every literal `t!("...")` / `tr!("...")` key
   across all crate sources (comment lines excluded) - 1032 distinct keys,
   0 missing from `en.toml`. Dynamic key producers were checked separately:
   `DeviceKind::translation_key` (`crates/gearport-core/src/device.rs:105-122`),
   the action-label macro table (`crates/gearport-core/src/binding/action.rs`),
   and overlay lock-key titles (`crates/gearport-overlay/src/lock_key.rs:28-37`)
   all resolve into the catalog. The one dot-string in `action.rs` that is not
   a catalog key (`"i18n.key"`, line 310) is doc-comment prose.
3. Interpolation-argument audit: every `t!`/`tr!` call site with named
   arguments was compared against the placeholder set of its key. The regex
   sweep flagged 10 candidates; all 10 were manually verified as false
   positives from multi-line call syntax (arguments on following lines), e.g.
   `features/advice.rs:293-297` passes both `source` and `updated`. Zero real
   placeholder/argument mismatches.
4. Crowdin scripts' built-in self-tests were executed locally:
   `merge_crowdin_download.py --self-test` -> 3 tests OK;
   `english_fill_in_report.py --self-test` -> 2 tests OK.
5. `.config/crowdin.yml` cross-check: `export_languages` plus
   `languages_mapping` cover exactly the 23 non-English codes in
   `gearport_core::locale::SUPPORTED` (with the deliberate Crowdin-side renames
   `es-ES`->`es`, `no`->`nb`, `sv-SE`->`sv`). No orphan or missing mapping.
6. rust-i18n unification check: `Cargo.lock` contains exactly one
   `rust-i18n` package (4.2.1), and gpui-component resolves the same one, so
   the "one process-global locale atomic shared with the framework" premise
   documented at `crates/gearport-core/src/locale.rs:14-18` holds. (Stale
   4.2.4 sources exist in the local registry cache from unrelated builds; they
   are not in the lock graph.)
7. gpui-component bundle inspection at the pinned revision: root
   `Cargo.toml:128` pins `gpui-kit` tag `v0.8.1`; `Cargo.lock` resolves
   gpui-component to `#99576db...`. The bundled
   `crates/component/locales/ui.yml` at that revision was scanned for locale
   coverage (counts below in finding P2-1).

## Findings

### P2-1: stale doc claim about which locales gpui-component bundles

Location: `crates/gearport-core/src/locale.rs:22-27` (doc comment on
`SUPPORTED`).

Evidence: the comment states that "a subset (`en`, `zh-CN`, `zh-HK`, `it`) also
matches gpui-component's bundled `ui.yml`, so choosing one localizes the
framework's own widgets too", and that under other locales framework widget
strings "fall back to English". The bundled `ui.yml` at the pinned revision
(v0.8.1, checkout `99576db`) actually carries per-key locale maps with these
coverage counts: `en` 120, `pt-BR` 120, `zh-CN` 120, `zh-HK` 120, `zh-TW` 83,
`it` 44.

Impact: the documented contract is wrong in both directions. `pt-BR` is fully
bundled, so a Brazilian-Portuguese selection localizes framework widgets too,
contrary to the comment; `zh-TW` and `it` are only partially bundled, so their
widget strings half-localize and half-fall-back, a state the comment does not
describe. Anyone maintaining `SUPPORTED` (adding a locale, auditing picker
behavior, or debugging "why is this widget still English") gets misled by the
only in-repo statement of this coupling. The coupling itself is real and
unguarded: nothing in tests or CI verifies the claimed subset against the
pinned upstream file, so the comment drifted silently when upstream added
`pt-BR`/`zh-TW` keys.

Suggested direction (not applied, review is read-only): correct the comment to
the measured coverage, and ideally encode the claim where it can be checked -
e.g. a small test or xtask assertion that reads the pinned gpui-component
`ui.yml` (locatable via `cargo metadata`, the same technique
`crates/gearport-desktop/build.rs` already uses for themes) and compares its
locale-key set against the documented subset.

### P2-2: backlight channel drops the UI language; overlay never re-localizes for it

Location: `crates/gearport-ipc/src/ipc.rs:902-911` (`BacklightObservation`),
`crates/gearport-overlay/src/main.rs:142-158` (backlight stream),
`crates/gearport-overlay/src/backlight.rs:29-34` and `:96-98` (localized
rendering).

Evidence: three of the four overlay observation channels carry the configured
UI language on the wire - `ActionRingInvocation` (`ipc.rs:880`),
`LockKeyObservation` (`ipc.rs:927`), `NoticeObservation` (`ipc.rs:982`) - and
the overlay activates the locale from it before rendering: `main.rs:90`
(notices), `main.rs:110` (lock keys), `main.rs:130` (ring invocations).
`BacklightObservation` is the odd one out: it has no `language` field, and the
backlight stream loop (`main.rs:142-158`) is the only receive loop that never
calls `gearport_core::locale::activate`. Yet the backlight view renders
translated text: `t!("device.backlight")` (`backlight.rs:31`) and the window
title `t!("overlay.backlight_window_title")` (`backlight.rs:97`).

Failure scenario: the overlay process resolves its startup locale with
`activate(None)` (`main.rs:51`), i.e. system locale. A user whose stored
setting differs from the system locale (setting `ru`, system `en-US` - a
common configuration, and precisely what the setting exists for) sees the
keyboard-backlight OSD in the system language if it is the first UI event
after overlay launch, before any ring invocation or notice has re-activated
the process locale. Later events mask the gap because the shared global atomic
finally gets the configured language, which makes the defect intermittent and
hard to reproduce - the classic shape of a dropped-field bug.

Constraint on the fix: adding `language` to `BacklightObservation` touches the
wire format, which per `crates/gearport-ipc/AGENTS.md` is append-only with
golden regeneration and a `PROTOCOL_VERSION` move once per release. The
cheaper alternative is for the agent to publish the resolved language once at
observe-spawn time (the agent already knows `config.app_settings.language`,
`server.rs:125`), but any choice must keep the single-decision rule: the
overlay should not re-derive negotiation logic itself.

Severity rationale: user-visible wrong-language string, transient OSD, requires
a specific event ordering; cosmetic rather than functional, hence P2 not P1.

### P2-3: Windows stack-reserve hardening exists only for the desktop binary

Location: `crates/gearport-desktop/build.rs:33-43` (the `/STACK:8388608` link
arg and its comment), `crates/gearport-desktop/scripts/smoke-launch.py:1-21`
(the 0xC00000FD regression guard), versus `crates/gearport-agent/build.rs` and
`crates/gearport-overlay/build.rs` (neither emits a stack link arg) and
`crates/gearport-agent/src/tray_windows.rs:78-81` (tray thread spawned without
`stack_size`).

Evidence: the desktop build script documents a real, historical crash: the
embedded catalog "registers ~23k keys in one generated debug initializer", the
Windows main-thread reserve is 1 MiB by default, and the first `t!` call
overflowed it (0xC00000FD) at startup (wave22, commit `f7e08293`). The fix
was binary-specific: a linker `/STACK` arg in the desktop build script plus a
smoke-launch guard script. All three binaries expand the same
`rust_i18n::i18n!("../gearport-ui/locales", fallback = "en")` over the same
growing catalog (desktop `main.rs:44`, agent `main.rs:36`, overlay
`main.rs:17`), so the initializer exposure is identical, but neither sibling
build script nor smoke coverage acknowledges it.

Exposure analysis, stated with its uncertainty: the overlay renders ring
labels and window titles on the GPUI main thread, the closest analog to the
desktop crash site; the agent's first `t!` happens on the spawned tray thread
(no explicit `stack_size`). Mitigating factors: release-profile frames are
smaller than the debug frames that crashed, and `.cargo/config.toml:32-35`
sets `RUST_MIN_STACK=16777216` for cargo-launched processes - but that covers
spawned threads under `cargo run`/`test`, not the shipped executables' main
thread (whose stack comes from the PE header) nor tray threads of installed
agents. No crash has been observed for agent/overlay at this head, so this is
reported as an asymmetry in an existing hardening measure, not a reproduced
defect.

Suggested direction: mirror the desktop `/STACK` link arg into the agent and
overlay build scripts (they are already declared twins for the resource
embedding), and extend the smoke-launch guard to both binaries, or document
why each sibling is exempt.

### P2-4: `SUPPORTED` picker order contradicts its own documented rule for `be`

Location: `crates/gearport-core/src/locale.rs:28-29` (rule statement) and
`:30-55` (the table), specifically `:31` (`("be", "Беларуская")`) versus the
Cyrillic block at `:48-49` (`ru`, `uk`).

Evidence: the comment states "Order here is the order shown in the Settings
picker (after \"Follow system\"): native-name alphabetical within each
script." The rest of the table follows that rule cleanly (Latin block:
Čeština, Dansk, Deutsch, English, ..., Türkçe; then Greek; then Cyrillic
Русский, Українська; then CJK; then Hangul). But `Беларуская` is a Cyrillic
native name placed first in the whole list, detached from the Cyrillic block
where the stated rule would put it (Беларуская < Русский < Українська). It is
also not first under any codepoint sort (Cyrillic sorts after Latin), so it is
neither the rule nor Unicode order - it looks like an insertion at the top
that nobody reconciled with the documented invariant.

Impact: cosmetic (picker row order only) plus a doc/data mismatch in the one
place the ordering policy is written down. The parity test cannot catch this
(it checks key sets, not `SUPPORTED` order), and `i18n.md:39-43` repeats the
"native-name alphabetical per script" rule, so the wrong data is now doubly
endorsed by prose. Either move `be` next to `ru`/`uk`, or amend both comments
if front-placement is intentional.

## Observations (no action requested)

- The parity test's hand-rolled line parser (`catalog_parity.rs:97-126`) is
  adequate for the catalogs' current, machine-generated shape (verified: it
  agrees with the `tomllib`-based scan on all 24 files), but it parses
  differently from real TOML (no support for quoted keys, inline tables, or
  multi-line strings). Since `rust-i18n` compiles the same files at build time
  and the merge script uses `tomllib`, a future hand-edit that the line parser
  misreads would surface as a confusing parity failure rather than a parse
  error. Worth knowing, not worth churning now.
- Coverage guards form a closed loop and were verified intact: parity test
  asserts its own `include_str!` list equals `SUPPORTED`
  (`catalog_parity.rs:59-71`); wiring tests assert the relative `i18n!` path
  resolves in all three binaries (overlay `tests.rs:31-35`, agent
  `tests.rs`, desktop `services/i18n/tests.rs::typed_translation_keys_resolve`
  including dynamic keys); the Crowdin merge refuses English fill-ins and
  restores omitted keys from the pre-download snapshot (self-tested, both
  suites pass locally).
- `resolve()` deliberately treats an unrecognized stored code as
  "follow system" (`locale.rs:57-69`), tested at `:191-201`. Intentional, not
  a defect.
- The `merge_crowdin_download.py` skip-path for a downloaded catalog with no
  pre-download snapshot (`:110-113`) leaves the sparse file in the tree for the
  subsequent `git add crates/gearport-ui/locales/`. Reachable only if Crowdin
  gains a language the git side does not ship, which the "adding a locale"
  procedure (drop the file first, per `i18n.md:39-43`) prevents in practice.

## Checks relevant to this theme (what was run, what was not)

Run: both Crowdin script self-test suites (exit 0, 3+2 tests OK); offline
structural scans listed in Method items 1-3, 5-7. Not run: `cargo test -p
gearport-ui locale` / `cargo test -p gearport-desktop i18n` (full toolchain
gate; this review changed no code, and the parity facts they enforce were
re-derived offline in item 1 with a stricter parser). No push was performed,
so the pre-push gate does not apply.