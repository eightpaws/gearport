# Wave 71 review: MCP connector (`gearport mcp`)

Read-only review round for wave71 on branch `wave71/w5` (base `29fd6bc2`,
release line 0.1.2-beta.4). Theme: the `mcp-connector` surface, primarily
`crates/gearport-cli/src/cmd/mcp.rs` plus the seams it borrows from
(`cmd/devices.rs`, `agent.rs`, `gearport-core::config`, `gearport-legacy`).
No source files were changed; this report is the only edit.

Sources inspected: `crates/gearport-cli/src/{lib.rs,main.rs,agent.rs}`,
`crates/gearport-cli/src/cmd.rs`, `crates/gearport-cli/src/cmd/mcp.rs`,
`crates/gearport-cli/src/cmd/devices.rs`,
`crates/gearport-core/src/config/file.rs`, `crates/gearport-core/src/update_feed.rs`,
`crates/gearport-camera/src/lib.rs`, `crates/gearport-legacy/src/live.rs`,
`docs/specs/ai-agent-connector.md`, `docs/reports/wave67-review-mcp-connector.md`.

## Summary

The connector is in solid shape: the confirmation gate fires before any disk
access, the allowlist rejects non-approved keys wholesale, serials and camera
identifiers are suppressed, batching is rejected cleanly, and stdout stays
protocol-pure (logging goes to stderr via `init_stderr`, `lib.rs:34`; the only
`println!` sites in the dependency graph are `#[cfg(test)]` probes in
`gearport-camera/src/inventory.rs:716-759`). The module's 15 unit tests pass
(`cargo test -p gearport-cli --lib cmd::mcp`: 15 passed, 0 failed).

No P0 findings. Seven P2 findings below, ordered by relevance. Several are
drift-from-contract issues: the spec (`docs/specs/ai-agent-connector.md`) and
the wave67 review promise guarantees the current code does not fully keep.

## Findings

### F1 (P2) - The `MAX_LINE_LEN` guard does not bound buffering, contrary to its own comment

`crates/gearport-cli/src/cmd/mcp.rs:52-54` states: "a line larger than this is
refused instead of buffered forever". The implementation contradicts the claim:
`input.read_line(&mut line)` at `mcp.rs:73` grows `line` without limit until a
newline or EOF, and the size check at `mcp.rs:85` runs only after the full line
is already in memory. A peer streaming megabytes without a newline forces the
process to buffer all of it before the refusal fires.

Impact is bounded by the trust model (whoever can spawn `gearport` locally can
already run every CLI verb, per the wave67 threat model), so this is not a
security escalation; it is a false safety invariant in the code comments and a
real, if local, memory-exhaustion path. Fix direction: read through a capped
reader (for example `input.by_ref().take((MAX_LINE_LEN + 1) as u64)`), refuse
when the cap is exceeded, and drain or drop the remainder of the oversized line
so framing survives.

### F2 (P2) - Inventory collection decision is duplicated from `cmd/devices.rs`

`mcp.rs:714-728` (`collect_inventory`) re-implements the agent-first/fallback
decision that owns its home in `cmd/devices.rs:359-366` (`collect`). The
comment at `mcp.rs:715-717` admits the duplication ("the canonical decision
lives in `cmd/devices.rs` `collect`, which this wave's file ownership kept out
of reach"). The two copies already differ in shape: `devices.rs` routes through
the `agent_snapshot()` helper (`devices.rs:382`), while `mcp.rs` inlines the
`connect` + `snapshot` chain. AGENTS.md ("Single source of truth") treats a
second copy of a shared decision as the trigger to consolidate, not to keep;
any future change to the fallback policy (timeouts, skew handling, source
labeling) must now be made twice or the surfaces drift.

### F3 (P2) - `list_devices` output shape drifted from the reused envelope

Spec section 2.2 (`docs/specs/ai-agent-connector.md:49-53`) and the tool table
(`:73`, "Reuses `api devices` output shape") require the MCP listing to reuse
the existing JSON surface so "the two surfaces cannot drift". They have:

- `devices --json` emits `schema_version`, `source`, `count`,
  `private_suppressed`, `devices` (with per-row policy projection) and
  `camera_audio` (`cmd/devices.rs:334-344`). The MCP envelope
  (`mcp.rs:707-711`) emits only `source`, `count`, `devices` - no
  `private_suppressed` marker, so a consumer cannot tell "serials withheld by
  policy" from "no suppression policy applied" at the document level.
- Serial suppression is done by hand: `suppress_serial` (`mcp.rs:733-737`)
  inserts `"serial": null` into the serialized row instead of going through the
  policy owner `mask_serial` / `with_policy` (`cmd/devices.rs:106-112,
  414-419`). Same result today under `Suppress`, but the decision now lives in
  two places, again against the AGENTS.md single-source rule.

### F4 (P2) - Synchronous G710 HID probe can stall the whole session; no timeout, no `spawn_blocking`

`tool_g710_status` (`mcp.rs:648-650`) calls `gearport_legacy::probe_g710_live()`
(`gearport-legacy/src/live.rs:159`), a synchronous open/read/close of the raw
HID vendor channel, directly inside the async session loop (`mcp.rs:350`). The
module comment (`mcp.rs:65-67`) justifies blocking reads because "every tool
runs to completion between two lines", which is true for well-behaved hardware
but leaves no defense when a device or driver wedges: the session stops
answering `ping` and every subsequent request until the client kills the
process. The wave67 review (`docs/reports/wave67-review-mcp-connector.md:112-117`)
explicitly recommended wrapping this call (spawn_blocking or a bounded budget)
and/or serializing access against the agent; neither landed.

### F5 (P2) - The write tool has neither the audit log nor the dry-run preview the spec promises

Spec section 4 requires of every write tool (`docs/specs/ai-agent-connector.md`):

- "Auditing. Every write tool logs a structured line: tool, args hash,
  outcome, timestamp" (`:112-113`). `tool_patch_config` (`mcp.rs:489-520`)
  performs no logging of any kind - the only diagnostic output anywhere in the
  module is the serialization-failure `eprintln!` at `mcp.rs:104`.
- Dry-run previews "show the intended final state ... even on refused calls"
  (`:96-97`, and `:66-68`). A refused `patch_config` returns a bare
  "repeat with confirm: true" string (`mcp.rs:493-497`) with no preview of
  which keys would change.

For the surface whose entire safety story is "one gated write tool", the
missing audit trail is the most consequential gap here: after a
prompt-injection-driven write there is no local record of what was attempted
or applied.

### F6 (P2) - `initialize` echoes any requested `protocolVersion`, supported or not

`initialize_result` (`mcp.rs:217-229`) returns whatever version string the
client asked for. MCP negotiation expects a server that cannot comply with the
requested revision to answer with the latest revision it does support; the
client then disconnects or downgrades. Echoing an arbitrary string (including
future revisions with different semantics, e.g. resource or pagination changes)
lets a client believe it negotiated features this server never implements.
The behavior is deliberate and documented (`mcp.rs:8-9`, "so any recent MCP
client negotiates without a version fight"), so this is recorded as a conscious
deviation with a compatibility cost rather than an oversight - but the deviation
should be written down in the spec's protocol section, which currently describes
correct negotiation.

### F7 (P2, carried over from wave67) - `get_config` hands the full config and filesystem paths to the model context

`tool_get_config` (`mcp.rs:476-485`) serializes the entire parsed config plus
the resolved config path. The wave67 review (`wave67-review-mcp-connector.md:104-106`)
flagged exactly this: config content "can expose user paths and theme choices;
low severity, but prefer returning parsed app settings plus a redacted view
over blind file dump". Tool results ride into remote model contexts, so the
recommendation stands. Not re-prioritized upward: severity remains low and the
fix is a scoping decision (whole-config vs `app_settings`-only view).

## Verified non-issues (checked, no finding)

- Confirmation gate: strict `Value::Bool(true)` check before disk access
  (`mcp.rs:492-498`), covered by tests including `"yes"`/`1`/missing variants
  (`mcp.rs:879-906`).
- Allowlist: unknown keys and typed mismatches rejected wholesale; `auto_update`
  refused with an explicit "not part of this build" message, matching the
  wave67 amendment #4 (`mcp.rs:534-581`, tests `:909-930`).
- Batching: top-level JSON arrays rejected as invalid requests, per the
  2025-06-18 revision (`mcp.rs:145-147`, test `:749-752`).
- Privacy masking field names match the actual structs: `Camera` serializes
  `unique_id`/`serial_number` (`gearport-camera/src/lib.rs:292,295`), which is
  what `CAMERA_PRIVATE_FIELDS` masks (`mcp.rs:60`).
- Conflict-safe writes: `patch_and_save` loads through `ConfigFile::load_from_path`
  and saves via the conflict-aware writer, mapping `ConfigError::Conflict` to
  retry guidance (`mcp.rs:608-628`; `gearport-core/src/config/file.rs:57-62`).
- Subcommand registration is covered by the clap structural test
  (`gearport-cli/src/lib.rs:71`).

## Observations (scope gaps, not defects)

- Spec M5 items not yet present: per-session rate limiting, single-write
  serialization per device, log sanitization sweep. Expected for the milestone
  plan; listed so the gap is visible against spec section 4 and M5.
- Spec M6 (optional) `resources/*` mirror and change notifications: absent,
  consistent with "only if M1-M5 land clean".
- `docs/specs/ai-agent-connector.md` still carries "Status: proposed ... No
  code lands here", which is stale now that M2-M4 shipped; worth a status bump
  when the spec next gets touched (guidance-change candidate, not applied here).

## Checks run

- `cargo test -p gearport-cli --lib cmd::mcp` (toolchain
  `stable-x86_64-pc-windows-msvc`): 15 passed, 0 failed, 496 filtered out.
- Static reading of every cited location above; no build or clippy gate was
  run because no source changed.

## Suggested guidance changes

None applied. Candidate for maintainer discussion: an ast-grep or review note
pinning "inventory collection and serial-projection decisions live in
`cmd/devices.rs`; `cmd/mcp.rs` must consume them, not re-derive them" (F2/F3
are exactly the copy-trigger pattern AGENTS.md describes).