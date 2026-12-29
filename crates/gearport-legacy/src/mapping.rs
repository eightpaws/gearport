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
            // `index + 1` must stay within `u8`: at index 255 the key
            // would wrap to 0 (release) or panic (debug). An entry that
            // cannot be numbered is a malformed payload, so report
            // `BadLength` rather than silently wrapping.
            let key = u8::try_from(index)
                .ok()
                .and_then(|k| k.checked_add(1))
                .ok_or(LegacyError::BadLength {
                    expected: GKEY_COUNT * MAPPING_ENTRY_LEN,
                    got: payload.len(),
                })?;
            let usage = u16::from_le_bytes([chunk[0], chunk[1]]);
            Ok(GKeyMapping { key, usage })
        })
        .collect()
}

/// Whether a feature 9 payload is the all-zero mirroring-disable sequence.
#[must_use]
pub fn is_mirror_disabled(payload: &[u8]) -> bool {
    payload.len() == MIRROR_DISABLE_LEN && payload.iter().all(|&byte| byte == 0x00)
}

/// Build a G-key mapping table from usage codes: one entry per usage,
/// in order, with the 2-bytes-per-key little-endian layout feature 9
/// carries on the wire (`g710-hidpp10-ids.md`, row 6). The bytes are
/// produced the same way [`crate::encode::encode_gkey_mapping`] ships
/// them, so a caller that hands usages here never re-derives the
/// feature 9 payload layout on its own.
///
/// # Errors
///
/// [`LegacyError::BadLength`] when the usage list is empty: a feature 9
/// table always carries at least one G key.
pub fn remap_table_from_usages(usages: &[u16]) -> Result<Vec<GKeyMapping>, LegacyError> {
    if usages.is_empty() {
        return Err(LegacyError::BadLength {
            expected: MAPPING_ENTRY_LEN,
            got: 0,
        });
    }
    let mut payload = Vec::with_capacity(usages.len() * MAPPING_ENTRY_LEN);
    for usage in usages {
        payload.extend_from_slice(&usage.to_le_bytes());
    }
    decode_gkey_mapping(&payload)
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

    #[test]
    fn remap_table_from_usages_builds_two_byte_entries() {
        // G1..G6 -> F1..F6 per g710-protocol.md section 4: every usage
        // lands as its full 16-bit value, little-endian.
        let table = remap_table_from_usages(&[0x003a, 0x003b, 0x003c, 0x003d, 0x003e, 0x003f])
            .expect("six usages build a table");
        assert_eq!(table.len(), 6);
        assert_eq!(table[0].key(), 1);
        assert_eq!(table[0].usage(), 0x003a);
        assert_eq!(table[5].key(), 6);
        assert_eq!(table[5].usage(), 0x003f);
        // The wire payload matches the documented default table byte
        // for byte: two bytes per key, little-endian.
        let payload = crate::encode::encode_gkey_mapping(&table).expect("encode");
        assert_eq!(
            payload,
            vec![
                0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
            ]
        );
    }

    #[test]
    fn remap_table_from_usages_round_trips_through_the_decoder() {
        let usages = [0x0049u16, 0x004a, 0x0349];
        let table = remap_table_from_usages(&usages).expect("table");
        assert_eq!(table.len(), 3);
        // The decoder sees the same usages the caller handed in: no
        // byte-truncation, no shifted pairing.
        for (entry, usage) in table.iter().zip(&usages) {
            assert_eq!(entry.usage(), *usage);
        }
    }

    #[test]
    fn rejects_at_index_255_instead_of_overflowing_the_key() {
        // 256 two-byte entries: the last one would need key = 255 + 1 =
        // 256, which does not fit in u8. The decoder must report
        // BadLength, never panic (debug) or wrap to key = 0 (release).
        // 256 entries: 512 bytes of a valid-looking payload.
        let payload = [0x3a, 0x00].repeat(256);
        assert_eq!(payload.len(), 256 * MAPPING_ENTRY_LEN);
        let err = decode_gkey_mapping(&payload).expect_err("256 entries must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: GKEY_COUNT * MAPPING_ENTRY_LEN,
                got: 512
            }
        );
    }

    #[test]
    fn accepts_index_254_with_key_255() {
        // Boundary: the largest index whose key still fits u8 is 254
        // (key 255). The decoder accepts it; the writer rejects tables
        // larger than GKEY_COUNT.
        let mut payload = vec![0x3a, 0x00];
        payload.resize(255 * MAPPING_ENTRY_LEN, 0);
        let mapping = decode_gkey_mapping(&payload).expect("255 entries decode");
        assert_eq!(mapping.len(), 255);
        assert_eq!(mapping[254].key(), 255);
        assert_eq!(mapping[254].usage(), 0x0000);
    }

    #[test]
    fn remap_table_from_usages_rejects_more_than_255_usages() {
        // 256 usages build a 512-byte payload whose last entry would
        // overflow the key; the error must surface, not panic.
        let usages = [0x003au16; 256];
        let err = remap_table_from_usages(&usages).expect_err("256 usages must fail");
        assert_eq!(
            err,
            LegacyError::BadLength {
                expected: GKEY_COUNT * MAPPING_ENTRY_LEN,
                got: 512
            }
        );
    }

    #[test]
    fn remap_table_from_usages_rejects_an_empty_list() {
        // A feature 9 table always carries at least one G key.
        assert_eq!(
            remap_table_from_usages(&[]),
            Err(LegacyError::BadLength {
                expected: MAPPING_ENTRY_LEN,
                got: 0
            })
        );
    }
}
