//! Game-mode state, the `0x0305` report. [hypothesis]
//!
//! Per the K900/g710 README cited in `g710-hidpp10-ids.md` (row 7), game mode
//! is reported over the frame `05 [game mode] 19 49 51 ff ff ff`, the Windows
//! path of LGS. The row enumerates 8 tokens while calling the frame 7 bytes;
//! the documented write frame is the 7-byte `05 [game mode] 19 49 51 ff ff`,
//! and the live keyboard answers the GET with the full 8-byte form
//! (`hw-g710-live.md`, `hw-g710-write.md`). [`decode_game_mode`] accepts both
//! forms; the capture (g710-usbpcap-plan.md, scenario F) decides the final
//! layout. The Linux path only suppresses the Win key in the driver, so this
//! decode is a Windows-side hypothesis pending USBPcap.

/// Byte length of the game-mode report frame as the write path sends it
/// (g710-hidpp10-ids.md, row 7): the documented layout is 7 bytes. The live
/// keyboard's GET answers the 8-byte form; [`decode_game_mode`] accepts
/// both. [hypothesis] The capture decides the final layout.
pub const GAME_MODE_REPORT_LEN: usize = 7;
/// Fixed prefix of the frame: `0x05`, one byte of state, `0x19`.
/// Shared with the write side (`crate::encode`) so decoder and encoder
/// build and validate the same bytes.
pub(crate) const PREFIX: [u8; 3] = [0x05, 0x00, 0x19];
/// Fixed suffix of the frame: `0x49 0x51 0xff 0xff`. Per
/// g710-hidpp10-ids.md, row 7 the frame is 7 bytes; the enumeration
/// there carries one extra trailing `0xff`, which the spec text itself
/// contradicts. [hypothesis] Capture decides the final suffix. Shared with
/// the write side (`crate::encode`).
pub(crate) const SUFFIX: [u8; 4] = [0x49, 0x51, 0xff, 0xff];

/// Whether game mode is engaged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameModeState {
    /// Game mode off (`state` byte 0).
    Off,
    /// Game mode on (any non-zero `state` byte).
    On,
}

/// Decode the game-mode state byte of a `0x0305` report.
///
/// Accepts the documented 7-byte write frame `05 [state] 19 49 51 ff ff`
/// and the 8-byte form the live keyboard answers on the GET
/// (`05 [state] 19 49 51 ff ff ff`, K900/g710 row 7, `hw-g710-live.md`):
/// the trailing `0xff` is the only difference. The state byte decides On
/// (any non-zero) or Off (zero) either way.
///
/// # Errors
///
/// [`LegacyError::BadLength`] when the frame is not 7 or 8 bytes;
/// [`LegacyError::UnknownCode`] when the prefix or suffix bytes deviate
/// from the documented `05 .. 19 49 51 ff ff`.
pub fn decode_game_mode(payload: &[u8]) -> Result<GameModeState, crate::error::LegacyError> {
    use crate::error::LegacyError;
    if payload.len() != GAME_MODE_REPORT_LEN && payload.len() != GAME_MODE_REPORT_LEN + 1 {
        return Err(LegacyError::BadLength {
            expected: GAME_MODE_REPORT_LEN,
            got: payload.len(),
        });
    }
    let state = if payload[1] == 0 {
        GameModeState::Off
    } else {
        GameModeState::On
    };
    if payload[0] != PREFIX[0] || payload[2] != PREFIX[2] {
        return Err(LegacyError::UnknownCode {
            context: "game mode prefix",
            code: payload[2],
        });
    }
    if payload[3..7] != SUFFIX || (payload.len() == 8 && payload[7] != 0xff) {
        return Err(LegacyError::UnknownCode {
            context: "game mode frame",
            code: payload[3],
        });
    }
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::LegacyError;

    /// The documented frame with game mode on: `05 01 19 49 51 ff ff ff`.
    /// g710-hidpp10-ids.md, row 7 says "7 bytes" and enumerates the same
    /// seven bytes; a trailing token is a typo in the enumeration. The
    /// length follows the spec text. [hypothesis] Capture (§5, scenario 5)
    /// decides the final layout.
    const FRAME_ON: [u8; GAME_MODE_REPORT_LEN] = [0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff];

    #[test]
    fn decodes_game_mode_on() {
        assert_eq!(decode_game_mode(&FRAME_ON), Ok(GameModeState::On));
    }

    #[test]
    fn decodes_game_mode_off() {
        let mut frame = FRAME_ON;
        frame[1] = 0x00;
        assert_eq!(decode_game_mode(&frame), Ok(GameModeState::Off));
    }

    #[test]
    fn any_nonzero_state_byte_is_on() {
        let mut frame = FRAME_ON;
        frame[1] = 0x02;
        assert_eq!(decode_game_mode(&frame), Ok(GameModeState::On));
    }

    #[test]
    fn rejects_wrong_length() {
        let err = decode_game_mode(&FRAME_ON[..6]).expect_err("short frame must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: 7,
                got: 6
            }
        );
    }

    /// The live keyboard answers the game-mode GET with the 8-byte form
    /// (`hw-g710-live.md`, `hw-g710-write.md`): the trailing `0xff` is
    /// the only difference from the documented write frame.
    #[test]
    fn decodes_the_live_8_byte_frame() {
        let mut frame = FRAME_ON.to_vec();
        frame.push(0xff);
        assert_eq!(decode_game_mode(&frame), Ok(GameModeState::On));
        frame[1] = 0x00;
        assert_eq!(decode_game_mode(&frame), Ok(GameModeState::Off));
    }

    /// The 8th byte must be `0xff`: a different trailing byte is a
    /// frame the spec does not document.
    #[test]
    fn rejects_an_8_byte_frame_with_a_wrong_trailing_byte() {
        let mut frame = FRAME_ON.to_vec();
        frame.push(0x00);
        assert!(matches!(
            decode_game_mode(&frame),
            Err(LegacyError::UnknownCode { .. })
        ));
    }

    #[test]
    fn rejects_bad_prefix() {
        let mut frame = FRAME_ON;
        frame[0] = 0x06;
        let err = decode_game_mode(&frame).expect_err("bad first byte must fail");
        assert!(matches!(err, LegacyError::UnknownCode { .. }));
    }

    #[test]
    fn rejects_bad_suffix() {
        let mut frame = FRAME_ON;
        frame[4] = 0x00;
        assert!(matches!(
            decode_game_mode(&frame),
            Err(LegacyError::UnknownCode { .. })
        ));
    }
}
