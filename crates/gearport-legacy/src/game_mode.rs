//! Game-mode state, the `0x0305` report.
//!
//! The live G710+ answers the feature-5 GET with an 8-byte frame
//! `05 [game mode] 19 49 51 ff ff ff` (`docs/reports/hw-g710-live.md`,
//! 2026-12-28 run). That settles the contradiction in
//! `g710-hidpp10-ids.md` row 7: the row enumerates 8 tokens and the
//! frame is 8 bytes; the "7 bytes" text of the same row was the typo.
//! The 7-byte frame this module used to hold is rejected, not
//! accepted: the length is checked first, so a 7-byte payload fails
//! with [`crate::error::LegacyError::BadLength`].
//!
//! The frame is self-framing: its first byte is its own report id
//! `0x05`. The state byte is index 1: `0x00` = off, any other value =
//! on. The suffix `49 51 ff ff ff` and the prefix `05 .. 19` are
//! hardware-confirmed; the state byte's value domain beyond off/on is
//! still per the K900/g710 documentation.

/// Byte length of the game-mode report frame, as the live G710+
/// answers it (`docs/reports/hw-g710-live.md`).
pub const GAME_MODE_REPORT_LEN: usize = 8;
/// Fixed prefix of the frame: `0x05`, one byte of state, `0x19`.
/// Shared with the write side (`crate::encode`) so decoder and encoder
/// build and validate the same bytes.
pub(crate) const PREFIX: [u8; 3] = [0x05, 0x00, 0x19];
/// Fixed suffix of the frame: `0x49 0x51 0xff 0xff 0xff`. Shared with
/// the write side (`crate::encode`).
pub(crate) const SUFFIX: [u8; 5] = [0x49, 0x51, 0xff, 0xff, 0xff];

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
/// The frame is exactly [`GAME_MODE_REPORT_LEN`] bytes. The former
/// 7-byte layout is rejected with [`LegacyError::BadLength`]: the live
/// keyboard answers 8 bytes.
///
/// # Errors
///
/// [`LegacyError::BadLength`] when the frame is not exactly
/// [`GAME_MODE_REPORT_LEN`] bytes; [`LegacyError::UnknownCode`] when the
/// prefix or suffix bytes deviate from the documented
/// `05 .. 19 49 51 ff ff ff`.
pub fn decode_game_mode(payload: &[u8]) -> Result<GameModeState, crate::error::LegacyError> {
    use crate::error::LegacyError;
    if payload.len() != GAME_MODE_REPORT_LEN {
        return Err(LegacyError::BadLength {
            expected: GAME_MODE_REPORT_LEN,
            got: payload.len(),
        });
    }
    if payload[0] != PREFIX[0] || payload[2] != PREFIX[2] {
        return Err(LegacyError::UnknownCode {
            context: "game mode prefix",
            code: payload[2],
        });
    }
    if payload[3..] != SUFFIX {
        return Err(LegacyError::UnknownCode {
            context: "game mode frame",
            code: payload[3],
        });
    }
    let state = if payload[1] == 0 {
        GameModeState::Off
    } else {
        GameModeState::On
    };
    Ok(state)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::LegacyError;

    /// The frame the live G710+ answers with game mode on:
    /// `05 01 19 49 51 ff ff ff` (`docs/reports/hw-g710-live.md`).
    const FRAME_ON: [u8; GAME_MODE_REPORT_LEN] = [0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff, 0xff];

    /// The frame this module used to hold before the live run:
    /// `05 01 19 49 51 ff ff` (7 bytes). Kept only to pin the
    /// rejection, never decoded.
    const LEGACY_FRAME_ON: [u8; 7] = [0x05, 0x01, 0x19, 0x49, 0x51, 0xff, 0xff];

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
    fn rejects_the_seven_byte_frame() {
        // The decision, pinned: the live keyboard answers 8 bytes, so
        // the 7-byte frame is a length error, never a silent decode.
        let err = decode_game_mode(&LEGACY_FRAME_ON).expect_err("7-byte frame must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: 8,
                got: 7
            }
        );
    }

    #[test]
    fn rejects_wrong_length() {
        let err = decode_game_mode(&FRAME_ON[..6]).expect_err("short frame must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: 8,
                got: 6
            }
        );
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
