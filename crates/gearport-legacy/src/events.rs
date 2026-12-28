//! Report 3: G/M key events. [hypothesis]
//!
//! Per jk8978/logitech-g710-macos cited in `g710-hidpp10-ids.md` (row 3),
//! report 3 carries key events in 4 bytes: `KEY_MACRO1-6` for G1-G6,
//! `KEY_MACRO_PRESET1-3` for M1-M3, `KEY_MACRO_RECORD_START` for M-R. The
//! exact bit layout is unconfirmed by capture, so this module decodes the
//! documented per-byte interpretation and rejects any other length.

use crate::error::LegacyError;

/// Byte length of report 3 (g710-hidpp10-ids.md, row 3).
pub const REPORT3_LEN: usize = 4;

/// Which key a report-3 event refers to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key3Event {
    /// `KEY_MACRO1-6`: G1-G6 pressed.
    GKey(u8),
    /// `KEY_MACRO_PRESET1-3`: profile layer M1-M3 toggled.
    MKey(u8),
    /// `KEY_MACRO_RECORD_START`: macro recording started (M-R).
    RecordStart,
}

/// A decoded report-3 payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report3 {
    event: Key3Event,
}

impl Report3 {
    /// Decode one report-3 input payload.
    ///
    /// # Errors
    ///
    /// [`LegacyError::BadLength`] when the payload is not exactly
    /// [`REPORT3_LEN`] bytes; [`LegacyError::UnknownCode`] when the event
    /// byte is none of the documented macro codes (unknown bytes must never
    /// decode silently).
    pub fn decode(payload: &[u8]) -> Result<Self, LegacyError> {
        if payload.len() != REPORT3_LEN {
            return Err(LegacyError::BadLength {
                expected: REPORT3_LEN,
                got: payload.len(),
            });
        }
        // [hypothesis] The spec documents the three event families but not
        // the exact byte positions; decode the leading code byte, the only
        // position the external drivers agree on.
        let code = payload[0];
        let event = match code {
            0x01..=0x06 => Key3Event::GKey(code - 0x01 + 1),
            0x11..=0x13 => Key3Event::MKey(code - 0x11 + 1),
            0x21 => Key3Event::RecordStart,
            other => {
                return Err(LegacyError::UnknownCode {
                    context: "report 3 event",
                    code: other,
                });
            }
        };
        Ok(Self { event })
    }

    /// Which key or action the event refers to.
    #[must_use]
    pub const fn event(&self) -> Key3Event {
        self.event
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_g_key_events() {
        for index in 1u8..=6 {
            let report = Report3::decode(&[index - 1 + 1, 0, 0, 0]).expect("G key decodes");
            assert_eq!(report.event(), Key3Event::GKey(index));
        }
    }

    #[test]
    fn decodes_m_key_events() {
        for index in 1u8..=3 {
            let report = Report3::decode(&[0x10 + index, 0, 0, 0]).expect("M key decodes");
            assert_eq!(report.event(), Key3Event::MKey(index));
        }
    }

    #[test]
    fn decodes_record_start() {
        let report = Report3::decode(&[0x21, 0, 0, 0]).expect("M-R decodes");
        assert_eq!(report.event(), Key3Event::RecordStart);
    }

    #[test]
    fn rejects_short_payloads() {
        let err = Report3::decode(&[0x01, 0x02]).expect_err("short payload must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: 4,
                got: 2
            }
        );
    }

    #[test]
    fn rejects_long_payloads() {
        assert!(matches!(
            Report3::decode(&[0x01, 0, 0, 0, 0]),
            Err(LegacyError::BadLength { .. })
        ));
    }

    #[test]
    fn rejects_unknown_event_codes() {
        let err = Report3::decode(&[0xff, 0, 0, 0]).expect_err("unknown code must fail");
        assert_eq!(
            err,
            LegacyError::UnknownCode {
                context: "report 3 event",
                code: 0xff
            }
        );
    }

    #[test]
    fn sibling_code_ranges_do_not_collide() {
        // 0x06 is G6, not an M key; 0x13 is M3; boundaries must not overlap.
        assert_eq!(
            Report3::decode(&[0x06, 0, 0, 0]).expect("G6").event(),
            Key3Event::GKey(6)
        );
        assert_eq!(
            Report3::decode(&[0x13, 0, 0, 0]).expect("M3").event(),
            Key3Event::MKey(3)
        );
        assert!(
            Report3::decode(&[0x07, 0, 0, 0]).is_err(),
            "gap code 0x07 must fail"
        );
    }
}
