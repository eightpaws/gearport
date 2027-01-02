//! `gearport mcp` - a stdio connector for AI agents, speaking MCP over
//! JSON-RPC 2.0.
//!
//! The server reads one JSON-RPC message per line from stdin and answers on
//! stdout; nothing else ever touches stdout, so the protocol channel stays
//! clean. Supported requests: `initialize`, `ping`, `tools/list` and
//! `tools/call`; notifications (no `id`) are answered with silence, as the
//! protocol requires. The `protocolVersion` a client asks for is echoed back,
//! so any recent MCP client negotiates without a version fight.
//!
//! # Safety model
//!
//! Every tool is read-only except `patch_config`, and that one refuses to do
//! anything unless its arguments carry `"confirm": true`. Its writes touch a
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

use std::io::{BufRead, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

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
/// to serve the stream: the current-thread runtime schedules nothing else,
/// and every tool runs to completion between two lines.
pub async fn run() -> Result<ExitCode> {
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    loop {
        let mut line = String::new();
        match input.read_line(&mut line) {
            Ok(0) => break, // EOF: the client closed the pipe.
            Ok(_) => {}
            // A signal interruption is retried, not fatal.
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            // The read end died with the writer: end the session quietly.
            Err(_) => break,
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let response = if line.len() > MAX_LINE_LEN {
            error_response(
                &Value::Null,
                PARSE_ERROR,
                "request line exceeds the size limit",
            )
        } else {
            match handle_line(line).await {
                Some(response) => response,
                // A notification: the protocol wants silence for it.
                None => continue,
            }
        };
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
/// is. The client's requested `protocolVersion` is echoed when present, so a
/// client negotiating any recent revision completes the handshake.
fn initialize_result(params: &Value) -> Value {
    let requested = params.get("protocolVersion").and_then(Value::as_str);
    json!({
        "protocolVersion": requested.unwrap_or(PROTOCOL_VERSION),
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
                "description": "The whole user configuration parsed as JSON, with the resolved \
                    config path and schema version. Read-only.",
                "inputSchema": read_only_schema(),
            },
            {
                "name": "patch_config",
                "description": "Writes allowlisted keys of the [app_settings] table: \
                    check_for_updates (boolean) and update_channel (\"stable\", \"beta\", or \
                    null to follow the running version's channel). The keys merge into the \
                    current config and save through the conflict-safe config writer; unrelated \
                    keys are preserved. This is the only writing tool, and it refuses every \
                    call whose arguments do not carry \"confirm\": true. The auto_update key \
                    is not part of this build yet.",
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
                            "description": "Must be true; any other value refuses the write.",
                        },
                    },
                    "required": ["settings", "confirm"],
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
        "g710_status" => finish(tool_g710_status()),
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

/// `get_config`: the parsed configuration plus where it lives.
fn tool_get_config() -> Result<Value> {
    let path = config_path()?;
    let (config, _) = ConfigFile::load_from_path(&path)?;
    let parsed = serde_json::to_value(&config).map_err(|error| anyhow!("{error}"))?;
    Ok(json!({
        "path": path.display().to_string(),
        "schema_version": config.schema_version,
        "config": parsed,
    }))
}

/// `patch_config`: the confirmation gate first, then the allowlisted merge
/// and the conflict-safe save.
fn tool_patch_config(arguments: &Value) -> ToolOutcome {
    // The gate stands before any disk access or key validation: an
    // unconfirmed call learns nothing about the config beyond the refusal.
    if arguments.get("confirm") != Some(&Value::Bool(true)) {
        return ToolOutcome::Refused(
            "patch_config writes the user config; repeat the call with \"confirm\": true to \
             apply it."
                .to_owned(),
        );
    }
    let Some(settings) = arguments
        .get("settings")
        .filter(|settings| settings.is_object())
    else {
        return ToolOutcome::Refused(
            "patch_config needs a \"settings\" object with at least one allowlisted key \
             (check_for_updates, update_channel)."
                .to_owned(),
        );
    };
    match config_path() {
        Ok(path) => match patch_and_save(&path, settings) {
            Ok(applied) => ToolOutcome::Done(json!({
                "saved": true,
                "path": path.display().to_string(),
                "applied": applied,
            })),
            Err(problem) => ToolOutcome::Refused(problem),
        },
        Err(error) => ToolOutcome::Refused(error.to_string()),
    }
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
/// folded into one JSON payload.
fn tool_g710_status() -> Result<Value> {
    g710_answer(gearport_legacy::probe_g710_live())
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

/// The inventory payload: the same agent-first preference `gearport devices`
/// makes, projected through its row builders so the two surfaces cannot drift
/// in shape.
async fn list_devices_payload() -> Result<Value> {
    let (inventories, standalone, source) = collect_inventory().await?;
    let rows = devices::device_rows(&inventories, &standalone, &[], &[]);
    let mut device_list = Vec::with_capacity(rows.len());
    for row in &rows {
        let mut value = serde_json::to_value(row).map_err(|error| anyhow!("{error}"))?;
        suppress_serial(&mut value);
        device_list.push(value);
    }
    Ok(json!({
        "source": source,
        "count": device_list.len(),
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

/// Blank the serial of one serialized device row. The suppression decision
/// belongs to `cmd/devices.rs` (devinfo contract section 4); this surface pins
/// itself to its default and exposes no flag that lifts it.
fn suppress_serial(row: &mut Value) {
    if let Some(object) = row.as_object_mut() {
        object.insert("serial".to_owned(), Value::Null);
    }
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
    fn initialize_echoes_the_requested_version_and_names_the_server() {
        let negotiated = initialize_result(&json!({ "protocolVersion": "2025-06-18" }));
        assert_eq!(negotiated["protocolVersion"], json!("2025-06-18"));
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
        let required = patch["inputSchema"]["required"]
            .as_array()
            .expect("required list");
        assert!(
            required.contains(&json!("confirm")),
            "the write tool must demand confirm in its schema"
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
    fn serial_suppression_blanks_the_row_serial_and_nothing_else() {
        let mut row = json!({ "product": "MX Master", "serial": "ABC123" });
        suppress_serial(&mut row);
        assert_eq!(row["serial"], Value::Null);
        assert_eq!(row["product"], json!("MX Master"));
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
