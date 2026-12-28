//! Feature 9: G-key mapping. [hypothesis]
//!
//! Per jk8978/logitech-g710-macos cited in `g710-hidpp10-ids.md` (row 6),
//! feature 9 maps G keys at 2 bytes per key (not 1 as on the G510), and 13
//! zero bytes disable the default G-key to number-row mirroring. The
//! mirroring is enabled by firmware; disabling it is a set-side action. This
//! module decodes the observed mapping state read-only.

use crate::error::LegacyError;

/// Bytes in the all-zero mirroring-disable payload (g710-hidpp10-ids.md, row 6).
pub const MIRROR_DISABLE_LEN: usize = 13;
/// Bytes per G-key mapping entry: 2 (not 1 as on the G510).
pub const MAPPING_ENTRY_LEN: usize = 2;
/// G keys on the device (g710-protocol.md, section 4).
pub const GKEY_COUNT: usize = 6;

/// One decoded G-key mapping entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GKeyMapping {
    key: u8,
    usage: u16,
}

impl GKeyMapping {
    /// G key index, 1..=6.
    #[must_use]
    pub const fn key(self) -> u8 {
        self.key
    }

    /// The HID usage the key is mapped to (USB usage codes per
    /// `g710-protocol.md`, section 4: `0x003a`..=`0x003f` are F1..F6).
    #[must_use]
    pub const fn usage(self) -> u16 {
        self.usage
    }
}

/// Decode the feature 9 mapping payload: a sequence of 2-byte entries, one
/// per G key.
///
/// # Errors
///
/// [`LegacyError::BadLength`] when the payload length is not a multiple of
/// [`MAPPING_ENTRY_LEN`] or empty. Individual usage values are passed
/// through unrestricted: unknown usages are not this decoder's business.
pub fn decode_gkey_mapping(payload: &[u8]) -> Result<Vec<GKeyMapping>, LegacyError> {
    if payload.is_empty() {
        return Err(LegacyError::BadLength {
            expected: MAPPING_ENTRY_LEN,
            got: 0,
        });
    }
    if !payload.len().is_multiple_of(MAPPING_ENTRY_LEN) {
        return Err(LegacyError::BadLength {
            expected: MAPPING_ENTRY_LEN,
            got: payload.len(),
        });
    }
    payload
        .chunks(MAPPING_ENTRY_LEN)
        .enumerate()
        .map(|(index, chunk)| {
            let key = u8::try_from(index).map_err(|_| LegacyError::BadLength {
                expected: GKEY_COUNT * MAPPING_ENTRY_LEN,
                got: payload.len(),
            })?;
            let usage = u16::from_le_bytes([chunk[0], chunk[1]]);
            Ok(GKeyMapping {
                key: key + 1,
                usage,
            })
        })
        .collect()
}

/// Whether a feature 9 payload is the all-zero mirroring-disable sequence.
#[must_use]
pub fn is_mirror_disabled(payload: &[u8]) -> bool {
    payload.len() == MIRROR_DISABLE_LEN && payload.iter().all(|&byte| byte == 0x00)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_two_byte_entries_in_key_order() {
        // G1 -> 0x003a (F1), G2 -> 0x003b (F2) per g710-protocol.md §4.
        let payload = [0x3a, 0x00, 0x3b, 0x00];
        let mapping = decode_gkey_mapping(&payload).expect("payload decodes");
        assert_eq!(mapping.len(), 2);
        assert_eq!(mapping[0].key(), 1);
        assert_eq!(mapping[0].usage(), 0x003a);
        assert_eq!(mapping[1].key(), 2);
        assert_eq!(mapping[1].usage(), 0x003b);
    }

    #[test]
    fn decodes_full_six_key_mapping() {
        let payload = [
            0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
        ];
        let mapping = decode_gkey_mapping(&payload).expect("payload decodes");
        assert_eq!(mapping.len(), 6);
        for (index, entry) in mapping.iter().enumerate() {
            assert_eq!(entry.key(), u8::try_from(index).expect("queue fits u8") + 1);
        }
    }

    #[test]
    fn rejects_empty_payload() {
        let err = decode_gkey_mapping(&[]).expect_err("empty must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: 2,
                got: 0
            }
        );
    }

    #[test]
    fn rejects_odd_length() {
        let err = decode_gkey_mapping(&[0x3a, 0x00, 0x3b]).expect_err("odd must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: 2,
                got: 3
            }
        );
    }

    #[test]
    fn zero_payload_is_not_mirror_disabled_at_wrong_length() {
        // 12 zeros is a valid mapping payload (G6 -> 0x0000), not the
        // mirroring-disable sequence, which is exactly 13 bytes.
        assert!(!is_mirror_disabled(&[0x00; 12]));
        assert!(
            decode_gkey_mapping(&[0x00; 12]).is_ok(),
            "12 zeros decode as a full mapping"
        );
    }

    #[test]
    fn thirteen_zero_bytes_are_mirror_disabled() {
        assert!(is_mirror_disabled(&[0x00; MIRROR_DISABLE_LEN]));
    }

    #[test]
    fn non_zero_payload_is_not_mirror_disabled() {
        assert!(!is_mirror_disabled(
            &[0x00; 12].into_iter().chain([0x01]).collect::<Vec<_>>()
        ));
    }
}
