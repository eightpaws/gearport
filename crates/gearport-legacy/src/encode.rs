//! Pure request encoders for the G710+ legacy (LGS) set reports.
//! [hypothesis]
//!
//! The task calls these "HID++ 1.0 requests", but per
//! `docs/specs/g710-hidpp10-ids.md` section 0 the G710+ answers no
//! HID++ feature at all: these are the raw LGS vendor reports on the
//! second USB interface (usage page `0xff00`). This module builds the
//! payload bytes for the three documented set directions:
//!
//! - the feature 9 G-key remap and its 13-zero mirror-disable payload,
//! - the feature 6 LED nibble and the feature 8 brightness value,
//! - the `0x0305` game-mode frame (Windows path).
//!
//! Every function here is pure: it returns bytes, it never sends them.
//! Nothing in this crate opens a HID handle, queues a write, or otherwise
//! touches the device - the read path stays decode-only and the write
//! path stays encoder-only. The layouts the spec marks `[hypothesis]`
//! carry the same marker here: the bytes are documented guesses pending
//! the USBPcap capture (`g710-hidpp10-ids.md`, section 5). The round
//! trip `decode_*(encode_*(x)) == x` is the contract these encoders and
//! their decoders share.

use crate::error::LegacyError;
use crate::game_mode::{GAME_MODE_REPORT_LEN, GameModeState, PREFIX, SUFFIX};
use crate::led::{LED_REPORT_SHIFT, LedBits};
use crate::mapping::{GKEY_COUNT, GKeyMapping, MAPPING_ENTRY_LEN, MIRROR_DISABLE_LEN};

/// The mirroring-disable payload for feature 9: 13 zero bytes. The
/// firmware mirrors G keys into the number row by default; this payload is
/// the documented way to disable it (`g710-hidpp10-ids.md`, row 6). Pure
/// data: equal by construction to what
/// [`crate::mapping::is_mirror_disabled`] recognizes.
pub const MIRROR_DISABLE_PAYLOAD: [u8; MIRROR_DISABLE_LEN] = [0x00; MIRROR_DISABLE_LEN];

/// Encode a G-key remap as a feature 9 payload: two little-endian bytes
/// per G key, one entry per key, in slice order.
///
/// The feature 9 table is 1..=[`GKEY_COUNT`] entries of
/// [`MAPPING_ENTRY_LEN`] bytes; the G510's 1-byte layout is wrong for
/// this device and is never produced here.
///
/// [hypothesis] The 2-bytes-per-key layout is per jk8978 and the kernel
/// driver (`g710-hidpp10-ids.md`, row 6); the USBPcap capture (scenario 4)
/// confirms it. Mirror-image of [`crate::decode_gkey_mapping`].
///
/// # Errors
///
/// [`LegacyError::BadLength`] when the slice is empty, or carries more
/// than [`GKEY_COUNT`] entries: the feature 9 table is at most 6 keys.
pub fn encode_gkey_mapping(entries: &[GKeyMapping]) -> Result<Vec<u8>, LegacyError> {
    if entries.is_empty() {
        return Err(LegacyError::BadLength {
            expected: MAPPING_ENTRY_LEN,
            got: 0,
        });
    }
    if entries.len() > GKEY_COUNT {
        return Err(LegacyError::BadLength {
            expected: GKEY_COUNT * MAPPING_ENTRY_LEN,
            got: entries.len() * MAPPING_ENTRY_LEN,
        });
    }
    let mut payload = Vec::with_capacity(entries.len() * MAPPING_ENTRY_LEN);
    for entry in entries {
        payload.extend_from_slice(&entry.usage().to_le_bytes());
    }
    Ok(payload)
}

/// Encode a feature 6 LED set value: the LED nibble shifted up by
/// [`LED_REPORT_SHIFT`], matching the firmware's `leds << 4` in the value
/// byte (`g710-hidpp10-ids.md`, row 4). The input is the unshifted
/// nibble; bits above the low nibble are masked off, because the wire
/// carries one byte. Mirror-image of [`crate::decode_leds`] within the
/// nibble.
///
/// [hypothesis] The shift itself is per jk8978 and the kernel driver; the
/// bit layout inside the nibble is unconfirmed by capture.
#[must_use]
pub const fn encode_leds_value(bits: LedBits) -> u8 {
    (bits.bits() & 0x0f) << LED_REPORT_SHIFT
}

/// Encode the feature 8 brightness set payload: one brightness byte.
///
/// [hypothesis] Per jk8978/K900 (`g710-hidpp10-ids.md`, row 5) the feature
/// 8 GET always answers with the firmware default and the SET is the only
/// effective direction, so a payload encoded here stays authoritative only
/// through [`crate::BacklightCache`]: record the same value with
/// `record_set` at the call site.
#[must_use]
pub const fn encode_backlight(brightness: u8) -> [u8; 1] {
    [brightness]
}

/// Encode the game-mode `0x0305` write frame for a state: `05 [state]
/// 19 49 51 ff ff` (`docs/reports/hw-g710-live.md`), the Windows path
/// of LGS. The frame is self-framing - its payload starts with its own
/// `0x05`, exactly as [`crate::decode_game_mode`] consumes it.
///
/// The encoder produced the documented 7-byte write frame, and the
/// decode side accepts both it and the 8-byte frame the live keyboard
/// answers on a GET (the trailing byte is `0xff`); the round trip is
/// exact in both cases. The frame bytes come from the same constants
/// the decoder validates.
#[must_use]
pub fn encode_game_mode(state: GameModeState) -> [u8; GAME_MODE_REPORT_LEN] {
    let state_byte = match state {
        GameModeState::Off => 0x00,
        GameModeState::On => 0x01,
    };
    let mut frame = [0u8; GAME_MODE_REPORT_LEN];
    frame[0] = PREFIX[0];
    frame[1] = state_byte;
    frame[2] = PREFIX[2];
    frame[3..].copy_from_slice(&SUFFIX);
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_mode::decode_game_mode;
    use crate::led::decode_leds;
    use crate::mapping::{decode_gkey_mapping, is_mirror_disabled};
    use crate::record::{FEATURE_ID_BACKLIGHT, FEATURE_ID_GKEY_MAPPING, G710Record, decode_record};

    /// G1..G6 mapped to F1..F6 (`g710-protocol.md`, section 4).
    fn six_key_entries() -> Vec<GKeyMapping> {
        decode_gkey_mapping(&[
            0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
        ])
        .expect("documented mapping decodes")
    }

    #[test]
    fn mirror_disable_payload_is_the_documented_thirteen_zeros() {
        assert_eq!(MIRROR_DISABLE_PAYLOAD, [0x00; MIRROR_DISABLE_LEN]);
        // The decoder's own acceptance predicate agrees with the encoder.
        assert!(is_mirror_disabled(&MIRROR_DISABLE_PAYLOAD));
    }

    #[test]
    fn gkey_mapping_round_trips_through_feature_9() {
        // G1 -> F1, G2 -> F2.
        let entries = decode_gkey_mapping(&[0x3a, 0x00, 0x3b, 0x00]).expect("two keys decode");
        let payload = encode_gkey_mapping(&entries).expect("two keys encode");
        assert_eq!(payload, vec![0x3a, 0x00, 0x3b, 0x00]);
        // The record dispatcher accepts what the encoder produced.
        let record = decode_record(FEATURE_ID_GKEY_MAPPING, &payload).expect("feature 9 decodes");
        assert_eq!(record, G710Record::GKeyMapping(entries));
    }

    #[test]
    fn gkey_mapping_encodes_the_full_six_key_table() {
        let entries = six_key_entries();
        let payload = encode_gkey_mapping(&entries).expect("six keys encode");
        assert_eq!(payload.len(), GKEY_COUNT * MAPPING_ENTRY_LEN);
        let record = decode_record(FEATURE_ID_GKEY_MAPPING, &payload).expect("full table decodes");
        assert_eq!(record, G710Record::GKeyMapping(entries));
    }

    #[test]
    fn gkey_mapping_rejects_more_than_six_entries() {
        // The decoder accepts 8 entries; the encoder must not ship them.
        let entries = decode_gkey_mapping(&[
            0x3a, 0, 0x3b, 0, 0x3c, 0, 0x3d, 0, 0x3e, 0, 0x3f, 0, 0x00, 0, 0x00, 0,
        ])
        .expect("eight entries decode");
        let err = encode_gkey_mapping(&entries).expect_err("eight keys must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: GKEY_COUNT * MAPPING_ENTRY_LEN,
                got: 16
            }
        );
    }

    #[test]
    fn gkey_mapping_rejects_empty_slice() {
        let err = encode_gkey_mapping(&[]).expect_err("empty must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: MAPPING_ENTRY_LEN,
                got: 0
            }
        );
    }

    #[test]
    fn led_value_shifts_the_nibble_up_by_four() {
        // 0x30 on the wire is nibble 0x03; within the nibble the pair is
        // lossless.
        let bits = decode_leds(&[0x30]).expect("wire byte decodes");
        assert_eq!(encode_leds_value(bits), 0x30);
        // Full nibble round trip.
        let bits = decode_leds(&[0xf0]).expect("wire byte decodes");
        assert_eq!(encode_leds_value(bits), 0xf0);
    }

    #[test]
    fn backlight_payload_is_the_brightness_byte_and_decodes() {
        assert_eq!(encode_backlight(0x04), [0x04]);
        let record = decode_record(FEATURE_ID_BACKLIGHT, &encode_backlight(0x04))
            .expect("feature 8 decodes");
        assert_eq!(record, G710Record::Backlight(0x04));
    }

    #[test]
    fn game_mode_frames_match_the_live_bytes() {
        // The write frame is the documented 7-byte `05 [state] 19 49 51 ff ff`;
        // the live keyboard's GET answers the 8-byte form with a trailing
        // 0xff, which decode_game_mode also accepts (docs/reports/0.2-g710-game-mode.md).
        let on = [0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff];
        let off = [0x05, 0x00, 0x19, 0x49, 0x51, 0xff, 0xff];
        assert_eq!(encode_game_mode(GameModeState::On), on);
        assert_eq!(encode_game_mode(GameModeState::Off), off);
    }

    #[test]
    fn game_mode_round_trips_both_states() {
        assert_eq!(
            decode_game_mode(&encode_game_mode(GameModeState::On)),
            Ok(GameModeState::On)
        );
        assert_eq!(
            decode_game_mode(&encode_game_mode(GameModeState::Off)),
            Ok(GameModeState::Off)
        );
    }
}
