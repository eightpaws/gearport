//! Live control session for the G710+ (046d:c24d): writes with a
//! pre-state backup, read-back verification, and rollback. [hypothesis]
//!
//! [`crate::live`] is the crate's read-only hardware probe; this module is
//! the write side of the same raw-HID channel. It follows
//! `docs/specs/g710-write-plan.md`: payloads are encoded through
//! [`crate::encode`] as the only byte source ([`WritePlan`] round-trip
//! verifies every payload before it leaves), the pre-state is read before
//! the first frame goes out, trusted features verify through their
//! read-back, and a session that fails a read-back rolls back to the
//! pre-state (g710-write-plan.md, section 5: a rollback is a rewrite of
//! the previous state, from the copy saved in advance).
//!
//! Verification policy (g710-write-plan.md, section 4.3):
//!
//! - feature 6 (LEDs) and feature 9 (G-key mapping): the GET is trusted,
//!   so a read-back that disagrees with the written payload fails the
//!   step and triggers a rollback;
//! - feature 8 (backlight): the GET always answers the firmware default,
//!   so the step verifies only through the host-side [`BacklightCache`] -
//!   `NotTrusted`, never `Failed`;
//! - the `0x0305` game-mode frame: the live keyboard answers the GET with
//!   8 bytes where the documented write frame is 7 (`hw-g710-live.md`);
//!   [`crate::decode_game_mode`] accepts both forms, so a read-back that
//!   decodes to the written state is `Verified (8 bytes)`. A read-back
//!   that does not decode at all is still a note, never a failure: the
//!   write already went out and the layout is capture-pending
//!   (g710-usbpcap-plan.md, scenario F).
//!
//! The device-facing half of the session is the [`ControlChannel`] trait:
//! one feature GET and one feature SET per id, no handle in sight. The
//! Windows transport ([`imp`]) implements it over `async-hid`; the tests
//! implement it over a mock channel, so the session logic - backup,
//! read-back verification, rollback - is exercised without live devices.
//! [`run_session`] is the session itself and is pure: unit-tested
//! without hardware.
//!
//! Rollback restores the pre-state of every feature the session wrote:
//! feature 9 falls back to the documented G1..G6 -> F1..F6 default when
//! its pre-state was never read, feature 8 to the pre-state byte or
//! [`DEFAULT_BRIGHTNESS`], and feature 6 is skipped with a note when its
//! pre-state is unknown - a state the session never read is not
//! restorable.
//!
//! Every layout stays `[hypothesis]` until the USBPcap capture
//! (g710-protocol.md, section 7) confirms it. The Windows transport has
//! no FFI: `async-hid` owns the HID handle, and it closes on drop.

use std::fmt;

use thiserror::Error;

use crate::backlight::{BacklightCache, DEFAULT_BRIGHTNESS};
use crate::error::LegacyError;
use crate::game_mode::{GameModeState, decode_game_mode};
use crate::led::LedBits;
use crate::record::{
    FEATURE_ID_BACKLIGHT, FEATURE_ID_GKEY_MAPPING, FEATURE_ID_LEDS, REPORT_ID_GAME_MODE,
};
use crate::writer::{StepVerdict, WriteError, WriteIntent, WritePlan};

/// The device-facing half of a live control session: one feature GET and
/// one feature SET per feature id, without any handle in sight.
///
/// The Windows transport ([`imp`]) implements it over `async-hid`; tests
/// implement it over a mock channel, so [`run_session`] - the backup,
/// read-back verification, and rollback logic - is exercised without
/// live devices (g710-write-plan.md, sections 3-5).
pub trait ControlChannel {
    /// Read one feature report; `None` when the device answered nothing
    /// or the GET failed (the `HID_QUIRK_NOGET` class of problem,
    /// g710-write-plan.md, section 4). The payload excludes the
    /// report/feature id.
    fn read_feature(&mut self, id: u8) -> Option<Vec<u8>>;

    /// Write one feature report: `id`, then `payload`. The error string
    /// is reported in the session notes, never panicked on.
    fn write_feature(&mut self, id: u8, payload: &[u8]) -> Result<(), String>;
}

/// The documented firmware-default G-key mapping: G1..G6 -> F1..F6
/// (`g710-protocol.md`, section 4, `usagedata 0x003a..0x003f`). A
/// feature 9 rollback whose pre-state was never read restores this
/// table (g710-write-plan.md, section 5).
const DEFAULT_REMAP_PAYLOAD: [u8; 12] = [
    0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
];

/// The pre-state of one device, read before any write goes out. The
/// payloads are the raw feature contents as the GETs answered them; a
/// `None` means the frame could not be read or did not decode, and the
/// rollback then has no saved value for that feature (it notes the gap
/// and, where the protocol documents a default, falls back to it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct G710PreState {
    /// The OS-reported name of the device.
    pub device_name: String,
    /// The feature 6 LED payload the GET answered, raw.
    pub leds: Option<Vec<u8>>,
    /// The feature 8 byte the GET answered. The GET always answers the
    /// firmware default, so this is a report, not the installed setting
    /// (`g710-protocol.md`, section 6).
    pub backlight: Option<u8>,
    /// The feature 9 mapping payload the GET answered, raw.
    pub mapping: Option<Vec<u8>>,
    /// The game-mode state the `0x0305` GET decoded to, when it decoded.
    pub game_mode: Option<GameModeState>,
    /// What could not be read or decoded, and why.
    pub notes: Vec<String>,
}

impl G710PreState {
    fn empty(name: &str) -> Self {
        Self {
            device_name: name.to_owned(),
            leds: None,
            backlight: None,
            mapping: None,
            game_mode: None,
            notes: Vec::new(),
        }
    }
}

impl fmt::Display for G710PreState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{} (G710+ pre-state)", self.device_name)?;
        writeln!(
            f,
            "  feature 6 (LEDs):    {}",
            payload_line(self.leds.as_deref())
        )?;
        writeln!(
            f,
            "  feature 8 (backlight): {}",
            self.backlight.map_or_else(
                || "not read".to_owned(),
                |b| format!("0x{b:02x} (GET answers the firmware default)")
            )
        )?;
        writeln!(
            f,
            "  feature 9 (mapping): {}",
            payload_line(self.mapping.as_deref())
        )?;
        writeln!(
            f,
            "  game mode:             {}",
            self.game_mode.map_or_else(
                || "not read".to_owned(),
                |mode| match mode {
                    GameModeState::Off => "off".to_owned(),
                    GameModeState::On => "on".to_owned(),
                }
            )
        )?;
        if !self.notes.is_empty() {
            writeln!(f, "  notes: {}", self.notes.join("; "))?;
        }
        Ok(())
    }
}

fn payload_line(payload: Option<&[u8]>) -> String {
    use std::fmt::Write;
    match payload {
        Some(bytes) => {
            let mut text = String::with_capacity(2 + bytes.len() * 2);
            text.push_str("0x");
            for b in bytes {
                let _ = write!(text, "{b:02x}");
            }
            text
        }
        None => "not read".to_owned(),
    }
}

/// One step the live session performed: the id and payload it wrote,
/// the verdict, and the payload the device answered on read-back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveStep {
    /// The feature or report id the step wrote to.
    pub id: u8,
    /// The payload the step wrote, id excluded.
    pub payload: Vec<u8>,
    /// How the step verified.
    pub verdict: StepVerdict,
    /// The payload the device answered on read-back, empty when no
    /// read-back happened (a failed write, or feature 8).
    pub readback: Vec<u8>,
}

/// The outcome of one live control session: the pre-state backup, every
/// step of the plan with its verdict, the rollback frames when the
/// session rolled back, and the brightness cache after the session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LiveWriteReport {
    /// The device the session wrote to.
    pub device_name: String,
    /// The pre-state saved before the first frame went out.
    pub pre_state: G710PreState,
    /// The write steps, in plan order, with their verdicts.
    pub steps: Vec<LiveStep>,
    /// Whether the session rolled back after a read-back mismatch.
    pub rolled_back: bool,
    /// The rollback frames the session rewrote, with their verdicts.
    /// Empty when the session verified.
    pub rollback: Vec<LiveStep>,
    /// The brightness cache the session ended with: feature 8 writes
    /// are authoritative only through it.
    pub cache: BacklightCache,
    /// What the session could not read, write, or verify, and why.
    pub notes: Vec<String>,
}

impl fmt::Display for LiveWriteReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{} (G710+ live session)", self.device_name)?;
        for step in &self.steps {
            writeln!(
                f,
                "  write feature {id}: {payload:x?} -> {verdict:?}",
                id = step.id,
                payload = step.payload,
                verdict = step.verdict
            )?;
            if !step.readback.is_empty() {
                writeln!(f, "    readback: {readback:x?}", readback = step.readback)?;
            }
        }
        if self.rolled_back {
            writeln!(f, "  ROLLED BACK:")?;
            for step in &self.rollback {
                writeln!(
                    f,
                    "    restore feature {id}: {payload:x?} -> {verdict:?}",
                    id = step.id,
                    payload = step.payload,
                    verdict = step.verdict
                )?;
            }
        }
        if !self.notes.is_empty() {
            writeln!(f, "  notes: {}", self.notes.join("; "))?;
        }
        writeln!(
            f,
            "  cache: brightness 0x{:02x} (set seen: {})",
            self.cache.brightness(),
            self.cache.set_seen()
        )?;
        Ok(())
    }
}

/// Errors of the live control session.
#[derive(Debug, Error)]
#[non_exhaustive]
pub enum G710ControlError {
    /// No G710+ (046d:c24d) on the usage page `0xff00`.
    #[error("G710+ (046d:c24d, usage page 0xff00) is not connected or not writable")]
    DeviceNotFound,
    /// The device handle could not be opened or enumerated.
    #[error("could not open the G710+ interface: {0}")]
    Open(String),
    /// The live control transport does not exist on this platform.
    #[error(
        "the live G710+ control transport is Windows-only for now (g710-protocol.md section 7)"
    )]
    Unsupported,
    /// The write plan refused the intentions before any frame went out:
    /// encoding, round-trip, or an empty session.
    #[error("the write plan refused the session: {0}")]
    Plan(#[from] WriteError),
    /// A profile layer outside M1..M3 was requested.
    #[error("profile layer {layer} is outside M1..M3 (g710-protocol.md section 5)")]
    Layer {
        /// The layer the caller asked for.
        layer: u8,
    },
}

/// The write buffer one step sends: the report or feature id first, then
/// the payload - except the game-mode frame, which is self-framing
/// (`0x05` is both its id and its first byte, g710-hidpp10-ids.md,
/// row 7), so it goes out as-is. The comparison side of the same rule
/// lives in [`verify_readback`].
// Live writing is Windows-only; the pure rule is unit-tested on every host.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the live write path is Windows-only; tests cover the rule"
    )
)]
fn write_buffer(id: u8, payload: &[u8]) -> Vec<u8> {
    if id == REPORT_ID_GAME_MODE && payload.first() == Some(&REPORT_ID_GAME_MODE) {
        return payload.to_vec();
    }
    let mut buffer = Vec::with_capacity(payload.len() + 1);
    buffer.push(id);
    buffer.extend_from_slice(payload);
    buffer
}

/// The rollback frames for the features a session already wrote, in the
/// order they should be restored: reverse of the write order
/// (g710-write-plan.md, section 5 - a rewrite of the previous state from
/// the pre-state copy). A feature whose pre-state was never read:
/// feature 9 falls back to the documented G1..G6 -> F1..F6 default and
/// notes it, feature 8 to the pre-state byte or [`DEFAULT_BRIGHTNESS`],
/// feature 6 is skipped with a note - a state the session never read is
/// not restorable.
///
/// Pure: unit-tested without hardware.
fn rollback_plan(
    pre: &G710PreState,
    written: &[(u8, Vec<u8>)],
) -> (Vec<(u8, Vec<u8>)>, Vec<String>) {
    let mut frames = Vec::new();
    let mut notes = Vec::new();
    for (id, _) in written.iter().rev() {
        let payload = match *id {
            FEATURE_ID_GKEY_MAPPING => {
                if let Some(saved) = &pre.mapping {
                    saved.clone()
                } else {
                    notes.push(
                        "feature 9: pre-state was not read; rolling back to the documented \
                         G1..G6 -> F1..F6 default (g710-write-plan.md section 5)"
                            .to_owned(),
                    );
                    DEFAULT_REMAP_PAYLOAD.to_vec()
                }
            }
            FEATURE_ID_BACKLIGHT => {
                let byte = pre.backlight.unwrap_or(DEFAULT_BRIGHTNESS);
                if pre.backlight.is_none() {
                    notes.push(
                        "feature 8: pre-state was not read; rolling back to the cache \
                         default, unconfirmed (g710-write-plan.md section 5)"
                            .to_owned(),
                    );
                }
                vec![byte]
            }
            FEATURE_ID_LEDS => {
                if let Some(saved) = &pre.leds {
                    saved.clone()
                } else {
                    notes.push(
                        "feature 6: pre-state was not read; the LED state cannot be \
                         restored"
                            .to_owned(),
                    );
                    continue;
                }
            }
            other => {
                notes.push(format!("feature {other}: no rollback path is documented"));
                continue;
            }
        };
        frames.push((*id, payload));
    }
    (frames, notes)
}

/// Build a [`G710PreState`] from the frames the live transport read, for
/// the writable features. Pure: unit-tested without hardware.
fn pre_state_from(device_name: &str, frames: &[(u8, Vec<u8>)]) -> G710PreState {
    let mut state = G710PreState::empty(device_name);
    for (id, payload) in frames {
        match *id {
            FEATURE_ID_LEDS => state.leds = Some(payload.clone()),
            FEATURE_ID_BACKLIGHT => match payload.first() {
                Some(&byte) => state.backlight = Some(byte),
                None => state.notes.push("feature 8: empty GET response".to_owned()),
            },
            FEATURE_ID_GKEY_MAPPING => state.mapping = Some(payload.clone()),
            REPORT_ID_GAME_MODE => match read_game_mode(*id, payload) {
                Ok(mode) => state.game_mode = Some(mode),
                Err(e) => state.notes.push(format!("feature {id}: {e}")),
            },
            other => state
                .notes
                .push(format!("feature {other}: not a writable feature")),
        }
    }
    state
}

/// The game-mode state one `0x0305` GET frame decodes to, through the
/// live transport's decoder - it accepts the frame with its id inside
/// the payload or framed outside (`crate::live`).
fn read_game_mode(id: u8, payload: &[u8]) -> Result<GameModeState, LegacyError> {
    match crate::live::decode_live_record(id, payload) {
        Ok(crate::record::G710Record::GameMode(mode)) => Ok(mode),
        // `decode_record(5, ..)` only answers GameMode; the arm is the
        // type-system's proof that one, not a fallback.
        Ok(_) => Err(LegacyError::UnknownCode {
            context: "game-mode frame",
            code: 0,
        }),
        Err(e) => Err(e),
    }
}

/// Validate the read-back of one step against the payload written.
/// Feature 6 and 9 trust the GET, so the read-back IS the latched
/// payload. Feature 8's GET never verifies. The game-mode frame decodes
/// through [`read_game_mode`], which accepts the documented 7-byte frame
/// and the 8-byte form the live keyboard answers (`hw-g710-live.md`); a
/// read-back matching neither is a note, never a failure: the write
/// already went out.
fn verify_readback(
    id: u8,
    payload: &[u8],
    readback: &[u8],
    notes: &mut Vec<String>,
) -> StepVerdict {
    match id {
        FEATURE_ID_BACKLIGHT => StepVerdict::NotTrusted,
        REPORT_ID_GAME_MODE => match read_game_mode(id, readback) {
            Ok(decoded) => {
                let written = decode_game_mode(payload).ok();
                if written == Some(decoded) {
                    StepVerdict::Verified
                } else {
                    notes.push(format!(
                        "feature {id}: game-mode read-back {decoded:?} is not the written \
                         state {written:?}"
                    ));
                    StepVerdict::NotTrusted
                }
            }
            Err(e) => {
                notes.push(format!(
                    "feature {id}: game-mode read-back did not decode ({e}); the \
                     frame matches neither documented length (7 or 8 bytes)"
                ));
                StepVerdict::NotTrusted
            }
        },
        _ => {
            // Feature 6 and 9: the GET is trusted, so the payload the
            // device answers must equal the payload the session wrote.
            if readback == payload {
                StepVerdict::Verified
            } else {
                StepVerdict::Failed
            }
        }
    }
}

/// Read the pre-state backup of the writable features through one
/// [`ControlChannel`]: GET every id in [`PRE_STATE_IDS`], decode what
/// answers, and turn every failed read into a note. Pure: unit-tested
/// without hardware.
pub(crate) fn read_pre_state(device_name: &str, channel: &mut dyn ControlChannel) -> G710PreState {
    let mut frames: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut read_notes: Vec<String> = Vec::new();
    for &id in &PRE_STATE_IDS {
        match channel.read_feature(id) {
            Some(payload) => frames.push((id, payload)),
            None => read_notes.push(format!("feature {id}: pre-state not read")),
        }
    }
    let mut state = pre_state_from(device_name, &frames);
    // Device-side notes first: they outrank the decode notes.
    state.notes.splice(0..0, read_notes);
    state
}

/// Run one live control session against any [`ControlChannel`]: back up
/// the pre-state, write the plan, verify every trusted read-back, and
/// roll back on a mismatch. A failed read-back never panics: it restores
/// the pre-state and reports.
///
/// `device_name` is reported in the session; `intents` is the plan,
/// encoded and round-trip verified before the first frame goes out. The
/// function is pure with respect to the channel: it issues only reads
/// and writes through it, and the tests drive it with a mock
/// (g710-write-plan.md, sections 3-5).
///
/// # Errors
///
/// [`G710ControlError::Plan`] when the plan refuses the intentions
/// before any frame goes out.
pub fn run_session(
    device_name: &str,
    intents: &[WriteIntent],
    channel: &mut dyn ControlChannel,
) -> Result<LiveWriteReport, G710ControlError> {
    // The plan is built and round-trip verified before the first frame
    // goes out: a refused plan leaves the device untouched
    // (g710-write-plan.md, section 3.4).
    let plan = WritePlan::new(intents)?;

    // Pre-state backup: every writable feature read before the first
    // write. A frame that fails to read is a note, never a failure.
    let pre_state = read_pre_state(device_name, channel);

    let mut cache = BacklightCache::new();
    let mut steps: Vec<LiveStep> = Vec::new();
    let mut written: Vec<(u8, Vec<u8>)> = Vec::new();
    let mut rollback: Vec<LiveStep> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    let mut rolled_back = false;

    for step in plan.steps() {
        let id = step.id();
        let payload = step.payload().to_vec();
        if let Err(e) = channel.write_feature(id, &payload) {
            // The write itself failed: nothing latched at this
            // feature. Earlier written features still roll back if
            // the session broke, so report and break.
            steps.push(LiveStep {
                id,
                payload,
                verdict: StepVerdict::Failed,
                readback: Vec::new(),
            });
            notes.push(format!("feature {id}: the write failed: {e}"));
            rolled_back = true;
            break;
        }
        written.push((id, payload.clone()));
        if id == FEATURE_ID_BACKLIGHT {
            // Feature 8 never verifies through its GET: the host
            // cache is the authority (g710-write-plan.md, sections
            // 1.6 and 4.3).
            cache.record_set(payload[0]);
            steps.push(LiveStep {
                id,
                payload,
                verdict: StepVerdict::NotTrusted,
                readback: Vec::new(),
            });
            continue;
        }
        let readback = channel.read_feature(id).unwrap_or_default();
        let verdict = verify_readback(id, &payload, &readback, &mut notes);
        steps.push(LiveStep {
            id,
            payload,
            verdict,
            readback,
        });
        if verdict == StepVerdict::Failed {
            // A trusted read-back disagrees: the session stops, it
            // never retries (g710-write-plan.md, sections 3.6, 5).
            notes.push(format!(
                "feature {id}: read-back disagrees with the write; rolling back"
            ));
            rolled_back = true;
            break;
        }
    }

    if rolled_back {
        let (restored, mut restore_notes) = rollback_plan(&pre_state, &written);
        for (id, payload) in restored {
            let verdict = match channel.write_feature(id, &payload) {
                Ok(()) => {
                    if id == FEATURE_ID_BACKLIGHT {
                        cache.record_set(payload[0]);
                    }
                    StepVerdict::Verified
                }
                Err(e) => {
                    notes.push(format!("feature {id}: rollback write failed: {e}"));
                    StepVerdict::Failed
                }
            };
            rollback.push(LiveStep {
                id,
                payload,
                verdict,
                readback: Vec::new(),
            });
        }
        notes.append(&mut restore_notes);
    }

    Ok(LiveWriteReport {
        device_name: device_name.to_owned(),
        pre_state,
        steps,
        rolled_back,
        rollback,
        cache,
        notes,
    })
}

/// The feature ids the pre-state read asks for, in read order.
pub const PRE_STATE_IDS: [u8; 4] = [
    FEATURE_ID_LEDS,
    FEATURE_ID_BACKLIGHT,
    FEATURE_ID_GKEY_MAPPING,
    REPORT_ID_GAME_MODE,
];

/// The profile-layer LED nibble for M1..M3: layer 1 -> bit 0, layer 2 ->
/// bit 1, layer 3 -> bit 2 (the fourth nibble bit is M-R). [hypothesis]
/// The per-bit assignment is the part without capture confirmation
/// (`g710-protocol.md`, section 4); the hardware layer switch itself is
/// the keyboard's, LGS only displays state (g710-protocol.md, section
/// 5), so this nibble is the host-side half of a layer switch.
///
/// # Errors
///
/// [`G710ControlError::Layer`] when the layer is outside 1..=3.
pub fn profile_nibble(layer: u8) -> Result<LedBits, G710ControlError> {
    if !(1..=3).contains(&layer) {
        return Err(G710ControlError::Layer { layer });
    }
    // Decode the wire byte so the nibble carries the documented
    // `leds << 4` (feature 6, g710-hidpp10-ids.md row 4).
    let value = 0x01u8 << (layer - 1);
    crate::led::decode_leds(&[value << 4]).map_err(|e| G710ControlError::Open(e.to_string()))
}

/// The [`WriteIntent`] that lights the M-layer LED for one profile layer:
/// [`profile_nibble`] as a feature 6 write. The hardware layer switch
/// is the keyboard's (g710-protocol.md, section 5); this is the LED half.
///
/// # Errors
///
/// [`G710ControlError::Layer`] when the layer is outside 1..=3.
pub fn profile_intent(layer: u8) -> Result<WriteIntent, G710ControlError> {
    Ok(WriteIntent::Leds(profile_nibble(layer)?))
}

/// Run one live control session: back up the pre-state, write the plan,
/// verify every trusted read-back, and roll back on a mismatch. A failed
/// read-back never panics: it restores the pre-state and reports.
///
/// # Errors
///
/// [`G710ControlError::DeviceNotFound`] when the keyboard is absent,
/// [`G710ControlError::Open`] when the handle cannot be opened,
/// [`G710ControlError::Unsupported`] on a non-Windows host,
/// [`G710ControlError::Plan`] when the plan refuses the intentions
/// before any frame goes out.
pub fn apply_live(intents: &[WriteIntent]) -> Result<LiveWriteReport, G710ControlError> {
    imp::apply(intents)
}

/// Read the pre-state of the connected G710+ without writing anything:
/// the backup a [`apply_live`] session takes, on its own.
///
/// # Errors
///
/// The same errors as [`apply_live`], minus the plan refusals (no plan
/// is built here).
pub fn backup_live() -> Result<G710PreState, G710ControlError> {
    imp::backup()
}

/// The Windows implementation: enumeration and feature GET/SET through
/// `async-hid`, which owns the HID handle. No FFI in this crate. The
/// session logic itself is [`run_session`], shared with the mock-channel
/// tests; the imp only adapts the async-hid transport to
/// [`ControlChannel`].
#[cfg(target_os = "windows")]
mod imp {
    use super::{
        ControlChannel, G710ControlError, G710PreState, LiveWriteReport, read_pre_state,
        run_session, write_buffer,
    };
    use crate::{LOGITECH_VENDOR_ID, PRODUCT_ID, USAGE_PAGE, WriteIntent};
    use async_hid::{AsyncHidFeatureHandle, DeviceFeatureHandle, HidBackend};
    use futures_lite::{future, stream::StreamExt};

    /// Scratch capacity for one GET feature report, as in `crate::live`:
    /// comfortably above the longest vendor feature (feature 9 is 13
    /// payload bytes plus its id).
    const FEATURE_BUF: usize = 64;

    pub(super) fn apply(intents: &[WriteIntent]) -> Result<LiveWriteReport, G710ControlError> {
        // Single-threaded: a park-based executor drives the futures, the
        // Windows backend waits on a thread-pool wait, no async runtime
        // in this crate.
        let (name, mut channel) = future::block_on(open_channel())?;
        run_session(&name, intents, &mut channel)
    }

    pub(super) fn backup() -> Result<G710PreState, G710ControlError> {
        let (name, mut channel) = future::block_on(open_channel())?;
        Ok(read_pre_state(&name, &mut channel))
    }

    /// The async-hid transport behind [`ControlChannel`]: GET and SET for
    /// the whole session on one feature handle; it closes on drop.
    struct HidChannel {
        handle: DeviceFeatureHandle,
    }

    impl ControlChannel for HidChannel {
        fn read_feature(&mut self, id: u8) -> Option<Vec<u8>> {
            // GET one feature; the payload is what the GET answered after
            // the request id, `None` when the device answered nothing or
            // the call failed. A failed GET is a report, never a panic (the
            // `HID_QUIRK_NOGET` class, g710-write-plan.md section 4).
            let mut buf = vec![0u8; FEATURE_BUF];
            buf[0] = id;
            match future::block_on(self.handle.read_feature_report(&mut buf)) {
                Ok(0) | Err(_) => None,
                Ok(n) => Some(buf[1..n.min(buf.len())].to_vec()),
            }
        }

        fn write_feature(&mut self, id: u8, payload: &[u8]) -> Result<(), String> {
            // The game-mode frame is self-framing (its payload starts with
            // its own `0x05`), so it goes out as-is; every other feature
            // carries the id byte first (`write_buffer`).
            let buffer = write_buffer(id, payload);
            future::block_on(self.handle.write_feature_report(&buffer))
                .map_err(|e| format!("{e:?}"))
        }
    }

    /// Open the G710+ second USB interface and its feature handle. The
    /// handle answers GET and SET for the whole session; it closes on
    /// drop.
    async fn open_channel() -> Result<(String, HidChannel), G710ControlError> {
        let backend = HidBackend::default();
        let mut devices = Vec::new();
        let mut stream = match backend.enumerate().await {
            Ok(s) => s,
            Err(e) => return Err(G710ControlError::Open(format!("{e:?}"))),
        };
        while let Some(device) = stream.next().await {
            devices.push(device);
        }
        let device = devices
            .iter()
            .find(|d| {
                d.vendor_id == LOGITECH_VENDOR_ID
                    && d.product_id == PRODUCT_ID
                    && d.usage_page == USAGE_PAGE
            })
            .ok_or(G710ControlError::DeviceNotFound)?;
        let name = device.name.clone();
        // A feature handle in read and write mode: the session's one
        // channel for both directions (g710-write-plan.md, section 2).
        let handle = match device.open_feature_handle().await {
            Ok(h) => h,
            Err(e) => return Err(G710ControlError::Open(format!("{e:?}"))),
        };
        Ok((name, HidChannel { handle }))
    }
}

/// Other hosts: the live control transport guards the Windows-only path.
#[cfg(not(target_os = "windows"))]
mod imp {
    use super::{G710ControlError, G710PreState, LiveWriteReport, WriteIntent};

    pub(super) fn apply(intents: &[WriteIntent]) -> Result<LiveWriteReport, G710ControlError> {
        let _ = intents;
        Err(G710ControlError::Unsupported)
    }

    pub(super) fn backup() -> Result<G710PreState, G710ControlError> {
        Err(G710ControlError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::encode_game_mode;
    use crate::led::decode_leds;
    use crate::mapping::decode_gkey_mapping;
    use crate::writer::{PlannedStep, WriteError, WriteIntent, WritePlan};
    use std::collections::{BTreeMap, BTreeSet};

    fn default_table() -> Vec<crate::mapping::GKeyMapping> {
        decode_gkey_mapping(&[
            0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
        ])
        .expect("documented table decodes")
    }

    /// The documented default G1..G6 -> F1..F6 remap table as a feature
    /// 9 payload.
    fn default_payload() -> Vec<u8> {
        crate::encode::encode_gkey_mapping(&default_table()).expect("table encodes")
    }

    #[test]
    fn the_write_buffer_prefixes_the_id_except_for_the_self_framed_game_frame() {
        // Feature 6: the id and the payload are separate on the wire.
        assert_eq!(write_buffer(FEATURE_ID_LEDS, &[0x30]), vec![0x06, 0x30]);
        // The game frame carries its own `0x05`: a second id would be
        // wrong.
        let frame = encode_game_mode(GameModeState::On);
        assert_eq!(write_buffer(REPORT_ID_GAME_MODE, &frame), frame.to_vec());
    }

    #[test]
    fn trusted_readbacks_verify_and_mismatches_fail() {
        let mut notes = Vec::new();
        // Feature 6: the GET is trusted, so the answer IS the latch.
        assert_eq!(
            verify_readback(FEATURE_ID_LEDS, &[0x30], &[0x30], &mut notes),
            StepVerdict::Verified
        );
        assert_eq!(
            verify_readback(FEATURE_ID_LEDS, &[0x30], &[0x20], &mut notes),
            StepVerdict::Failed
        );
        // Feature 9: same trust.
        assert_eq!(
            verify_readback(
                FEATURE_ID_GKEY_MAPPING,
                &[0x3a, 0x00],
                &[0x3a, 0x00],
                &mut notes
            ),
            StepVerdict::Verified
        );
        // Feature 8: the GET never verifies.
        assert_eq!(
            verify_readback(FEATURE_ID_BACKLIGHT, &[0x04], &[], &mut notes),
            StepVerdict::NotTrusted
        );
        assert!(notes.is_empty());
    }

    #[test]
    fn the_game_frame_read_back_decodes_the_written_state() {
        let mut notes = Vec::new();
        let frame = encode_game_mode(GameModeState::On).to_vec();
        // A 7-byte answer decodes and matches the written state.
        assert_eq!(
            verify_readback(REPORT_ID_GAME_MODE, &frame, &frame, &mut notes),
            StepVerdict::Verified
        );
        // The live keyboard's 8-byte answer decodes too (the trailing
        // `0xff`, K900/g710 row 7, hw-g710-live.md): the state byte is
        // what verifies.
        let mut long = frame.clone();
        long.push(0xff);
        assert_eq!(
            verify_readback(REPORT_ID_GAME_MODE, &frame, &long, &mut notes),
            StepVerdict::Verified
        );
        assert!(
            notes.is_empty(),
            "a decoded 8-byte answer is trusted: {notes:?}"
        );
        // A read-back matching neither documented length, or carrying a
        // wrong state, is a note, never a failure - the write already
        // went out.
        let mut broken = long.clone();
        broken[4] = 0x00;
        assert_eq!(
            verify_readback(REPORT_ID_GAME_MODE, &frame, &broken, &mut notes),
            StepVerdict::NotTrusted
        );
        let mut wrong_state = frame.clone();
        wrong_state[1] = 0x00;
        assert_eq!(
            verify_readback(REPORT_ID_GAME_MODE, &frame, &wrong_state, &mut notes),
            StepVerdict::NotTrusted
        );
        assert!(!notes.is_empty());
    }

    #[test]
    fn the_rollback_plan_is_the_reverse_of_the_write_order() {
        let pre = G710PreState {
            device_name: "G710".to_owned(),
            leds: Some(vec![0x30]),
            backlight: Some(0x04),
            mapping: Some(default_payload()),
            game_mode: None,
            notes: Vec::new(),
        };
        let written = vec![
            (FEATURE_ID_GKEY_MAPPING, default_payload()),
            (FEATURE_ID_BACKLIGHT, vec![0x06]),
            (FEATURE_ID_LEDS, vec![0x30]),
        ];
        let (frames, notes) = rollback_plan(&pre, &written);
        assert!(notes.is_empty());
        assert_eq!(
            frames,
            vec![
                (FEATURE_ID_LEDS, vec![0x30]),
                (FEATURE_ID_BACKLIGHT, vec![0x04]),
                (FEATURE_ID_GKEY_MAPPING, default_payload()),
            ],
            "the last written feature is restored first"
        );
    }

    #[test]
    fn the_rollback_plan_falls_back_to_the_documented_defaults() {
        // A session on a device whose GETs never answered: feature 9
        // restores the documented G1..G6 -> F1..F6, feature 8 the cache
        // default, feature 6 is skipped with a note.
        let pre = G710PreState::empty("G710");
        let written = vec![
            (FEATURE_ID_GKEY_MAPPING, default_payload()),
            (FEATURE_ID_BACKLIGHT, vec![0x06]),
            (FEATURE_ID_LEDS, vec![0x30]),
        ];
        let (frames, notes) = rollback_plan(&pre, &written);
        assert_eq!(
            frames,
            vec![
                (FEATURE_ID_BACKLIGHT, vec![DEFAULT_BRIGHTNESS]),
                (FEATURE_ID_GKEY_MAPPING, DEFAULT_REMAP_PAYLOAD.to_vec()),
            ],
            "feature 6 is not restorable from an unread pre-state"
        );
        assert_eq!(notes.len(), 3, "feature 6, 9 and 8 notes: {notes:?}");
    }

    #[test]
    fn the_pre_state_carries_every_readable_feature() {
        let frame = encode_game_mode(GameModeState::On).to_vec();
        let state = pre_state_from(
            "G710",
            &[
                (FEATURE_ID_LEDS, vec![0x30]),
                (FEATURE_ID_BACKLIGHT, vec![0x00]),
                (FEATURE_ID_GKEY_MAPPING, default_payload()),
                (REPORT_ID_GAME_MODE, frame),
            ],
        );
        assert_eq!(state.leds, Some(vec![0x30]));
        assert_eq!(state.backlight, Some(0x00));
        assert_eq!(state.mapping, Some(default_payload()));
        assert_eq!(state.game_mode, Some(GameModeState::On));
        assert!(state.notes.is_empty());
    }

    #[test]
    fn the_display_reports_the_session() {
        let report = LiveWriteReport {
            device_name: "G710".to_owned(),
            pre_state: G710PreState::empty("G710"),
            steps: vec![LiveStep {
                id: FEATURE_ID_LEDS,
                payload: vec![0x30],
                verdict: StepVerdict::Verified,
                readback: vec![0x30],
            }],
            rolled_back: false,
            rollback: Vec::new(),
            cache: BacklightCache::new(),
            notes: vec!["feature 8: pre-state not read".to_owned()],
        };
        let text = report.to_string();
        assert!(text.contains("feature 6"));
        assert!(text.contains("Verified"));
        assert!(text.contains("notes"));
    }

    #[test]
    fn the_profile_nibble_selects_one_layer_bit() {
        // The nibble the wire byte decodes to: bit 0, 1, or 2.
        assert_eq!(
            profile_nibble(1).expect("M1"),
            decode_leds(&[0x10]).expect("nibble")
        );
        assert_eq!(
            profile_nibble(2).expect("M2"),
            decode_leds(&[0x20]).expect("nibble")
        );
        assert_eq!(
            profile_nibble(3).expect("M3"),
            decode_leds(&[0x40]).expect("nibble")
        );
        assert!(matches!(
            profile_nibble(4),
            Err(G710ControlError::Layer { layer: 4 })
        ));
        // The layer intent is a feature 6 LED write with that nibble.
        assert_eq!(
            profile_intent(2).expect("M2"),
            WriteIntent::Leds(decode_leds(&[0x20]).expect("nibble"))
        );
    }

    #[test]
    fn the_plan_orders_mapping_first_and_game_mode_last() {
        let plan = WritePlan::new(&[
            WriteIntent::GameMode(GameModeState::On),
            WriteIntent::Remap(default_table()),
            WriteIntent::Leds(decode_leds(&[0x20]).expect("nibble")),
        ])
        .expect("session");
        let ids: Vec<u8> = plan.steps().iter().map(PlannedStep::id).collect();
        assert_eq!(
            ids,
            vec![
                FEATURE_ID_GKEY_MAPPING,
                FEATURE_ID_LEDS,
                REPORT_ID_GAME_MODE
            ]
        );
    }

    /// A mock [`ControlChannel`]: latched features answer their GET,
    /// primed ones answer a stale payload once the feature was written
    /// (the NVRAM-loss class, g710-write-plan.md section 5), and every
    /// write is recorded in order. The in-memory stand-in the session
    /// tests run against - no hardware, no handles.
    struct MockChannel {
        latched: BTreeMap<u8, Vec<u8>>,
        primed: BTreeMap<u8, Vec<u8>>,
        written: BTreeSet<u8>,
        blind: bool,
        writes: Vec<(u8, Vec<u8>)>,
    }

    impl MockChannel {
        fn new() -> Self {
            Self {
                latched: BTreeMap::new(),
                primed: BTreeMap::new(),
                written: BTreeSet::new(),
                blind: false,
                writes: Vec::new(),
            }
        }

        /// A device whose GETs never answer: every read is None.
        fn blind() -> Self {
            Self {
                blind: true,
                ..Self::new()
            }
        }

        fn latch(mut self, id: u8, payload: Vec<u8>) -> Self {
            self.latched.insert(id, payload);
            self
        }

        fn primed(mut self, id: u8, response: Vec<u8>) -> Self {
            self.primed.insert(id, response);
            self
        }
    }

    impl ControlChannel for MockChannel {
        fn read_feature(&mut self, id: u8) -> Option<Vec<u8>> {
            if self.blind {
                return None;
            }
            // A stale primed response only takes over once the session
            // wrote the feature: before that the GET answers the latch,
            // after it the device "loses" the write in its GET.
            if self.primed.contains_key(&id) && self.written.contains(&id) {
                return self.primed.get(&id).cloned();
            }
            self.latched.get(&id).cloned()
        }

        fn write_feature(&mut self, id: u8, payload: &[u8]) -> Result<(), String> {
            self.writes.push((id, payload.to_vec()));
            self.written.insert(id);
            self.latched.insert(id, payload.to_vec());
            Ok(())
        }
    }

    /// The pre-state features every healthy mock answers with: LED
    /// `0x30`, firmware-default backlight, the documented mapping, and
    /// the live keyboard's 8-byte game-mode frame.
    fn seeded() -> MockChannel {
        MockChannel::new()
            .latch(FEATURE_ID_LEDS, vec![0x30])
            .latch(FEATURE_ID_BACKLIGHT, vec![0x00])
            .latch(FEATURE_ID_GKEY_MAPPING, default_payload())
            .latch(
                REPORT_ID_GAME_MODE,
                vec![0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff],
            )
            // The live keyboard answers the game-mode GET with the
            // 8-byte frame whatever the last write was
            // (hw-g710-live.md).
            .primed(
                REPORT_ID_GAME_MODE,
                vec![0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff],
            )
    }

    #[test]
    fn the_session_writes_every_intent_and_verifies_the_trusted_features() {
        // A full session: remap, LEDs, backlight, game mode. The
        // trusted features verify through their read-back; feature 8
        // goes through the host cache; the 8-byte game-frame read-back
        // decodes and verifies. The write order follows
        // session_rank (g710-write-plan.md section 3): mapping,
        // backlight, LEDs, game mode.
        let mut channel = seeded();
        let report = run_session(
            "Mock G710",
            &[
                WriteIntent::Remap(default_table()),
                WriteIntent::Leds(decode_leds(&[0x20]).expect("nibble")),
                WriteIntent::Backlight(0x06),
                WriteIntent::GameMode(GameModeState::On),
            ],
            &mut channel,
        )
        .expect("the session runs");

        assert!(!report.rolled_back, "notes: {:?}", report.notes);
        let ids: Vec<u8> = channel.writes.iter().map(|(id, _)| *id).collect();
        assert_eq!(
            ids,
            vec![
                FEATURE_ID_GKEY_MAPPING,
                FEATURE_ID_BACKLIGHT,
                FEATURE_ID_LEDS,
                REPORT_ID_GAME_MODE
            ]
        );
        let verdicts: Vec<(u8, StepVerdict)> =
            report.steps.iter().map(|s| (s.id, s.verdict)).collect();
        assert_eq!(
            verdicts,
            vec![
                (FEATURE_ID_GKEY_MAPPING, StepVerdict::Verified),
                (FEATURE_ID_BACKLIGHT, StepVerdict::NotTrusted),
                (FEATURE_ID_LEDS, StepVerdict::Verified),
                (REPORT_ID_GAME_MODE, StepVerdict::Verified),
            ]
        );
        // Feature 8 verifies only through the cache.
        assert_eq!(report.cache.brightness(), 0x06);
        assert!(report.cache.set_seen());
        // The game-frame read-back is the primed 8-byte answer, and it
        // decodes to the written state.
        let game = report
            .steps
            .iter()
            .find(|s| s.id == REPORT_ID_GAME_MODE)
            .expect("the game step");
        assert_eq!(
            game.readback,
            vec![0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff]
        );
        // The pre-state backup carried every readable feature.
        assert_eq!(report.pre_state.leds, Some(vec![0x30]));
        assert_eq!(report.pre_state.backlight, Some(0x00));
        assert_eq!(report.pre_state.mapping, Some(default_payload()));
        assert_eq!(report.pre_state.game_mode, Some(GameModeState::On));
        assert!(report.pre_state.notes.is_empty());
    }

    #[test]
    fn a_stale_readback_rolls_the_session_back_in_reverse_write_order() {
        // The mapping writes and verifies; the LED write latches, but
        // the GET answers the stale payload (the NVRAM-loss class,
        // hw-g710-write.md item 7): the session stops, rolls back both
        // written features in reverse of the write order, and restores
        // the pre-state.
        let stale = vec![0x20];
        let mut channel = seeded().primed(FEATURE_ID_LEDS, stale);
        let report = run_session(
            "Mock G710",
            &[
                WriteIntent::Remap(default_table()),
                WriteIntent::Leds(decode_leds(&[0x30]).expect("nibble")),
            ],
            &mut channel,
        )
        .expect("the session reports, never panics");

        assert!(report.rolled_back);
        // The mapping step ran first and verified; the LED step
        // mismatched and failed.
        assert_eq!(report.steps[0].id, FEATURE_ID_GKEY_MAPPING);
        assert_eq!(report.steps[0].verdict, StepVerdict::Verified);
        assert_eq!(report.steps[1].id, FEATURE_ID_LEDS);
        assert_eq!(report.steps[1].verdict, StepVerdict::Failed);
        // Rollback restores the pre-state, reverse of the write order:
        // LEDs first (the last written), then the mapping.
        assert_eq!(
            report.rollback,
            vec![
                LiveStep {
                    id: FEATURE_ID_LEDS,
                    payload: vec![0x30],
                    verdict: StepVerdict::Verified,
                    readback: Vec::new(),
                },
                LiveStep {
                    id: FEATURE_ID_GKEY_MAPPING,
                    payload: default_payload(),
                    verdict: StepVerdict::Verified,
                    readback: Vec::new(),
                },
            ]
        );
        // The mock device holds the restored state.
        assert_eq!(channel.latched[&FEATURE_ID_LEDS], vec![0x30]);
        assert_eq!(channel.latched[&FEATURE_ID_GKEY_MAPPING], default_payload());
        // No retry: the write log shows one write per feature plus the
        // rollback, nothing repeated.
        assert_eq!(channel.writes.len(), 4, "writes: {:?}", channel.writes);
    }

    #[test]
    fn a_failed_write_rolls_back_the_features_already_written() {
        // Feature 8 latches, then feature 6 fails at the device: the
        // session must roll the backlight back through the cache and
        // the pre-state.
        struct FailingChannel {
            inner: MockChannel,
            fail_ids: Vec<u8>,
        }
        impl ControlChannel for FailingChannel {
            fn read_feature(&mut self, id: u8) -> Option<Vec<u8>> {
                self.inner.read_feature(id)
            }
            fn write_feature(&mut self, id: u8, payload: &[u8]) -> Result<(), String> {
                if self.fail_ids.contains(&id) {
                    return Err("device refused the write".to_owned());
                }
                self.inner.write_feature(id, payload)
            }
        }
        let mut channel = FailingChannel {
            inner: seeded(),
            fail_ids: vec![FEATURE_ID_LEDS],
        };
        let report = run_session(
            "Mock G710",
            &[
                WriteIntent::Backlight(0x06),
                WriteIntent::Leds(decode_leds(&[0x20]).expect("nibble")),
            ],
            &mut channel,
        )
        .expect("the session reports, never panics");

        assert!(report.rolled_back);
        assert_eq!(report.steps[0].verdict, StepVerdict::NotTrusted);
        assert_eq!(report.steps[1].id, FEATURE_ID_LEDS);
        assert_eq!(report.steps[1].verdict, StepVerdict::Failed);
        // Only feature 8 was written; the rollback restores it from
        // its pre-state byte, through the cache (the GET never
        // verifies there).
        assert_eq!(report.rollback.len(), 1);
        assert_eq!(report.rollback[0].id, FEATURE_ID_BACKLIGHT);
        assert_eq!(report.rollback[0].payload, vec![0x00]);
        assert_eq!(report.cache.brightness(), 0x00);
        assert!(report.cache.set_seen());
    }

    #[test]
    fn an_unreadable_pre_state_rolls_back_to_the_documented_defaults() {
        // A device whose GETs never answer: the mapping write fails its
        // read-back, and the rollback restores the documented
        // G1..G6 -> F1..F6 default with a note.
        let mut channel = MockChannel::blind();
        let report = run_session(
            "Mock G710",
            &[WriteIntent::Remap(default_table())],
            &mut channel,
        )
        .expect("the session reports, never panics");

        assert!(report.rolled_back);
        assert_eq!(report.rollback.len(), 1);
        assert_eq!(report.rollback[0].id, FEATURE_ID_GKEY_MAPPING);
        assert_eq!(report.rollback[0].payload, DEFAULT_REMAP_PAYLOAD.to_vec());
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.contains("pre-state was not read")),
            "notes: {:?}",
            report.notes
        );
    }

    #[test]
    fn a_refused_plan_never_reaches_the_channel() {
        // An empty session leaves the device untouched: the refusal
        // happens before the first frame (g710-write-plan.md,
        // section 3.4).
        struct SilentChannel;
        impl ControlChannel for SilentChannel {
            fn read_feature(&mut self, _id: u8) -> Option<Vec<u8>> {
                panic!("a refused plan must not read")
            }
            fn write_feature(&mut self, _id: u8, _payload: &[u8]) -> Result<(), String> {
                panic!("a refused plan must not write")
            }
        }
        let error = run_session("Mock G710", &[], &mut SilentChannel)
            .expect_err("an empty plan is refused");
        assert!(matches!(
            error,
            G710ControlError::Plan(WriteError::EmptyPlan)
        ));
    }
}
