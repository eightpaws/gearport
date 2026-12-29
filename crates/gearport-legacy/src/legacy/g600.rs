//! Typed report parsing for the G600 (046d:c24a).
//!
//! Identity comes from [`openlogi_device_registry::g600`] - the single
//! source of device IDs in this repository - together with the report ids
//! libratbag's `driver-logitech-g600.c` documents (`0xf0`, `0xf3`-`0xf5`)
//! and the 154-byte onboard-profile length. Payload contents are **not**
//! decoded: no G600 capture exists in this repository, so only report ids
//! and lengths are verified and the frame contents stay opaque.

use crate::LegacyError;

use super::{DeviceIdentity, Evidence, FrameRule};
use openlogi_device_registry::{LOGITECH_VENDOR_ID, g600 as registry};

/// G600 vendor collection on the second USB interface, straight from the
/// registry (the single source of device IDs in this repository).
pub const G600_COLLECTION: DeviceIdentity = DeviceIdentity {
    vendor_id: LOGITECH_VENDOR_ID,
    product_id: registry::G600_PRODUCT_ID,
    usage_page: registry::G600_USAGE_PAGE,
    usage_id: registry::G600_USAGE_ID,
    evidence: Evidence::Registry("openlogi_device_registry::g600"),
};

/// Length of one G600 onboard profile, in bytes (libratbag, via the
/// registry).
pub const G600_PROFILE_LEN: usize = 154;

/// Documented report ids of the G600 vendor collection. The wire value is
/// the id itself; payload contents are not recorded anywhere in this
/// repository.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum G600ReportId {
    /// `0xf0`: active profile and DPI slot.
    ActiveProfile = 0xf0,
    /// `0xf3`: onboard profile 1.
    OnboardProfile1 = 0xf3,
    /// `0xf4`: onboard profile 2.
    OnboardProfile2 = 0xf4,
    /// `0xf5`: onboard profile 3.
    OnboardProfile3 = 0xf5,
}

impl G600ReportId {
    /// Every documented report id.
    pub const ALL: [Self; 4] = [
        Self::ActiveProfile,
        Self::OnboardProfile1,
        Self::OnboardProfile2,
        Self::OnboardProfile3,
    ];

    /// The wire report id.
    #[must_use]
    pub const fn report_id(self) -> u8 {
        self as u8
    }

    /// What this report id carries, in one line.
    #[must_use]
    pub const fn meaning(self) -> &'static str {
        match self {
            Self::ActiveProfile => "active profile and DPI slot",
            Self::OnboardProfile1 => "onboard profile 1",
            Self::OnboardProfile2 => "onboard profile 2",
            Self::OnboardProfile3 => "onboard profile 3",
        }
    }

    /// Decode a raw wire id, refusing anything undocumented.
    ///
    /// # Errors
    ///
    /// [`LegacyError::UnknownCode`] when `id` is not one of the documented
    /// report ids.
    pub fn from_id(id: u8) -> Result<Self, LegacyError> {
        match id {
            0xf0 => Ok(Self::ActiveProfile),
            0xf3 => Ok(Self::OnboardProfile1),
            0xf4 => Ok(Self::OnboardProfile2),
            0xf5 => Ok(Self::OnboardProfile3),
            other => Err(LegacyError::UnknownCode {
                context: "G600 frame report id",
                code: other,
            }),
        }
    }
}

/// A G600 report frame that passed the documented id and length checks.
/// The payload contents are not interpreted: no reviewed byte layout is
/// committed yet.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum G600Frame {
    /// Report `0xf0`: active profile and DPI slot.
    ActiveProfileAndDpiSlot,
    /// Report `0xf3`..=`0xf5`: one 154-byte onboard profile, indexed by
    /// the last report id byte.
    OnboardProfile {
        /// Profile index: `0xf3` -> 1, `0xf4` -> 2, `0xf5` -> 3.
        index: u8,
    },
}

impl G600Frame {
    /// The wire report id of this frame.
    ///
    /// # Panics
    ///
    /// Panics in debug builds when an `OnboardProfile` carries an index
    /// outside `1..=3`: only [`parse`] produces such frames, and any
    /// another index would claim a wire id this table does not document.
    #[must_use]
    pub const fn report_id(&self) -> u8 {
        match self {
            Self::ActiveProfileAndDpiSlot => 0xf0,
            Self::OnboardProfile { index } => {
                debug_assert!(
                    *index >= 1 && *index <= 3,
                    "profile indexes run 1..=3 (report ids 0xf3..=0xf5)"
                );
                0xf2 + *index
            }
        }
    }
}

/// Frame rules documented for the G600 (libratbag `driver-logitech-g600.c`,
/// as recorded in `openlogi-device-registry`'s G600 docs). Payload contents
/// are not decoded here: the bytes live outside this repository.
pub const G600_FRAME_RULES: &[FrameRule] = &[
    FrameRule {
        report_id: G600ReportId::ActiveProfile.report_id(),
        length: None,
        meaning: G600ReportId::ActiveProfile.meaning(),
    },
    FrameRule {
        report_id: G600ReportId::OnboardProfile1.report_id(),
        length: Some(G600_PROFILE_LEN),
        meaning: G600ReportId::OnboardProfile1.meaning(),
    },
    FrameRule {
        report_id: G600ReportId::OnboardProfile2.report_id(),
        length: Some(G600_PROFILE_LEN),
        meaning: G600ReportId::OnboardProfile2.meaning(),
    },
    FrameRule {
        report_id: G600ReportId::OnboardProfile3.report_id(),
        length: Some(G600_PROFILE_LEN),
        meaning: G600ReportId::OnboardProfile3.meaning(),
    },
];

/// Check a raw G600 frame against the documented rules.
///
/// The report id must be one of `0xf0`, `0xf3`, `0xf4`, `0xf5`; the three
/// profile frames must carry exactly [`G600_PROFILE_LEN`] bytes (the
/// documented onboard profile length). Contents are not decoded - that is
/// the next capture's job (`docs/specs/legacy-0.3.md`).
///
/// # Errors
///
/// [`LegacyError::UnknownCode`] for an undocumented report id,
/// [`LegacyError::BadLength`] for a profile frame of the wrong size.
pub fn parse(report_id: u8, payload: &[u8]) -> Result<G600Frame, LegacyError> {
    let id = G600ReportId::from_id(report_id)?;
    let frame = match id {
        G600ReportId::ActiveProfile => G600Frame::ActiveProfileAndDpiSlot,
        G600ReportId::OnboardProfile1 => G600Frame::OnboardProfile { index: 1 },
        G600ReportId::OnboardProfile2 => G600Frame::OnboardProfile { index: 2 },
        G600ReportId::OnboardProfile3 => G600Frame::OnboardProfile { index: 3 },
    };
    // Only the profile frames carry a documented payload length; the
    // active-profile frame accepts any length.
    if !matches!(id, G600ReportId::ActiveProfile) && payload.len() != G600_PROFILE_LEN {
        return Err(LegacyError::BadLength {
            expected: G600_PROFILE_LEN,
            got: payload.len(),
        });
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_documented_id_round_trips() {
        for id in G600ReportId::ALL {
            assert_eq!(G600ReportId::from_id(id.report_id()), Ok(id));
        }
        assert_eq!(G600ReportId::ActiveProfile.report_id(), 0xf0);
        assert_eq!(G600ReportId::OnboardProfile3.report_id(), 0xf5);
    }

    #[test]
    fn undocumented_ids_are_refused() {
        for id in [0x00, 0xf1, 0xf2, 0xf6, 0xff] {
            assert_eq!(
                G600ReportId::from_id(id),
                Err(LegacyError::UnknownCode {
                    context: "G600 frame report id",
                    code: id
                }),
                "0x{id:02x} must be refused"
            );
        }
    }

    #[test]
    fn active_profile_frame_accepts_any_payload() {
        assert_eq!(parse(0xf0, &[0x01]), Ok(G600Frame::ActiveProfileAndDpiSlot));
        assert_eq!(parse(0xf0, &[]), Ok(G600Frame::ActiveProfileAndDpiSlot));
    }

    #[test]
    fn profile_frames_need_exactly_154_bytes() {
        let profile = vec![0x00; G600_PROFILE_LEN];
        assert_eq!(
            parse(0xf3, &profile),
            Ok(G600Frame::OnboardProfile { index: 1 })
        );
        assert_eq!(
            parse(0xf5, &profile),
            Ok(G600Frame::OnboardProfile { index: 3 })
        );
        assert_eq!(
            parse(0xf4, &[0x00; 100]),
            Err(LegacyError::BadLength {
                expected: G600_PROFILE_LEN,
                got: 100
            })
        );
        assert!(parse(0xf3, &[]).is_err(), "empty profile must fail");
    }

    #[test]
    fn frame_report_id_matches_the_wire() {
        assert_eq!(G600Frame::ActiveProfileAndDpiSlot.report_id(), 0xf0);
        assert_eq!(G600Frame::OnboardProfile { index: 2 }.report_id(), 0xf4);
    }

    #[test]
    fn a_profile_frame_never_reports_an_undocumented_id() {
        // Every documented id round-trips: parse(id) then frame.report_id().
        for id in G600ReportId::ALL {
            let payload = match id {
                G600ReportId::ActiveProfile => vec![0x00],
                _ => vec![0x00; G600_PROFILE_LEN],
            };
            let frame = parse(id.report_id(), &payload).expect("documented id");
            assert_eq!(frame.report_id(), id.report_id());
        }
        // Indexes outside 1..=3 claim a wire id the table does not document
        // (0xf2 and 0xf6), so they must be refused at their source.
        #[cfg(debug_assertions)]
        {
            for index in [0u8, 4, 255] {
                let frame = G600Frame::OnboardProfile { index };
                let result = std::panic::catch_unwind(|| frame.report_id());
                assert!(
                    result.is_err(),
                    "index {index} must not claim an undocumented wire id"
                );
            }
        }
    }

    #[test]
    fn frame_rules_agree_with_the_report_ids() {
        for rule in G600_FRAME_RULES {
            let id = G600ReportId::from_id(rule.report_id).expect("documented id");
            assert_eq!(rule.meaning, id.meaning());
            let expected_len = match id {
                G600ReportId::ActiveProfile => None,
                _ => Some(G600_PROFILE_LEN),
            };
            assert_eq!(rule.length, expected_len);
        }
    }

    #[test]
    fn payload_contents_never_change_the_interpretation() {
        // The parser verifies the report id argument and the payload
        // length only: the payload stays opaque, so corrupted bytes,
        // flipped bits, and payloads shaped like *other* report ids all
        // decode to the same frame as the canonical ones.
        let canonical: Vec<u8> = vec![0x00; G600_PROFILE_LEN];
        let one_flipped_bit = {
            let mut p = vec![0xa5u8; G600_PROFILE_LEN];
            p[77] ^= 0x40;
            p
        };
        let id_shaped = {
            let mut p = vec![0x5au8; G600_PROFILE_LEN];
            p[0] = 0xf5;
            p
        };
        let patterns: [&[u8]; 6] = [
            &[],
            &canonical,
            &[0xf4u8; G600_PROFILE_LEN],
            &one_flipped_bit,
            &id_shaped,
            &[0xffu8; G600_PROFILE_LEN],
        ];
        for index in 1u8..=3 {
            let id = 0xf2 + index;
            // The empty payload belongs to the id-only frame alone: a
            // profile frame demands its documented length whatever the
            // contents, and the non-empty patterns below prove the
            // contents themselves never change the verdict.
            for payload in &patterns[1..] {
                assert_eq!(
                    parse(id, payload),
                    Ok(G600Frame::OnboardProfile { index }),
                    "report {id:#04x} with {} bytes of payload",
                    payload.len()
                );
            }
        }
        // The id-only frame stays lenient under every shape, empty
        // and full-size alike.
        for payload in patterns {
            assert_eq!(
                parse(0xf0, payload),
                Ok(G600Frame::ActiveProfileAndDpiSlot),
                "0xf0 with {} bytes of payload",
                payload.len()
            );
        }
    }
}
