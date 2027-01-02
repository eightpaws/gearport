# Wave 67 w12 review: MCP connector security/threat model and w7 feasibility

Read-only review for wave67 (base cd80f5de). Scope per tasks.md: security/threat
model for the `gearport mcp` stdio connector (w7), compatibility with the MCP
specification, and feasibility of the proposed w7 tool set. No code was changed.

Sources inspected: `crates/gearport-cli/src/{lib.rs,cmd.rs,agent.rs}`,
`crates/gearport-cli/src/cmd/{api.rs,devices.rs,camera.rs,g710.rs,guard.rs}`,
`crates/gearport-cli/Cargo.toml`, `crates/gearport-core/src/{update_feed.rs,config/file.rs,config/settings.rs}`,
`crates/gearport-camera/src/lib.rs`. MCP spec facts against the published
2025-06-18 revision (current stable; stdio transport binding).

## Summary

The plan is sound and lands within existing seams: every data source w7 needs
already exists in-repo, the required crates (`serde`, `serde_json`, `tokio`,
`anyhow`) are already workspace dependencies of `gearport-cli`, and there is a
direct CLI precedent for confirmation-gated writes (`guard`: dry-run default,
writes only with `--confirm`). Three findings matter before implementation:

1. **P1 - privacy**: MCP tool output feeds an LLM context that often leaves the
   machine. Device serials and host-reported names (which can carry a person's
   name, see the `«Микрофон (Ирина)»` note at `cmd/devices.rs:47-50`) must obey
   the same suppression default as `devices --json` (devinfo-contract §4).
2. **P1 - cross-stream dependency**: `patch_config` allows `auto_update`, which
   does not exist yet - `AppSettings` today has `check_for_updates`, the inert
   `auto_install_updates`, and `update_channel`
   (`crates/gearport-core/src/config/settings.rs:181-204`). `auto_update` is w2's
   addition. w7 must either land after w2 or treat the key as absent.
3. **P2 - spec gaps in the task description**: `inputSchema` per tool and
   `isError`-result tool failures are mandatory spec elements the w7 brief does
   not mention; they should be added as requirements, not invented mid-PR.

Overall verdict: feasible for 0.1.2 with the additions listed under Required
amendments.

## MCP specification compatibility

Current stable revision is 2025-06-18. Points where w7's design must conform
(the brief covers most but misses some):

- **Framing.** stdio transport is newline-delimited JSON-RPC 2.0 on stdin/
  stdout, one message per line, UTF-8. Line-delimited (not Content-Length) is
  the correct and simplest choice and matches what clients launch subprocesses
  with. The server MUST write only protocol messages to stdout; all diagnostics
  go to stderr. `gearport_core::logging::init_stderr()` already routes logs to
  stderr (`crates/gearport-cli/src/lib.rs:34`), so this holds - but the mcp
  module must never reuse helper code that `println!`s. A stray `println!` on
  stdout corrupts the stream; a single unit test asserting "protocol output is
  valid JSON-RPC frames" is cheap insurance.
- **initialize handshake.** Client sends `initialize` with its
  `protocolVersion`; server replies with `serverInfo` (name, version) and
  `capabilities: {"tools": {}}`. If the client's requested version is
  unsupported, reply with the latest version the server supports; the client
  then disconnects or downgrades. After the response the client sends the
  `notifications/initialized` notification (no id, no reply). Missing this
  handling makes strict clients hang or drop the session.
- **tools/list** must return for each tool: `name`, `description`, and
  `inputSchema` (JSON Schema, draft 2020-12). An empty schema `{}` is legal but
  makes the agent guess arguments; each tool should declare its real schema -
  this is also what enables client-side validation before `tools/call`.
- **tools/call**: `params = {name, arguments}`. Argument validation failures
  and tool-execution failures are NOT JSON-RPC errors - they are results with
  `"isError": true` and explanatory text content. Reserve JSON-RPC error codes
  for protocol level: `-32700` parse error, `-32601` method not found,
  `-32602` invalid params, `-32603` internal.
- **Results shape**: content is an array of content blocks; the practical form
  is `[{"type": "text", "text": "<json or human summary>"}]`. The brief's
  "MCP content text JSON" matches.
- **Batching was removed** in 2025-06-18. Do not accept JSON arrays of
  requests; reject a top-level array cleanly rather than processing items.
- **Non-message lines** (stray output, blank lines) should be skipped or answered
  with a parse-error response without id, never panic; cap line length (e.g.
  1 MiB) and total buffered size to bound memory.
- Notifications `notifications/cancelled` may be ignored for short local tools;
  long-running tools (g710 HID reads) should still finish promptly.

Compatibility verdict: nothing in the spec forces new dependencies or
architecture; the whole surface is ~a few hundred lines over `serde_json`.

## Security and threat model

Trust boundary reality check: any local process that can execute `gearport`
can already do everything the CLI can do. `gearport mcp` therefore adds no new
local privilege escalation, and `"confirm": true` is a misuse guardrail for the
connected agent, not an authentication mechanism - say so plainly in the help
text and docs so nobody mistakes it for access control.

Actual threats, ordered by relevance:

1. **Prompt-injection-driven misuse (main risk).** Untrusted content (web page,
   email, repo README read by the agent) can steer the agent into calling tools.
   The blast radius is bounded exactly by the write surface, which is why
   patch_config must stay limited to the three named app_settings keys with
   value validation, merged through the gearport-core config API (typed struct
   round-trip), never raw TOML text surgery. `guard`'s dry-run-default pattern
   (`cmd.rs:69-72`) is the in-repo precedent to mirror.
2. **Privacy exfiltration via read tools.** Tool results ride into remote model
   contexts. `list_devices` and `camera_list` must reuse the devinfo-contract
   suppression semantics (`SerialPolicy::Suppress` default at
   `cmd/devices.rs:68-95`; camera private fields `unique_id`/`serial`), not raw
   enumeration output. `enumerate_cameras()` itself (`gearport-camera lib.rs:377`)
   returns full structs - masking happens at the projection layer, so w7 must
   project explicitly. `get_config` returning full TOML text can expose user
   paths and theme choices; low severity, but prefer returning parsed app
   settings plus a redacted view over blind file dump.
3. **Config-file races.** The desktop GUI also writes config.toml. w7 should
   use `ConfigFile::load_from_path` + mutate typed fields + `save_atomic`
   (`gearport-core/src/config/file.rs:137,292`) and consider asking the running
   agent to `reload` afterwards (the `api reload` path exists) so a patched
   setting actually takes effect without restart.
4. **Resource exhaustion / device contention.** `g710_status` opens the raw HID
   vendor channel; rapid repeat calls could contend with the GUI or wedge.
   Route agent-backed calls through `crate::agent::call` (which already owns a
   timeout budget, `agent.rs:37-41`), serialize g710 access behind a mutex or
   document the worst case, and add a modest per-session rate limit if simple
   to implement.
5. **Path scoping.** No tool argument may name a filesystem path. patch_config
   operates on the single known config location resolved by gearport-core;
   anything else is out of scope by construction.

Not a threat here: network exposure (server is stdio-only, localhost-less),
secrets in the process (nothing reads credential stores), remote attacks (no
listener).

## w7 tool-set feasibility, tool by tool

- `gearport_status` - trivial. Version from `env!("CARGO_PKG_VERSION")`; channel
  from persisted `UpdateChannel` (`gearport-core/src/update_feed.rs:23-42`);
  health from an agent ping via the existing `crate::agent` helpers.
- `list_devices` - reuse, do not rewrite. Two proven projections exist: the
  agent-backed JSON path (`cmd/api.rs`, envelope in `api/output`) and the
  read-only inspector (`cmd/devices.rs`, 1800+ lines including the G710 legacy
  probe merge). Wrap one of them with suppression defaults. Prefer the agent
  snapshot when reachable, direct enumeration fallback otherwise, matching the
  documented CLI behavior.
- `get_config` / `patch_config` - config API is ready
  (`ConfigFile::load_from_path`, typed `AppSettings`, atomic save). Blocking
  dependency: `auto_update` is w2's field (finding P1 above); `check_for_updates`
  and `update_channel` exist today.
- `camera_list` - one-liner over `gearport_camera::enumerate_cameras()` plus the
  masking projection. Fully feasible, no async runtime needed (sync fn).
- `g710_status` - exists as `gearport g710 status --json`
  (`cmd/g710.rs:38,131`) via gearport-legacy. Reuse the status function, wrap
  the blocking HID read appropriately (spawn_blocking or documented sync
  call); it is fast in practice but not instant.
- `update_info` - feasible only in the local, no-network sense: channel choice,
  current version, feed URLs come from `update_feed.rs`. The real updater engine
  lives in `gearport-desktop` (`platform/updater.rs`, gpui-updater), which the
  CLI must not depend on. Keep update_info informational; do not offer check/
  install/download over MCP in 0.1.2 - that pulls verification policy decisions
  (minisig/checksum selection, see wave64 review) into a second consumer.

Dependency check: no Cargo.toml additions needed; serde_json/tokio/anyhow are
already there. Wiring is one enum variant in `cmd.rs` plus dispatch, following
every existing subcommand; the clap structural test (`cli_command_tree_is_well_formed`)
covers registration.

## Required amendments for w7

1. Project device/camera listings through the devinfo-contract suppression
   default; serials null unless an explicit opt-in arrives later (P1).
2. Add `inputSchema` to every tool and use `isError`-results for tool failures;
   reserve JSON-RPC error codes for protocol faults (P2).
3. Handle `initialize` version negotiation + `notifications/initialized`;
   skip/reject non-object lines with a size cap; no batching (P2).
4. Treat `auto_update` in patch_config as dependent on w2 landing first, or
   reject the key with a clear "unsupported in this build" error instead of
   silently dropping it (P1).
5. Never write to stdout outside JSON-RPC frames; assert it in a test.
6. Document that `confirm` is an agent-hygiene gate, not authorization; keep
   read-only default and the three-key write allowlist.

## Nice-to-have (post-0.1.2)

- Resources (read-only URIs like `gearport://state`) once the tool surface is
  stable; prompts for common workflows.
- A `tools/list_changed` notification if device inventory should refresh live.