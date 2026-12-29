//! Raw G710+ report dispatch. [hypothesis]
//!
//! The decoders in this crate each take the payload of one report. This module
//! adds the report-level envelope described in `docs/specs/g710-protocol.md`
//! sections 4-6 and `docs/specs/g710-hidpp10-ids.md` section 2:
//!
//! - report id `3`: G1-G6 / M1-M3 / M-R key events (4-byte payload),
//! - feature id `6`: LED state for M1-M3 and M-R (`leds << 4`),
//! - feature id `8`: backlight brightness byte,
//! - feature id `9`: G-key mapping (2 bytes per key) or the 13-zero
//!   mirroring-disable payload,
//! - report id `5`: the `0x0305` game-mode frame `05 [mode] 19 49 51
//!   ff ff ff`, 8 bytes as the live G710+ answers it.
//!
//! Every layout is marked `[hypothesis]` in the spec until the USBPcap capture
//! confirms it; unknown ids and malformed payloads are errors, never silent
//! fallbacks.

use crate::error::LegacyError;
use crate::events::Report3;
use crate::game_mode::{GameModeState, decode_game_mode};
use crate::led::{LedBits, decode_leds};
use crate::mapping::{GKeyMapping, decode_gkey_mapping, is_mirror_disabled};

/// Report id of the G/M key-event input report (`KEY_MACRO*`), 4 bytes.
pub const REPORT_ID_KEY_EVENTS: u8 = 3;
/// Report id of the game-mode `0x0305` frame (leading `0x05` of the frame).
pub const REPORT_ID_GAME_MODE: u8 = 5;
/// Feature id of the M1-M3 / M-R LED state report.
pub const FEATURE_ID_LEDS: u8 = 6;
/// Feature id of the backlight brightness report.
pub const FEATURE_ID_BACKLIGHT: u8 = 8;
/// Feature id of the G-key mapping report.
pub const FEATURE_ID_GKEY_MAPPING: u8 = 9;

/// One decoded G710+ vendor record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum G710Record {
    /// Report 3: a G1-G6, M1-M3 or M-R key event.
    KeyEvent(Report3),
    /// Feature 6: the LED nibble for M1-M3 and M-R.
    Leds(LedBits),
    /// Feature 8: the raw backlight brightness byte. The firmware GET response
    /// always returns its default (see [`crate::BacklightCache`]), so callers
    /// must not treat this byte as authoritative after a local set.
    Backlight(u8),
    /// Feature 9: a 2-bytes-per-key G-key mapping table.
    GKeyMapping(Vec<GKeyMapping>),
    /// Feature 9: the 13-zero payload that disables G-key mirroring into the
    /// number row.
    MirrorDisabled,
    /// Report `0x0305` (`0x05`): game-mode state on the Windows path.
    GameMode(GameModeState),
}

/// Decode one vendor record from its report/feature id and payload.
///
/// The payload excludes the id byte; use [`decode_report`] when the report
/// carries its id as its first byte.
///
/// # Errors
///
/// [`LegacyError::UnknownCode`] when `id` is none of the documented report or
/// feature ids, plus whatever the per-report decoder rejects (wrong payload
/// length, unknown event code, malformed game-mode prefix or suffix).
pub fn decode_record(id: u8, payload: &[u8]) -> Result<G710Record, LegacyError> {
    match id {
        REPORT_ID_KEY_EVENTS => Report3::decode(payload).map(G710Record::KeyEvent),
        REPORT_ID_GAME_MODE => decode_game_mode(payload).map(G710Record::GameMode),
        FEATURE_ID_LEDS => decode_leds(payload).map(G710Record::Leds),
        FEATURE_ID_BACKLIGHT => {
            let Some(&brightness) = payload.first() else {
                return Err(LegacyError::BadLength {
                    expected: 1,
                    got: 0,
                });
            };
            Ok(G710Record::Backlight(brightness))
        }
        FEATURE_ID_GKEY_MAPPING => {
            if is_mirror_disabled(payload) {
                Ok(G710Record::MirrorDisabled)
            } else {
                decode_gkey_mapping(payload).map(G710Record::GKeyMapping)
            }
        }
        other => Err(LegacyError::UnknownCode {
            context: "G710 report id",
            code: other,
        }),
    }
}

/// Decode one vendor record whose first byte is its report/feature id.
///
/// # Errors
///
/// [`LegacyError::BadLength`] when the report is empty, plus everything
/// [`decode_record`] rejects.
pub fn decode_report(report: &[u8]) -> Result<G710Record, LegacyError> {
    let Some((&id, payload)) = report.split_first() else {
        return Err(LegacyError::BadLength {
            expected: 1,
            got: 0,
        });
    };
    decode_record(id, payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Key3Event;

    #[test]
    fn dispatches_every_documented_id() {
        let key = decode_report(&[3, 0x01, 0, 0, 0]).expect("G1 event decodes");
        assert!(matches!(
            key,
            G710Record::KeyEvent(report) if report.event() == Key3Event::GKey(1)
        ));

        assert_eq!(
            decode_record(FEATURE_ID_LEDS, &[0x30]).expect("LEDs decode"),
            G710Record::Leds(decode_leds(&[0x30]).expect("nibble"))
        );
        assert_eq!(
            decode_record(FEATURE_ID_BACKLIGHT, &[0x04]).expect("brightness decodes"),
            G710Record::Backlight(0x04)
        );
        assert_eq!(
            decode_record(FEATURE_ID_GKEY_MAPPING, &[0x00; 13]).expect("mirror disable"),
            G710Record::MirrorDisabled
        );
        assert!(matches!(
            decode_record(FEATURE_ID_GKEY_MAPPING, &[0x3a, 0x00, 0x3b, 0x00])
                .expect("mapping decodes"),
            G710Record::GKeyMapping(entries) if entries.len() == 2
        ));
        assert_eq!(
            decode_record(
                REPORT_ID_GAME_MODE,
                &[0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff]
            )
            .expect("game mode decodes"),
            G710Record::GameMode(GameModeState::On)
        );
    }

    #[test]
    fn rejects_unknown_id_and_empty_report() {
        assert_eq!(
            decode_record(0x42, &[]),
            Err(LegacyError::UnknownCode {
                context: "G710 report id",
                code: 0x42
            })
        );
        assert_eq!(
            decode_report(&[]),
            Err(LegacyError::BadLength {
                expected: 1,
                got: 0
            })
        );
    }

    #[test]
    fn rejects_empty_backlight_payload() {
        assert_eq!(
            decode_record(FEATURE_ID_BACKLIGHT, &[]),
            Err(LegacyError::BadLength {
                expected: 1,
                got: 0
            })
        );
    }
}
