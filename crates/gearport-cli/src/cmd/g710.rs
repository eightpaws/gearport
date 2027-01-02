//! `gearport g710` — live control of the connected G710+ (046d:c24d).
//!
//! Read and write sessions over the legacy raw-HID channel owned by
//! `gearport-legacy`: status (read-only probe, also as JSON), pre-state
//! backup, and the documented set directions (LED, backlight, game mode,
//! profile layer, G-key remap). Every write session backs the pre-state
//! up first, verifies each trusted read-back, and rolls back on a
//! mismatch — the contract lives in `gearport_legacy::apply_live`
//! (g710-write-plan.md, sections 3-5). Writes additionally go through an
//! explicit `--yes` confirmation ([`confirm_write_gate`]): a command
//! without the flag never reaches the transport. The layouts stay
//! `[hypothesis]` until the USBPcap capture confirms them.
//!
//! Exit codes follow one rule: `status` is a read, so an absent device
//! is an answer - the state line prints and the exit stays 0 (the
//! acceptance checklist pins `gearport g710 status` at RC 0). Every
//! write command refuses instead: exiting 0 there would tell a script
//! the settings landed when no byte went out. The two seams that own
//! the decision, testable without hardware, are [`probe_answer`] (read)
//! and [`session_answer`] (write). `selftest` is the third reading
//! contract: it prints its full JSON verdict even when the device is
//! absent, but the exit goes non-zero, because an acceptance gate must
//! be able to fail.

use std::fmt::Write as _;

use anyhow::{Context, Result, anyhow};
use clap::{Args, Subcommand, ValueEnum};
use gearport_legacy::{
    self, G710ControlError, G710LiveError, GameModeState, WriteIntent, profile_intent,
};

/// One `gearport g710` invocation: a subcommand per setting.
#[derive(Debug, Subcommand)]
pub enum G710Cmd {
    /// Read the live G710+ state without writing (LED, backlight, game
    /// mode), as text or with `--json` for machines.
    Status(StatusArgs),
    /// Read and print the pre-state backup a write session would take.
    Backup,
    /// Read-only live acceptance probe: one JSON verdict over the status
    /// snapshot and the backup pre-state, with per-check booleans and a
    /// final `"ok"`. Writes nothing; exits non-zero unless every check
    /// passes.
    Selftest,
    /// Write the feature 6 LED nibble, verified, with rollback on
    /// mismatch. Requires `--yes`.
    Leds(LedsArgs),
    /// Write the feature 8 backlight byte; the GET never verifies, the
    /// host cache is the authority. Requires `--yes`.
    Backlight(BacklightArgs),
    /// Write the `0x0305` game-mode frame (Windows path). Requires
    /// `--yes`.
    GameMode(GameModeArgs),
    /// Select a profile layer (M1..M3) by its LED nibble, verified.
    /// Requires `--yes`.
    Profile(ProfileArgs),
    /// Remap the G keys (feature 9) as a table of usages, verified.
    /// Requires `--yes`.
    Remap(RemapArgs),
}

#[derive(Debug, Args)]
pub struct StatusArgs {
    /// Emit the state as a single JSON object instead of text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
pub struct LedsArgs {
    /// The LED nibble byte as written on the wire, e.g. `0x30` (nibble 3).
    value: String,
    /// The explicit write confirmation: without it the command refuses.
    #[arg(long)]
    yes: bool,
}

#[derive(Debug, Args)]
pub struct BacklightArgs {
    /// The brightness byte, `0..=0xff`.
    value: u8,
    /// The explicit write confirmation: without it the command refuses.
    #[arg(long)]
    yes: bool,
}

#[derive(Debug, Clone, ValueEnum)]
pub enum GameModeArg {
    /// Game mode off.
    Off,
    /// Game mode on.
    On,
}

#[derive(Debug, Args)]
pub struct GameModeArgs {
    /// The game-mode state to write.
    state: GameModeArg,
    /// The explicit write confirmation: without it the command refuses.
    #[arg(long)]
    yes: bool,
}

#[derive(Debug, Args)]
pub struct ProfileArgs {
    /// The profile layer: 1, 2, or 3 (M1..M3).
    layer: u8,
    /// The explicit write confirmation: without it the command refuses.
    #[arg(long)]
    yes: bool,
}

#[derive(Debug, Args)]
pub struct RemapArgs {
    /// The usages, one per G key from G1, as 16-bit values, e.g.
    /// `0x003a 0x003b 0x003c 0x003d 0x003e 0x003f` (F1..F6).
    usages: Vec<String>,
    /// The explicit write confirmation: without it the command refuses.
    #[arg(long)]
    yes: bool,
}

impl G710Cmd {
    /// Dispatch one subcommand; every write session reports its steps,
    /// rollback, and notes. Read-only subcommands never confirm; write
    /// subcommands pass [`confirm_write_gate`] before anything reaches
    /// the transport.
    pub fn run(self) -> Result<()> {
        match self {
            Self::Status(args) => status(args.json),
            Self::Backup => backup(),
            Self::Selftest => selftest(),
            Self::Leds(args) => {
                confirm_write_gate(args.yes, "g710 leds")?;
                let value = parse_hex(&args.value, "LED value")?;
                report(&[WriteIntent::Leds(
                    gearport_legacy::decode_leds(&[value])
                        .context("the LED nibble byte does not decode")?,
                )])
            }
            Self::Backlight(args) => {
                confirm_write_gate(args.yes, "g710 backlight")?;
                report(&[WriteIntent::Backlight(args.value)])
            }
            Self::GameMode(args) => {
                confirm_write_gate(args.yes, "g710 game-mode")?;
                let state = match args.state {
                    GameModeArg::Off => GameModeState::Off,
                    GameModeArg::On => GameModeState::On,
                };
                report(&[WriteIntent::GameMode(state)])
            }
            Self::Profile(args) => {
                confirm_write_gate(args.yes, "g710 profile")?;
                let intent = profile_intent(args.layer).context("the profile layer")?;
                report(&[intent])
            }
            Self::Remap(args) => {
                confirm_write_gate(args.yes, "g710 remap")?;
                // Feature 9 carries two little-endian bytes per G key
                // (`g710-hidpp10-ids.md`, row 6): every usage is a 16-bit
                // value, and the table layout belongs to the crate that
                // owns the wire format, not to this wrapper.
                let mut usages = Vec::new();
                for usage in &args.usages {
                    usages.push(parse_hex16(usage, "usage")?);
                }
                let table = gearport_legacy::remap_table_from_usages(&usages)
                    .context("the remap table does not carry a G key")?;
                report(&[WriteIntent::Remap(table)])
            }
        }
    }
}

/// The write gate: the live transport is reached only when the operator
/// passed the explicit `--yes` confirmation. A plain invocation is an
/// error, never a write - the gate is the first check of every write
/// subcommand, before any bytes are encoded or any handle is opened.
pub fn confirm_write_gate(yes: bool, command: &str) -> Result<()> {
    if !yes {
        return Err(anyhow!(
            "`{command}` writes to the device; rerun it with `--yes` to confirm the write"
        ));
    }
    Ok(())
}

/// The live state as one JSON object: the device name, the decoded
/// readings, every raw frame in read order, and the notes the probe
/// collected. An empty execution reads as nulls - the machine sees the
/// same honesty as a human.
fn status_json(snapshot: &gearport_legacy::G710LiveSnapshot) -> String {
    let mut text = String::new();
    text.push_str("{\n");
    let _ = writeln!(text, "  \"kind\": \"g710_live_status\",");
    write_json_string(&mut text, "device_name", &snapshot.device_name);
    let _ = writeln!(text, "  \"m1_m3_m_r_leds\": {},", led_json(snapshot.leds));
    let _ = writeln!(
        text,
        "  \"m_keys_lit\": {},",
        opt_json(snapshot.m_keys.map(gearport_legacy::MKeyState::lit_count))
    );
    let _ = writeln!(
        text,
        "  \"backlight_report\": {},",
        opt_json(snapshot.backlight_report)
    );
    let _ = writeln!(
        text,
        "  \"game_mode\": {},",
        game_mode_json(snapshot.game_mode)
    );
    text.push_str("  \"frames\": [");
    for (index, frame) in snapshot.frames.iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        text.push('\n');
        let _ = writeln!(
            text,
            "    {{\"id\": {}, \"payload_hex\": \"{}\"}}",
            frame.id,
            hex_payload(&frame.payload)
        );
    }
    text.push_str("  ],\n");
    text.push_str("  \"notes\": ");
    write_notes_array(&mut text, &snapshot.notes);
    text.push_str("\n}\n");
    text
}

fn write_json_string(text: &mut String, key: &str, value: &str) {
    text.push_str("  ");
    write_json_quoted(text, key);
    text.push_str(": ");
    write_json_quoted(text, value);
    text.push_str(",\n");
}

/// Write one optional string field: the quoted value when present, a
/// bare `null` when the reading never landed.
fn write_json_opt_string(text: &mut String, key: &str, value: Option<&str>) {
    text.push_str("  ");
    write_json_quoted(text, key);
    text.push_str(": ");
    match value {
        Some(value) => write_json_quoted(text, value),
        None => text.push_str("null"),
    }
    text.push_str(",\n");
}

/// Write the shared notes array: one quoted note per line, indented four
/// spaces, brackets closed exactly as the status report has always done
/// (empty stays `[\n  ]`, never a guess).
fn write_notes_array(text: &mut String, notes: &[String]) {
    text.push('[');
    for (index, note) in notes.iter().enumerate() {
        if index > 0 {
            text.push(',');
        }
        text.push('\n');
        text.push_str("    ");
        write_json_quoted(text, note);
    }
    text.push('\n');
    text.push_str("  ]");
}

/// Write one value already quoted and escaped.
fn write_json_quoted(text: &mut String, value: &str) {
    text.push('"');
    for ch in value.chars() {
        match ch {
            '"' => text.push_str("\\\""),
            '\\' => text.push_str("\\\\"),
            '\n' => text.push_str("\\n"),
            '\r' => text.push_str("\\r"),
            '\t' => text.push_str("\\t"),
            other => text.push(other),
        }
    }
    text.push('"');
}

fn opt_json<T: std::fmt::Display>(value: Option<T>) -> String {
    value.map_or_else(|| "null".to_owned(), |v| v.to_string())
}

fn led_json(leds: Option<gearport_legacy::LedBits>) -> String {
    leds.map_or_else(
        || "null".to_owned(),
        |leds| format!("\"0x{:02x}\"", leds.bits()),
    )
}

fn game_mode_json(state: Option<GameModeState>) -> String {
    match state {
        Some(GameModeState::On) => "\"on\"".to_owned(),
        Some(GameModeState::Off) => "\"off\"".to_owned(),
        None => "null".to_owned(),
    }
}

fn hex_payload(payload: &[u8]) -> String {
    let mut text = String::new();
    for byte in payload {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn status(json: bool) -> Result<()> {
    probe_answer(gearport_legacy::probe_g710_live(), json)
}

/// Fold one probe result into what `g710 status` prints and returns.
/// Read: an absent device or an unsupported platform is an answer, not a
/// failure - the explanatory line prints and the call is `Ok`, keeping
/// the process exit at 0 (the acceptance checklist pins the read at
/// RC 0). Any other probe failure is an error. Pure of the transport:
/// the result is injected, so both answers are testable without
/// hardware.
fn probe_answer(
    probe: Result<gearport_legacy::G710LiveSnapshot, G710LiveError>,
    json: bool,
) -> Result<()> {
    match probe {
        Ok(snapshot) => {
            if json {
                println!("{}", status_json(&snapshot));
            } else {
                println!("{snapshot}");
            }
            Ok(())
        }
        Err(G710LiveError::DeviceNotFound) => {
            println!("no G710+ (046d:c24d) is connected");
            Ok(())
        }
        Err(G710LiveError::Unsupported) => {
            println!("the live G710+ transport is Windows-only for now");
            Ok(())
        }
        Err(error) => Err(anyhow!("{error}")),
    }
}

fn backup() -> Result<()> {
    let pre = gearport_legacy::backup_live().context("the pre-state backup")?;
    println!("{pre}");
    Ok(())
}

/// Run the read-only selftest: probe the live status, then read the
/// pre-state backup the same way a write session would, fold both into
/// one JSON verdict, print it, and fail the process unless every check
/// holds. Nothing here writes: both legs are GET-only paths
/// ([`gearport_legacy::probe_g710_live`] and
/// [`gearport_legacy::backup_live`]), and the handles close on drop.
fn selftest() -> Result<()> {
    let probe = gearport_legacy::probe_g710_live();
    // The backup is worth a second open only when the device answered
    // the status probe; a failed probe already carries the reason, and
    // a second open would only repeat it.
    let backup = probe.as_ref().ok().map(|_| gearport_legacy::backup_live());
    selftest_answer(probe, backup)
}

/// Fold one probe (and the backup taken after it) into the verdict the
/// selftest prints and returns. The JSON always prints - including when
/// the device is absent or the platform is unsupported, because the
/// machine consumer needs the same honesty a human gets - but the call
/// is `Ok` only when every check held, so the process exit is the gate.
/// Pure of the transport: both results are injected, so the whole
/// matrix (healthy, missing readings, absent, unsupported, failed
/// backup) is testable without hardware.
fn selftest_answer(
    probe: Result<gearport_legacy::G710LiveSnapshot, G710LiveError>,
    backup: Option<Result<gearport_legacy::G710PreState, G710ControlError>>,
) -> Result<()> {
    let verdict = selftest_verdict(probe, backup);
    println!("{}", verdict.render_json());
    if verdict.ok() {
        Ok(())
    } else {
        Err(anyhow!(
            "gearport g710 selftest: the device did not pass every check; see the JSON verdict above"
        ))
    }
}

/// Fold one probe (and the backup taken after it) into the verdict the
/// selftest prints and returns. The JSON always prints - including when
/// the device is absent or the platform is unsupported, because the
/// machine consumer needs the same honesty a human gets - but the exit
/// is gated on [`SelftestVerdict::ok`], so a failing device fails the
/// process. Pure of the transport: both results are injected, so the
/// whole matrix (healthy, missing readings, absent, unsupported, failed
/// backup) is testable without hardware.
fn selftest_verdict(
    probe: Result<gearport_legacy::G710LiveSnapshot, G710LiveError>,
    backup: Option<Result<gearport_legacy::G710PreState, G710ControlError>>,
) -> SelftestVerdict {
    let (snapshot, probe_error) = match probe {
        Ok(snapshot) => (Some(snapshot), None),
        Err(G710LiveError::DeviceNotFound) => {
            (None, Some("no G710+ (046d:c24d) is connected".to_owned()))
        }
        Err(G710LiveError::Unsupported) => (
            None,
            Some("the live G710+ transport is Windows-only for now".to_owned()),
        ),
        Err(error) => (None, Some(error.to_string())),
    };
    SelftestVerdict {
        snapshot,
        probe_error,
        backup,
    }
}

/// One selftest run: the decoded status snapshot (when the probe reached
/// the device), why no reading could be taken when it did not, and the
/// backup leg's outcome. Every check is a derivation over these fields -
/// there is no stored second copy that could drift from them - so the
/// printed JSON and the exit gate can never disagree.
struct SelftestVerdict {
    /// The decoded status snapshot, present only when the probe opened
    /// the device.
    snapshot: Option<gearport_legacy::G710LiveSnapshot>,
    /// Why no reading could be taken, when the probe itself failed.
    probe_error: Option<String>,
    /// The backup leg's outcome: `None` when it never ran (the probe
    /// already failed and a second open would only repeat it), otherwise
    /// exactly what the pre-state read answered.
    backup: Option<Result<gearport_legacy::G710PreState, G710ControlError>>,
}

impl SelftestVerdict {
    /// The probe opened the device and got answers from it.
    fn device_present(&self) -> bool {
        self.snapshot.is_some()
    }

    /// At least one vendor frame came back from the device.
    fn feature_frames_seen(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|snapshot| !snapshot.frames.is_empty())
    }

    /// The feature 6 LED byte decoded into a nibble.
    fn led_nibble_decodes(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.leds.is_some())
    }

    /// The feature 8 GET answered a backlight byte.
    fn backlight_report_present(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.backlight_report.is_some())
    }

    /// The `0x0305` frame decoded into a game-mode state.
    fn game_mode_state_present(&self) -> bool {
        self.snapshot
            .as_ref()
            .is_some_and(|snapshot| snapshot.game_mode.is_some())
    }

    /// The backup leg read the pre-state a write session would restore
    /// from.
    fn backup_read(&self) -> bool {
        matches!(self.backup, Some(Ok(_)))
    }

    /// The final verdict: every check held. This is the single decision
    /// behind both the `"ok"` field and the process exit.
    fn ok(&self) -> bool {
        self.device_present()
            && self.feature_frames_seen()
            && self.led_nibble_decodes()
            && self.backlight_report_present()
            && self.game_mode_state_present()
            && self.backup_read()
    }

    /// Every note the run collected, merged in read order: the probe's
    /// decode notes first, then the backup leg's - its failure included,
    /// so the operator sees why the leg failed.
    fn notes(&self) -> Vec<String> {
        let mut notes: Vec<String> = Vec::new();
        if let Some(snapshot) = &self.snapshot {
            notes.extend(snapshot.notes.iter().cloned());
        }
        match &self.backup {
            Some(Ok(pre)) => notes.extend(pre.notes.iter().cloned()),
            Some(Err(error)) => notes.push(format!("the pre-state backup: {error}")),
            None => {}
        }
        notes
    }

    /// Render the verdict as one JSON object: the kind tag, the checks,
    /// the failure reason (null when the probe reached the device), the
    /// readings the probe decoded (nulls when it did not), the merged
    /// notes, and the final `ok`.
    fn render_json(&self) -> String {
        let mut text = String::new();
        text.push_str("{\n");
        text.push_str("  \"kind\": \"g710_selftest\",\n");
        text.push_str("  \"checks\": {\n");
        let _ = writeln!(text, "    \"device_present\": {},", self.device_present());
        let _ = writeln!(
            text,
            "    \"feature_frames_seen\": {},",
            self.feature_frames_seen()
        );
        let _ = writeln!(
            text,
            "    \"led_nibble_decodes\": {},",
            self.led_nibble_decodes()
        );
        let _ = writeln!(
            text,
            "    \"backlight_report_present\": {},",
            self.backlight_report_present()
        );
        let _ = writeln!(
            text,
            "    \"game_mode_state_present\": {},",
            self.game_mode_state_present()
        );
        let _ = writeln!(
            text,
            "    \"pre_state_backup_read\": {}",
            self.backup_read()
        );
        text.push_str("  },\n");
        write_json_opt_string(&mut text, "error", self.probe_error.as_deref());
        if let Some(snapshot) = &self.snapshot {
            write_json_opt_string(&mut text, "device_name", Some(&snapshot.device_name));
            let _ = writeln!(text, "  \"m1_m3_m_r_leds\": {},", led_json(snapshot.leds));
            let _ = writeln!(
                text,
                "  \"backlight_report\": {},",
                opt_json(snapshot.backlight_report)
            );
            let _ = writeln!(
                text,
                "  \"game_mode\": {},",
                game_mode_json(snapshot.game_mode)
            );
            let _ = writeln!(text, "  \"frames_read\": {},", snapshot.frames.len());
        } else {
            text.push_str("  \"device_name\": null,\n");
            text.push_str("  \"m1_m3_m_r_leds\": null,\n");
            text.push_str("  \"backlight_report\": null,\n");
            text.push_str("  \"game_mode\": null,\n");
            text.push_str("  \"frames_read\": 0,\n");
        }
        text.push_str("  \"notes\": ");
        write_notes_array(&mut text, &self.notes());
        text.push_str(",\n");
        let _ = writeln!(text, "  \"ok\": {}", self.ok());
        text.push_str("}\n");
        text
    }
}

fn report(intents: &[WriteIntent]) -> Result<()> {
    session_answer(gearport_legacy::apply_live(intents))
}

/// Fold one write-session result into what the command prints and
/// returns. Write: the session either ran and reports, or it failed -
/// and a device that is absent or on an unsupported platform is a
/// refusal whose message names the write that did not happen, so a
/// script reading the exit code never mistakes silence for applied
/// settings. Other failures keep the session context. Pure of the
/// transport: the result is injected, so the refusal is testable
/// without hardware.
fn session_answer(
    session: Result<gearport_legacy::LiveWriteReport, G710ControlError>,
) -> Result<()> {
    match session {
        Ok(report) => {
            println!("{report}");
            if report.rolled_back {
                println!("the session rolled back to the pre-state");
            }
            Ok(())
        }
        Err(G710ControlError::DeviceNotFound) => Err(anyhow!(
            "no G710+ (046d:c24d) is connected; the write did not happen"
        )),
        Err(G710ControlError::Unsupported) => Err(anyhow!(
            "the live G710+ transport is Windows-only for now; the write did not happen"
        )),
        Err(error) => Err(anyhow::Error::new(error).context("the live session")),
    }
}

/// Parse a hex literal: optional `0x` prefix, one or two digits.
fn parse_hex(text: &str, what: &str) -> Result<u8> {
    let trimmed = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    u8::from_str_radix(trimmed, 16).with_context(|| format!("`{text}` is not a valid {what}"))
}

/// Parse a 16-bit hex usage: optional `0x` prefix, up to four digits.
/// The remap usages are the full `u16` values of `g710-protocol.md`
/// section 4 (`0x003a..=0x003f` are F1..F6).
fn parse_hex16(text: &str, what: &str) -> Result<u16> {
    let trimmed = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    u16::from_str_radix(trimmed, 16).with_context(|| format!("`{text}` is not a valid {what}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gearport_legacy::{G710LiveFrame, G710LiveSnapshot, MKeyState, decode_leds};

    #[test]
    fn hex_parsing_accepts_both_prefixes() {
        assert_eq!(parse_hex("0x30", "test").expect("prefixed"), 0x30);
        assert_eq!(parse_hex("30", "test").expect("bare"), 0x30);
        assert_eq!(parse_hex("0X0F", "test").expect("upper"), 0x0f);
        parse_hex("zz", "test").expect_err("invalid hex must fail");
    }

    #[test]
    fn hex16_parsing_keeps_the_full_usage_width() {
        // The remap usages are 16-bit values (`g710-protocol.md` §4):
        // the parser must not truncate them to a byte.
        assert_eq!(parse_hex16("0x0349", "test").expect("prefixed"), 0x0349);
        assert_eq!(parse_hex16("003a", "test").expect("bare"), 0x003a);
        assert_eq!(parse_hex16("0X003f", "test").expect("upper"), 0x003f);
        parse_hex16("10000", "test").expect_err("over 16 bits must fail");
        parse_hex16("zz", "test").expect_err("invalid hex must fail");
    }

    #[test]
    fn the_remap_table_carries_two_bytes_per_usage() {
        // The regression this guards: the old wrapper packed one byte per
        // usage, so even argument counts silently produced a corrupted
        // table (e.g. `0x003a 0x003b` as one entry `0x3b3a`). The payload
        // the session sends must hold every usage as two little-endian
        // bytes in order.
        let usages = ["0x003a", "0x003b", "0x003c"];
        let mut parsed = Vec::new();
        for usage in usages {
            parsed.push(parse_hex16(usage, "usage").expect("usage parses"));
        }
        let table = gearport_legacy::remap_table_from_usages(&parsed).expect("table builds");
        assert_eq!(table.len(), 3, "one entry per usage");
        let expected: Vec<u16> = vec![0x003a, 0x003b, 0x003c];
        for (entry, usage) in table.iter().zip(&expected) {
            assert_eq!(entry.usage(), *usage);
        }
        // The wire bytes match the documented feature 9 layout.
        let payload = gearport_legacy::encode_gkey_mapping(&table).expect("encode");
        assert_eq!(payload, vec![0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00]);
    }

    #[test]
    fn an_empty_remap_is_refused_before_any_write() {
        // No usages: the table carrier refuses, no session starts.
        let usages: [u16; 0] = [];
        let error = gearport_legacy::remap_table_from_usages(&usages)
            .expect_err("an empty list must be refused");
        assert!(matches!(
            error,
            gearport_legacy::LegacyError::BadLength { .. }
        ));
    }

    #[test]
    fn the_command_tree_is_well_formed() {
        use clap::Subcommand;
        // The derive tree (conflicts, value parsers) must stay valid. The
        // top-level `Cli` tree test in the crate root covers the whole
        // subcommand set; this checks the g710 subtree builds on its own.
        let command = clap::Command::new("g710");
        G710Cmd::augment_subcommands(command).build();
    }

    #[test]
    fn the_gate_refuses_a_plain_write_and_accepts_confirmation() {
        // The refusal names the command and the flag, so the operator
        // knows exactly how to proceed.
        let error = confirm_write_gate(false, "g710 leds").expect_err("must refuse");
        let message = error.to_string();
        assert!(message.contains("--yes"), "must name the flag: {message}");
        assert!(
            message.contains("g710 leds"),
            "must name the command: {message}"
        );
        // A confirmation lets the gate through.
        confirm_write_gate(true, "g710 leds").expect("confirmed");
    }

    #[test]
    fn the_write_subcommands_all_take_the_gate_flag() {
        // The tree proves itself by parsing: every write subcommand takes
        // its positional value plus `--yes`; `--yes` never hides mandatory
        // values.
        for argv in [
            vec!["g710", "leds", "0x30", "--yes"],
            vec!["g710", "backlight", "16", "--yes"],
            vec!["g710", "game-mode", "on", "--yes"],
            vec!["g710", "profile", "2", "--yes"],
            vec!["g710", "remap", "0x0049", "0x004d", "--yes"],
        ] {
            G710Cmd::augment_subcommands(clap::Command::new("g710"))
                .try_get_matches_from(&argv)
                .unwrap_or_else(|e| panic!("{argv:?} must parse: {e}"));
        }
    }

    #[test]
    fn status_accepts_only_its_json_flag() {
        // `status --json` parses; `status --yes` is a plain error: the
        // read-only subcommands never confirm a write.
        G710Cmd::augment_subcommands(clap::Command::new("g710"))
            .try_get_matches_from(["g710", "status", "--json"])
            .expect("status parses its json flag");
        for argv in [
            ["g710", "status", "--yes"],
            ["g710", "backup", "--yes"],
            ["g710", "status", "extra"],
        ] {
            G710Cmd::augment_subcommands(clap::Command::new("g710"))
                .try_get_matches_from(argv)
                .expect_err("read-only subcommands must refuse write flags");
        }
    }

    #[test]
    fn each_write_subcommand_refuses_without_confirmation() {
        // The dispatch gate for every write path, freshly built, without
        // touching the transport: the refusal fires before any bytes are
        // encoded.
        let calls: [(G710Cmd, &str); 5] = [
            (
                G710Cmd::Leds(LedsArgs {
                    value: "0x30".to_owned(),
                    yes: false,
                }),
                "g710 leds",
            ),
            (
                G710Cmd::Backlight(BacklightArgs {
                    value: 0x10,
                    yes: false,
                }),
                "g710 backlight",
            ),
            (
                G710Cmd::GameMode(GameModeArgs {
                    state: GameModeArg::Off,
                    yes: false,
                }),
                "g710 game-mode",
            ),
            (
                G710Cmd::Profile(ProfileArgs {
                    layer: 2,
                    yes: false,
                }),
                "g710 profile",
            ),
            (
                G710Cmd::Remap(RemapArgs {
                    usages: vec!["0x0049".to_owned()],
                    yes: false,
                }),
                "g710 remap",
            ),
        ];
        for (cmd, name) in calls {
            let message = format!("{}", cmd.run().expect_err("must refuse the write"));
            assert!(message.contains("--yes"), "{name} must mention the flag");
            assert!(message.contains(name), "{name} must name itself");
        }
    }

    #[test]
    fn the_status_read_survives_an_absent_device() {
        // The read contract (acceptance section 3): a missing device or
        // an unsupported platform is an answer, not a failure - `status`
        // stays RC 0. Only transport failures surface as errors.
        for error in [
            gearport_legacy::G710LiveError::DeviceNotFound,
            gearport_legacy::G710LiveError::Unsupported,
        ] {
            let outcome = probe_answer(Err(error), false);
            outcome.expect("the read must succeed when the device is absent");
        }
        let open = probe_answer(
            Err(gearport_legacy::G710LiveError::Open("boom".to_owned())),
            true,
        );
        let message = format!("{}", open.expect_err("an open failure is a failure"));
        assert!(message.contains("boom"), "must carry the cause: {message}");
    }

    #[test]
    fn every_write_refuses_when_the_device_is_absent() {
        // The write contract (wave64 w6 / P2-4): no device means no
        // write, and the exit code must say so. Each write subcommand
        // funnels through this seam, so one decision covers them all.
        for error in [
            gearport_legacy::G710ControlError::DeviceNotFound,
            gearport_legacy::G710ControlError::Unsupported,
        ] {
            let refusal =
                session_answer(Err(error)).expect_err("a refused write must fail the process");
            let message = refusal.to_string();
            assert!(
                message.contains("did not happen"),
                "must name the unlanded write: {message}"
            );
        }
        // A handle that will not open keeps its own context, still failing.
        let open = session_answer(Err(gearport_legacy::G710ControlError::Open(
            "no handle".to_owned(),
        )))
        .expect_err("an unopenable handle is a failure");
        let chain = format!("{open:#}");
        assert!(chain.contains("the live session"), "context: {chain}");
        assert!(chain.contains("no handle"), "cause: {chain}");
    }

    #[test]
    fn a_completed_session_still_reports_successfully() {
        // The happy path keeps its shape: the report prints and the call
        // is Ok, so the exit code stays 0 for a session that ran.
        let report = gearport_legacy::LiveWriteReport {
            device_name: "Logitech G710 Keyboard".to_owned(),
            pre_state: gearport_legacy::G710PreState {
                device_name: "Logitech G710 Keyboard".to_owned(),
                leds: None,
                backlight: None,
                mapping: None,
                game_mode: None,
                notes: Vec::new(),
            },
            steps: Vec::new(),
            rolled_back: false,
            rollback: Vec::new(),
            cache: gearport_legacy::BacklightCache::new(),
            notes: Vec::new(),
        };
        session_answer(Ok(report)).expect("a completed session succeeds");
    }

    #[test]
    fn the_status_json_keeps_machine_readability() {
        let snapshot = G710LiveSnapshot {
            device_name: "Logitech G710 Keyboard".to_owned(),
            leds: decode_leds(&[0x30]).ok(),
            m_keys: Some(MKeyState::from_bits(
                decode_leds(&[0x30]).expect("the fixture nibble decodes"),
            )),
            backlight_report: Some(0x04),
            game_mode: Some(GameModeState::On),
            frames: vec![G710LiveFrame {
                id: 0x06,
                payload: vec![0x30],
            }],
            notes: vec!["feature 5: read-back did not decode".to_owned()],
        };
        let json = status_json(&snapshot);
        assert!(json.starts_with("{\n"));
        assert!(json.ends_with("}\n"));
        assert!(json.contains("Logitech G710 Keyboard"));
        // The nibble 0x03 decodes from the wire byte 0x30 and prints as
        // 0x03, not the raw wire byte.
        assert!(json.contains("0x03"));
        assert!(json.contains("\"id\": 6"));
        assert!(json.contains("read-back did not decode"));
        assert!(json.contains("\"game_mode\": \"on\""));
        // Empty execution stays honest: nulls, not guesses.
        let empty = G710LiveSnapshot {
            device_name: "G710".to_owned(),
            leds: None,
            m_keys: None,
            backlight_report: None,
            game_mode: None,
            frames: Vec::new(),
            notes: Vec::new(),
        };
        let json = status_json(&empty);
        assert!(json.contains("\"m1_m3_m_r_leds\": null"));
        assert!(json.contains("\"game_mode\": null"));
        assert!(json.contains("  \"frames\": ["));
    }

    #[test]
    fn json_escapes_the_payload_vocabulary() {
        let mut text = String::new();
        write_json_string(&mut text, "device", "a\"b\\c\nd");
        assert_eq!(text, "  \"device\": \"a\\\"b\\\\c\\nd\",\n");
    }

    fn fixture_snapshot() -> gearport_legacy::G710LiveSnapshot {
        let leds = decode_leds(&[0x30]).expect("the fixture nibble decodes");
        gearport_legacy::G710LiveSnapshot {
            device_name: "Logitech G710 Keyboard".to_owned(),
            leds: Some(leds),
            m_keys: Some(MKeyState::from_bits(leds)),
            backlight_report: Some(0x04),
            game_mode: Some(GameModeState::On),
            frames: vec![G710LiveFrame {
                id: 0x06,
                payload: vec![0x30],
            }],
            notes: Vec::new(),
        }
    }

    fn fixture_pre_state() -> gearport_legacy::G710PreState {
        gearport_legacy::G710PreState {
            device_name: "Logitech G710 Keyboard".to_owned(),
            leds: Some(vec![0x30]),
            backlight: Some(0x04),
            mapping: None,
            game_mode: Some(GameModeState::On),
            notes: Vec::new(),
        }
    }

    fn verdict_of(
        snapshot: gearport_legacy::G710LiveSnapshot,
        pre_state: gearport_legacy::G710PreState,
    ) -> SelftestVerdict {
        selftest_verdict(Ok(snapshot), Some(Ok(pre_state)))
    }

    #[test]
    fn the_selftest_passes_when_every_reading_lands() {
        let verdict = verdict_of(fixture_snapshot(), fixture_pre_state());
        assert!(verdict.ok(), "a fully answering device must pass");
        let json: serde_json::Value =
            serde_json::from_str(&verdict.render_json()).expect("the verdict is valid JSON");
        assert_eq!(json["kind"], "g710_selftest");
        let checks = json["checks"].as_object().expect("checks object");
        for gate in [
            "device_present",
            "feature_frames_seen",
            "led_nibble_decodes",
            "backlight_report_present",
            "game_mode_state_present",
            "pre_state_backup_read",
        ] {
            assert_eq!(checks[gate], serde_json::Value::Bool(true), "{gate}");
        }
        assert_eq!(json["error"], serde_json::Value::Null);
        assert_eq!(json["ok"], serde_json::Value::Bool(true));
        // The readings travel with the verdict, not just the gates.
        assert_eq!(json["device_name"], "Logitech G710 Keyboard");
        assert_eq!(json["m1_m3_m_r_leds"], "0x03");
        assert_eq!(json["backlight_report"], 4);
        assert_eq!(json["game_mode"], "on");
        assert_eq!(json["frames_read"], 1);
    }

    #[test]
    fn the_selftest_fails_when_a_device_is_absent() {
        // The acceptance contract: an absent device is a printed JSON
        // verdict with every gate false and a reason - never a silent
        // pass, unlike the plain `status` read.
        let verdict = selftest_verdict(Err(gearport_legacy::G710LiveError::DeviceNotFound), None);
        assert!(!verdict.ok(), "an absent device must fail the gate");
        let json: serde_json::Value =
            serde_json::from_str(&verdict.render_json()).expect("the verdict is valid JSON");
        let checks = json["checks"].as_object().expect("checks object");
        for (_, value) in checks {
            assert_eq!(*value, serde_json::Value::Bool(false));
        }
        assert_eq!(json["error"], "no G710+ (046d:c24d) is connected");
        assert_eq!(json["device_name"], serde_json::Value::Null);
        assert_eq!(json["frames_read"], 0);
        assert_eq!(json["ok"], serde_json::Value::Bool(false));
    }

    #[test]
    fn the_selftest_fails_on_an_unsupported_platform() {
        let verdict = selftest_verdict(Err(gearport_legacy::G710LiveError::Unsupported), None);
        assert!(!verdict.ok(), "an unsupported host must fail the gate");
        let json: serde_json::Value =
            serde_json::from_str(&verdict.render_json()).expect("the verdict is valid JSON");
        assert_eq!(
            json["error"],
            "the live G710+ transport is Windows-only for now"
        );
        assert_eq!(json["ok"], serde_json::Value::Bool(false));
    }

    #[test]
    fn a_missing_reading_fails_only_its_own_gate() {
        // The device answered, but the LED frame did not decode: exactly
        // one gate flips, and the verdict still fails overall.
        let mut snapshot = fixture_snapshot();
        snapshot.leds = None;
        snapshot.m_keys = None;
        let verdict = verdict_of(snapshot, fixture_pre_state());
        assert!(!verdict.ok(), "one failed gate fails the verdict");
        let json: serde_json::Value =
            serde_json::from_str(&verdict.render_json()).expect("the verdict is valid JSON");
        let checks = json["checks"].as_object().expect("checks object");
        assert_eq!(checks["led_nibble_decodes"], serde_json::Value::Bool(false));
        assert_eq!(checks["device_present"], serde_json::Value::Bool(true));
        assert_eq!(
            checks["backlight_report_present"],
            serde_json::Value::Bool(true)
        );
        assert_eq!(
            checks["game_mode_state_present"],
            serde_json::Value::Bool(true)
        );
        assert_eq!(
            checks["pre_state_backup_read"],
            serde_json::Value::Bool(true)
        );
    }

    #[test]
    fn empty_frames_fail_the_feature_gate() {
        // The device opened but answered nothing: the snapshot decodes to
        // no frames, and `feature_frames_seen` must catch it even though
        // the other gates happen to agree.
        let snapshot = gearport_legacy::G710LiveSnapshot {
            frames: Vec::new(),
            ..fixture_snapshot()
        };
        let verdict = verdict_of(snapshot, fixture_pre_state());
        let json: serde_json::Value =
            serde_json::from_str(&verdict.render_json()).expect("the verdict is valid JSON");
        assert_eq!(
            json["checks"]["feature_frames_seen"],
            serde_json::Value::Bool(false)
        );
        assert!(!verdict.ok());
    }

    #[test]
    fn a_failed_backup_leg_fails_the_verdict() {
        // The probe answered everything, but the pre-state read failed:
        // the rollback source is gone, so the selftest must not pass.
        let verdict = selftest_verdict(
            Ok(fixture_snapshot()),
            Some(Err(gearport_legacy::G710ControlError::Open(
                "handle busy".to_owned(),
            ))),
        );
        assert!(!verdict.ok(), "a failed backup leg fails the gate");
        let json: serde_json::Value =
            serde_json::from_str(&verdict.render_json()).expect("the verdict is valid JSON");
        assert_eq!(
            json["checks"]["pre_state_backup_read"],
            serde_json::Value::Bool(false)
        );
        // The failure reason reaches the notes, so the operator sees why.
        let notes = json["notes"].as_array().expect("notes array");
        assert!(
            notes
                .iter()
                .any(|note| note.as_str().is_some_and(|n| n.contains("handle busy"))),
            "the backup failure must surface in notes: {notes:?}"
        );
        assert_eq!(json["ok"], serde_json::Value::Bool(false));
    }

    #[test]
    fn the_selftest_subcommand_takes_no_flags() {
        // `selftest` is read-only by construction: it parses bare, and
        // write-confirmation flags are refused just like the other reads.
        G710Cmd::augment_subcommands(clap::Command::new("g710"))
            .try_get_matches_from(["g710", "selftest"])
            .expect("bare selftest parses");
        for argv in [["g710", "selftest", "--yes"], ["g710", "selftest", "extra"]] {
            G710Cmd::augment_subcommands(clap::Command::new("g710"))
                .try_get_matches_from(argv)
                .expect_err("selftest must refuse flags and arguments");
        }
    }
}
