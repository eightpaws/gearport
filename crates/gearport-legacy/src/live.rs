//! Live, read-only transport for the G710+ (046d:c24d).
//!
//! The decode side of this crate is pure and has always been; this module is
//! the crate's one piece that touches hardware, and it is read-only by
//! construction: every read is a HID **GET feature report** of the second USB
//! interface (usage page `0xff00`). No call in this module sends a set or an
//! output report - the write side stays in [`crate::writer`], which remains a
//! simulated device. The handle closes when the probe returns, by drop.
//!
//! What the probe reads, per `docs/specs/g710-protocol.md`:
//!
//! - feature `6`: the LED state nibble for M1-M3 and M-R,
//! - feature `8`: the backlight brightness byte (the GET always answers the
//!   firmware default, so the value is a report, not an authoritative setting),
//! - report `5`: the `0x0305` game-mode frame (Windows path).
//!
//! Every layout stays `[hypothesis]` until the USBPcap capture (section 7 of
//! the spec) confirms it. A GET that fails - feature absent, device busy,
//! empty response - becomes a `notes` entry, not an error: the probe keeps
//! reading what it can, and the caller sees what a machine answers. No new
//! decode lives here: frames go through [`crate::record::decode_record`].
//!
//! The live path exists on Windows only. Other platforms answer
//! [`G710LiveError::Unsupported`] - the spec limits the game-mode read to the
//! Windows raw path, and the capture has not confirmed the interface
//! elsewhere.

use std::fmt;

use crate::game_mode::GameModeState;
use crate::led::{LedBits, MKeyState};
use crate::record::{self, REPORT_ID_GAME_MODE};
// The live probe is Windows-only: these ids reach it through `super::`
// (the Windows `imp`), and the pure decode tests name them directly.
#[cfg(target_os = "windows")]
use crate::record::{FEATURE_ID_BACKLIGHT, FEATURE_ID_LEDS};

/// One vendor frame the live probe read: the report or feature id, and its
/// payload bytes without the id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct G710LiveFrame {
    /// The report or feature id the frame was read from.
    pub id: u8,
    /// The payload bytes, report id excluded.
    pub payload: Vec<u8>,
}

/// What the live probe found on one G710+.
///
/// Every reading is optional: `None` means the frame was absent, empty, or did
/// not decode - the reason is in [`G710LiveSnapshot::notes`], never a failure.
/// [`G710LiveSnapshot::frames`] keeps every raw frame in read order, so the
/// snapshot never hides what the device sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct G710LiveSnapshot {
    /// The OS-reported name of the device.
    pub device_name: String,
    /// The LED nibble (M1-M3 and M-R) read from feature 6, after the
    /// `leds << 4` shift.
    pub leds: Option<LedBits>,
    /// How many bits of the LED nibble are lit, derived from `leds`. The
    /// per-bit meaning of the nibble is unconfirmed by capture, so only the
    /// count is claimed here.
    pub m_keys: Option<MKeyState>,
    /// The brightness byte read from feature 8. The GET always answers the
    /// firmware default, so treat this as the report, not the setting.
    pub backlight_report: Option<u8>,
    /// The game-mode state decoded from the `0x0305` frame (report 5).
    pub game_mode: Option<GameModeState>,
    /// Every raw frame the probe read, in read order.
    pub frames: Vec<G710LiveFrame>,
    /// What could not be read or decoded, and why.
    pub notes: Vec<String>,
}

impl G710LiveSnapshot {
    // The pure snapshot machinery feeds the Windows-only live probe; on other
    // hosts only the decode tests exercise it.
    #[cfg_attr(
        all(not(target_os = "windows"), not(test)),
        expect(
            dead_code,
            reason = "the live probe is Windows-only; the decode tests cover this path"
        )
    )]
    fn empty(name: &str) -> Self {
        Self {
            device_name: name.to_owned(),
            leds: None,
            m_keys: None,
            backlight_report: None,
            game_mode: None,
            frames: Vec::new(),
            notes: Vec::new(),
        }
    }
}

impl fmt::Display for G710LiveSnapshot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "{} (G710+)", self.device_name)?;
        writeln!(f, "  M1-M3/M-R LEDs: {}", opt(self.leds.map(led_line)))?;
        writeln!(
            f,
            "  backlight report: {}",
            opt(self
                .backlight_report
                .map(|b| format!("0x{b:02x} (GET answers the firmware default)")))
        )?;
        writeln!(
            f,
            "  game mode: {}",
            opt(self.game_mode.map(|m| match m {
                GameModeState::Off => "off".to_owned(),
                GameModeState::On => "on".to_owned(),
            }))
        )?;
        if !self.notes.is_empty() {
            writeln!(f, "  notes: {}", self.notes.join("; "))?;
        }
        Ok(())
    }
}

fn opt<C: fmt::Display>(value: Option<C>) -> String {
    value.map_or_else(|| "not read".to_owned(), |c| c.to_string())
}

fn led_line(leds: LedBits) -> String {
    let state = MKeyState::from_bits(leds);
    format!(
        "0x{:02x} ({} of 4 bits lit)",
        leds.bits(),
        state.lit_count()
    )
}

/// Errors of the live G710+ probe.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum G710LiveError {
    /// No G710+ (046d:c24d) on the usage page `0xff00`.
    #[error("G710+ (046d:c24d, usage page 0xff00) is not connected or not readable")]
    DeviceNotFound,
    /// The device could not be opened or enumerated.
    #[error("could not open the G710+ interface: {0}")]
    Open(String),
    /// The live transport does not exist on this platform.
    #[error("the live G710+ transport is Windows-only for now (g710-protocol.md section 7)")]
    Unsupported,
}

/// Probe the connected G710+ read-only: open its second USB interface, GET the
/// LED, backlight and game-mode reports, close the handle.
///
/// Every reading is tried once and independently; frames that fail land in
/// [`G710LiveSnapshot::notes`]. The only errors are a missing device or an
/// unopenable handle. The transport is Windows-only.
pub fn probe_g710_live() -> Result<G710LiveSnapshot, G710LiveError> {
    imp::probe()
}

/// Build the snapshot from frames the live transport read. Pure: unit-tested
/// without hardware.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the live probe is Windows-only; the decode tests cover this path"
    )
)]
fn snapshot_from(device_name: &str, frames: &[(u8, Vec<u8>)]) -> G710LiveSnapshot {
    let mut snapshot = G710LiveSnapshot::empty(device_name);
    for (id, payload) in frames {
        snapshot.frames.push(G710LiveFrame {
            id: *id,
            payload: payload.clone(),
        });
        match decode_live_record(*id, payload) {
            Ok(record::G710Record::Leds(leds)) => {
                snapshot.leds = Some(leds);
                snapshot.m_keys = Some(MKeyState::from_bits(leds));
            }
            Ok(record::G710Record::Backlight(brightness)) => {
                snapshot.backlight_report = Some(brightness);
            }
            Ok(record::G710Record::GameMode(state)) => snapshot.game_mode = Some(state),
            Ok(other) => snapshot
                .notes
                .push(format!("feature {id}: unexpected record {other:?}")),
            Err(e) => snapshot.notes.push(format!("feature {id}: {e}")),
        }
    }
    snapshot
}

/// Decode one live frame with the crate's record decoder.
///
/// The `0x0305` game-mode frame carries its own `0x05` prefix inside the
/// payload, and a Windows GET feature response supplies the id as its first
/// byte separately. A response whose payload already carries the `0x05`
/// decodes as is; a response that framed it outside is reframed before
/// decoding. Both readings are tried, the first that decodes wins; layouts
/// remain `[hypothesis]` until the capture confirms them.
///
/// Crate-internal so the live write session ([`crate::control`]) can decode
/// the game-mode read-back through the same single source of truth.
pub(crate) fn decode_live_record(
    id: u8,
    payload: &[u8],
) -> Result<record::G710Record, crate::error::LegacyError> {
    if id == REPORT_ID_GAME_MODE {
        let whole = record::decode_record(id, payload);
        if whole.is_ok() {
            return whole;
        }
        let mut reframed = vec![REPORT_ID_GAME_MODE];
        reframed.extend_from_slice(payload);
        return record::decode_record(id, &reframed);
    }
    record::decode_record(id, payload)
}

/// The Windows implementation: enumeration and GET feature reports through
/// `async-hid`, which owns the HID handle. No FFI in this crate.
#[cfg(target_os = "windows")]
mod imp {
    use super::{
        FEATURE_ID_BACKLIGHT, FEATURE_ID_LEDS, G710LiveError, G710LiveSnapshot,
        REPORT_ID_GAME_MODE, snapshot_from,
    };
    use crate::{LOGITECH_VENDOR_ID, PRODUCT_ID, USAGE_PAGE};
    use async_hid::{AsyncHidFeatureHandle, HidBackend};
    use futures_lite::{future, stream::StreamExt};

    /// Scratch capacity for one GET feature report. Comfortably above the
    /// longest vendor feature (feature 9 is 13 payload bytes plus its id);
    /// excess is inert, `read_feature_report` truncates to what the device
    /// answers.
    const FEATURE_BUF: usize = 64;

    /// The feature ids the read-only probe GETs, in read order.
    const PROBED_FEATURES: [u8; 3] = [FEATURE_ID_LEDS, FEATURE_ID_BACKLIGHT, REPORT_ID_GAME_MODE];

    pub(super) fn probe() -> Result<G710LiveSnapshot, G710LiveError> {
        // Single-threaded probe: a park-based executor drives the futures, and
        // the Windows backend waits on a thread-pool wait, not an async
        // runtime. No third-party runtime in this crate.
        future::block_on(run())
    }

    async fn run() -> Result<G710LiveSnapshot, G710LiveError> {
        let backend = HidBackend::default();
        let mut devices = Vec::new();
        let mut stream = match backend.enumerate().await {
            Ok(s) => s,
            Err(e) => return Err(G710LiveError::Open(format!("{e:?}"))),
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
            .ok_or(G710LiveError::DeviceNotFound)?;

        // Opening the feature handle is this module's only open. It is a
        // GET-only handle: feature reports in, nothing written, and the OS
        // handle closes on drop.
        let mut handle = match device.open_feature_handle().await {
            Ok(h) => h,
            Err(e) => return Err(G710LiveError::Open(format!("{e:?}"))),
        };
        let mut frames: Vec<(u8, Vec<u8>)> = Vec::new();
        let mut read_notes: Vec<String> = Vec::new();
        for &id in &PROBED_FEATURES {
            let mut buf = vec![0u8; FEATURE_BUF];
            buf[0] = id;
            match handle.read_feature_report(&mut buf).await {
                Ok(0) => read_notes.push(format!("feature {id}: empty response")),
                Ok(n) => frames.push((id, buf[1..n.min(buf.len())].to_vec())),
                Err(e) => read_notes.push(format!("feature {id}: {e:?}")),
            }
        }
        let mut snapshot = snapshot_from(&device.name, &frames);
        // Device-side errors first: they outrank the decode notes.
        snapshot.notes.splice(0..0, read_notes);
        Ok(snapshot)
    }
}

/// Other hosts: the live transport guards the Windows-only path.
#[cfg(not(target_os = "windows"))]
mod imp {
    use super::{G710LiveError, G710LiveSnapshot};

    pub(super) fn probe() -> Result<G710LiveSnapshot, G710LiveError> {
        Err(G710LiveError::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_mode::GameModeState;
    // The feature ids are only re-imported into this module on Windows (the
    // live probe's host); the pure decode tests name them on every host.
    use crate::record::{FEATURE_ID_BACKLIGHT, FEATURE_ID_LEDS};

    const FRAME_GAME_MODE_ON: [u8; 8] = [0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff];

    #[test]
    fn snapshot_decodes_the_spec_frames() {
        let snapshot = snapshot_from(
            "G710",
            &[
                (FEATURE_ID_LEDS, vec![0x30]),
                (FEATURE_ID_BACKLIGHT, vec![0x04]),
                (REPORT_ID_GAME_MODE, FRAME_GAME_MODE_ON.to_vec()),
            ],
        );
        assert_eq!(snapshot.leds, crate::led::decode_leds(&[0x30]).ok());
        assert_eq!(snapshot.m_keys.map(MKeyState::lit_count), Some(2));
        assert_eq!(snapshot.backlight_report, Some(0x04));
        assert_eq!(snapshot.game_mode, Some(GameModeState::On));
        assert!(snapshot.notes.is_empty());
        assert_eq!(
            snapshot.frames,
            vec![
                G710LiveFrame {
                    id: FEATURE_ID_LEDS,
                    payload: vec![0x30]
                },
                G710LiveFrame {
                    id: FEATURE_ID_BACKLIGHT,
                    payload: vec![0x04]
                },
                G710LiveFrame {
                    id: REPORT_ID_GAME_MODE,
                    payload: FRAME_GAME_MODE_ON.to_vec()
                },
            ]
        );
    }

    #[test]
    fn empty_frames_yield_an_empty_snapshot_with_no_notes() {
        let snapshot = snapshot_from("G710", &[]);
        assert_eq!(snapshot.leds, None);
        assert_eq!(snapshot.backlight_report, None);
        assert_eq!(snapshot.game_mode, None);
        assert!(snapshot.frames.is_empty());
        assert!(snapshot.notes.is_empty());
    }

    #[test]
    fn device_errors_become_notes() {
        let snapshot = snapshot_from("G710", &[(REPORT_ID_GAME_MODE, vec![0x00])]);
        assert_eq!(snapshot.game_mode, None);
        assert_eq!(snapshot.notes.len(), 1);
        assert!(
            snapshot.notes[0].starts_with("feature 5:"),
            "note keeps the record context: {:?}",
            snapshot.notes[0]
        );
    }

    #[test]
    fn game_mode_reframes_a_payload_without_the_id_prefix() {
        // Windows GET feature response: the id arrives separately, the
        // payload starts at the state byte.
        assert!(matches!(
            decode_live_record(
                REPORT_ID_GAME_MODE,
                &[0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff]
            ),
            Ok(record::G710Record::GameMode(GameModeState::On))
        ));
    }

    #[test]
    fn game_mode_accepts_a_payload_that_carries_its_own_prefix() {
        // The live frame on its own: payload starts with the `0x05`.
        assert!(matches!(
            decode_live_record(
                REPORT_ID_GAME_MODE,
                &[0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff]
            ),
            Ok(record::G710Record::GameMode(GameModeState::On))
        ));
    }

    /// The documented 7-byte write frame (g710-hidpp10-ids.md, row 7;
    /// hw-g710-live.md) reaches the decoder both as the whole frame
    /// and, after reframing the id that a Windows GET supplies
    /// outside the payload, as the same 7 bytes.
    #[test]
    fn game_mode_accepts_the_documented_7_byte_frame_either_way() {
        let frame7 = [0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff];
        // The whole frame: the payload starts with its own `0x05`.
        assert!(matches!(
            decode_live_record(REPORT_ID_GAME_MODE, &frame7),
            Ok(record::G710Record::GameMode(GameModeState::On))
        ));
        // The reframed payload: the id arrives separately, and the
        // reframing answers the documented 7 bytes.
        assert!(matches!(
            decode_live_record(
                REPORT_ID_GAME_MODE,
                &[0x01, 0x19, 0x49, 0x51, 0xff, 0xff]
            ),
            Ok(record::G710Record::GameMode(GameModeState::On))
        ));
    }

    #[test]
    fn game_mode_rejects_malformed_frames_either_way() {
        use crate::error::LegacyError;
        // A two-byte frame and an empty frame both break the documented
        // length of the `0x0305` frame, before or after reframing.
        for payload in [&[][..], &[0x01, 0x02][..]] {
            assert!(matches!(
                decode_live_record(REPORT_ID_GAME_MODE, payload),
                Err(LegacyError::BadLength { .. })
            ));
        }
    }
}
