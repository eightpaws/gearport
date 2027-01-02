//! `gearport mcp` - a stdio connector for AI agents, speaking MCP over
//! JSON-RPC 2.0.
//!
//! The server reads one JSON-RPC message per line from stdin and answers on
//! stdout; nothing else ever touches stdout, so the protocol channel stays
//! clean. Supported requests: `initialize`, `ping`, `tools/list` and
//! `tools/call`; notifications (no `id`) are answered with silence, as the
//! protocol requires. The `protocolVersion` a client asks for is echoed only
//! when this server supports that revision; anything else gets the server's
//! own revision back, and the client downgrades or disconnects as the
//! protocol intends.
//!
//! # Safety model
//!
//! Every tool is read-only except `patch_config`, and that one refuses to
//! save anything unless its arguments carry `"confirm": true` - or ask for a
//! `"dry_run"` preview, which merges in memory and writes nothing. Every
//! `patch_config` call leaves one structured audit line on the diagnostic
//! channel: tool, arguments hash, outcome, timestamp. Its writes touch a
//! fixed allowlist of `[app_settings]` keys (`check_for_updates`,
//! `update_channel`) through the same conflict-safe [`ConfigFile`] the GUI
//! uses - no arbitrary paths, no arbitrary keys, no device writes, no network.
//! Serials and capture identifiers stay masked in `list_devices` and
//! `camera_list`, the suppression default of the devinfo contract owned by
//! `cmd/devices.rs`: this surface carries no flag that would expose them.
//!
//! Tool payloads are returned as one JSON text content block each. The
//! optional `structuredContent` field of newer MCP revisions is deliberately
//! not emitted, for maximum client compatibility.

use std::io::{BufRead, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Result, anyhow};
use gearport_core::config::{Config, ConfigError, ConfigFile};
use gearport_core::device::{DeviceInventory, StandaloneDevice};
use gearport_core::paths;
use gearport_core::update_feed::UpdateChannel;
use gearport_legacy::{G710LiveError, G710LiveSnapshot, GameModeState, MKeyState};
use serde_json::{Map, Value, json};

use crate::cmd::devices;

/// The MCP protocol revision advertised when a client does not name one.
const PROTOCOL_VERSION: &str = "2024-11-05";

/// The protocol revisions this server actually speaks (wave71 F6). A client
/// asking for anything else is answered with [`PROTOCOL_VERSION`] and decides
/// for itself whether to downgrade or disconnect: echoing an arbitrary string
/// would promise semantics - resources, pagination, batching - this server
/// never implements.
const SUPPORTED_PROTOCOL_VERSIONS: [&str; 1] = [PROTOCOL_VERSION];

/// How long one live G710+ probe may occupy the session before it is refused
/// (wave71 F4). The probe is synchronous raw-HID I/O on a blocking thread; a
/// wedged device or driver must not stop the session from answering `ping`
/// and every later request.
const G710_PROBE_BUDGET: Duration = Duration::from_secs(5);

/// The server name reported in `initialize`.
const SERVER_NAME: &str = "gearport";

/// JSON-RPC standard error codes this server emits.
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;

/// Guard against a runaway peer: a line larger than this is refused instead
/// of buffered forever. Four megabytes is far above any legitimate request.
const MAX_LINE_LEN: usize = 4 * 1024 * 1024;

/// Camera fields this server masks out of `camera_list`, following the
/// suppression default of the devinfo contract (policy owned by
/// `cmd/devices.rs`; the field names differ because [`gearport_camera::Camera`]
/// and `CameraInfo` spell them differently).
const CAMERA_PRIVATE_FIELDS: [&str; 2] = ["unique_id", "serial_number"];

/// Serve MCP requests from stdin until the client hangs up. Returns the
/// process exit status: EOF and a broken pipe are normal endings, not errors.
///
/// The read is blocking, which is sound here because this process exists only
/// to serve the stream: the current-thread runtime schedules nothing else.
/// Every tool either runs to completion between two lines or, for the one
/// synchronous HID probe, runs on a blocking thread under a time budget
/// ([`G710_PROBE_BUDGET`]) so a wedged device cannot stall the session.
pub async fn run() -> Result<ExitCode> {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    loop {
        // The cap bounds the buffer itself, not just the check afterwards:
        // `take` stops reading at the limit, so a peer streaming megabytes
        // without a newline cannot force this process to buffer them all
        // before the refusal fires (wave71 F1).
        let answer = match read_line_capped(&mut input, MAX_LINE_LEN) {
            Ok(LineRead::Oversized) => Some(error_response(
                &Value::Null,
                PARSE_ERROR,
                "request line exceeds the size limit",
            )),
            Ok(LineRead::Line(line)) => {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                handle_line(line).await
            }
            // A signal interruption is retried, not fatal.
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            // EOF (the client closed the pipe) or a dead read end: ending the
            // session quietly is the correct termination for both.
            Ok(LineRead::Eof) | Err(_) => break,
        };
        // A notification: the protocol wants silence for it.
        let Some(response) = answer else { continue };
        let text = match serde_json::to_string(&response) {
            Ok(text) => text,
            Err(error) => {
                // An unserializable response would be an internal fault; keep
                // serving and report on the diagnostic channel rather than
                // corrupting the protocol stream.
                eprintln!("(mcp: could not serialize a response: {error})");
                continue;
            }
        };
        // A failed write means the client went away; leaving quietly is the
        // correct termination for both ends of the conversation.
        if writeln!(output, "{text}").is_err() || output.flush().is_err() {
            break;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// One outcome of reading a single stdin message.
#[derive(Debug)]
enum LineRead {
    /// The peer closed the pipe.
    Eof,
    /// A complete line within the cap; the caller trims and decodes it.
    Line(String),
    /// The line grew past the cap: refused, and its remainder already
    /// dropped so the framing of following messages survives.
    Oversized,
}

/// Read one line through a hard cap of `limit` bytes. Unlike a bare
/// `read_line`, the buffer cannot grow past `limit + 1` bytes: when the cap
/// is reached without a newline, the rest of the oversized line is drained
/// chunk by chunk instead of buffered (wave71 F1). A line that is not valid
/// UTF-8 decodes lossily - the decoder answers such a message with a parse
/// error instead of ending the session over one bad byte.
fn read_line_capped(input: &mut impl BufRead, limit: usize) -> std::io::Result<LineRead> {
    let mut buffer: Vec<u8> = Vec::new();
    let read = input
        .by_ref()
        .take((limit + 1) as u64)
        .read_until(b'\n', &mut buffer)?;
    if read == 0 {
        return Ok(LineRead::Eof);
    }
    if !buffer.ends_with(b"\n") && buffer.len() > limit {
        drain_line_tail(input);
        return Ok(LineRead::Oversized);
    }
    Ok(LineRead::Line(
        String::from_utf8_lossy(&buffer).into_owned(),
    ))
}

/// Drop everything up to and including the next newline (or EOF) without
/// buffering it, so an oversized line cannot desynchronize the framing of
/// the messages that follow. Stops exactly at the newline: consuming past it
/// would eat the head of the next message. Bounded steps keep memory flat.
fn drain_line_tail(input: &mut impl BufRead) {
    loop {
        let newline_at = match input.fill_buf() {
            Ok(buffer) => buffer.iter().position(|&byte| byte == b'\n'),
            Err(_) => return,
        };
        if let Some(position) = newline_at {
            input.consume(position + 1);
            return;
        }
        let buffered = match input.fill_buf() {
            Ok(buffer) => buffer.len(),
            Err(_) => return,
        };
        if buffered == 0 {
            return; // EOF: nothing left to drop.
        }
        input.consume(buffered);
    }
}

/// One decoded stdin line: an answerable request, a notification to stay
/// quiet about, or a malformed message answered with this error code.
#[derive(Debug)]
enum Message {
    /// A valid request whose `id` travels back untouched, whatever shape it
    /// has (number or string).
    Request {
        /// The request id to echo.
        id: Value,
        /// The method name.
        method: String,
        /// The `params` member, `Null` when the request omitted it.
        params: Value,
    },
    /// A notification: handled, never answered.
    Notification,
    /// Malformed JSON-RPC; answer with this code and a null id.
    Invalid(i64),
}

/// Decode one line into a [`Message`]. Lenient where leniency cannot hurt
/// (extra members are ignored), strict where the protocol demands it: the
/// `jsonrpc` version marker and the request/notification split.
fn classify(line: &str) -> Message {
    let parsed: Value = match serde_json::from_str(line) {
        Ok(value) => value,
        Err(_) => return Message::Invalid(PARSE_ERROR),
    };
    let Some(object) = parsed.as_object() else {
        return Message::Invalid(INVALID_REQUEST);
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return Message::Invalid(INVALID_REQUEST);
    }
    // No `id` at all marks a notification. An explicit null id is an invalid
    // request per JSON-RPC 2.0, so it is answered as one rather than dropped.
    let id = match object.get("id") {
        Some(id) if !id.is_null() => id.clone(),
        None => return Message::Notification,
        Some(_) => return Message::Invalid(INVALID_REQUEST),
    };
    let Some(method) = object.get("method").and_then(Value::as_str) else {
        return Message::Invalid(INVALID_REQUEST);
    };
    Message::Request {
        id,
        method: method.to_owned(),
        params: object.get("params").cloned().unwrap_or(Value::Null),
    }
}

/// Route one line to its answer, or `None` when the protocol wants silence
/// (a notification).
async fn handle_line(line: &str) -> Option<Value> {
    match classify(line) {
        Message::Invalid(code) => Some(error_response(&Value::Null, code, error_text(code))),
        Message::Notification => None,
        Message::Request { id, method, params } => match method.as_str() {
            "initialize" => Some(ok_response(&id, &initialize_result(&params))),
            "ping" => Some(ok_response(&id, &json!({}))),
            "tools/list" => Some(ok_response(&id, &tools_list())),
            "tools/call" => match split_call_params(&params) {
                Err(problem) => Some(error_response(&id, INVALID_PARAMS, &problem)),
                Ok((name, arguments)) => match run_tool(&name, &arguments).await {
                    ToolOutcome::Done(payload) => Some(ok_response(&id, &tool_content(&payload))),
                    ToolOutcome::Refused(reason) => Some(ok_response(&id, &tool_failure(&reason))),
                    ToolOutcome::Unknown => Some(error_response(
                        &id,
                        INVALID_PARAMS,
                        &format!("unknown tool {name:?}"),
                    )),
                },
            },
            other => Some(error_response(
                &id,
                METHOD_NOT_FOUND,
                &format!("method {other:?} is not supported"),
            )),
        },
    }
}

/// Pull `name` and `arguments` out of a `tools/call` params object.
fn split_call_params(params: &Value) -> std::result::Result<(String, Value), String> {
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| "tools/call requires a non-empty string \"name\"".to_owned())?;
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => Value::Object(Map::default()),
        Some(arguments) if arguments.is_object() => arguments.clone(),
        Some(_) => return Err("\"arguments\" must be a JSON object".to_owned()),
    };
    Ok((name.to_owned(), arguments))
}

/// The answer to `initialize`: the capabilities this server has and who it
/// is. The client's requested `protocolVersion` is echoed only when this
/// server supports that revision; anything else is answered with the server's
/// own [`PROTOCOL_VERSION`], letting the client downgrade or disconnect per
/// the MCP negotiation rules instead of being promised semantics that were
/// never implemented (wave71 F6).
fn initialize_result(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    let negotiated = requested
        .filter(|version| SUPPORTED_PROTOCOL_VERSIONS.contains(version))
        .unwrap_or(PROTOCOL_VERSION);
    json!({
        "protocolVersion": negotiated,
        "capabilities": {
            "tools": { "listChanged": false },
        },
        "serverInfo": {
            "name": SERVER_NAME,
            "version": env!("CARGO_PKG_VERSION"),
        },
    })
}

/// A fresh schema for a tool that takes no arguments at all.
fn read_only_schema() -> Value {
    json!({ "type": "object", "properties": {}, "additionalProperties": false })
}

/// The tool catalog served by `tools/list`. Descriptions carry the safety
/// story with them: which tools read, which write, and what gates a write.
fn tools_list() -> Value {
    json!({
        "tools": [
            {
                "name": "gearport_status",
                "description": "Runtime snapshot: installed version, configured update channel \
                    and the channel this build follows, the launch update-check setting, host \
                    OS, and whether the background agent is reachable. Read-only.",
                "inputSchema": read_only_schema(),
            },
            {
                "name": "list_devices",
                "description": "Logitech HID++ inventory: receivers, their paired devices, and \
                    standalone devices - from the running agent when one is reachable, from the \
                    host otherwise. Serials are suppressed. Cameras belong to camera_list and \
                    the G710+ keyboard to g710_status. Read-only.",
                "inputSchema": read_only_schema(),
            },
            {
                "name": "get_config",
                "description": "The whole user configuration parsed as JSON, with the schema \
                    version and the config location redacted to a home-relative form (tool \
                    results ride into model contexts; full filesystem paths are withheld). \
                    Read-only.",
                "inputSchema": read_only_schema(),
            },
            {
                "name": "patch_config",
                "description": "Writes allowlisted keys of the [app_settings] table: \
                    check_for_updates (boolean) and update_channel (\"stable\", \"beta\", or \
                    null to follow the running version's channel). The keys merge into the \
                    current config and save through the conflict-safe config writer; unrelated \
                    keys are preserved. This is the only writing tool: it refuses every call \
                    whose arguments do not carry \"confirm\": true, and every call - refused \
                    or applied - is recorded on the diagnostic channel with an arguments hash, \
                    outcome, and timestamp. Pass \"dry_run\": true instead of confirming to \
                    preview the merged result without saving anything. The auto_update key is \
                    not part of this build yet.",
                "inputSchema": json!({
                    "type": "object",
                    "properties": {
                        "settings": {
                            "type": "object",
                            "description": "At least one allowlisted key to apply.",
                            "properties": {
                                "check_for_updates": {
                                    "type": "boolean",
                                    "description": "Whether Gearport checks for updates at launch.",
                                },
                                "update_channel": {
                                    "description": "The update channel to follow, or null to \
                                        follow the running version's channel again.",
                                    "oneOf": [
                                        { "type": "string", "enum": ["stable", "beta"] },
                                        { "type": "null" },
                                    ],
                                },
                            },
                            "additionalProperties": false,
                        },
                        "confirm": {
                            "type": "boolean",
                            "description": "Must be true for a saving call; any other value \
                                refuses the write.",
                        },
                        "dry_run": {
                            "type": "boolean",
                            "description": "When true, preview the merged result without \
                                saving; stands in place of the confirmation.",
                        },
                    },
                    "required": ["settings"],
                    "additionalProperties": false,
                }),
            },
            {
                "name": "camera_list",
                "description": "UVC cameras attached right now, as the host sees them: names, \
                    USB ids, and resolution/fps limits. Capture identifiers and serials are \
                    masked. Read-only.",
                "inputSchema": read_only_schema(),
            },
            {
                "name": "g710_status",
                "description": "Live read-only probe of the G710+ (046d:c24d) keyboard: LED \
                    nibble, lit M-key count, backlight report byte, game mode, and the probe's \
                    notes. A missing keyboard or an unsupported platform is an answer, not a \
                    failure.",
                "inputSchema": read_only_schema(),
            },
            {
                "name": "update_info",
                "description": "Update-subsystem facts: installed version, the picked channel, \
                    the channel this build follows, and whether launch checks are on. Performs \
                    no network access. Read-only.",
                "inputSchema": read_only_schema(),
            },
        ],
    })
}

/// What a tool call produced.
#[derive(Debug)]
enum ToolOutcome {
    /// The tool ran; the payload becomes one text content block.
    Done(Value),
    /// The tool declined the call (a write without confirmation, an invalid
    /// value); the reason becomes an `isError` result the agent can read.
    Refused(String),
    /// The name is not one of this server's tools: a protocol-level invalid
    /// params error, not a tool result.
    Unknown,
}

/// Dispatch one `tools/call` by name. Only the two tools that reach the agent
/// or the HID bus are async; everything else is a plain function call.
async fn run_tool(name: &str, arguments: &Value) -> ToolOutcome {
    match name {
        "gearport_status" => finish(status_payload().await),
        "list_devices" => finish(list_devices_payload().await),
        "get_config" => finish(tool_get_config()),
        "patch_config" => tool_patch_config(arguments),
        "camera_list" => finish(tool_camera_list()),
        "g710_status" => finish(tool_g710_status().await),
        "update_info" => finish(tool_update_info()),
        _ => ToolOutcome::Unknown,
    }
}

/// Fold a tool's result into its outcome.
fn finish(result: Result<Value>) -> ToolOutcome {
    match result {
        Ok(payload) => ToolOutcome::Done(payload),
        Err(error) => ToolOutcome::Refused(error.to_string()),
    }
}

/// One text content block carrying a payload as pretty JSON.
fn tool_content(payload: &Value) -> Value {
    let text = serde_json::to_string_pretty(payload)
        .unwrap_or_else(|error| format!("could not render the result: {error}"));
    json!({ "content": [{ "type": "text", "text": text }] })
}

/// One `isError` result: the tool declined, and the text says why. Agents
/// read this as recoverable feedback, which is exactly what a refused write
/// is - hence a result, not a protocol error.
fn tool_failure(reason: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": reason.to_owned() }],
        "isError": true,
    })
}

/// A successful JSON-RPC response echoing `id`.
fn ok_response(id: &Value, result: &Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

/// A JSON-RPC error response echoing `id` (null when unusable).
fn error_response(id: &Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

/// The standard wording behind each error code this server emits.
fn error_text(code: i64) -> &'static str {
    match code {
        PARSE_ERROR => "parse error",
        INVALID_REQUEST => "invalid request",
        METHOD_NOT_FOUND => "method not found",
        INVALID_PARAMS => "invalid params",
        _ => "unexpected error",
    }
}

/// Resolve the user config location, mapping a path failure into the caller's
/// error type. One entry point so every config tool resolves identically.
fn config_path() -> Result<PathBuf> {
    paths::config_path().map_err(|error| anyhow!("{error}"))
}

/// Load the user config from the resolved default path.
fn load_app_config() -> Result<Config> {
    let (config, _) = ConfigFile::load_from_path(&config_path()?)?;
    Ok(config)
}

/// The status payload: version and OS always, settings when the config loads,
/// plus the agent reachability probe folded in by the async caller.
async fn status_payload() -> Result<Value> {
    let mut payload = status_base(load_app_config());
    let agent_running = crate::agent::connect().await.is_ok();
    payload["agent_running"] = json!(agent_running);
    Ok(payload)
}

/// The pure core of the status report, decoupled from the agent probe so the
/// shape is testable without a runtime or hardware.
fn status_base(config: Result<Config>) -> Value {
    match config {
        Ok(config) => status_from_config(&config),
        Err(error) => json!({
            "version": env!("CARGO_PKG_VERSION"),
            "os": std::env::consts::OS,
            "config_error": error.to_string(),
        }),
    }
}

/// Status fields derived from a loaded config.
fn status_from_config(config: &Config) -> Value {
    let settings = &config.app_settings;
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "os": std::env::consts::OS,
        "check_for_updates": settings.check_for_updates,
        "channel": {
            "chosen": settings.update_channel.map(UpdateChannel::as_str),
            "followed": UpdateChannel::followed(
                settings.update_channel,
                env!("CARGO_PKG_VERSION"),
            )
            .as_str(),
        },
    })
}

/// The update-subsystem facts, read straight from the config: no feed is
/// contacted, so the tool never depends on the network.
fn tool_update_info() -> Result<Value> {
    Ok(update_info_payload(&load_app_config()?))
}

/// The pure shape of `update_info`, testable on any constructed config.
fn update_info_payload(config: &Config) -> Value {
    let settings = &config.app_settings;
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "check_for_updates": settings.check_for_updates,
        "channel_chosen": settings.update_channel.map(UpdateChannel::as_str),
        "channel_followed": UpdateChannel::followed(
            settings.update_channel,
            env!("CARGO_PKG_VERSION"),
        )
        .as_str(),
    })
}

/// `get_config`: the parsed configuration plus where it lives, with the
/// location redacted to a home-relative form (wave71 F7): tool results ride
/// into remote model contexts, and a full filesystem path leaks the user's
/// name and directory layout for no operational gain.
fn tool_get_config() -> Result<Value> {
    let path = config_path()?;
    let (config, _) = ConfigFile::load_from_path(&path)?;
    let parsed = serde_json::to_value(&config).map_err(|error| anyhow!("{error}"))?;
    Ok(json!({
        "path": redact_config_path(&path),
        "schema_version": config.schema_version,
        "config": parsed,
    }))
}

/// The config location as a tool result may show it: everything under the
/// home directory collapses to `~/...`; anything else - including a host with
/// no discoverable home - keeps only the bare file name, and a path with no
/// file name at all becomes `<redacted>`.
fn redact_config_path(path: &Path) -> String {
    redact_path_under_home(path, paths::home_dir().ok().as_deref())
}

/// The pure core of [`redact_config_path`], with the home directory injected
/// so the rule is testable on synthetic paths.
fn redact_path_under_home(path: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home
        && let Ok(relative) = path.strip_prefix(home)
    {
        let mut shown = String::from("~");
        for component in relative.components() {
            shown.push('/');
            shown.push_str(&component.as_os_str().to_string_lossy());
        }
        return shown;
    }
    path.file_name().map_or_else(
        || "<redacted>".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// `patch_config`: the confirmation gate first, then the allowlisted merge
/// and the conflict-safe save. Every terminal outcome leaves one audit line
/// on the diagnostic channel (wave71 F5, spec section 4), and both a refusal
/// and a `"dry_run": true` call report the changes they involve - the former
/// derived from the caller's own arguments, the latter from the config on
/// disk, saved by nothing.
fn tool_patch_config(arguments: &Value) -> ToolOutcome {
    let dry_run = arguments.get("dry_run") == Some(&Value::Bool(true));
    // The gate stands before any disk access or key validation: an
    // unconfirmed call learns nothing about the config beyond the refusal -
    // except the preview of the changes its own arguments request.
    if !dry_run && arguments.get("confirm") != Some(&Value::Bool(true)) {
        audit_write("patch_config", arguments, "refused-unconfirmed");
        return ToolOutcome::Refused(unconfirmed_refusal(arguments));
    }
    let Some(settings) = arguments
        .get("settings")
        .filter(|settings| settings.is_object())
    else {
        audit_write("patch_config", arguments, "refused-missing-settings");
        return ToolOutcome::Refused(
            "patch_config needs a \"settings\" object with at least one allowlisted key \
             (check_for_updates, update_channel)."
                .to_owned(),
        );
    };
    match config_path() {
        Err(error) => {
            audit_write("patch_config", arguments, "refused-config-path");
            ToolOutcome::Refused(error.to_string())
        }
        Ok(path) if dry_run => match preview_patch(&path, settings) {
            Ok(applied) => {
                audit_write("patch_config", arguments, "previewed");
                ToolOutcome::Done(json!({
                    "saved": false,
                    "dry_run": true,
                    "path": redact_config_path(&path),
                    "applied": applied,
                }))
            }
            Err(problem) => {
                audit_write("patch_config", arguments, "refused-invalid");
                ToolOutcome::Refused(problem)
            }
        },
        Ok(path) => match patch_and_save(&path, settings) {
            Ok(applied) => {
                audit_write("patch_config", arguments, "saved");
                ToolOutcome::Done(json!({
                    "saved": true,
                    "path": redact_config_path(&path),
                    "applied": applied,
                }))
            }
            Err(problem) => {
                audit_write("patch_config", arguments, "save-failed");
                ToolOutcome::Refused(problem)
            }
        },
    }
}

/// The refusal an unconfirmed write earns, plus the preview of the changes
/// it would have made when those can be derived from the arguments alone.
fn unconfirmed_refusal(arguments: &Value) -> String {
    let base = "patch_config writes the user config; repeat the call with \"confirm\": true to \
                apply it.";
    match arguments
        .get("settings")
        .filter(|settings| settings.is_object())
        .and_then(parse_settings_patch_ok)
    {
        Some(changes) => {
            let planned: Vec<String> = changes.iter().map(describe_change).collect();
            format!("{base} Planned changes: {}.", planned.join(", "))
        }
        None => base.to_owned(),
    }
}

/// [`parse_settings_patch`] folded into an `Option`, for callers that only
/// want the parsed changes when the arguments happen to carry valid ones.
fn parse_settings_patch_ok(patch: &Value) -> Option<Vec<SettingChange>> {
    parse_settings_patch(patch).ok()
}

/// One validated change as the preview text an agent reads.
fn describe_change(change: &SettingChange) -> String {
    match change {
        SettingChange::CheckForUpdates(flag) => format!("check_for_updates={flag}"),
        SettingChange::UpdateChannel(Some(channel)) => {
            format!("update_channel={}", channel.as_str())
        }
        SettingChange::UpdateChannel(None) => {
            "update_channel=null (follow the running version's channel)".to_owned()
        }
    }
}

/// One structured audit line per write-tool call (spec section 4: tool, args
/// hash, outcome, timestamp), on the diagnostic channel where the CLI's logs
/// live - stdout stays protocol-pure. The line is written unconditionally,
/// not through the log filter, so an audit record cannot be silenced.
fn audit_write(tool: &str, arguments: &Value, outcome: &str) {
    let entry = json!({
        "tool": tool,
        "args_hash": arguments_hash(arguments),
        "outcome": outcome,
        "timestamp": rfc3339_utc(SystemTime::now()),
    });
    eprintln!("{entry}");
}

/// A short, stable fingerprint of the call arguments: FNV-1a over their
/// serialization. Not a security primitive - a correlation id for the audit
/// trail, stable across runs so repeated attempts at the same call group
/// together without the arguments themselves being recorded.
fn arguments_hash(arguments: &Value) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in serde_json::to_string(arguments)
        .unwrap_or_default()
        .as_bytes()
    {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The timestamp as RFC 3339 UTC (spec section 2.3), computed without a date
/// crate: whole seconds since the epoch become a civil date by Howard
/// Hinnant's algorithm. A pre-epoch instant clamps to the epoch rather than
/// wrapping.
fn rfc3339_utc(moment: SystemTime) -> String {
    let seconds = moment
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let days = i64::try_from(seconds / 86_400).unwrap_or(i64::MAX);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds % 86_400 / 3600,
        seconds % 3600 / 60,
        seconds % 60
    )
}

/// Days since the Unix epoch as a `(year, month, day)` tuple. Every component
/// stays signed: they feed straight into the timestamp formatting, and no
/// lossy narrowing is needed anywhere.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// One validated key of a settings patch, ready to apply.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SettingChange {
    /// Set the launch update-check flag.
    CheckForUpdates(bool),
    /// Set the picked update channel, or clear it (`None`) to follow the
    /// running version's channel again.
    UpdateChannel(Option<UpdateChannel>),
}

/// Parse one settings object against the allowlist. Pure validation: no
/// config is read or written, and every rejection names the offending key.
fn parse_settings_patch(patch: &Value) -> Result<Vec<SettingChange>, String> {
    let Some(object) = patch.as_object() else {
        return Err("settings must be a JSON object".to_owned());
    };
    let mut changes = Vec::new();
    for (key, value) in object {
        match key.as_str() {
            "check_for_updates" => {
                let flag = value
                    .as_bool()
                    .ok_or_else(|| "check_for_updates expects a boolean".to_owned())?;
                changes.push(SettingChange::CheckForUpdates(flag));
            }
            "update_channel" => {
                let channel = match value {
                    Value::Null => None,
                    other => Some(
                        serde_json::from_value::<UpdateChannel>(other.clone()).map_err(|_| {
                            "update_channel expects \"stable\", \"beta\" or null".to_owned()
                        })?,
                    ),
                };
                changes.push(SettingChange::UpdateChannel(channel));
            }
            // The field lands with the automatic-update change; refusing here
            // beats writing a key `deny_unknown_fields` would reject on load.
            "auto_update" => {
                return Err(
                    "auto_update is not part of this build's configuration yet; it arrives \
                     with the automatic-update setting change"
                        .to_owned(),
                );
            }
            other => {
                return Err(format!(
                    "unknown setting {other:?}; accepted keys are check_for_updates and \
                     update_channel (auto_update is not available in this build)"
                ));
            }
        }
    }
    if changes.is_empty() {
        return Err(
            "settings object is empty; provide check_for_updates or update_channel".to_owned(),
        );
    }
    Ok(changes)
}

/// Apply validated changes to a config and echo the resulting values of the
/// patched keys.
fn apply_changes(config: &mut Config, changes: &[SettingChange]) -> Map<String, Value> {
    let mut applied = Map::new();
    for change in changes {
        match *change {
            SettingChange::CheckForUpdates(flag) => {
                config.app_settings.check_for_updates = flag;
                applied.insert("check_for_updates".to_owned(), json!(flag));
            }
            SettingChange::UpdateChannel(channel) => {
                config.app_settings.update_channel = channel;
                let echo = channel.map_or(Value::Null, |channel| {
                    Value::String(channel.as_str().to_owned())
                });
                applied.insert("update_channel".to_owned(), echo);
            }
        }
    }
    applied
}

/// Validate a patch, merge it onto the config currently on disk at `target`,
/// and save through the conflict-safe writer. Shared by the tool and the
/// tests, which drive it against a temporary path.
fn patch_and_save(target: &Path, patch: &Value) -> Result<Map<String, Value>, String> {
    let changes = parse_settings_patch(patch)?;
    let (mut config, mut file) = ConfigFile::load_from_path(target).map_err(|e| e.to_string())?;
    let applied = apply_changes(&mut config, &changes);
    file.save(&config)
        .map_err(|error| describe_save_error(&error))?;
    Ok(applied)
}

/// The dry-run twin of [`patch_and_save`]: validate the patch and fold it
/// onto the config currently on disk, but save nothing. The returned map
/// carries the resulting values of the patched keys - the preview a dry run
/// exists to show (spec section 4).
fn preview_patch(target: &Path, patch: &Value) -> Result<Map<String, Value>, String> {
    let changes = parse_settings_patch(patch)?;
    let (mut config, _) = ConfigFile::load_from_path(target).map_err(|e| e.to_string())?;
    Ok(apply_changes(&mut config, &changes))
}

/// The save failure as guidance an agent can act on: a conflict tells the
/// caller to re-read and retry, anything else reports itself.
fn describe_save_error(error: &ConfigError) -> String {
    match error {
        ConfigError::Conflict { .. } => {
            "the config changed on disk since this call loaded it; read it again (get_config) \
             and retry"
                .to_owned()
        }
        other => other.to_string(),
    }
}

/// `camera_list`: enumeration plus the privacy mask, sharing the projection
/// machinery `devices --json` uses.
fn tool_camera_list() -> Result<Value> {
    let cameras = gearport_camera::enumerate_cameras();
    let mut rows = Vec::with_capacity(cameras.len());
    for camera in &cameras {
        let value = serde_json::to_value(camera).map_err(|error| anyhow!("{error}"))?;
        rows.push(devices::project_private_fields(
            value,
            &CAMERA_PRIVATE_FIELDS,
            devices::SerialPolicy::Suppress,
        ));
    }
    Ok(json!({ "count": rows.len(), "cameras": rows }))
}

/// `g710_status`: the same read-only probe `gearport g710 status` drives,
/// folded into one JSON payload. The probe is synchronous raw-HID I/O, so it
/// runs on a blocking thread under [`G710_PROBE_BUDGET`] (wave71 F4): a wedged
/// device or driver costs one refusal here, never the whole session - `ping`
/// and every later request keep being answered. A timed-out probe keeps
/// running to completion on its thread; nothing cancels HID reads mid-syscall.
async fn tool_g710_status() -> Result<Value> {
    let probe = tokio::task::spawn_blocking(gearport_legacy::probe_g710_live);
    match tokio::time::timeout(G710_PROBE_BUDGET, probe).await {
        Ok(Ok(answer)) => g710_answer(answer),
        Ok(Err(join_error)) => Err(anyhow!("the G710+ probe thread failed: {join_error}")),
        Err(_) => Err(anyhow!(
            "the G710+ probe did not answer within {} seconds; the keyboard or its driver \
             may be wedged - retry, or check the connection",
            G710_PROBE_BUDGET.as_secs()
        )),
    }
}

/// Fold one probe result into the tool payload. Absence and an unsupported
/// platform are answers; only a real probe failure is a refusal. The result
/// is injected, so every branch is testable without hardware.
fn g710_answer(probe: std::result::Result<G710LiveSnapshot, G710LiveError>) -> Result<Value> {
    match probe {
        Ok(snapshot) => Ok(g710_payload(&snapshot)),
        Err(G710LiveError::DeviceNotFound) => Ok(g710_absent("no G710+ (046d:c24d) is connected")),
        Err(G710LiveError::Unsupported) => Ok(g710_absent(
            "the live G710+ transport is Windows-only for now",
        )),
        Err(error) => Err(anyhow!("{error}")),
    }
}

/// The absent/unusable answer, shared by both non-hardware outcomes.
fn g710_absent(reason: &str) -> Value {
    json!({
        "kind": "g710_live_status",
        "found": false,
        "reason": reason,
    })
}

/// The live readings as one payload. Raw frames stay out on purpose: they
/// are diagnostic noise for an agent, and `gearport g710 status --json`
/// carries them in full.
fn g710_payload(snapshot: &G710LiveSnapshot) -> Value {
    json!({
        "kind": "g710_live_status",
        "found": true,
        "device_name": snapshot.device_name,
        "m1_m3_m_r_leds": snapshot.leds.map(|leds| format!("0x{:02x}", leds.bits())),
        "m_keys_lit": snapshot.m_keys.map(MKeyState::lit_count),
        "backlight_report": snapshot.backlight_report,
        "game_mode": match snapshot.game_mode {
            Some(GameModeState::On) => json!("on"),
            Some(GameModeState::Off) => json!("off"),
            None => Value::Null,
        },
        "notes": snapshot.notes,
    })
}

/// Device-row fields this server masks out of `list_devices`, projected
/// through the same policy machinery `devices --json` uses (wave71 F3): the
/// suppression decision stays owned by `cmd/devices.rs`, and this surface
/// pins itself to its default - `SerialPolicy::Suppress` - exposing no flag
/// that would lift it.
const DEVICE_ROW_PRIVATE_FIELDS: [&str; 1] = ["serial"];

/// The inventory payload: the agent-first preference `gearport devices`
/// makes, projected through its row builders, wrapped in the same document
/// shape `devices --json` emits (`schema_version`, `source`, `count`,
/// `private_suppressed`, `devices`) so the two surfaces cannot drift.
/// `camera_audio` is deliberately absent: cameras belong to the dedicated
/// `camera_list` tool, and enumerating them twice would only slow the read.
async fn list_devices_payload() -> Result<Value> {
    let (inventories, standalone, source) = collect_inventory().await?;
    let rows = devices::device_rows(&inventories, &standalone, &[], &[]);
    let mut device_list = Vec::with_capacity(rows.len());
    for row in &rows {
        let value = serde_json::to_value(row).map_err(|error| anyhow!("{error}"))?;
        device_list.push(devices::project_private_fields(
            value,
            &DEVICE_ROW_PRIVATE_FIELDS,
            devices::SerialPolicy::Suppress,
        ));
    }
    Ok(json!({
        "schema_version": 1,
        "source": source,
        "count": device_list.len(),
        // This surface never carries serials, so the marker is constant.
        "private_suppressed": true,
        "devices": device_list,
    }))
}

/// One inventory view: the agent's snapshot when it answers, the host's own
/// enumeration otherwise. Mirrors the documented CLI behaviour; the canonical
/// decision lives in `cmd/devices.rs` `collect`, which this wave's file
/// ownership kept out of reach.
async fn collect_inventory() -> Result<(Vec<DeviceInventory>, Vec<StandaloneDevice>, &'static str)>
{
    if let Ok(client) = crate::agent::connect().await
        && let Ok(snapshot) = crate::agent::snapshot(&client).await
    {
        return Ok((snapshot.inventory, snapshot.standalone, "agent"));
    }
    let inventories = gearport_hid::enumerate().await?;
    let standalone = gearport_hid::enumerate_standalone().await?;
    Ok((inventories, standalone, "direct"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classify_separates_requests_notifications_and_bad_lines() {
        assert!(matches!(
            classify("not json"),
            Message::Invalid(PARSE_ERROR)
        ));
        assert!(matches!(
            classify("[1,2]"),
            Message::Invalid(INVALID_REQUEST)
        ));
        assert!(matches!(
            classify("{\"id\":1,\"method\":\"ping\"}"),
            Message::Invalid(INVALID_REQUEST)
        ));
        assert!(matches!(
            classify("{\"jsonrpc\":\"2.0\",\"id\":null,\"method\":\"ping\"}"),
            Message::Invalid(INVALID_REQUEST)
        ));
        assert!(matches!(
            classify("{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}"),
            Message::Notification
        ));
        match classify("{\"jsonrpc\":\"2.0\",\"id\":7,\"method\":\"tools/list\",\"params\":{}}") {
            Message::Request { id, method, params } => {
                assert_eq!(id, json!(7));
                assert_eq!(method, "tools/list");
                assert_eq!(params, json!({}));
            }
            other => panic!("expected a request, got {other:?}"),
        }
    }

    #[test]
    fn classify_defaults_missing_params_to_null() {
        match classify("{\"jsonrpc\":\"2.0\",\"id\":\"a\",\"method\":\"ping\"}") {
            Message::Request { params, .. } => assert_eq!(params, Value::Null),
            other => panic!("expected a request, got {other:?}"),
        }
    }

    #[test]
    fn initialize_negotiates_only_supported_protocol_versions() {
        // A supported revision is echoed so the handshake completes (wave71 F6).
        let negotiated = initialize_result(&json!({ "protocolVersion": PROTOCOL_VERSION }));
        assert_eq!(negotiated["protocolVersion"], json!(PROTOCOL_VERSION));
        // Anything else gets the server's own revision, never the requested
        // string: echoing an unknown revision would promise semantics this
        // server does not implement.
        let future = initialize_result(&json!({ "protocolVersion": "2099-01-01" }));
        assert_eq!(future["protocolVersion"], json!(PROTOCOL_VERSION));
        let newer = initialize_result(&json!({ "protocolVersion": "2025-06-18" }));
        assert_eq!(newer["protocolVersion"], json!(PROTOCOL_VERSION));
        assert_eq!(negotiated["serverInfo"]["name"], json!(SERVER_NAME));
        assert!(negotiated["serverInfo"]["version"].is_string());

        let bare = initialize_result(&Value::Null);
        assert_eq!(bare["protocolVersion"], json!(PROTOCOL_VERSION));
    }

    #[test]
    fn tools_list_advertises_every_tool_and_gates_the_write() {
        let catalog = tools_list();
        let tools = catalog["tools"].as_array().expect("tools array");
        let names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["name"].as_str().expect("tool name"))
            .collect();
        assert_eq!(
            names,
            [
                "gearport_status",
                "list_devices",
                "get_config",
                "patch_config",
                "camera_list",
                "g710_status",
                "update_info",
            ]
        );
        let patch = tools
            .iter()
            .find(|tool| tool["name"] == json!("patch_config"))
            .expect("patch_config present");
        // The write gate is documented in the schema itself: either the
        // confirmation or the dry-run flag must be offered, and the write
        // refusal stays the default answer.
        let properties = patch["inputSchema"]["properties"]
            .as_object()
            .expect("properties");
        assert!(
            properties.contains_key("confirm"),
            "the write tool must document its confirmation gate"
        );
        assert!(
            properties.contains_key("dry_run"),
            "the write tool must document its dry-run preview"
        );
        assert!(
            patch["description"]
                .as_str()
                .is_some_and(|text| text.contains("confirm")),
            "the description must name the confirmation contract"
        );
    }

    #[test]
    fn call_params_demand_a_name_and_object_arguments() {
        split_call_params(&json!({ "name": "" })).expect_err("an empty name must fail");
        split_call_params(&json!({})).expect_err("a missing name must fail");
        split_call_params(&json!({ "name": "ping", "arguments": 3 }))
            .expect_err("scalar arguments must fail");
        let (name, arguments) =
            split_call_params(&json!({ "name": "gearport_status" })).expect("valid call");
        assert_eq!(name, "gearport_status");
        assert_eq!(arguments, json!({}));
    }

    #[test]
    fn status_base_reports_settings_and_degrades_on_a_broken_config() {
        let mut config = Config::default();
        config.app_settings.check_for_updates = false;
        config.app_settings.update_channel = Some(UpdateChannel::Beta);
        let payload = status_base(Ok(config));
        assert_eq!(payload["check_for_updates"], json!(false));
        assert_eq!(payload["channel"]["chosen"], json!("beta"));
        assert_eq!(payload["version"], json!(env!("CARGO_PKG_VERSION")));

        let broken = status_base(Err(anyhow!("unreadable")));
        assert_eq!(broken["config_error"], json!("unreadable"));
    }

    #[test]
    fn update_info_reflects_picked_and_unpicked_channels() {
        let config = Config::default();
        let unpicked = update_info_payload(&config);
        // An unpicked install follows the running version, decided by the
        // channel owner itself rather than a copy of its rule here.
        assert_eq!(
            unpicked["channel_followed"],
            json!(UpdateChannel::followed(None, env!("CARGO_PKG_VERSION")).as_str())
        );
        assert_eq!(unpicked["channel_chosen"], Value::Null);

        let mut picked_beta = config.clone();
        picked_beta.app_settings.update_channel = Some(UpdateChannel::Beta);
        let beta = update_info_payload(&picked_beta);
        assert_eq!(beta["channel_chosen"], json!("beta"));
        assert_eq!(beta["channel_followed"], json!("beta"));

        let mut picked_stable = config;
        picked_stable.app_settings.update_channel = Some(UpdateChannel::Stable);
        let stable = update_info_payload(&picked_stable);
        assert_eq!(stable["channel_chosen"], json!("stable"));
        assert_eq!(stable["channel_followed"], json!("stable"));
    }

    #[test]
    fn patch_gate_refuses_anything_but_an_explicit_true_confirm() {
        // The gate fires before any disk access, so these calls are hermetic.
        for arguments in [
            json!({ "settings": { "check_for_updates": false } }),
            json!({ "settings": { "check_for_updates": false }, "confirm": "yes" }),
            json!({ "settings": { "check_for_updates": false }, "confirm": 1 }),
            json!({ "confirm": true }),
        ] {
            match tool_patch_config(&arguments) {
                ToolOutcome::Refused(reason) => assert!(
                    !reason.is_empty(),
                    "every refusal must explain itself: {reason}"
                ),
                other => panic!("expected a refusal, got {other:?}"),
            }
        }
        // confirm:true without a settings object is refused too, still
        // without touching disk.
        match tool_patch_config(&json!({ "confirm": true })) {
            ToolOutcome::Refused(reason) => {
                assert!(
                    reason.contains("settings"),
                    "names the missing key: {reason}"
                );
            }
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn parse_patch_accepts_only_the_allowlist() {
        let changes = parse_settings_patch(&json!({ "check_for_updates": false })).expect("parses");
        assert_eq!(changes, vec![SettingChange::CheckForUpdates(false)]);
        let cleared =
            parse_settings_patch(&json!({ "update_channel": Value::Null })).expect("parses");
        assert_eq!(cleared, vec![SettingChange::UpdateChannel(None)]);
        let beta = parse_settings_patch(&json!({ "update_channel": "beta" })).expect("parses");
        assert_eq!(
            beta,
            vec![SettingChange::UpdateChannel(Some(UpdateChannel::Beta))]
        );

        parse_settings_patch(&json!({})).expect_err("an empty object must fail");
        parse_settings_patch(&json!({ "launch_at_login": true }))
            .expect_err("a key outside the allowlist must fail");
        parse_settings_patch(&json!({ "auto_update": true }))
            .expect_err("the pending auto_update key must fail");
        parse_settings_patch(&json!({ "check_for_updates": "off" }))
            .expect_err("a string is not a boolean");
        parse_settings_patch(&json!({ "update_channel": "nightly" }))
            .expect_err("an unknown channel must fail");
    }

    #[test]
    fn patch_writes_merge_on_disk_and_reject_without_touching_it() {
        let directory = tempfile::tempdir().expect("temp directory");
        let path = directory.path().join("config.toml");

        // First write against a missing file starts from defaults.
        let first = patch_and_save(
            &path,
            &json!({ "check_for_updates": false, "update_channel": "beta" }),
        )
        .expect("first patch saves");
        assert_eq!(first["check_for_updates"], json!(false));
        assert_eq!(first["update_channel"], json!("beta"));

        // Both values landed on disk.
        let on_disk: Config = ConfigFile::load_from_path(&path).expect("reload").0;
        assert!(!on_disk.app_settings.check_for_updates);
        assert_eq!(
            on_disk.app_settings.update_channel,
            Some(UpdateChannel::Beta)
        );

        // A second patch merges onto the disk state: one key changes, the
        // other survives untouched.
        patch_and_save(&path, &json!({ "check_for_updates": true })).expect("second saves");
        let merged: Config = ConfigFile::load_from_path(&path).expect("final reload").0;
        assert!(merged.app_settings.check_for_updates);
        assert_eq!(
            merged.app_settings.update_channel,
            Some(UpdateChannel::Beta),
            "the merge must keep keys the patch did not touch"
        );

        // A rejected patch never writes: the file keeps its previous content.
        patch_and_save(&path, &json!({ "launch_at_login": false }))
            .expect_err("a non-allowlisted key must be refused");
        let unchanged: Config = ConfigFile::load_from_path(&path).expect("reload").0;
        assert_eq!(
            unchanged.app_settings.launch_at_login,
            merged.app_settings.launch_at_login
        );
    }

    #[test]
    fn clearing_the_channel_falls_back_to_following_the_version() {
        let directory = tempfile::tempdir().expect("temp directory");
        let path = directory.path().join("config.toml");
        patch_and_save(&path, &json!({ "update_channel": "stable" })).expect("picks");
        let cleared =
            patch_and_save(&path, &json!({ "update_channel": Value::Null })).expect("clears");
        assert_eq!(cleared["update_channel"], Value::Null);
        let on_disk: Config = ConfigFile::load_from_path(&path).expect("reload").0;
        assert_eq!(on_disk.app_settings.update_channel, None);
    }

    #[test]
    fn g710_absence_and_unsupported_platform_are_answers_not_failures() {
        let absent = g710_answer(Err(G710LiveError::DeviceNotFound)).expect("an answer");
        assert_eq!(absent["found"], json!(false));
        assert!(absent["reason"].is_string());
        let unsupported = g710_answer(Err(G710LiveError::Unsupported)).expect("an answer");
        assert_eq!(unsupported["found"], json!(false));
    }

    #[test]
    fn g710_snapshot_projects_every_reading_with_honest_nulls() {
        let snapshot = G710LiveSnapshot {
            device_name: "G710+".to_owned(),
            leds: None,
            m_keys: None,
            backlight_report: None,
            game_mode: None,
            frames: Vec::new(),
            notes: vec!["feature 6 frame absent".to_owned()],
        };
        let payload = g710_answer(Ok(snapshot)).expect("an answer");
        assert_eq!(payload["found"], json!(true));
        assert_eq!(payload["device_name"], json!("G710+"));
        assert_eq!(payload["m1_m3_m_r_leds"], Value::Null);
        assert_eq!(payload["m_keys_lit"], Value::Null);
        assert_eq!(payload["game_mode"], Value::Null);
        assert_eq!(payload["notes"], json!(["feature 6 frame absent"]));
    }

    #[test]
    fn device_rows_project_only_the_serial_through_the_shared_policy() {
        // The suppression decision belongs to `cmd/devices.rs` (devinfo
        // contract section 4); this surface pins the field list and drives
        // the shared projection, so a row loses nothing but its serial.
        let mut row = json!({ "product": "MX Master", "serial": "ABC123", "kind": "mouse" });
        let projected = devices::project_private_fields(
            std::mem::take(&mut row),
            &DEVICE_ROW_PRIVATE_FIELDS,
            devices::SerialPolicy::Suppress,
        );
        assert_eq!(projected["serial"], Value::Null);
        assert_eq!(projected["product"], json!("MX Master"));
        assert_eq!(projected["kind"], json!("mouse"));
    }

    #[test]
    fn capped_reads_bound_the_buffer_and_keep_the_framing() {
        // A peer streaming past the cap must not grow the buffer (wave71
        // F1): the oversized line is refused, its remainder dropped chunk by
        // chunk, and the next message still reads from its own boundary.
        let limit = 64;
        let oversized = format!("{}{}\n", "x".repeat(limit * 4), "{\"ping\"}");
        let following = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        let mut stream = std::io::Cursor::new(format!("{oversized}{following}\n").into_bytes());
        match read_line_capped(&mut stream, limit).expect("read") {
            LineRead::Oversized => {}
            other => panic!("expected an oversize refusal, got {other:?}"),
        }
        // The drain consumed everything up to the newline that ended the
        // oversized line; what remains is exactly the next message.
        let mut rest = Vec::new();
        stream
            .read_to_end(&mut rest)
            .expect("a cursor never blocks");
        let decoded: Value = serde_json::from_slice(&rest).expect("framing survived");
        assert_eq!(decoded["method"], json!("ping"));

        // A line exactly at the cap still decodes normally.
        let exact = format!("{}\n", "y".repeat(limit));
        let mut within = std::io::Cursor::new(exact.into_bytes());
        assert!(matches!(
            read_line_capped(&mut within, limit).expect("read"),
            LineRead::Line(_)
        ));

        // EOF is reported, not mistaken for an empty line.
        let mut empty = std::io::Cursor::new(Vec::new());
        assert!(matches!(
            read_line_capped(&mut empty, limit).expect("read"),
            LineRead::Eof
        ));
    }

    #[test]
    fn audit_timestamps_are_rfc3339_utc() {
        // Known instants, checked against the published calendar: the epoch
        // itself, a leap day with a non-midnight time, and pre-epoch clamping.
        assert_eq!(rfc3339_utc(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        // 2024-02-29T12:34:56Z is 1709210096 seconds after the epoch.
        let moment = UNIX_EPOCH + Duration::from_secs(1_709_210_096);
        assert_eq!(rfc3339_utc(moment), "2024-02-29T12:34:56Z");
        // A pre-epoch instant clamps instead of panicking or wrapping.
        let before = UNIX_EPOCH - Duration::from_hours(24);
        assert_eq!(rfc3339_utc(before), "1970-01-01T00:00:00Z");
    }

    #[test]
    fn civil_dates_match_the_published_calendar() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-1), (1969, 12, 31));
        // 2000-01-01 is day 10957; 2024-02-29 is day 19782.
        assert_eq!(civil_from_days(10_957), (2000, 1, 1));
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    }

    #[test]
    fn the_arguments_hash_is_stable_and_distinct_per_call() {
        let first = arguments_hash(&json!({ "settings": { "update_channel": "beta" } }));
        assert_eq!(
            first,
            arguments_hash(&json!({ "settings": { "update_channel": "beta" } }))
        );
        assert_ne!(
            first,
            arguments_hash(&json!({ "settings": { "update_channel": "stable" } }))
        );
        assert_eq!(first.len(), 16, "the hash renders as fixed-width hex");
    }

    #[test]
    fn config_locations_redact_to_home_relative_or_file_name() {
        let home = Path::new("/home/someone");
        assert_eq!(
            redact_path_under_home(&home.join(".config/gearport/config.toml"), Some(home)),
            "~/.config/gearport/config.toml"
        );
        // Outside the home directory only the file name survives.
        assert_eq!(
            redact_path_under_home(Path::new("/etc/gearport/config.toml"), Some(home)),
            "config.toml"
        );
        // With no discoverable home, nothing of the path is shown.
        assert_eq!(
            redact_path_under_home(Path::new("/srv/data/config.toml"), None),
            "config.toml"
        );
    }

    #[test]
    fn dry_runs_preview_without_touching_disk() {
        let directory = tempfile::tempdir().expect("temp directory");
        let path = directory.path().join("config.toml");
        patch_and_save(&path, &json!({ "check_for_updates": true })).expect("seeds");

        // A dry run merges onto the disk state and reports the result...
        let preview = preview_patch(&path, &json!({ "update_channel": "beta" })).expect("preview");
        assert_eq!(preview["update_channel"], json!("beta"));
        // ...and saves nothing: the file keeps its previous content.
        let on_disk: Config = ConfigFile::load_from_path(&path).expect("reload").0;
        assert_eq!(on_disk.app_settings.update_channel, None);
        assert!(on_disk.app_settings.check_for_updates);

        // An invalid patch fails the same way a real write would.
        preview_patch(&path, &json!({ "launch_at_login": false }))
            .expect_err("a non-allowlisted key must be refused");
    }

    #[test]
    fn unconfirmed_refusals_preview_the_changes_they_would_make() {
        // The refusal names the requested keys so an agent can review before
        // confirming (spec section 4), while remaining a refusal.
        let refusal = unconfirmed_refusal(&json!({
            "settings": { "check_for_updates": false, "update_channel": "beta" }
        }));
        assert!(
            refusal.contains("confirm"),
            "still demands the confirmation"
        );
        assert!(refusal.contains("check_for_updates=false"), "{}", refusal);
        assert!(refusal.contains("update_channel=beta"), "{}", refusal);

        // Invalid arguments earn the plain refusal, without a misleading preview.
        let plain = unconfirmed_refusal(&json!({ "settings": { "launch_at_login": true } }));
        assert!(!plain.contains("Planned changes"), "{plain}");
    }

    #[test]
    fn responses_carry_the_jsonrpc_marker_and_echo_the_id() {
        let ok = ok_response(&json!(42), &json!({}));
        assert_eq!(ok["jsonrpc"], json!("2.0"));
        assert_eq!(ok["id"], json!(42));
        let err = error_response(&Value::Null, METHOD_NOT_FOUND, "nope");
        assert_eq!(err["error"]["code"], json!(METHOD_NOT_FOUND));
        assert_eq!(err["error"]["message"], json!("nope"));
    }
}
