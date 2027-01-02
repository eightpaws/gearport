//! Feature 9: G-key mapping. [hypothesis]
//!
//! Per jk8978/logitech-g710-macos cited in `g710-hidpp10-ids.md` (row 6),
//! feature 9 maps G keys at 2 bytes per key (not 1 as on the G510), and 13
//! zero bytes disable the default G-key to number-row mirroring. The
//! mirroring is enabled by firmware; disabling it is a set-side action. This
//! module decodes the observed mapping state read-only.
//!
//! Set-side audit: the wire carries any 2-byte little-endian usage per
//! G key and the decoder passes values through unrestricted, while the
//! documented factory commands are the F1..F6 usages (`g710-protocol.md`,
//! section 4). The validated writer therefore ships only usages from the
//! [`gkey_commands`] catalog - USB HID keyboard-page codes, every G key
//! mapped once, no repeats - until the USBPcap capture confirms what
//! wider firmware acceptance looks like. Consumer-page (media) codes stay
//! out of the catalog: no spec, capture, or fixture shows feature 9
//! accepting them (`docs/reports/wave67-review-g710-remap-usages.md`).
//! Mirror disable stays separate: thirteen zero
//! bytes ([`crate::MIRROR_DISABLE_PAYLOAD`]), never part of a mapping
//! table.

use crate::error::LegacyError;
use thiserror::Error;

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

/// The audited target set for G-key remaps: the twelve function keys F1..F12,
/// USB HID keyboard usages `0x003a..=0x0045`. This is the factory-command
/// subset only; the full selectable set lives in [`GKEY_COMMANDS`] and
/// [`gkey_commands`], and validation runs against the catalog, not this
/// array. Kept exported because the wire contract documents it as the
/// factory default window (g710-protocol.md, section 4).
///
/// Audit: `Device_Manifest.xml` documents the factory command of G1..G6 as
/// F1..F6 (`0x003a..0x003f`, `g710-protocol.md` section 4); F7..F12 continue
/// the same standard keyboard usage numbering. The wire itself accepts any
/// 16-bit usage per key and the decoder stays permissive, but the validated
/// writer ships only catalogued usages until the USBPcap capture (scenario
/// 4) confirms what wider firmware acceptance looks like. [hypothesis]
pub const FUNCTION_KEY_USAGES: [u16; 12] = [
    0x003a, 0x003b, 0x003c, 0x003d, 0x003e, 0x003f, 0x0040, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045,
];

/// One selectable target command for a G-key assignment: the display label
/// and the USB HID keyboard-page usage code the firmware would emit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GKeyCommand {
    label: &'static str,
    usage: u16,
}

impl GKeyCommand {
    /// The human-readable label shown in the picker (e.g. `"F1"`, `"A"`,
    /// `"Page Up"`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        self.label
    }

    /// The USB HID keyboard-page usage code (`0x07`) carried in the
    /// feature 9 mapping entry for this target.
    #[must_use]
    pub const fn usage(self) -> u16 {
        self.usage
    }
}

/// The full audited target catalog for G-key remaps, ordered for display:
/// function keys F1..F12, letters A-Z, digits 1-0, then the editing and
/// navigation keys. Every entry is a USB HID **keyboard-page** usage;
/// consumer-page (media) codes such as PlayPause (`0x00cd`) are deliberately
/// absent - nothing in the specs, captures, or fixtures shows feature 9
/// accepting them (`docs/reports/wave67-review-g710-remap-usages.md`), and
/// shipping an unproven code to the device is exactly what the catalog exists
/// to prevent. [hypothesis] beyond F1..F6, pending the USBPcap capture.
pub const GKEY_COMMANDS: &[GKeyCommand] = &[
    // Function keys F1..F12 (0x003a..0x0045).
    GKeyCommand {
        label: "F1",
        usage: 0x003a,
    },
    GKeyCommand {
        label: "F2",
        usage: 0x003b,
    },
    GKeyCommand {
        label: "F3",
        usage: 0x003c,
    },
    GKeyCommand {
        label: "F4",
        usage: 0x003d,
    },
    GKeyCommand {
        label: "F5",
        usage: 0x003e,
    },
    GKeyCommand {
        label: "F6",
        usage: 0x003f,
    },
    GKeyCommand {
        label: "F7",
        usage: 0x0040,
    },
    GKeyCommand {
        label: "F8",
        usage: 0x0041,
    },
    GKeyCommand {
        label: "F9",
        usage: 0x0042,
    },
    GKeyCommand {
        label: "F10",
        usage: 0x0043,
    },
    GKeyCommand {
        label: "F11",
        usage: 0x0044,
    },
    GKeyCommand {
        label: "F12",
        usage: 0x0045,
    },
    // Letters A-Z (0x0004..0x001d).
    GKeyCommand {
        label: "A",
        usage: 0x0004,
    },
    GKeyCommand {
        label: "B",
        usage: 0x0005,
    },
    GKeyCommand {
        label: "C",
        usage: 0x0006,
    },
    GKeyCommand {
        label: "D",
        usage: 0x0007,
    },
    GKeyCommand {
        label: "E",
        usage: 0x0008,
    },
    GKeyCommand {
        label: "F",
        usage: 0x0009,
    },
    GKeyCommand {
        label: "G",
        usage: 0x000a,
    },
    GKeyCommand {
        label: "H",
        usage: 0x000b,
    },
    GKeyCommand {
        label: "I",
        usage: 0x000c,
    },
    GKeyCommand {
        label: "J",
        usage: 0x000d,
    },
    GKeyCommand {
        label: "K",
        usage: 0x000e,
    },
    GKeyCommand {
        label: "L",
        usage: 0x000f,
    },
    GKeyCommand {
        label: "M",
        usage: 0x0010,
    },
    GKeyCommand {
        label: "N",
        usage: 0x0011,
    },
    GKeyCommand {
        label: "O",
        usage: 0x0012,
    },
    GKeyCommand {
        label: "P",
        usage: 0x0013,
    },
    GKeyCommand {
        label: "Q",
        usage: 0x0014,
    },
    GKeyCommand {
        label: "R",
        usage: 0x0015,
    },
    GKeyCommand {
        label: "S",
        usage: 0x0016,
    },
    GKeyCommand {
        label: "T",
        usage: 0x0017,
    },
    GKeyCommand {
        label: "U",
        usage: 0x0018,
    },
    GKeyCommand {
        label: "V",
        usage: 0x0019,
    },
    GKeyCommand {
        label: "W",
        usage: 0x001a,
    },
    GKeyCommand {
        label: "X",
        usage: 0x001b,
    },
    GKeyCommand {
        label: "Y",
        usage: 0x001c,
    },
    GKeyCommand {
        label: "Z",
        usage: 0x001d,
    },
    // Digits 1-9 then 0 (0x001e..0x0027).
    GKeyCommand {
        label: "1",
        usage: 0x001e,
    },
    GKeyCommand {
        label: "2",
        usage: 0x001f,
    },
    GKeyCommand {
        label: "3",
        usage: 0x0020,
    },
    GKeyCommand {
        label: "4",
        usage: 0x0021,
    },
    GKeyCommand {
        label: "5",
        usage: 0x0022,
    },
    GKeyCommand {
        label: "6",
        usage: 0x0023,
    },
    GKeyCommand {
        label: "7",
        usage: 0x0024,
    },
    GKeyCommand {
        label: "8",
        usage: 0x0025,
    },
    GKeyCommand {
        label: "9",
        usage: 0x0026,
    },
    GKeyCommand {
        label: "0",
        usage: 0x0027,
    },
    // Editing and navigation keys.
    GKeyCommand {
        label: "Enter",
        usage: 0x0028,
    },
    GKeyCommand {
        label: "Esc",
        usage: 0x0029,
    },
    GKeyCommand {
        label: "Backspace",
        usage: 0x002a,
    },
    GKeyCommand {
        label: "Tab",
        usage: 0x002b,
    },
    GKeyCommand {
        label: "Home",
        usage: 0x004a,
    },
    GKeyCommand {
        label: "Page Up",
        usage: 0x004b,
    },
    GKeyCommand {
        label: "Delete",
        usage: 0x004c,
    },
    GKeyCommand {
        label: "End",
        usage: 0x004d,
    },
    GKeyCommand {
        label: "Page Down",
        usage: 0x004e,
    },
    GKeyCommand {
        label: "Right",
        usage: 0x004f,
    },
    GKeyCommand {
        label: "Left",
        usage: 0x0050,
    },
    GKeyCommand {
        label: "Down",
        usage: 0x0051,
    },
    GKeyCommand {
        label: "Up",
        usage: 0x0052,
    },
];

/// The audited target catalog for G-key assignments, in display order.
/// Single source of truth: the picker UI lists these commands, and
/// [`validated_remap_table`] refuses every usage absent from this catalog.
#[must_use]
pub fn gkey_commands() -> &'static [GKeyCommand] {
    GKEY_COMMANDS
}

/// Why a caller-chosen remap table was refused before it reached the encoder.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum RemapUsageError {
    /// The table does not carry exactly one entry per G key.
    #[error(
        "a remap covers every G key: feature 9 expects {expected} usages \
         ({bytes} bytes), got {got}"
    )]
    WrongLength {
        /// The number of usages feature 9 carries: [`GKEY_COUNT`].
        expected: usize,
        /// The encoded payload size those entries would occupy.
        bytes: usize,
        /// The number of usages the caller supplied.
        got: usize,
    },
    /// A usage falls outside the audited catalog.
    #[error(
        "G{key} target 0x{usage:04x} is not an accepted usage; only the \
         catalogued keyboard commands (gkey_commands: F1..F12, A-Z, 1-0, \
         Enter/Esc/Backspace/Tab/Delete/Home/End/Page Up/Page Down/arrows) \
         ship until capture confirms wider firmware acceptance"
    )]
    UnknownUsage {
        /// The G key the offending usage sits on, 1-based.
        key: usize,
        /// The usage code the caller supplied.
        usage: u16,
    },
    /// The same target sits on two G keys.
    #[error(
        "usage 0x{usage:04x} repeats on G{first} and G{second}; every target \
         appears exactly once"
    )]
    DuplicateUsage {
        /// The repeated usage code.
        usage: u16,
        /// The first G key carrying it, 1-based.
        first: usize,
        /// The later G key repeating it, 1-based.
        second: usize,
    },
}

/// Validate a caller-chosen remap against the audited command catalog and
/// build the feature 9 table: exactly [`GKEY_COUNT`] usages (a 12-byte
/// payload), every one drawn from [`gkey_commands`], no target repeated. On
/// success the entries follow the same 2-bytes-per-key layout
/// [`remap_table_from_usages`] produces.
///
/// # Errors
///
/// [`RemapUsageError`] when the length, the catalog membership, or the
/// uniqueness rule is violated. Nothing reaches the device with a refused
/// table.
pub fn validated_remap_table(usages: &[u16]) -> Result<Vec<GKeyMapping>, RemapUsageError> {
    if usages.len() != GKEY_COUNT {
        return Err(RemapUsageError::WrongLength {
            expected: GKEY_COUNT,
            bytes: GKEY_COUNT * MAPPING_ENTRY_LEN,
            got: usages.len(),
        });
    }
    for (index, &usage) in usages.iter().enumerate() {
        if !GKEY_COMMANDS.iter().any(|command| command.usage == usage) {
            return Err(RemapUsageError::UnknownUsage {
                key: index + 1,
                usage,
            });
        }
        if let Some(first) = usages[..index].iter().position(|&other| other == usage) {
            return Err(RemapUsageError::DuplicateUsage {
                usage,
                first: first + 1,
                second: index + 1,
            });
        }
    }
    Ok(usages
        .iter()
        .copied()
        .zip(1u8..)
        .map(|(usage, key)| GKeyMapping { key, usage })
        .collect())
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

    /// Every sliding window of six consecutive function-key usages builds a
    /// valid table whose entries survive the encode/decode round trip, so
    /// each of F1..F12 (`0x003a..=0x0045`) rides the wire exactly once per
    /// key slot it occupies.
    #[test]
    fn validated_tables_round_trip_every_function_key_usage() {
        for start in 0..=FUNCTION_KEY_USAGES.len() - GKEY_COUNT {
            let usages = &FUNCTION_KEY_USAGES[start..start + GKEY_COUNT];
            let table = validated_remap_table(usages).expect("window validates");
            assert_eq!(table.len(), GKEY_COUNT);
            for (entry, &usage) in table.iter().zip(usages) {
                assert_eq!(entry.usage(), usage);
            }
            let payload = crate::encode::encode_gkey_mapping(&table).expect("encode");
            assert_eq!(payload.len(), GKEY_COUNT * MAPPING_ENTRY_LEN);
            let decoded = decode_gkey_mapping(&payload).expect("decode");
            assert_eq!(decoded, table, "round trip preserves the table");
        }
    }

    #[test]
    fn factory_default_window_is_the_documented_g1_to_g6_table() {
        // g710-protocol.md section 4: the factory command of G1..G6 is
        // F1..F6, usages 0x003a..0x003f.
        let usages = &FUNCTION_KEY_USAGES[..GKEY_COUNT];
        assert_eq!(usages, &[0x003a, 0x003b, 0x003c, 0x003d, 0x003e, 0x003f]);
        let table = validated_remap_table(usages).expect("factory table validates");
        assert_eq!(
            table.iter().map(|entry| entry.key()).collect::<Vec<_>>(),
            vec![1, 2, 3, 4, 5, 6]
        );
    }

    #[test]
    fn validated_table_rejects_a_wrong_number_of_usages() {
        // Feature 9 carries exactly one entry per G key: 12 bytes, never a
        // partial or oversized table.
        assert_eq!(
            validated_remap_table(&[]),
            Err(RemapUsageError::WrongLength {
                expected: GKEY_COUNT,
                bytes: GKEY_COUNT * MAPPING_ENTRY_LEN,
                got: 0
            })
        );
        assert_eq!(
            validated_remap_table(&FUNCTION_KEY_USAGES[..5]),
            Err(RemapUsageError::WrongLength {
                expected: GKEY_COUNT,
                bytes: GKEY_COUNT * MAPPING_ENTRY_LEN,
                got: 5
            })
        );
        assert_eq!(
            validated_remap_table(&[0x003a; 7]),
            Err(RemapUsageError::WrongLength {
                expected: GKEY_COUNT,
                bytes: GKEY_COUNT * MAPPING_ENTRY_LEN,
                got: 7
            })
        );
    }

    #[test]
    fn validated_table_rejects_usages_outside_the_target_set() {
        // One foreign usage among otherwise-valid ones is refused, naming
        // the G key and the code.
        let mut usages = FUNCTION_KEY_USAGES[..GKEY_COUNT].to_vec();
        usages[2] = 0x0046; // F13: past the audited range
        assert_eq!(
            validated_remap_table(&usages),
            Err(RemapUsageError::UnknownUsage {
                key: 3,
                usage: 0x0046
            })
        );
        // The all-zero mirroring-disable sequence is not a mapping table.
        let mirror = vec![0x0000u16; GKEY_COUNT];
        assert!(matches!(
            validated_remap_table(&mirror),
            Err(RemapUsageError::UnknownUsage { usage: 0x0000, .. })
        ));
    }

    #[test]
    fn validated_table_rejects_a_repeated_target() {
        let mut usages = FUNCTION_KEY_USAGES[..GKEY_COUNT].to_vec();
        usages[5] = usages[0]; // F1 sits on both G1 and G6
        assert_eq!(
            validated_remap_table(&usages),
            Err(RemapUsageError::DuplicateUsage {
                usage: 0x003a,
                first: 1,
                second: 6
            })
        );
    }

    #[test]
    fn validated_table_entries_match_the_permissive_builder_layout() {
        // The validated writer ships the same 2-bytes-per-key layout as
        // remap_table_from_usages: one decision, one owner.
        let usages = &FUNCTION_KEY_USAGES[3..3 + GKEY_COUNT];
        let strict = validated_remap_table(usages).expect("validates");
        let loose = remap_table_from_usages(usages).expect("builds");
        assert_eq!(strict, loose);
    }

    #[test]
    fn catalog_covers_the_task_specification_ranges() {
        // w5 contract: F1..F12 (0x3a..0x45), letters A-Z (0x04..0x1d),
        // digits 1-0 (0x1e..0x27), plus Enter/Esc/Tab/Backspace/Delete/
        // Home/End/PgUp/PgDn/arrows. Labels stay stable for the picker UI.
        let by_label: Vec<&str> = gkey_commands().iter().map(|c| c.label()).collect();
        for label in [
            "Enter",
            "Esc",
            "Tab",
            "Backspace",
            "Delete",
            "Home",
            "End",
            "Page Up",
            "Page Down",
            "Right",
            "Left",
            "Down",
            "Up",
        ] {
            assert!(by_label.contains(&label), "catalog must offer {label}");
        }
        // Exact keyboard-page codes, not just presence.
        let usage_of = |label: &str| -> Option<u16> {
            gkey_commands()
                .iter()
                .find(|c| c.label() == label)
                .map(|c| c.usage())
        };
        assert_eq!(usage_of("F1"), Some(0x003a));
        assert_eq!(usage_of("F12"), Some(0x0045));
        assert_eq!(usage_of("A"), Some(0x0004));
        assert_eq!(usage_of("Z"), Some(0x001d));
        assert_eq!(usage_of("1"), Some(0x001e));
        assert_eq!(usage_of("0"), Some(0x0027));
        assert_eq!(usage_of("Enter"), Some(0x0028));
        assert_eq!(usage_of("Esc"), Some(0x0029));
        assert_eq!(usage_of("Backspace"), Some(0x002a));
        assert_eq!(usage_of("Tab"), Some(0x002b));
        assert_eq!(usage_of("Delete"), Some(0x004c));
        assert_eq!(usage_of("Home"), Some(0x004a));
        assert_eq!(usage_of("End"), Some(0x004d));
        assert_eq!(usage_of("Page Up"), Some(0x004b));
        assert_eq!(usage_of("Page Down"), Some(0x004e));
        assert_eq!(usage_of("Right"), Some(0x004f));
        assert_eq!(usage_of("Left"), Some(0x0050));
        assert_eq!(usage_of("Down"), Some(0x0051));
        assert_eq!(usage_of("Up"), Some(0x0052));
    }

    #[test]
    fn catalog_has_unique_labels_and_usages() {
        // Duplicate targets would make the picker ambiguous and defeat the
        // uniqueness rule of validated tables; check both axes at once.
        let commands = gkey_commands();
        assert!(commands.len() >= FUNCTION_KEY_USAGES.len());
        for (index, command) in commands.iter().enumerate() {
            let label_dup = commands[..index]
                .iter()
                .any(|other| other.label() == command.label());
            assert!(!label_dup, "duplicate label {:?}", command.label());
            let usage_dup = commands[..index]
                .iter()
                .any(|other| other.usage() == command.usage());
            assert!(!usage_dup, "duplicate usage 0x{:04x}", command.usage());
        }
    }

    #[test]
    fn function_key_window_is_still_exactly_the_catalog_function_keys() {
        // The factory default window keeps its documented identity: the
        // first twelve catalog entries are FUNCTION_KEY_USAGES value for
        // value, so existing F1..F12 consumers see no drift.
        let head: Vec<u16> = gkey_commands()[..FUNCTION_KEY_USAGES.len()]
            .iter()
            .map(|command| command.usage())
            .collect();
        assert_eq!(head, FUNCTION_KEY_USAGES.to_vec());
    }

    #[test]
    fn every_catalog_usage_validates_and_round_trips_through_feature_9() {
        // One representative table per catalog entry: pair the entry under
        // test with five other distinct catalog usages, validate, encode,
        // decode, and compare. This is the catalog round trip the task asks
        // for - every selectable target rides the wire unchanged.
        let commands = gkey_commands();
        for command in commands {
            let mut usages = vec![command.usage()];
            for other in commands.iter().map(|entry| entry.usage()) {
                if usages.len() == GKEY_COUNT {
                    break;
                }
                if other != command.usage() && !usages.contains(&other) {
                    usages.push(other);
                }
            }
            assert_eq!(usages.len(), GKEY_COUNT);
            let table = validated_remap_table(&usages)
                .unwrap_or_else(|error| panic!("{} validates: {error}", command.label()));
            let payload = crate::encode::encode_gkey_mapping(&table).expect("encode");
            assert_eq!(payload.len(), GKEY_COUNT * MAPPING_ENTRY_LEN);
            let decoded = decode_gkey_mapping(&payload).expect("decode");
            assert_eq!(decoded, table, "{} round trips", command.label());
            assert_eq!(decoded[0].usage(), command.usage());
        }
    }

    #[test]
    fn consumer_page_media_usages_are_refused_by_validation() {
        // PlayPause/Next/Prev/Mute/VolUp/VolDn are consumer-page (0x0c)
        // codes. No spec, capture, or fixture shows feature 9 accepting
        // them (wave67-review-g710-remap-usages.md), so they stay out of
        // the catalog and validation names each refusal.
        for (index, usage) in [0x00cd, 0x00b5, 0x00b6, 0x00e2, 0x00e9, 0x00ea]
            .into_iter()
            .enumerate()
        {
            let mut usages = FUNCTION_KEY_USAGES[..GKEY_COUNT].to_vec();
            usages[index] = usage;
            assert_eq!(
                validated_remap_table(&usages),
                Err(RemapUsageError::UnknownUsage {
                    key: index + 1,
                    usage,
                }),
                "media usage 0x{usage:04x} must be refused"
            );
        }
    }
}
