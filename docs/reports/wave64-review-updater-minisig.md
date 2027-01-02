# Wave 64 w13 review: updater minisign wiring (w7 commit 17883409)

Audit of `crates/gearport-desktop/src/platform/updater.rs` against the
`gpui-updater-pre` / `gpui-updater-core` 0.2.0 API, per the wave64 task list
(w13): does the detached `.minisig` fetch work, does `Verification::Checksum`
still pass without a signature, can the wiring fail on releases lacking
`.minisig`, and are there tests.

Upstream sources inspected at
`~/.cargo/registry/src/index.crates.io-*/gpui-updater-core-0.2.0/src/`
(`source/github.rs`, `engine.rs`, `verify.rs`, `release.rs`). Line numbers
below marked `(core)` refer to those files.

## Summary of the four audit questions

1. **Does it fetch the detached `.minisig` correctly?** The fetch mechanism
   itself is correct: exact-name lookup, additive, blank-tolerant. But there
   is an asset-selection collision that can make the wrong file be picked as
   the update artifact on any release that publishes minisigs (P1-1).
2. **Does `Verification::Checksum` still pass without a signature?** Yes,
   verified in code and pinned by an existing test (no gaps found).
3. **Can the wiring fail on releases lacking `.minisig`?** No; absence is
   handled as `None` at every layer (no gaps found).
4. **Are there tests?** The shipped policy and the checksum-refusal paths are
   tested; the minisign path itself has zero test coverage, upstream and
   downstream (P2-1).

## P1

### P1-1 Asset pattern `.msi` also matches `<name>.msi.minisig`; on the next
signed release the updater can select the signature file as the artifact

- The shipped patterns are case-insensitive substrings, all of which must be
  contained in the asset name: `["gearport", "windows", <arch>, ".msi"]`
  (`crates/gearport-desktop/src/platform/updater.rs:197-204`).
- Upstream selection takes the FIRST asset whose name contains every pattern
  (`(core) source/github.rs:191-201`, `asset_matches` + `select_asset`).
- A detached signature named `gearport-0.1.2-windows-x86_64.msi.minisig`
  (exactly what `.github/workflows/release.yml:340` produces with
  `-x "$artifact.minisig"`) contains all four patterns: `gearport`,
  `windows`, `x86_64`, and the substring `.msi` inside `.msi.minisig`. The
  same holds for `.dmg.minisig` and `.tar.gz.minisig` on the other platforms.
- GitHub returns release assets in ascending creation order, and the publish
  step attaches `dist/*.minisig` (release.yml:493) BEFORE `dist/*.msi`
  (release.yml:496), so on the next release the signature file will likely
  precede the installer in the API array and win `select_asset`.
- Consequence chain when that happens: the "artifact" is the `.minisig`
  text file; `SHA256SUMS` never lists signature files (release.yml:244 hashes
  only `*.dmg *.zip *.msi *.deb *.rpm *.pkg.tar.zst *.flatpak`), so
  `sha256` resolves to `None` (`(core) source/github.rs:157-166`,
  `parse_sha256_for` basename match fails); under `Verification::Checksum`
  the precheck then refuses the release at check time
  (`(core) engine.rs:145-149`), and every client ends in `Errored` instead
  of offering the update.
- Mitigating facts: this fails CLOSED (nothing installs), it is invisible in
  the current releases - v0.1.0, v0.1.1 and v0.1.2 publish only
  `<name>.msi` + `SHA256SUMS`, no `.minisig` assets (checked live via
  `api.github.com/repos/eightpaws/gearport/releases`), so the collision only
  activates with the first release that attaches signatures; and the exact
  API ordering assumption should be confirmed against such a release.
- Why it matters anyway: w7's stated goal is "builds with the key verify the
  publication signature when one exists". With this collision, the moment
  signatures exist, the engine stops finding updates at all on Windows (the
  platform where the engine, not Sparkle, is the only backend).
- Suggested direction (not applied here, reviewer stream): make the main
  asset match exclude names ending in the signature suffix, or match the
  extension exactly rather than as a substring. Either fix belongs upstream
  in `gpui-updater-core` (`select_asset`), or Gearport can work around it by
  tightening `update_asset_patterns` (e.g. require the name to end with the
  extension) if the upstream API allows; today `asset_patterns` cannot express
  "ends with".

## P2

### P2-1 The minisign verification path has no test anywhere

- Downstream, `crates/gearport-desktop/src/platform/updater.rs` tests pin the
  config shape (`the_shipped_engine_config_requires_checksums_and_wires_the_key`,
  lines 650-659), checksum refusal (`a_release_without_a_published_checksum_
  is_refused`, lines 738-757) and forged checksums
  (`a_forged_checksum_errors_and_leaves_the_install_target_alone`, lines
  761-816). None of them exercises a signature: `FixedSource`/`fake_release`
  never set `signature` or `signature_url` (lines 671-678), and in test
  builds `GEARPORT_UPDATE_MINISIGN_PUBLIC_KEY` is unset, so
  `minisign_public_key()` is `None` (lines 189-193) and the whole
  signature branch is skipped.
- The comment at lines 621-625 acknowledges `GitHubSource` keeps its flags
  private, so no test can assert `with_minisig()` was actually requested.
  The one behavioral assertion available offline is that
  `engine_source` constructs for both channels (lines 626-633).
- Upstream 0.2.0 likewise has no test for `verify_minisign` or
  `resolve_minisign`: `engine.rs` tests use Ed25519 fixtures only, and
  `verify.rs` tests cover SHA-256 and Ed25519 but not minisign.
- Net effect: w7's headline fix ("verify update minisign signatures") ships
  unverified end-to-end. A regression in the suffix, the URL fetch, or the
  key plumbing would not turn any test red.
- Suggested coverage (matches the existing fixture style): with the
  localhost `serve_bytes` helper (lines 683-708), serve a valid minisig over
  a `signature_url` on a `Release` built with an injected test key, assert
  the download verifies; then flip one byte of the payload and assert
  `Errored` with a signature error; plus a case where the release advertises
  no `.minisig` and the same config still verifies by checksum alone (this
  last one also pins audit question 3).

### P2-2 Stale "Strict policy" comment in the Windows build gate

- `.github/workflows/build.yml:540-546` justifies the updater-env validation
  gate with "the updater's Strict policy fails every Windows check with
  'policy requires a minisign signature...'". No code path uses
  `Verification::Strict` anymore; the shipped policy is `Checksum`
  (`updater.rs:155`), and wave63 w7 corrected the module docs but left this
  comment. The gate itself is still worthwhile (an empty key would silently
  downgrade signed builds to checksum-only), but the cited failure mode no
  longer exists. Docs-only fix; flagged because the comment states a
  verifiably false property about the shipping configuration.

## No gaps found

- **Detached-signature fetch mechanics.** `with_minisig()` sets the suffix
  `.minisig` (`(core) source/github.rs:78-83`); `fetch_latest` resolves
  `signature_url` by exact name equality `<main asset>.minisig`
  (`(core) source/github.rs:148-155`), which matches the workflow's
  `-x "$artifact.minisig"` naming (release.yml:340). The signature body is
  fetched lazily at download-verification time
  (`(core) engine.rs:324-336`, `resolve_minisign`) only when a public key is
  configured, over the same retried HTTP stack as the rest of the flow.
- **Checksum policy passes without a signature.** `Verification::Checksum`
  requires only a published SHA-256; `requires_signature()` is false for it
  (`(core) engine.rs:52-64`), `precheck` enforces only the checksum
  (`(core) engine.rs:145-149`), and `verify_artifact` checks the signature
  purely additively when key + signature are both present
  (`(core) engine.rs:262-267`). The desktop-side refusal of a checksum-less
  release is tested (`updater.rs:738-757`).
- **Releases lacking `.minisig` cannot fail the wiring.** Missing signature
  asset yields `signature_url: None` (`.find(...).map(...)`,
  `(core) source/github.rs:148-155`); a fetched-but-blank body is treated as
  absent via `non_empty` (`(core) engine.rs:313-316, 331-334`); the
  fail-closed-on-empty-signature guard applies only to policies that require
  a signature (`(core) engine.rs:271-275`), which Checksum is not. The
  commit message's "additive under Verification::Checksum" claim holds.
- **Key embedding.** `MINISIGN_PUBLIC_KEY` is read with `option_env!` and
  normalized (trim, empty filtered) at `updater.rs:115-118, 187-193`;
  unsigned/dev builds therefore verify by checksum alone, exactly as the
  module docs (lines 14-18, 130-136) state after w7's doc corrections. The
  release environment is validated non-empty for signed builds
  (build.yml:547-553, release.yml:294-296), and release.yml:303-307
  cross-checks the Linux installer key against the same variable.
- **Current release reality.** v0.1.0-v0.1.2 attach no `.minisig` assets
  (live API check), so today every client - signed or not - verifies by
  SHA256SUMS alone; w7's change is dormant but harmless until signatures
  ship, at which point P1-1 decides whether it helps or bricks the check.

## Verification performed

- Read `updater.rs` (all 843 lines) at wave64 head `770c33f1`.
- Read upstream `gpui-updater-core` 0.2.0 `source/github.rs`, `engine.rs`,
  `verify.rs`, `release.rs`, `http.rs` from the cargo registry cache.
- Live-checked published assets of v0.1.0/v0.1.1/v0.1.2 via the GitHub
  releases API.
- Ran `./cargo-msvc.cmd test -p gearport-desktop platform::updater` on this
  worktree; result recorded below.

TESTS: `./cargo-msvc.cmd test -p gearport-desktop platform::updater` at
770c33f1 - 15 passed, 0 failed (incl. the checksum-refusal, forged-checksum,
shipped-config and offer-only tests cited above); no signature-path test
exists to run, per P2-1.