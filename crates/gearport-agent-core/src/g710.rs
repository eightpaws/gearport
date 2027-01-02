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
//! `backlight` GET answer. The authority persists the last proved
//! brightness to a small state file under the config directory and seeds
//! itself from it on the first request, so a restart resumes the memory;
//! a missing, unreadable, or corrupt file is a cold start, never an error.
//!
//! The rollback memory is process-wide too: every completed write session
//! records the pre-state it backed up in [`PRE_STATE_MEMORY`], and
//! `Rollback` rewrites the fields that record carried through the same
//! live-session path (verification and in-session rollback included). A
//! field the record does not carry - or that the encoder refuses - is
//! skipped with an honest note instead of failing the whole rollback, and
//! a restart clears the record: `Rollback` then refuses with
//! `NoSavedState` rather than guessing. The rollback session deliberately
//! does not record its own backup, so rolling back twice walks nowhere.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};

use gearport_ipc::{G710CommandError, G710Request, G710Response};
use gearport_legacy::{
    self, BacklightCache, G710ControlError, G710LiveError, G710LiveSnapshot, G710PreState,
    GameModeState, LiveStep, LiveWriteReport, StepVerdict, WriteIntent, WritePlan,
};
use serde_json::{Map, Value, json};
use tracing::warn;

/// The version of the JSON reports this module emits. Version 2 added the
/// additive `backlight_cached` field to the Status report; version 3 added
/// the Rollback report kind. A reader that names only the fields it knows
/// is unaffected by any of these shapes.
const G710_JSON_SCHEMA_VERSION: u32 = 3;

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
    /// A rollback of the last recorded pre-state.
    pub const ROLLBACK: &str = "gearport-g710-rollback";
}

/// The file name of the backlight state under the config directory: one
/// small JSON document carrying the last proved brightness across agent
/// restarts.
const STATE_FILE: &str = "g710-backlight.json";

/// The on-disk carrier of the brightness memory. Every failure here is
/// non-fatal: a missing, unreadable, or corrupt file is a cold start, and
/// a failed write costs only the next restart's resume - the running
/// agent keeps its memory either way.
struct BacklightStore {
    path: PathBuf,
}

impl BacklightStore {
    fn at(path: PathBuf) -> Self {
        Self { path }
    }

    /// The cache the file proves, or `None` when there is nothing to
    /// resume from: no file, unreadable bytes, or a document that does
    /// not carry a brightness byte.
    fn load(&self) -> Option<BacklightCache> {
        let text = std::fs::read_to_string(&self.path).ok()?;
        let parsed: Value = match serde_json::from_str(&text) {
            Ok(value) => value,
            Err(e) => {
                warn!(
                    error = %e,
                    path = %self.path.display(),
                    "G710 backlight state is corrupt - starting cold"
                );
                return None;
            }
        };
        let byte = u8::try_from(parsed.get("brightness")?.as_u64()?).ok()?;
        let mut cache = BacklightCache::new();
        cache.record_set(byte);
        Some(cache)
    }

    /// Record `brightness` for the next process. The document lands
    /// through a staging file beside the final one and a single rename,
    /// so a reader never observes a half-written document: an interrupted
    /// save leaves either the previous document or the new one intact,
    /// never a torn mix. Failures are logged, never raised - the running
    /// agent keeps its memory either way.
    fn save(&self, brightness: u8) {
        let body = json!({ "brightness": brightness }).to_string();
        if let Some(parent) = self.path.parent()
            && let Err(e) = std::fs::create_dir_all(parent)
        {
            warn!(
                error = %e,
                path = %parent.display(),
                "could not create the directory for the G710 backlight state"
            );
            return;
        }
        let staging = self.staging_path();
        if let Err(e) = std::fs::write(&staging, &body) {
            warn!(
                error = %e,
                path = %staging.display(),
                "could not write the staged G710 backlight state"
            );
            return;
        }
        if let Err(e) = std::fs::rename(&staging, &self.path) {
            warn!(
                error = %e,
                path = %self.path.display(),
                "could not move the staged G710 backlight state into place"
            );
            let _ = std::fs::remove_file(&staging);
        }
    }

    /// A unique staging name beside the final document: the process id
    /// separates concurrent agents, the counter separates concurrent
    /// savers inside one process, so no two writers ever share a staging
    /// file.
    fn staging_path(&self) -> PathBuf {
        static STAGED: AtomicU32 = AtomicU32::new(0);
        let seq = STAGED.fetch_add(1, Ordering::Relaxed);
        let stem = self.path.file_stem().map_or_else(
            || "g710-backlight".to_owned(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        let mut staged = self.path.clone();
        staged.set_file_name(format!("{stem}.{}.{}.tmp", std::process::id(), seq));
        staged
    }
}

/// The process-wide brightness authority: feature 8's GET answers the
/// firmware default, so the last brightness a session proved it set is
/// remembered here. The memory survives from request to request in
/// process memory and, through the [`BacklightStore`] state file, across
/// agent restarts: every proved set is written to disk, and the first
/// request of the next process seeds from it.
struct BrightnessAuthority {
    cache: Mutex<BacklightCache>,
    /// Where proved brightness persists; `None` when no config directory
    /// resolves, leaving the authority memory-only for this process.
    store: Option<BacklightStore>,
}

impl BrightnessAuthority {
    /// An authority with no brightness observed yet and no state file:
    /// memory-only.
    const fn new() -> Self {
        Self {
            cache: Mutex::new(BacklightCache::new()),
            store: None,
        }
    }

    /// The production authority: the state file under the config
    /// directory backs it, seeded now so the first request already
    /// carries the last proved brightness. Without a resolvable config
    /// directory it degrades to [`Self::new`].
    fn process_wide() -> Self {
        match gearport_core::paths::config_dir() {
            Ok(dir) => Self::with_store(BacklightStore::at(dir.join(STATE_FILE))),
            Err(e) => {
                warn!(
                    error = %e,
                    "no config directory - the G710 backlight memory stays process-local"
                );
                Self::new()
            }
        }
    }

    /// An authority backed by the state file at `store`, seeded from
    /// whatever that file proves today.
    fn with_store(store: BacklightStore) -> Self {
        let cache = store.load().unwrap_or_default();
        Self {
            cache: Mutex::new(cache),
            store: Some(store),
        }
    }

    fn lock(&self) -> MutexGuard<'_, BacklightCache> {
        // A panic elsewhere must not brick the authority: the cache is
        // plain data, so poison recovery keeps the last known value.
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Fold one finished session's cache into the authority: a session
    /// that observed a set is authoritative and replaces the memory, and
    /// the replacement is recorded for the next process; a session that
    /// never touched feature 8 leaves the memory exactly as it was.
    fn note_session(&self, session: BacklightCache) {
        if session.set_seen() {
            let brightness = session.brightness();
            *self.lock() = session;
            if let Some(store) = &self.store {
                store.save(brightness);
            }
        }
    }

    /// The authority's current view, for a Status report.
    fn snapshot(&self) -> BacklightCache {
        *self.lock()
    }
}

/// The one authority this agent process serves every G710+ request from.
/// Built on first use, so the state-file seed lands lazily with the first
/// request rather than at process start.
static BRIGHTNESS_AUTHORITY: LazyLock<BrightnessAuthority> =
    LazyLock::new(BrightnessAuthority::process_wide);

/// The process-wide record of the pre-state the last completed write
/// session backed up: what [`G710Request::Rollback`] restores. Memory-only
/// by design - a restart clears it, and a rollback then refuses with
/// [`G710CommandError::NoSavedState`] rather than guessing at a keyboard
/// this process has never seen.
static PRE_STATE_MEMORY: LazyLock<Mutex<Option<G710PreState>>> =
    LazyLock::new(|| Mutex::new(None));

/// Record the pre-state a completed write session backed up, replacing
/// whatever an earlier session recorded.
fn record_pre_state(pre: &G710PreState) {
    // A panic elsewhere must not brick the memory: the record is plain
    // data, so poison recovery keeps the last recorded value.
    let mut memory = PRE_STATE_MEMORY.lock().unwrap_or_else(PoisonError::into_inner);
    *memory = Some(pre.clone());
}

/// The recorded pre-state, if the last completed write session left one.
fn load_pre_state() -> Option<G710PreState> {
    PRE_STATE_MEMORY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone()
}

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
            gearport_legacy::validated_remap_table(&usages)
                .map(WriteIntent::Remap)
                .map_err(|e| encoding(e.to_string()))
        }),
        G710Request::Rollback { confirm } => {
            if !confirm {
                return refusal(G710CommandError::ConfirmationRequired);
            }
            rollback_response(load_pre_state().as_ref())
        }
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
/// answers the firmware default. The session's pre-state backup becomes
/// the rollback record: a later `Rollback` restores what this session
/// found before its first frame went out.
fn write_response(intents: &[WriteIntent], kind: &'static str) -> G710Response {
    match gearport_legacy::apply_live(intents) {
        Ok(report) => {
            BRIGHTNESS_AUTHORITY.note_session(report.cache);
            record_pre_state(&report.pre_state);
            success(&write_report(&report, kind))
        }
        Err(e) => refusal(control_error(e)),
    }
}

/// Serve one confirmed [`G710Request::Rollback`]: rewrite the fields the
/// recorded pre-state carried through one live session, note every field
/// that could not be restored, and refuse with
/// [`G710CommandError::NoSavedState`] when the process recorded nothing.
/// The rollback session deliberately does not record its own backup - the
/// record must keep pointing at the state before the last write, so a
/// second rollback walks nowhere.
fn rollback_response(saved: Option<&G710PreState>) -> G710Response {
    let Some(pre) = saved else {
        return refusal(G710CommandError::NoSavedState);
    };
    let (intents, skipped) = restore_intents(pre);
    if intents.is_empty() {
        // The record carried nothing restorable: report the gaps honestly
        // instead of opening the device for an empty plan.
        return success(&nothing_to_restore_report(pre, &skipped));
    }
    match gearport_legacy::apply_live(&intents) {
        Ok(report) => {
            BRIGHTNESS_AUTHORITY.note_session(report.cache);
            success(&rollback_report(&report, &skipped))
        }
        Err(e) => refusal(control_error(e)),
    }
}

/// The write intents that re-encode the restorable fields of one saved
/// pre-state, plus an honest note for every field the record did not
/// carry or the encoders refuse. Every byte layout comes from the
/// crate's own decoders and encoder gate - this module re-derives no
/// wire format, and a field that cannot be restored is skipped, never
/// guessed: the rollback reports the gap instead of failing whole.
fn restore_intents(pre: &G710PreState) -> (Vec<WriteIntent>, Vec<String>) {
    let mut intents = Vec::new();
    let mut skipped = Vec::new();

    // Feature 6: the LED nibble, decoded from the saved wire payload.
    match pre.leds.as_deref() {
        None => skipped.push("feature 6 (LEDs): no saved value".to_string()),
        Some(payload) => match gearport_legacy::decode_leds(payload) {
            Ok(bits) => intents.push(WriteIntent::Leds(bits)),
            Err(e) => skipped.push(format!(
                "feature 6 (LEDs): the saved payload does not decode ({e})"
            )),
        },
    }

    // Feature 8: the backlight byte crosses as the record carries it.
    // The GET answers the firmware default, so this restores what the
    // backup read, not a proof of the installed setting.
    match pre.backlight {
        None => skipped.push("feature 8 (backlight): no saved value".to_string()),
        Some(byte) => intents.push(WriteIntent::Backlight(byte)),
    }

    // Feature 9: the mirror-disable sequence when the record carried it,
    // otherwise the decoded table - validated through the crate's own
    // encoder gate, so an over-capacity table is skipped, not sent.
    match pre.mapping.as_deref() {
        None => skipped.push("feature 9 (mapping): no saved value".to_string()),
        Some(payload) if gearport_legacy::is_mirror_disabled(payload) => {
            intents.push(WriteIntent::DisableMirror);
        }
        Some(payload) => match gearport_legacy::decode_gkey_mapping(payload) {
            Ok(table) => {
                let intent = WriteIntent::Remap(table);
                match WritePlan::new(std::slice::from_ref(&intent)) {
                    Ok(_) => intents.push(intent),
                    Err(e) => skipped.push(format!(
                        "feature 9 (mapping): the encoder refuses the saved table ({e})"
                    )),
                }
            }
            Err(e) => skipped.push(format!(
                "feature 9 (mapping): the saved payload does not decode ({e})"
            )),
        },
    }

    // The game-mode frame: the decoded state crosses as-is.
    match pre.game_mode {
        None => skipped.push("game mode: no saved value".to_string()),
        Some(state) => intents.push(WriteIntent::GameMode(state)),
    }

    (intents, skipped)
}

/// The report of a rollback session: the session's own fields under the
/// Rollback kind, with the notes for every field the record could not
/// restore ahead of the session's notes.
fn rollback_report(session: &LiveWriteReport, skipped: &[String]) -> Value {
    let mut fields = session_fields(session);
    let mut notes = skipped.to_vec();
    notes.extend(session.notes.iter().cloned());
    fields.insert("notes".into(), json!(notes));
    versioned(kind::ROLLBACK, fields)
}

/// The report of a rollback that found nothing restorable: the record's
/// own fields, empty steps, and the skip notes - no device was opened.
fn nothing_to_restore_report(pre: &G710PreState, skipped: &[String]) -> Value {
    let authority = BRIGHTNESS_AUTHORITY.snapshot();
    let mut fields = Map::new();
    fields.insert("pre_state".into(), json!(pre_state_fields(pre)));
    fields.insert("steps".into(), json!([]));
    fields.insert("rolled_back".into(), json!(false));
    fields.insert("rollback".into(), json!([]));
    fields.insert(
        "cache".into(),
        json!({
            "brightness": format!("{:#04x}", authority.brightness()),
            "set_seen": authority.set_seen(),
        }),
    );
    fields.insert("notes".into(), json!(skipped));
    versioned(kind::ROLLBACK, fields)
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
    // GET answer and `backlight_cached` as what the agent last set - in
    // this process or one resumed from the state file. Null until a session
    // has proved a set; the field is additive, so a reader that names only
    // the fields it knows is unaffected.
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
    versioned(kind, session_fields(report))
}

/// The fields every live-session report shares: the pre-state the session
/// backed up, every step's verdict, whether the session rolled itself
/// back, and the brightness cache it ended with.
fn session_fields(report: &LiveWriteReport) -> Map<String, Value> {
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
    fields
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
            G710Request::Rollback { confirm: false },
        ] {
            let reply = execute(request);
            assert!(!reply.ok, "{reply:?}");
            assert_eq!(reply.error, Some(G710CommandError::ConfirmationRequired));
            assert!(reply.json.is_empty());
        }
    }

    /// A confirmed remap whose table fails validation is refused before any
    /// hardware opens: the intent builder is the second decision of the
    /// handler, and every refusal carries the encoder's reason.
    #[test]
    fn invalid_remaps_are_refused_before_the_device_opens() {
        // The audited target set lives in gearport-legacy; one copy, checked
        // here through the agent boundary.
        let targets = &gearport_legacy::FUNCTION_KEY_USAGES[..gearport_legacy::GKEY_COUNT];
        let mut short = targets.to_vec();
        short.pop();
        let mut foreign = targets.to_vec();
        foreign[0] = 0x0046;
        let mut repeated = targets.to_vec();
        *repeated.last_mut().expect("table carries entries") = repeated[0];
        for usages in [vec![], short, foreign, repeated] {
            let reply = execute(G710Request::Remap {
                usages,
                confirm: true,
            });
            assert!(!reply.ok, "refused: {reply:?}");
            match reply.error {
                Some(G710CommandError::Encoding { message }) => {
                    assert!(!message.is_empty(), "the refusal names its reason");
                }
                other => panic!("expected an encoding refusal, got {other:?}"),
            }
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

    /// The state file carries the last proved brightness across the
    /// restart boundary: what one authority wrote to disk, the next
    /// authority built from the same file seeds - and the Status report
    /// built from that seed shows the resumed value.
    #[test]
    fn the_state_file_round_trips_the_proved_brightness() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(STATE_FILE);

        // No file yet: a cold start writes nothing into the seed.
        let cold = BrightnessAuthority::with_store(BacklightStore::at(path.clone()));
        assert!(!cold.snapshot().set_seen());

        // One process proves a set; the file now carries it.
        let mut session = BacklightCache::new();
        session.record_set(0x06);
        cold.note_session(session);
        assert!(path.exists(), "the proved set lands on disk");

        // The next process seeds from the same file.
        let resumed = BrightnessAuthority::with_store(BacklightStore::at(path));
        let snapshot = resumed.snapshot();
        assert!(snapshot.set_seen());
        assert_eq!(snapshot.brightness(), 0x06);

        // And the Status report exposes the resumed value like any other.
        let leds = gearport_legacy::decode_leds(&[0x30]).expect("feature 6 decodes");
        let live = G710LiveSnapshot {
            device_name: "G710+".into(),
            leds: Some(leds),
            m_keys: Some(gearport_legacy::MKeyState::from_bits(leds)),
            backlight_report: Some(0x00),
            game_mode: None,
            frames: vec![],
            notes: vec![],
        };
        let report = status_report(&live, resumed.snapshot());
        assert_eq!(report["backlight_cached"], "0x06");
    }

    /// A corrupt state file is a cold start, never a failure: the torn
    /// document is discarded without a panic, the authority starts empty,
    /// and the next proved set replaces the damage on disk.
    #[test]
    fn a_corrupt_state_file_is_a_cold_start_not_an_error() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(STATE_FILE);
        std::fs::write(&path, "{ not json").expect("write the torn document");

        let authority = BrightnessAuthority::with_store(BacklightStore::at(path.clone()));
        assert!(!authority.snapshot().set_seen());

        // The healed write replaces the corrupt document, and the resume
        // after it reads the fresh value.
        let mut session = BacklightCache::new();
        session.record_set(0x04);
        authority.note_session(session);

        let resumed = BrightnessAuthority::with_store(BacklightStore::at(path));
        assert_eq!(resumed.snapshot().brightness(), 0x04);
    }

    /// A document that parses but does not carry a usable brightness
    /// byte (a wrong type, a number above the byte, or no object at all)
    /// is the same cold start: no panic, no seeded memory.
    #[test]
    fn an_unusable_document_is_a_cold_start_too() {
        let dir = tempfile::tempdir().expect("temp dir");
        for body in [
            r#"{"brightness": "bright"}"#,
            r#"{"brightness": 300}"#,
            r#"{"other": 1}"#,
            "[1, 2, 3]",
        ] {
            let path = dir.path().join(STATE_FILE);
            std::fs::write(&path, body).expect("write the document");
            let store = BacklightStore::at(path);
            assert!(store.load().is_none(), "{body} must not seed a cache");
        }
    }

    /// A save into a directory that does not exist yet creates it and
    /// lands the document: a wiped config directory costs one restart's
    /// resume, never a failed save or a panic.
    #[test]
    fn a_save_creates_a_missing_directory() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("nested").join("deep").join(STATE_FILE);
        assert!(!path.parent().expect("parent").exists());

        let authority = BrightnessAuthority::with_store(BacklightStore::at(path.clone()));
        let mut session = BacklightCache::new();
        session.record_set(0x05);
        authority.note_session(session);

        assert!(path.exists(), "the save creates the whole chain");
        let resumed = BrightnessAuthority::with_store(BacklightStore::at(path));
        assert_eq!(resumed.snapshot().brightness(), 0x05);
    }

    /// The atomic save leaves no staging files behind: after every save
    /// the directory holds exactly the state document, so repeated sets
    /// do not litter the config directory with `.tmp` debris.
    #[test]
    fn saves_leave_no_staging_files_behind() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join(STATE_FILE);
        let authority = BrightnessAuthority::with_store(BacklightStore::at(path.clone()));

        for brightness in [0x01u8, 0x02, 0x03] {
            let mut session = BacklightCache::new();
            session.record_set(brightness);
            authority.note_session(session);
        }

        let entries: Vec<_> = std::fs::read_dir(dir.path())
            .expect("read dir")
            .map(|entry| {
                entry
                    .expect("entry")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        assert_eq!(entries, vec![STATE_FILE.to_owned()]);

        // The last write wins on disk as well as in memory.
        let resumed = BrightnessAuthority::with_store(BacklightStore::at(path));
        assert_eq!(resumed.snapshot().brightness(), 0x03);
    }

    /// A rollback with nothing recorded refuses instead of guessing: the
    /// keyboard stays untouched rather than being rewritten from a memory
    /// this process never kept.
    #[test]
    fn rollback_without_a_recorded_pre_state_refuses() {
        let reply = rollback_response(None);
        assert!(!reply.ok, "{reply:?}");
        assert_eq!(reply.error, Some(G710CommandError::NoSavedState));
        assert!(reply.json.is_empty());
    }

    /// After a write session records its pre-state, a rollback rebuilds
    /// the restorable fields from exactly that record: the LED nibble
    /// decodes through the crate decoder, the backlight byte crosses as
    ///-is, the mapping table passes the encoder gate, and the game-mode
    /// state rides along - nothing is re-derived here.
    #[test]
    fn rollback_after_a_write_restores_the_recorded_fields() {
        let pre = G710PreState {
            device_name: "G710+".into(),
            leds: Some(vec![0x30]),
            backlight: Some(0x08),
            mapping: Some(vec![
                0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
            ]),
            game_mode: Some(GameModeState::Off),
            notes: vec![],
        };
        record_pre_state(&pre);
        let loaded = load_pre_state().expect("the record round-trips");
        assert_eq!(loaded, pre);

        let (intents, skipped) = restore_intents(&loaded);
        assert!(skipped.is_empty(), "every field restored: {skipped:?}");
        assert_eq!(
            intents,
            vec![
                WriteIntent::Leds(gearport_legacy::decode_leds(&[0x30]).expect("decodes")),
                WriteIntent::Backlight(0x08),
                WriteIntent::Remap(
                    gearport_legacy::remap_table_from_usages(
                        &(0x003a..=0x003f).collect::<Vec<u16>>(),
                    )
                    .expect("table"),
                ),
                WriteIntent::GameMode(GameModeState::Off),
            ]
        );
        // The crate's own encoder gate accepts every restored field.
        WritePlan::new(&intents).expect("the restored intents plan");
    }

    /// Fields the record does not carry are skipped with an honest note,
    /// not guessed: a partial record restores what it has and reports the
    /// gaps beside it.
    #[test]
    fn rollback_skips_fields_the_record_does_not_carry() {
        let pre = G710PreState {
            device_name: "G710+".into(),
            leds: None,
            backlight: Some(0x04),
            mapping: None,
            game_mode: None,
            notes: vec![],
        };
        let (intents, skipped) = restore_intents(&pre);
        assert_eq!(intents, vec![WriteIntent::Backlight(0x04)]);
        assert_eq!(skipped.len(), 3, "{skipped:?}");
        assert!(
            skipped.iter().all(|note| note.ends_with("no saved value")),
            "every gap says so: {skipped:?}"
        );
    }

    /// The 13-zero mirror-disable payload restores as the disable intent,
    /// classified by the crate's own checker rather than re-patterned.
    #[test]
    fn rollback_restores_the_mirror_disable_payload() {
        let pre = G710PreState {
            device_name: "G710+".into(),
            leds: None,
            backlight: None,
            mapping: Some(vec![0x00; gearport_legacy::MIRROR_DISABLE_LEN]),
            game_mode: None,
            notes: vec![],
        };
        let (intents, _) = restore_intents(&pre);
        assert_eq!(intents, vec![WriteIntent::DisableMirror]);
    }

    /// A payload the decoder refuses becomes a skip note, never a failed
    /// rollback: the gap is reported and the rest still restores.
    #[test]
    fn an_undecodable_saved_mapping_becomes_a_skip_note() {
        let pre = G710PreState {
            device_name: "G710+".into(),
            leds: None,
            backlight: None,
            // Odd length: not the mirror-disable sequence, not decodable.
            mapping: Some(vec![0x3a, 0x00, 0x3b]),
            game_mode: None,
            notes: vec![],
        };
        let (intents, skipped) = restore_intents(&pre);
        assert!(intents.is_empty());
        // Three missing fields plus the undecodable mapping payload.
        assert_eq!(skipped.len(), 4, "{skipped:?}");
        assert!(
            skipped
                .iter()
                .any(|note| note.starts_with("feature 9 (mapping): the saved payload")),
            "the mapping gap names itself: {skipped:?}"
        );
    }

    /// The rollback report names itself under the Rollback kind and puts
    /// the skip notes ahead of the session's own notes; a rollback that
    /// found nothing restorable still answers with the record and the
    /// gaps instead of opening the device.
    #[test]
    fn the_rollback_report_carries_the_kind_and_the_skip_notes() {
        let pre = G710PreState {
            device_name: "G710+".into(),
            leds: None,
            backlight: None,
            mapping: None,
            game_mode: None,
            notes: vec![],
        };
        let session = LiveWriteReport {
            device_name: "G710+".into(),
            pre_state: pre.clone(),
            steps: vec![],
            rolled_back: false,
            rollback: vec![],
            cache: BacklightCache::new(),
            notes: vec!["session note".into()],
        };
        let value = rollback_report(&session, &["feature 6 (LEDs): no saved value".to_string()]);
        assert_eq!(value["kind"], kind::ROLLBACK);
        assert_eq!(value["schema_version"], G710_JSON_SCHEMA_VERSION);
        assert_eq!(value["notes"][0], "feature 6 (LEDs): no saved value");
        assert_eq!(value["notes"][1], "session note");

        let nothing =
            nothing_to_restore_report(&pre, &["game mode: no saved value".to_string()]);
        assert_eq!(nothing["kind"], kind::ROLLBACK);
        assert_eq!(nothing["steps"].as_array().expect("steps array").len(), 0);
        assert_eq!(nothing["notes"][0], "game mode: no saved value");
        assert_eq!(nothing["pre_state"]["device_name"], "G710+");
    }
}
