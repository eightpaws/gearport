# AI Agent Connector - Design Spec

Status: proposed (wave 67, stream w6). Target release: 0.1.2. No code lands here;
this file is the contract for the follow-up streams that implement `gearport mcp`.

## 1. Goals

Give AI agents first-class access to Gearport so they can answer questions about
the user's setup, change settings safely, and watch device state - without a GUI,
without an account, and without inventing bespoke integrations per tool.

Four concrete goals:

1. **State snapshot.** An agent should be able to ask one question - "what does my
   Gearport look like right now" - and get a coherent, versioned answer: devices,
   profiles, camera endpoints, update channel, permissions health.
2. **Fast reads.** Reads must not launch enumeration, spawn processes, or wait on
   permission prompts. They come from the running agent's inventory cache or direct
   read-only HID probes, and return well under a second in the common case.
3. **Safe edits.** Writes go through validated paths: schema-checked config patches,
   hardware writes that reuse existing verified flows (backup, rollback, dry-run),
   and explicit confirmation gates. An agent should never be able to brick a device
   or silently rewrite arbitrary config.
4. **Monitoring.** A subscription/notification surface (initially: poll-friendly
   resources plus log tailing) so an agent can notice battery, connection changes,
   or update availability over time.

Non-goals for 0.1.2: remote/network serving (stdio/local only), multi-user auth,
write access to raw fixtures or cassettes, automatic restart of the agent.

## 2. Protocol

Two layers over the same core functions, both implemented in `gearport-cli`:

### 2.1 `gearport mcp` - stdio MCP server

- Line-delimited JSON-RPC 2.0 on stdin/stdout, MCP-compatible handshake:
  `initialize`, `notifications/initialized`, `tools/list`, `tools/call`, and
  `resources/list`, `resources/read` where useful. One request -> one line response;
  stdout carries only protocol traffic, logs go to stderr.
- The command connects to the running agent when available (`connect_as` semantics,
  no raw version comparisons in the connector) and falls back to direct read-only
  paths when no agent runs, mirroring how `gearport list` behaves today.
- Process lifetime matches the client's: start on demand, exit on stdin close.
  No daemonizing.

### 2.2 Plain CLI JSON - the human/script path

Every tool has a CLI equivalent that prints machine-readable JSON to stdout
(`gearport api ...` already establishes this contract). `gearport mcp` reuses the
same dispatch code, so the two surfaces cannot drift: the MCP layer is a thin
transport, not a second business-logic implementation. Single source of truth stays
in `gearport-cli` command handlers.

### 2.3 Wire conventions

- All responses are JSON objects with `ok: true/false`; errors carry
  `error: { code, message, details? }` where codes are stable strings
  (`no_agent`, `device_not_found`, `confirmation_required`, `validation_failed`).
- Device references use the opaque IDs from the agent inventory (never names);
  commands validate the ID before touching hardware.
- Timestamps are RFC 3339 UTC. Money-free, locale-free: numbers are numbers.

## 3. Tools

Read tools work without any flag. Write tools require `"confirm": true` as an
explicit argument; without it they fail with `confirmation_required` and report
exactly what would have happened (dry-run preview).

| Tool | Args | Kind | Notes |
|---|---|---|---|
| `get_state` | - | read | Versioned snapshot: app version, agent health, channels, device summary, camera count, permissions. |
| `list_devices` | `kind?` | read | Opaque IDs, names, model keys, connection type, capabilities, battery. Reuses `api devices` output shape. |
| `get_config` | `section?` | read | TOML text or parsed JSON of config.toml; path-scoped to the Gearport config file. |
| `patch_config` | `patch` (object), `confirm` | write | Merge into app_settings only; allowlisted keys in 0.1.2 (see section 5). Validated by gearport-core before save; then asks the agent to reload. |
| `get_logs` | `lines?`, `since?` | read | Tail of the shared logging output, sanitized (no secrets, redacted paths where configured). |
| `camera_list` | - | read | Capture endpoints via camera enumeration; ids, names, audio/video classes. |
| `camera_refresh` | `confirm` | read-ish | Explicit re-enumeration only - never triggered implicitly, honoring the no-startup-scan rule. Counts as a write gate because it opens device handles. |
| `g710_status` | - | read | G710+ state via the existing status path, JSON mode of the current g710 command. |
| `g710_action` | `action`, params, `confirm` | write | Backup/rollback/backlight/game-mode/remap; each maps onto an existing verified g710 subcommand (writes need `--yes` there too). Remap payloads are length-validated (12 bytes / 6 usages). |
| `update_check` | - | read | Current version vs channel head; reports channel, latest known version, staged state. |
| `update_set_channel` | `channel`, `confirm` | write | Persist `update_channel`; effective immediately via the channel-switch path if available. |
| `update_install` | `confirm` | write | Trigger download_and_install through the shared updater; respects offer-only rules unless auto_update is on. Never restarts silently. |
| `hooks_actions` | - | read | Enumerate mapped actions/profiles visible to the agent (read-only in 0.1.2). |

Resources (for clients that prefer `resources/read`): `gearport://state`,
`gearport://devices`, `gearport://config/app_settings`, `gearport://logs/tail`.
They mirror the corresponding tools' outputs.

## 4. Safety model

- **Read-only default.** Every tool is safe until it declares a write flag.
  The server refuses unknown arguments rather than ignoring them.
- **Confirmation gate.** Write tools do nothing meaningful without
  `"confirm": true` in the call arguments *and* pass their own validation.
  Dry-run previews show the intended final state (config diff key list, device
  write summary) even on refused calls, so the user/agent can review.
- **Path scoping.** Config access touches exactly one file (the Gearport config,
  discovered the same way every other consumer discovers it - one owner exports the
  decision). No directory traversal, no arbitrary paths, no env mutation.
- **Validation at the owner.** `patch_config` runs the gearport-core config parse
  and schema check; invalid merges are rejected wholesale, never partially applied.
  Hardware writes reuse existing verified flows (G710 backup/rollback, DPI cycles),
  not new wire code.
- **Rate limits.** Per-session budget: N calls/second soft limit (default 10/s),
  hard cap on concurrent hardware operations (one write at a time per device);
  excess returns `rate_limited` instead of queuing behind the GUI.
- **No privilege escalation.** The connector inherits the user session and the
  same OS permissions (Input Monitoring / Camera) the app already needs; it never
  prompts for or widens permissions itself - `get_state` reports missing
  permissions so the agent can tell the user which pane to open.
- **Auditing.** Every write tool logs a structured line: tool, args hash, outcome,
  timestamp. Log file is the shared Gearport log.

## 5. Config patch allowlist (0.1.2)

`patch_config` accepts only these top-level app_settings keys, each with a typed
range enforced by serde validation in gearport-core:

- `check_for_updates` (bool)
- `auto_update` (bool)
- `update_channel` ("stable" | "beta")
- `launch_at_login` (bool)
- `show_in_menu_bar` (bool)

Anything else fails with `validation_failed` listing the allowed keys. Expanding
the allowlist is a deliberate later change with tests, not a runtime toggle.

## 6. Example exchanges

Initialize + tools list (abridged):

```json
--> {"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{}}}
<-- {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","serverInfo":{"name":"gearport","version":"0.1.2"},"capabilities":{"tools":{},"resources":{}}}}
--> {"jsonrpc":"2.0","method":"notifications/initialized"}
--> {"jsonrpc":"2.0","id":2,"method":"tools/list"}
<-- {"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"get_state",...},{"name":"list_devices",...}]}}
```

A refused write shows the confirmation contract:

```json
--> {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"patch_config","arguments":{"patch":{"app_settings":{"update_channel":"beta"}}}}}
<-- {"jsonrpc":"2.0","id":3,"result":{"isError":true,"content":[{"type":"text","text":"{\"ok\":false,\"error\":{\"code\":\"confirmation_required\",\"message\":\"patch_config sets update_channel=beta; re-call with confirm=true to apply\"}}"}]}}
```

A successful state read:

```json
--> {"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"get_state","arguments":{}}}
<-- {"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"{\"ok\":true,\"state\":{\"version\":\"0.1.2-beta.3\",\"agent\":\"running\",\"channel\":\"stable\",\"devices\":[{\"id\":\"opq:7f3a\",\"name\":\"MX Master 3S\",\"model_key\":\"mx_master_3s\",\"connection\":\"bolt\",\"battery\":82}],\"cameras\":1,\"permissions\":{\"input_monitoring\":\"granted\",\"camera\":\"granted\"}}"}]}]}}
```

## 7. Implementation plan (0.1.2 milestones)

M1 - CLI JSON surface parity. Confirm every planned tool maps onto an existing
`gearport api` / `gearport g710` / `gearport camera` / guard-style handler; add the
few missing JSON outputs behind those handlers only. Deliverable: table mapping
tool -> handler, plus JSON tests for new outputs.

M2 - Transport. `crates/gearport-cli/src/cmd/mcp.rs`: line-delimited JSON-RPC loop,
initialize/tools-list/tools-call/resources handling, error envelope, exit on EOF.
Dependency-light: serde_json is already in the tree; no new heavy deps. Tests:
protocol parsing against fixture exchanges (initialize, list, call, bad request).

M3 - Read tools. Wire get_state, list_devices, get_config, camera_list, g710_status,
update_info onto existing handlers; agent-first with documented read-only fallback
when no agent runs. Tests: snapshot shapes, agent-less fallback.

M4 - Write tools with gates. patch_config (allowlist + merge via gearport-core),
g710_action (delegates to verified g710 commands incl. remap usage validation),
update_set_channel/install (shared updater entry points), camera_refresh. Each:
confirmation refusal path, dry-run preview, audit log line. Tests: refusal without
confirm, valid merge persists, invalid merge rejected whole, g710 payload length
rejection.

M5 - Hardening pass. Rate limiting per session, single-write serialization per
device, log sanitization sweep, error-code freeze (documented enum), security
notes updated. Release note entry drafted (not published here).

M6 (optional stretch for 0.1.2) - Resources and notifications: `resources/*`
mirror, `log_tail` incremental cursor, and an MCP notification when the agent
reports an update staged or a battery warning. Only if M1-M5 land clean.

## 8. Open questions

- Should `hooks_actions` expose action *execution* (trigger a bound action) in a
  later wave, given hook synthesis is GUI/agent-owned? Leaning yes, gated like
  g710 writes, but out of scope for 0.1.2.
- Windows named-pipe transport if consumers dislike spawning the binary per client;
  stdio remains the required baseline.
- Whether to advertise an MCP `notifications/tools/list_changed` after agent
  connect/disconnect transitions; cheap to add, decide during M2 review.