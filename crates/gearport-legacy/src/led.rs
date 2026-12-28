//! Feature 6: LED state for M1-M3 and M-R. [hypothesis]
//!
//! Per jk8978/logitech-g710-macos cited in `g710-hidpp10-ids.md` (row 4),
//! the LED state travels in feature 6 value 0 as `leds << 4`. The bit
//! layout of `leds` itself is unconfirmed by capture; the decode below keeps
//! the raw nibble and rejects frames shorter than the value byte.

use crate::error::LegacyError;

/// Shift applied by the firmware to the LED nibble (g710-hidpp10-ids.md, row 4).
pub const LED_REPORT_SHIFT: u32 = 4;

/// The LED nibble of feature 6, shifted back to `0..=0x0f`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LedBits(u8);

impl LedBits {
    /// The unshifted LED nibble.
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
}

/// Decode the LED byte of a feature 6 report.
///
/// # Errors
///
/// [`LegacyError::BadLength`] when the payload is empty.
pub fn decode_leds(payload: &[u8]) -> Result<LedBits, LegacyError> {
    let Some(&value) = payload.first() else {
        return Err(LegacyError::BadLength {
            expected: 1,
            got: 0,
        });
    };
    Ok(LedBits(value >> LED_REPORT_SHIFT))
}

/// Which of the three profile layers (or M-R) is lit, derived from a
/// [`LedBits`] nibble. [hypothesis] The per-bit assignment of M1/M2/M3/M-R
/// inside the nibble is the part without capture confirmation; this view only
/// reports which bits are set, without guessing their meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MKeyState {
    lit_count: u32,
}

impl MKeyState {
    /// Count the lit LEDs in the nibble.
    #[must_use]
    pub const fn lit_count(self) -> u32 {
        self.lit_count
    }

    /// Whether the nibble is entirely dark.
    #[must_use]
    pub const fn all_off(self) -> bool {
        self.lit_count == 0
    }

    /// Build from the raw nibble.
    #[must_use]
    pub const fn from_bits(bits: LedBits) -> Self {
        Self {
            lit_count: bits.bits().count_ones(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shifts_back_the_reported_nibble() {
        // 0x30 = 0b0011_0000 -> nibble 0b0011.
        assert_eq!(decode_leds(&[0x30]), Ok(LedBits(0x03)));
    }

    #[test]
    fn dark_nibble_decodes_to_zero() {
        assert_eq!(decode_leds(&[0x00]), Ok(LedBits(0x00)));
    }

    #[test]
    fn full_nibble_decodes_to_f() {
        assert_eq!(decode_leds(&[0xf0]), Ok(LedBits(0x0f)));
    }

    #[test]
    fn rejects_empty_payload() {
        let err = decode_leds(&[]).expect_err("empty payload must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: 1,
                got: 0
            }
        );
    }

    #[test]
    fn m_key_state_counts_lit_bits() {
        let state = MKeyState::from_bits(LedBits(0b0101));
        assert_eq!(state.lit_count(), 2);
        assert!(!state.all_off());
        assert!(MKeyState::from_bits(LedBits(0)).all_off());
    }
}
