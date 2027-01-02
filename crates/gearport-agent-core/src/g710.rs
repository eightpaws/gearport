//! G710+ request handlers executed inside the agent process.
//!
//! The G710+ answers no HID++ request: its configuration lives in vendor
//! reports on its second USB interface (`docs/specs/g710-protocol.md`).
//! [`execute`] is the single entry the agent's IPC server calls, and it is
//! the only code path here that touches the keyboard: it wraps the
//! `gearport-legacy` control/live channels, which own the device handle,
//! and it answers every request with a versioned JSON report (`kind` +
//! `schema_version` + the step's payload).
//!
//! The confirmation gate is the first decision of every write: a mutating
//! request whose `confirm` is `false` is refused before a device handle
//! opens, so a GUI can never drive the keyboard without an explicit
//! confirmation. Reads (`Status`, `Backup`) need no confirmation and never
//! latch a byte.
//!
//! The brightness authority is process-wide: feature 8's GET answers the
//! firmware default, so `BRIGHTNESS_AUTHORITY` keeps the last brightness
//! a session proved it set, and it survives from request to request. The
//! Status report carries that value as `backlight_cached` beside the raw
//! `backlight` GET answer. The authority lives in memory only - an agent
//! restart forgets it (no state file is written), and a Status taken after
//! a restart reports no cached brightness until a new set lands.

use std::sync::{Mutex, MutexGuard, PoisonError};

use gearport_ipc::{G710CommandError, G710Request, G710Response};
use gearport_legacy::{
    self, BacklightCache, G710ControlError, G710LiveError, G710LiveSnapshot, G710PreState,
    GameModeState, LiveStep, LiveWriteReport, StepVerdict, WriteIntent,
};
use serde_json::{Map, Value, json};

/// The version of the JSON reports this module emits. Version 2 added the
/// additive `backlight_cached` field to the Status report; a reader that
/// names only the fields it knows is unaffected by either shape.
const G710_JSON_SCHEMA_VERSION: u32 = 2;

/// The `kind` of each report this module builds. Unit variants, not string
/// constants: every report names itself, so a client tells reports apart
/// without parsing.
mod kind {
    /// A read-only live status.
    pub const STATUS: &str = "gearport-g710-status";
    /// A read-only pre-state backup.
    pub const BACKUP: &str = "gearport-g710-backup";
    /// A feature 6 LEDs write.
    pub const LEDS: &str = "gearport-g710-leds";
    /// A feature 8 backlight write.
    pub const BACKLIGHT: &str = "gearport-g710-backlight";
    /// A `0x0305` game-mode write.
    pub const GAME_MODE: &str = "gearport-g710-game-mode";
    /// A profile-layer LED write.
    pub const PROFILE: &str = "gearport-g710-profile";
    /// A feature 9 G-key remap write.
    pub const REMAP: &str = "gearport-g710-remap";
}

/// The process-wide brightness authority: feature 8's GET answers the
/// firmware default, so the last brightness a session proved it set is
/// remembered here and survives from request to request. Memory-only by
/// design - an agent restart clears it, and no state file is written
/// because no configuration location owns device runtime state.
struct BrightnessAuthority {
    cache: Mutex<BacklightCache>,
}

impl BrightnessAuthority {
    /// An authority with no brightness observed yet.
    const fn new() -> Self {
        Self {
            cache: Mutex::new(BacklightCache::new()),
        }
    }

    fn lock(&self) -> MutexGuard<'_, BacklightCache> {
        // A panic elsewhere must not brick the authority: the cache is
        // plain data, so poison recovery keeps the last known value.
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Fold one finished session's cache into the authority: a session
    /// that observed a set is authoritative and replaces the memory; a
    /// session that never touched feature 8 leaves it exactly as it was.
    fn note_session(&self, session: BacklightCache) {
        if session.set_seen() {
            *self.lock() = session;
        }
    }

    /// The authority's current view, for a Status report.
    fn snapshot(&self) -> BacklightCache {
        *self.lock()
    }
}

/// The one authority this agent process serves every G710+ request from.
static BRIGHTNESS_AUTHORITY: BrightnessAuthority = BrightnessAuthority::new();

/// Run one G710+ request. Blocking hardware work; callers on an async
/// runtime run it on a blocking thread (the agent server does).
#[must_use]
pub fn execute(request: G710Request) -> G710Response {
    match request {
        G710Request::Status => match gearport_legacy::probe_g710_live() {
            Ok(snapshot) => success(&status_report(&snapshot, BRIGHTNESS_AUTHORITY.snapshot())),
            Err(G710LiveError::Unsupported) => refusal(G710CommandError::Unsupported),
            Err(e) => refusal(G710CommandError::Device {
                message: e.to_string(),
            }),
        },
        G710Request::Backup => match gearport_legacy::backup_live() {
            Ok(pre_state) => success(&backup_report(&pre_state)),
            Err(e) => refusal(control_error(e)),
        },
        G710Request::Leds { bits, confirm } => {
            write_gate(confirm, kind::LEDS, move || leds_intent(bits))
        }
        G710Request::Backlight {
            brightness,
            confirm,
        } => write_gate(confirm, kind::BACKLIGHT, move || {
            Ok(WriteIntent::Backlight(brightness))
        }),
        G710Request::GameMode { on, confirm } => write_gate(confirm, kind::GAME_MODE, move || {
            Ok(WriteIntent::GameMode(if on {
                GameModeState::On
            } else {
                GameModeState::Off
            }))
        }),
        G710Request::Profile { layer, confirm } => write_gate(confirm, kind::PROFILE, move || {
            gearport_legacy::profile_intent(layer).map_err(control_error)
        }),
        G710Request::Remap { usages, confirm } => write_gate(confirm, kind::REMAP, move || {
            gearport_legacy::remap_table_from_usages(&usages)
                .map(WriteIntent::Remap)
                .map_err(|e| encoding(e.to_string()))
        }),
    }
}

/// The confirmation gate of one write: a request without its confirmation
/// is refused before the device opens. The closure builds the intent once
/// the gate is passed; the live session runs after it.
fn write_gate<F>(confirm: bool, kind: &'static str, build: F) -> G710Response
where
    F: FnOnce() -> Result<WriteIntent, G710CommandError>,
{
    if !confirm {
        return refusal(G710CommandError::ConfirmationRequired);
    }
    match build() {
        Ok(intent) => write_response(&[intent], kind),
        Err(error) => refusal(error),
    }
}

/// Run one live write session and render its report: `kind` names the
/// operation, the pre-state the session backed up, every step's verdict,
/// and the brightness cache the session ended with. A session that proved
/// a brightness set folds its cache into the process-wide authority, so
/// the next Status carries it even though feature 8's GET only ever
/// answers the firmware default.
fn write_response(intents: &[WriteIntent], kind: &'static str) -> G710Response {
    match gearport_legacy::apply_live(intents) {
        Ok(report) => {
            BRIGHTNESS_AUTHORITY.note_session(report.cache);
            success(&write_report(&report, kind))
        }
        Err(e) => refusal(control_error(e)),
    }
}

/// The feature 6 LEDs intent: the nibble request carries, decoded through
/// the crate decoder so the wire byte is the documented `leds << 4`
/// (`g710-hidpp10-ids.md`, row 4). A nibble above `0x0f` exceeds the M1-M3
/// /M-R bits and never latches, so it is refused before the device opens.
fn leds_intent(bits: u8) -> Result<WriteIntent, G710CommandError> {
    if bits > 0x0f {
        return Err(encoding(format!(
            "{bits:#04x} is above the M1-M3/M-R nibble"
        )));
    }
    gearport_legacy::decode_leds(&[bits << 4])
        .map(WriteIntent::Leds)
        .map_err(|e| encoding(e.to_string()))
}

fn success(report: &Value) -> G710Response {
    G710Response {
        ok: true,
        json: report.to_string(),
        error: None,
    }
}

fn refusal(error: G710CommandError) -> G710Response {
    G710Response {
        ok: false,
        json: String::new(),
        error: Some(error),
    }
}

fn encoding(message: String) -> G710CommandError {
    G710CommandError::Encoding { message }
}

fn control_error(error: G710ControlError) -> G710CommandError {
    match error {
        G710ControlError::Unsupported => G710CommandError::Unsupported,
        G710ControlError::Plan(e) => encoding(e.to_string()),
        G710ControlError::Layer { layer } => {
            encoding(format!("profile layer {layer} is outside M1..M3"))
        }
        // `DeviceNotFound`/`Open(_)` travel as the device refusal; the legacy
        // error is `non_exhaustive`, so a future variant lands here too.
        _ => G710CommandError::Device {
            message: error.to_string(),
        },
    }
}

/// The pre-state fields every pre-state-carrying report shares: the raw
/// feature payloads as the GETs answered them, plus the notes.
fn pre_state_fields(pre: &G710PreState) -> Map<String, Value> {
    let mut fields = Map::new();
    fields.insert("device_name".into(), json!(pre.device_name));
    fields.insert("leds".into(), json!(pre.leds.as_deref().map(hex)));
    fields.insert(
        "backlight".into(),
        json!(pre.backlight.map(|b| format!("{b:#04x}"))),
    );
    fields.insert("mapping".into(), json!(pre.mapping.as_deref().map(hex)));
    fields.insert(
        "game_mode".into(),
        json!(pre.game_mode.map(game_mode_label)),
    );
    fields.insert("notes".into(), json!(pre.notes));
    fields
}

fn status_report(snapshot: &G710LiveSnapshot, authority: BacklightCache) -> Value {
    let mut fields = pre_state_fields(&G710PreState {
        device_name: snapshot.device_name.clone(),
        // The snapshot's nibble is the decoded LED byte; the report shows
        // the wire byte the feature 6 GET answers.
        leds: snapshot.leds.map(|leds| vec![leds.bits() << 4]),
        backlight: snapshot.backlight_report,
        mapping: None,
        game_mode: snapshot.game_mode,
        notes: snapshot.notes.clone(),
    });
    // Feature 8's GET answers the firmware default, never the installed
    // setting, so the status carries the authority's last proved brightness
    // beside it under its own name: a client reads `backlight` as the raw
    // GET answer and `backlight_cached` as what this agent process last set.
    // Null until a session has proved a set; the field is additive, so a
    // reader that names only the fields it knows is unaffected.
    fields.insert(
        "backlight_cached".into(),
        json!(
            authority
                .set_seen()
                .then(|| format!("{:#04x}", authority.brightness()))
        ),
    );
    // The status carries the decoded live readings on top of the pre-state
    // fields: the lit-bit count and every raw frame the probe read.
    fields.insert(
        "m_keys_lit".into(),
        json!(snapshot.m_keys.map(gearport_legacy::MKeyState::lit_count)),
    );
    fields.insert(
        "frames".into(),
        json!(
            snapshot
                .frames
                .iter()
                .map(|frame| {
                    json!({
                        "id": frame.id,
                        "payload": hex(&frame.payload),
                    })
                })
                .collect::<Vec<_>>()
        ),
    );
    versioned(kind::STATUS, fields)
}

fn backup_report(pre: &G710PreState) -> Value {
    versioned(kind::BACKUP, pre_state_fields(pre))
}

fn write_report(report: &LiveWriteReport, kind: &'static str) -> Value {
    let mut fields = Map::new();
    // The session's pre-state backup rides nested, not flat: the write
    // report is about the steps, and the backup is the restore copy.
    fields.insert(
        "pre_state".into(),
        json!(pre_state_fields(&report.pre_state)),
    );
    fields.insert(
        "steps".into(),
        json!(report.steps.iter().map(step_report).collect::<Vec<_>>()),
    );
    fields.insert("rolled_back".into(), json!(report.rolled_back));
    fields.insert(
        "rollback".into(),
        json!(report.rollback.iter().map(step_report).collect::<Vec<_>>()),
    );
    fields.insert(
        "cache".into(),
        json!({
            "brightness": format!("{:#04x}", report.cache.brightness()),
            "set_seen": report.cache.set_seen(),
        }),
    );
    versioned(kind, fields)
}

fn step_report(step: &LiveStep) -> Value {
    json!({
        "id": step.id,
        "payload": hex(&step.payload),
        "verdict": verdict_label(step.verdict),
        "readback": hex(&step.readback),
    })
}

fn verdict_label(verdict: StepVerdict) -> &'static str {
    match verdict {
        StepVerdict::Verified => "verified",
        StepVerdict::NotTrusted => "not_trusted",
        StepVerdict::Failed => "failed",
    }
}

fn game_mode_label(state: GameModeState) -> &'static str {
    match state {
        GameModeState::Off => "off",
        GameModeState::On => "on",
    }
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// `kind` + `schema_version` in front of the step's fields: every report
/// this module emits names itself and the schema it was written against.
fn versioned(kind: &str, fields: Map<String, Value>) -> Value {
    let mut report = Map::new();
    report.insert("kind".into(), json!(kind));
    report.insert("schema_version".into(), json!(G710_JSON_SCHEMA_VERSION));
    report.extend(fields);
    Value::Object(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every write refuses a missing confirmation before any hardware
    /// opens: the gate is the first decision of the handler.
    #[test]
    fn unconfirmed_writes_are_refused_before_the_device_opens() {
        for request in [
            G710Request::Leds {
                bits: 0x02,
                confirm: false,
            },
            G710Request::Backlight {
                brightness: 0x10,
                confirm: false,
            },
            G710Request::GameMode {
                on: true,
                confirm: false,
            },
            G710Request::Profile {
                layer: 1,
                confirm: false,
            },
            G710Request::Remap {
                usages: vec![0x003a],
                confirm: false,
            },
        ] {
            let reply = execute(request);
            assert!(!reply.ok, "{reply:?}");
            assert_eq!(reply.error, Some(G710CommandError::ConfirmationRequired));
            assert!(reply.json.is_empty());
        }
    }

    /// The reads carry no gate: they answer whatever the host permits, and
    /// a host without a G710+ answers the refusal, never a panic.
    #[test]
    fn reads_answer_or_refuse_the_host_they_find() {
        for request in [G710Request::Status, G710Request::Backup] {
            let reply = execute(request);
            if reply.ok {
                let value: Value = serde_json::from_str(&reply.json).expect("read json parses");
                assert_eq!(value["schema_version"], G710_JSON_SCHEMA_VERSION);
                assert!(value["kind"].is_string());
            } else {
                assert!(reply.error.is_some(), "{reply:?}");
            }
        }
    }

    /// A nibble above the M1-M3/M-R bits never latches; the handler
    /// refuses it before the device opens.
    #[test]
    fn leds_above_the_nibble_are_refused_before_the_device_opens() {
        let reply = execute(G710Request::Leds {
            bits: 0x10,
            confirm: true,
        });
        assert!(!reply.ok, "{reply:?}");
        assert!(matches!(
            reply.error,
            Some(G710CommandError::Encoding { .. })
        ));
    }

    /// The status report is versioned and carries every reading the
    /// probe decoded, from a fixture snapshot built like the live
    /// transport's: feature 6, feature 8 and a `0x0305` frame.
    #[test]
    fn the_status_report_is_versioned_and_carries_every_reading() {
        let leds = gearport_legacy::decode_leds(&[0x30]).expect("feature 6 decodes");
        let snapshot = G710LiveSnapshot {
            device_name: "G710+".into(),
            leds: Some(leds),
            m_keys: Some(gearport_legacy::MKeyState::from_bits(leds)),
            backlight_report: Some(0x08),
            game_mode: Some(GameModeState::Off),
            frames: vec![gearport_legacy::G710LiveFrame {
                id: 6,
                payload: vec![0x30],
            }],
            notes: vec!["feature 9: not read".into()],
        };
        let report = status_report(&snapshot, BacklightCache::new());
        assert_eq!(report["kind"], kind::STATUS);
        assert_eq!(report["schema_version"], G710_JSON_SCHEMA_VERSION);
        assert_eq!(report["device_name"], "G710+");
        // The feature 6 wire byte is the nibble shifted up.
        assert_eq!(report["leds"], "30");
        assert_eq!(report["m_keys_lit"], 2);
        assert_eq!(report["backlight"], "0x08");
        // Nothing has proved a set yet: the cached field is null while the
        // raw GET answer stands on its own.
        assert!(report["backlight_cached"].is_null());
        assert_eq!(report["game_mode"], "off");
        assert_eq!(report["frames"][0]["id"], 6);
        assert_eq!(report["frames"][0]["payload"], "30");
        assert_eq!(report["notes"][0], "feature 9: not read");
    }

    /// The feature 6 wire byte is the nibble shifted up by four: the
    /// status report must show the high-nibble byte the device answers,
    /// so a lit `0x08` latches as `"80"`, and every bit of the nibble
    /// rides up into its own high-nibble position rather than being
    /// relaid or dropped.
    #[test]
    fn the_status_report_pins_the_leds_wire_nibble_shift() {
        for (nibble, expected) in [
            (0x08u8, "80"),
            (0x02, "20"),
            (0x05, "50"),
            (0x0f, "f0"),
            (0x00, "00"),
        ] {
            let leds = gearport_legacy::decode_leds(&[nibble << 4]).expect("feature 6 decodes");
            assert_eq!(leds.bits(), nibble, "the nibble decodes unchanged");
            let snapshot = G710LiveSnapshot {
                device_name: "G710+".into(),
                leds: Some(leds),
                m_keys: Some(gearport_legacy::MKeyState::from_bits(leds)),
                backlight_report: None,
                game_mode: None,
                frames: vec![],
                notes: vec![],
            };
            assert_eq!(
                status_report(&snapshot, BacklightCache::new())["leds"],
                expected,
                "the wire byte for nibble {nibble:#04x} is the high nibble"
            );
        }
    }

    /// The write report is versioned and carries the session's pre-state,
    /// every step's verdict, and the brightness cache it ended with.
    #[test]
    fn the_write_report_is_versioned_and_carries_every_step() {
        let report = LiveWriteReport {
            device_name: "G710+".into(),
            pre_state: G710PreState {
                device_name: "G710+".into(),
                leds: Some(vec![0x30]),
                backlight: Some(0x08),
                mapping: Some(vec![0x3a, 0x00]),
                game_mode: Some(GameModeState::Off),
                notes: vec![],
            },
            steps: vec![LiveStep {
                id: 6,
                payload: vec![0x20],
                verdict: StepVerdict::Verified,
                readback: vec![0x20],
            }],
            rolled_back: false,
            rollback: vec![],
            cache: gearport_legacy::BacklightCache::new(),
            notes: vec![],
        };
        let value = write_report(&report, kind::LEDS);
        assert_eq!(value["kind"], kind::LEDS);
        assert_eq!(value["schema_version"], G710_JSON_SCHEMA_VERSION);
        assert_eq!(value["steps"][0]["id"], 6);
        assert_eq!(value["steps"][0]["payload"], "20");
        assert_eq!(value["steps"][0]["verdict"], "verified");
        assert_eq!(value["steps"][0]["readback"], "20");
        assert_eq!(value["pre_state"]["game_mode"], "off");
    }

    /// The intents each request family builds plan through the crate's own
    /// encoder and round-trip through the decoder the device replies go
    /// through: same bytes in, same record out.
    #[test]
    fn the_request_intents_round_trip_through_the_write_plan() {
        use gearport_legacy::{WritePlan, encode_game_mode};

        // Feature 6: the nibble request becomes the `leds << 4` wire byte.
        let leds = leds_intent(0x02).expect("nibble fits");
        let plan = WritePlan::new(&[leds]).expect("feature 6 plan");
        assert_eq!(plan.steps()[0].id(), 0x06);
        assert_eq!(plan.steps()[0].payload(), &[0x20]);

        // Feature 8: the brightness byte crosses as-is.
        let backlight = WriteIntent::Backlight(0x07);
        let plan = WritePlan::new(&[backlight]).expect("feature 8 plan");
        assert_eq!(plan.steps()[0].id(), 0x08);
        assert_eq!(plan.steps()[0].payload(), &[0x07]);

        // Feature 9: the documented G1..G6 table.
        let usages = (0x003a..=0x003f).collect::<Vec<u16>>();
        let remap = gearport_legacy::remap_table_from_usages(&usages).expect("six keys");
        let plan = WritePlan::new(&[WriteIntent::Remap(remap)]).expect("feature 9 plan");
        assert_eq!(plan.steps()[0].id(), 0x09);
        assert_eq!(plan.steps()[0].payload().len(), 12);

        // The game-mode frame is self-framing: `0x05` is its first byte.
        let frame = encode_game_mode(GameModeState::On);
        assert_eq!(frame[0], gearport_legacy::REPORT_ID_GAME_MODE);
    }

    /// Over-capacity remaps are refused by the encoder before any frame
    /// goes out: seven usages never reach the device.
    #[test]
    fn over_capacity_remaps_are_refused_by_the_encoder() {
        use gearport_legacy::{WriteError, WritePlan};

        let usages = (0..7).collect::<Vec<u16>>();
        let table = gearport_legacy::remap_table_from_usages(&usages).expect("built");
        let plan = WritePlan::new(&[WriteIntent::Remap(table)]);
        // `WritePlan::new` is the gate: an over-capacity table answers a
        // typed `WriteError`, it never reaches the device.
        assert!(matches!(plan, Err(WriteError::Encode(_))));
    }

    /// A profile layer outside M1..M3 is refused before the device opens.
    #[test]
    fn profile_layers_outside_m1_m3_are_refused() {
        let reply = execute(G710Request::Profile {
            layer: 4,
            confirm: true,
        });
        assert!(!reply.ok, "{reply:?}");
        assert!(matches!(
            reply.error,
            Some(G710CommandError::Encoding { .. })
        ));
    }

    /// The authority starts empty and only a session that proved a set
    /// fills it: write Backlight, then the next Status built from the
    /// authority carries that brightness beside the raw GET answer.
    #[test]
    fn a_proved_set_survives_into_the_next_status() {
        let authority = BrightnessAuthority::new();
        assert!(!authority.snapshot().set_seen());

        // What one finished Backlight session ends with: a recorded set.
        let mut session = BacklightCache::new();
        session.record_set(0x06);
        authority.note_session(session);

        // The next request's Status: feature 8's GET still answers the
        // firmware default, but the authority's memory rides alongside.
        let leds = gearport_legacy::decode_leds(&[0x30]).expect("feature 6 decodes");
        let snapshot = G710LiveSnapshot {
            device_name: "G710+".into(),
            leds: Some(leds),
            m_keys: Some(gearport_legacy::MKeyState::from_bits(leds)),
            backlight_report: Some(0x00),
            game_mode: None,
            frames: vec![],
            notes: vec![],
        };
        let report = status_report(&snapshot, authority.snapshot());
        assert_eq!(
            report["backlight"], "0x00",
            "the raw GET answer is untouched"
        );
        assert_eq!(report["backlight_cached"], "0x06");
    }

    /// A session that never touched feature 8 ends with an empty cache,
    /// and an empty cache never resets the authority: the last proved
    /// brightness survives requests that did not write backlight.
    #[test]
    fn an_empty_session_cache_never_resets_the_authority() {
        let authority = BrightnessAuthority::new();

        // Before any set: the authority holds nothing, and folding an
        // empty session cache creates no memory.
        authority.note_session(BacklightCache::new());
        assert!(!authority.snapshot().set_seen());

        let mut session = BacklightCache::new();
        session.record_set(0x03);
        authority.note_session(session);

        // A later request that only switched profile layers (LEDs write,
        // no feature 8) must leave the memory intact.
        authority.note_session(BacklightCache::new());
        let snapshot = authority.snapshot();
        assert!(snapshot.set_seen());
        assert_eq!(snapshot.brightness(), 0x03);
    }
}
