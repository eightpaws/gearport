# Wave 63 review w10: updates offer-only flow

Scope: background check, consent, `Available` handling, Later, checksum
verification, restart, config migration, and any leftover automatic install
paths, at wave63 base (`6b3e5048`, identical to `D:/work/gearport` develop).
Read-only review; no source modified. Paths are relative to the repo root;
line numbers refer to the reviewed head.

## P1

### P1-1 First-launch consent is unreachable; a network check runs before any consent UI, while the docs promise off-by-default opt-in

The consent dialog is gated on checks being already off:

- `crates/gearport-desktop/src/runtime.rs:113-117` - the prompt opens only
  when `!settings.update_prompt_seen && !settings.check_for_updates`.
- `crates/gearport-core/src/config/settings.rs:180-181` and `:503` -
  `check_for_updates` defaults to **true** (`default_true`, `Default` impl).

So a fresh install never sees the consent window (the gate condition can only
be true after the user manually disabled checks), and `install()`
(`crates/gearport-desktop/src/platform/updater.rs:245-247`) fires the launch
check against GitHub on the very first run with no user interaction at all.

This contradicts four places that document the opposite behavior:

- `crates/gearport-desktop/src/windows/update_consent.rs:3-4` - "Update
  checks default to off ... This small window ... is how a user opts in on
  first launch."
- `crates/gearport-core/src/config/settings.rs:192-195` - the
  `update_prompt_seen` doc calls it "a privacy-conscious default of
  `check_for_updates = false`", two struct-doc lines below a `default_true`.
- `docs/DECISIONS.md:789` - "Updates are opt-in and Gearport does not poll."
- `docs/config.example.toml:7` ships `check_for_updates = false` as the
  example value, and `runtime.rs:111-112` comments "since it defaults to
  off".

Introduced by `c9ad0eb1` ("auto-update on by default"), which changed the
gate and the serde default but not the consent-window contract or the
decision record. Either the default flips back to `false`, or the consent
docs, the DECISIONS entry, and the example config are updated to state that
one silent launch check happens by default and only installation requires
consent. As it stands the shipped privacy story and the shipped behavior
disagree, and the consent window is effectively dead code on fresh installs.

## P2

### P2-1 Module docs claim dev builds "fail closed" without the minisign key; the wired policy is checksum-only and never requires a signature

- `crates/gearport-desktop/src/platform/updater.rs:126-131` claims assets are
  verified "under `Verification::Strict`" and that "a build without [the key]
  (local/dev) fails closed: `check` returns an error rather than installing an
  unverified artifact."
- The actual wiring is `Verification::Checksum` at
  `crates/gearport-desktop/src/platform/updater.rs:143`. In that policy the
  upstream engine (`gpui-updater-core` 0.2.0, `engine.rs` `precheck` /
  `verify_artifact`) requires only a published SHA-256; a minisign signature
  is verified opportunistically when present and is not required.

Consequences: a release without a `SHA256SUMS` asset does fail closed at
check time (checksum requirement), and a checksum mismatch does end in
`Errored`, so the headline 0.1.2 guarantee holds. But a build with no
embedded key does not error - it installs a checksum-only-verified artifact,
and even a release build with the key embedded accepts an unsigned release
whose SHA256SUMS was rewritten alongside the artifact, because Checksum
policy never demands the signature. The guarantee is "integrity against
corruption over HTTPS from the release repo", not the authentication the doc
comment implies. Fix the comment, or move the policy to `Verification::Strict`
once every release is minisign-signed.

### P2-2 Legacy `auto_install_updates` handling has no test pinning it

The behavior reads correctly:

- `crates/gearport-core/src/config/settings.rs:186-191, 854-862` - the key is
  accepted, its value discarded (`IgnoredAny` -> `false`), and
  `skip_serializing` keeps it out of saved files.
- `crates/gearport-core/src/config/file.rs:408-416` (`reconcile_table`) drops
  stale keys on save, so an old file loses the key at the first write.
- `crates/gearport-core/src/config.rs:74-80, 143` - schema 12 makes older
  builds refuse a file that might carry the key.

But `grep -rn auto_install crates` finds zero test references: nothing proves
a v12 file carrying `auto_install_updates = true` loads, that the value can
never reach an install decision, or that a save removes the key. This is the
exact guarantee `b279adaf` claims to fix and w7 is chartered to test; flagging
here so the coverage lands with a red-before-green case for the discard path.

### P2-3 No way to cancel an in-flight download

Once `Download & Install` is clicked the status is busy
(`crates/gearport-desktop/src/windows/settings/updates.rs:114-117, 184`) and
the engine ignores further calls until it settles
(`gpui-updater-pre` `Updater::download_and_install` no-ops while busy). There
is no cancel button and no timeout surfaced in the UI; a stalled download
leaves the page in `Downloading` with every action disabled until the HTTP
layer gives up. `README.md:47` already lists cancellation as an open
verification item; recorded here as a known UX gap, not a regression.

### P2-4 `docs/reports/msi-autoupdate-status.md` predates the offer-only flow

It still describes `auto_install_updates` as a Settings toggle and the
pre-0.1.2 auto-restart-after-staging behavior (removed by `54833145`). w8 owns
the rewrite; noted from this stream's angle so the stale claims are not carried
into the 0.1.2 docs pass.

## Areas verified clean (no gaps found)

- **No automatic download/install path remains.** `download_and_install` is
  invoked only from the explicit button click
  (`crates/gearport-desktop/src/windows/settings/updates.rs:122-127`); the
  `UpdaterObserver` that used to auto-restart on `Staged` was deleted in
  `54833145` (verified via `git show`). Sparkle auto-checks and auto-downloads
  are forced off at every launch
  (`crates/gearport-desktop/src/platform/updater.rs:233-243`) and the bundle
  ships `SUEnableAutomaticChecks = false`
  (`xtask/src/commands/macos/bundle/sparkle.rs:68`, asserted in its tests at
  `:61`).
- **Background check is exactly one per launch, silent, offer-only.**
  `crates/gearport-desktop/src/platform/updater.rs:245-247, 256-274`; the
  engine check opens no window and a found update waits in Settings
  (`crates/gearport-desktop/src/app/menu.rs:167-175` opens the Updates page
  only to show progress).
- **`Available` handling renders the full state machine.** Tag, message,
  progress variants, and `Errored` are all mapped
  (`crates/gearport-desktop/src/windows/settings/updates.rs:87-112`); busy
  states disable the action button (`:184`).
- **Restart is user-driven only.** The sole restart affordance for updates is
  the `Staged` button (`updates.rs:128-133`); the other `cx.restart()` calls
  in `app/status.rs:154,177` belong to the agent-version-skew and config-error
  frames, unrelated to updates.
- **Checksum plumbing is wired and fails on mismatch.**
  `.with_checksums("SHA256SUMS")` (`platform/updater.rs:160`); the engine
  verifies SHA-256 post-download and maps failure to `Errored` (see P2-1 for
  the signature nuance).
- **Config migration for schema 12 is coherent.** Legacy key accepted and
  discarded, older builds refuse the file, key removed on save; migration
  backups and obsolete-field rejection intact (`config/file.rs:308-380`).
- **All manual check entry points converge on the shared entity**: app menu
  (`app/menu.rs:112`), agent tray deeplink (`gearport-agent/src/tray.rs:324-325`
  -> `app/deeplink.rs:66-68`), and the Settings page button; none can install.
- **Later/dismiss**: not present at this head, as expected - the key
  contract reserves `updates.later` for w1/w2 to wire in this wave.

## Method

Static review of the wave63 worktree at `6b3e5048` (byte-identical to the
base `D:/work/gearport` checkout; `git rev-parse` matches), plus targeted
`git show` of `c9ad0eb1`, `856bac85`, `b279adaf`, `54833145` and the vendored
`gpui-updater-core`/`gpui-updater-pre` 0.2.0 sources in the cargo registry.
No builds or tests were run (read-only stream).