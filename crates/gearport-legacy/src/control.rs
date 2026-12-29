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
//!   the 8-byte frame `05 .. 19 49 51 ff ff ff`, which the decoder now
//!   decodes, so a read-back that matches the written state is
//!   `Verified`; a read-back that does not decode stays a note, not a
//!   failure - the write already went out.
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
use crate::writer::{StepVerdict, WriteError, WriteIntent};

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
/// through [`read_game_mode`]: the live keyboard's 8-byte answer
/// (`hw-g710-live.md`) decodes and matches, so a read-back that
/// equals the written state is `Verified`; a read-back that does not
/// decode is a note, never a failure - the write already went out.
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
                     write already went out, the read-back is recorded as a note"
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
/// `async-hid`, which owns the HID handle. No FFI in this crate.
#[cfg(target_os = "windows")]
mod imp {
    use super::{
        G710ControlError, G710PreState, LiveStep, LiveWriteReport, PRE_STATE_IDS, pre_state_from,
        rollback_plan, verify_readback, write_buffer,
    };
    use crate::{
        BacklightCache, FEATURE_ID_BACKLIGHT, LOGITECH_VENDOR_ID, PRODUCT_ID, StepVerdict,
        USAGE_PAGE, WriteIntent, WritePlan,
    };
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
        future::block_on(run(intents))
    }

    pub(super) fn backup() -> Result<G710PreState, G710ControlError> {
        future::block_on(run_backup())
    }

    /// Open the G710+ second USB interface and its feature handle. The
    /// handle answers GET and SET for the whole session; it closes on
    /// drop.
    async fn open_device() -> Result<(String, DeviceFeatureHandle), G710ControlError> {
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
        Ok((name, handle))
    }

    /// GET one feature; the payload is what the GET answered after the
    /// request id, `None` when the device answered nothing or the call
    /// failed. A failed GET is a report, never a panic (the
    /// `HID_QUIRK_NOGET` class, g710-write-plan.md section 4).
    async fn read_feature(handle: &mut DeviceFeatureHandle, id: u8) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; FEATURE_BUF];
        buf[0] = id;
        match handle.read_feature_report(&mut buf).await {
            Ok(0) | Err(_) => None,
            Ok(n) => Some(buf[1..n.min(buf.len())].to_vec()),
        }
    }

    /// Read the pre-state of the writable features, with the read
    /// failures collected as notes.
    async fn read_pre_state(name: &str, handle: &mut DeviceFeatureHandle) -> G710PreState {
        let mut frames: Vec<(u8, Vec<u8>)> = Vec::new();
        let mut read_notes: Vec<String> = Vec::new();
        for &id in &PRE_STATE_IDS {
            match read_feature(handle, id).await {
                Some(payload) => frames.push((id, payload)),
                None => read_notes.push(format!("feature {id}: pre-state not read")),
            }
        }
        let mut state = pre_state_from(name, &frames);
        // Device-side notes first: they outrank the decode notes.
        state.notes.splice(0..0, read_notes);
        state
    }

    async fn run_backup() -> Result<G710PreState, G710ControlError> {
        let (name, mut handle) = open_device().await?;
        Ok(read_pre_state(&name, &mut handle).await)
    }

    async fn run(intents: &[WriteIntent]) -> Result<LiveWriteReport, G710ControlError> {
        // The plan is built and round-trip verified before the device is
        // opened: a refused plan leaves the device untouched
        // (g710-write-plan.md, section 3.4).
        let plan = WritePlan::new(intents)?;
        let (name, mut handle) = open_device().await?;
        let pre_state = read_pre_state(&name, &mut handle).await;

        let mut cache = BacklightCache::new();
        let mut steps: Vec<LiveStep> = Vec::new();
        let mut written: Vec<(u8, Vec<u8>)> = Vec::new();
        let mut rollback: Vec<LiveStep> = Vec::new();
        let mut notes: Vec<String> = Vec::new();
        let mut rolled_back = false;

        for step in plan.steps() {
            let id = step.id();
            let payload = step.payload().to_vec();
            let buffer = write_buffer(id, &payload);
            if let Err(e) = handle.write_feature_report(&buffer).await {
                // The write itself failed: nothing latched at this
                // feature. Earlier written features still roll back if
                // the session broke, so report and break.
                steps.push(LiveStep {
                    id,
                    payload,
                    verdict: StepVerdict::Failed,
                    readback: Vec::new(),
                });
                notes.push(format!("feature {id}: the write failed: {e:?}"));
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
            let readback = read_feature(&mut handle, id).await.unwrap_or_default();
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
                let buffer = write_buffer(id, &payload);
                let verdict = match handle.write_feature_report(&buffer).await {
                    Ok(()) => {
                        if id == FEATURE_ID_BACKLIGHT {
                            cache.record_set(payload[0]);
                        }
                        StepVerdict::Verified
                    }
                    Err(e) => {
                        notes.push(format!("feature {id}: rollback write failed: {e:?}"));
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
            device_name: name,
            pre_state,
            steps,
            rolled_back,
            rollback,
            cache,
            notes,
        })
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
    use crate::writer::{PlannedStep, WriteIntent, WritePlan};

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
        // The live keyboard's 8-byte answer decodes and matches the
        // written state - Verified (hw-g710-live.md).
        assert_eq!(
            verify_readback(REPORT_ID_GAME_MODE, &frame, &frame, &mut notes),
            StepVerdict::Verified
        );
        assert!(notes.is_empty());
        // A read-back that does not decode is a note, never a
        // failure - the write already went out.
        let mut wrong = frame.clone();
        wrong[4] = 0x00;
        assert_eq!(
            verify_readback(REPORT_ID_GAME_MODE, &frame, &wrong, &mut notes),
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
}
