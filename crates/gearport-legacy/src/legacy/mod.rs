//! 0.3 legacy devices: identity detection and typed frame parsing for the
//! LGS-era Logitech devices beyond the G710+ (G110, G500, G600, G602, G700).
//!
//! Evidence discipline (root AGENTS.md, `.agents/rules/rust.md`):
//!
//! - The G600 is the only device in this list with a confirmed identity in
//!   this repository ([`openlogi_device_registry::g600`], sourced from
//!   libratbag's `driver-logitech-g600.c`). Its report ids and the
//!   154-byte onboard-profile length are documented in that module's docs
//!   and re-exported here through [`g600`].
//! - G110, G500, G602, and G700 have **no protocol data** in this
//!   repository. Their identity and frame layouts are therefore explicitly
//!   `[hypothesis]` or missing; [`parse_frame`] refuses every frame of
//!   these devices with [`LegacyError::UnconfirmedDevice`] instead of
//!   inventing a layout. The G602 is only known through its bundled Nano
//!   receiver (`046d:c537`, [`openlogi_device_registry::receiver`]).
//!
//! See `docs/specs/legacy-0.3.md` for the specification and
//! `fixtures/raw-hid/legacy-0.3/records.json` for the recorded no-data
//! specimens.

use crate::LegacyError;
use openlogi_device_registry::{LOGITECH_VENDOR_ID, receiver::find_receiver};

pub mod g600;

pub use g600::{G600_COLLECTION, G600_FRAME_RULES, G600_PROFILE_LEN, G600Frame, G600ReportId};

/// A legacy Logitech device outside the G710+ scope of the rest of this
/// crate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LegacyDevice {
    /// G110 keyboard: no registry identity, no protocol data.
    G110,
    /// G500 mouse: no registry identity, no protocol data.
    G500,
    /// G600 MMO mouse: registry identity and documented frame ids.
    G600,
    /// G602 mouse: only the bundled Nano receiver is registered.
    G602,
    /// G700/G700n mouse: no registry identity, no protocol data.
    G700,
}

impl LegacyDevice {
    /// Every device this skeleton knows how to talk about, by id string.
    pub const ALL: [Self; 5] = [Self::G110, Self::G500, Self::G600, Self::G602, Self::G700];

    /// Stable lowercase id used by fixtures and reports.
    #[must_use]
    pub const fn id(&self) -> &'static str {
        match self {
            Self::G110 => "g110",
            Self::G500 => "g500",
            Self::G600 => "g600",
            Self::G602 => "g602",
            Self::G700 => "g700",
        }
    }

    /// Marketed name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::G110 => "Logitech G110",
            Self::G500 => "Logitech G500",
            Self::G600 => "Logitech G600 Gaming Mouse",
            Self::G602 => "Logitech G602",
            Self::G700 => "Logitech G700",
        }
    }

    /// The USB identity of the device's own collection, if this repository
    /// confirms one. `None` means "no evidence", never "guessed".
    #[must_use]
    pub const fn identity(&self) -> Option<DeviceIdentity> {
        match self {
            Self::G600 => Some(G600_COLLECTION),
            Self::G110 | Self::G500 | Self::G602 | Self::G700 => None,
        }
    }

    /// Whether this repository confirms a protocol for this device. Only
    /// the G600 is confirmed; the rest are `[hypothesis]` or no-data.
    #[must_use]
    pub const fn confirmed(&self) -> bool {
        matches!(self, Self::G600)
    }

    /// The stable lowercase id, parsed back into a device. `None` means
    /// "unknown id", never "guessed".
    ///
    /// [`Self::id`]
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|device| device.id() == id)
    }

    /// The frame rules this repository documents for this device. Only the
    /// G600 has any; every other device refuses parses and carries an
    /// empty rule list - an empty list is the typed form of "no evidence",
    /// never of "no frames".
    #[must_use]
    pub const fn documented_frame_rules(&self) -> &'static [FrameRule] {
        match self {
            Self::G600 => g600::G600_FRAME_RULES,
            Self::G110 | Self::G500 | Self::G602 | Self::G700 => &[],
        }
    }

    /// The `[hypothesis]` note of this device: what would have to be
    /// confirmed, and where the repository's silence ends. `None` for the
    /// G600 - a confirmed device has nothing left to hypothesize here.
    #[must_use]
    pub const fn hypothesis(&self) -> Option<&'static str> {
        match self {
            Self::G110 | Self::G500 => Some(
                "[hypothesis] no identity, report ids, or payload layout exist in this \
                 repository; a USB capture is required before any frame may be decoded.",
            ),
            Self::G602 => Some(
                "[hypothesis] only the bundled Nano receiver (046d:c537) is registered; \
                 the device collection identity and its protocol are unconfirmed.",
            ),
            Self::G700 => Some(
                "[hypothesis] no registry identity exists; a separate probe and a registry \
                 entry are required before any device may be detected (legacy-devices.md \
                 section 2.1).",
            ),
            Self::G600 => None,
        }
    }

    /// The evidence dossier this repository holds for this device: the
    /// facts observed in named repository sources, the open `[hypothesis]`,
    /// and what a confirmation would require. Facts state their source's
    /// confidence and never upgrade the device - [`Self::confirmed`] stays
    /// the single flag that decodes a frame.
    #[must_use]
    pub const fn evidence(&self) -> DeviceEvidence {
        DeviceEvidence {
            device_id: self.id(),
            confirmed: self.confirmed(),
            facts: match self {
                Self::G600 => g600_facts(),
                Self::G602 => g602_facts(),
                Self::G700 => g700_facts(),
                Self::G110 | Self::G500 => &[],
            },
            hypothesis: self.hypothesis(),
            requires: match self {
                Self::G600 => G600_REQUIRES,
                Self::G602 => G602_REQUIRES,
                Self::G700 => G700_REQUIRES,
                Self::G110 | Self::G500 => NO_DATA_REQUIRES,
            },
        }
    }
}

/// A single evidence fact about a legacy device: one line of what is
/// observed, and the repository file the fact is observed in. A fact is
/// stated at its source's confidence; it never upgrades the device.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct EvidenceFact {
    /// One line of what is known.
    pub statement: &'static str,
    /// Repository path of the file the fact is observed in.
    pub source: &'static str,
}

/// The evidence dossier of one legacy device: what this repository has
/// observed in named sources, the still-open `[hypothesis]`, and what a
/// confirmation would require. `confirmed` mirrors [`LegacyDevice::confirmed`]
/// and is the only verdict a decoder may trust.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceEvidence {
    /// Stable lowercase device id ([`LegacyDevice::id`]).
    pub device_id: &'static str,
    /// Whether the protocol itself is confirmed - only the G600.
    pub confirmed: bool,
    /// Facts observed in named repository sources, in source order.
    pub facts: &'static [EvidenceFact],
    /// The open `[hypothesis]` of this device, if any.
    pub hypothesis: Option<&'static str>,
    /// What would be required to confirm this device's protocol.
    pub requires: &'static [&'static str],
}

/// G600 facts: the registry identity and the libratbag-documented report
/// ids, both sourced from `openlogi-device-registry`.
const G600_FACTS: [EvidenceFact; 2] = [
    EvidenceFact {
        statement: "USB collection identity 046d:c24a, usage page 0xff80, usage id 0x0080",
        source: "crates/openlogi-device-registry/src/g600.rs",
    },
    EvidenceFact {
        statement: "vendor report ids 0xf0, 0xf3-0xf5 with a 154-byte onboard profile \
                    (libratbag driver-logitech-g600.c)",
        source: "crates/openlogi-device-registry/src/g600.rs",
    },
];

const G600_REQUIRES: &[&str] =
    &["USBPcap or registry capture of the 0xf0 / 0xf3-0xf5 payloads (legacy-0.3.md section 4)"];

/// G602 facts: the registered Nano receiver, and the wpid / DPI refusal
/// observed in `openlogi-device`'s write layer. Both are observations; the
/// device collection identity stays unconfirmed.
const G602_FACTS: [EvidenceFact; 2] = [
    EvidenceFact {
        statement: "bundled Nano receiver 046d:c537 is registered in the receiver table",
        source: "crates/openlogi-device-registry/src/receiver.rs",
    },
    EvidenceFact {
        statement: "the G602 (wpid 0x402c) answers the HID++ 2.0 getSensorDpiList request \
                    (0x2201) with InvalidArgument",
        source: "crates/openlogi-device/src/write/dpi.rs",
    },
];

const G602_REQUIRES: &[&str] = &[
    "the device collection USB identity (direct or through the receiver)",
    "a USB capture of the device frames",
];

/// G700 facts: a wired G700-series device answers the HID++ 2.0 protocol
/// ping with the HID++ 1.0 invalid-sub-id error, as documented by the
/// inventory cache tests. Reference observation; no registry entry, no
/// LGS report data.
const G700_FACTS: [EvidenceFact; 1] = [EvidenceFact {
    statement: "a G700-series device reads the HID++ 2.0 protocol ping (sub id 0x00) and \
                answers with the HID++ 1.0 invalid-sub-id error (issue #757 reference)",
    source: "crates/openlogi-device/src/inventory/tests/cache.rs",
}];

const G700_REQUIRES: &[&str] = &[
    "a probe and a registry entry (legacy-devices.md section 2.1)",
    "a USB capture of the device frames",
];

/// G110 / G500: nothing observed in this repository beyond their absence.
const NO_DATA_REQUIRES: &[&str] = &["a USB capture or a confirmed registry entry"];

const fn g600_facts() -> &'static [EvidenceFact] {
    &G600_FACTS
}

const fn g602_facts() -> &'static [EvidenceFact] {
    &G602_FACTS
}

const fn g700_facts() -> &'static [EvidenceFact] {
    &G700_FACTS
}

/// The evidence level behind an identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Evidence {
    /// Confirmed by the OpenLogi device registry (a named source module).
    Registry(&'static str),
    /// `[hypothesis]`: an educated guess, unconfirmed until capture.
    Hypothesis(&'static str),
    /// No data at all in this repository.
    NoData,
}

/// A USB HID collection identity.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DeviceIdentity {
    /// USB vendor ID.
    pub vendor_id: u16,
    /// USB product ID.
    pub product_id: u16,
    /// HID usage page of the collection.
    pub usage_page: u16,
    /// HID usage ID of the collection.
    pub usage_id: u16,
    /// How this identity is known.
    pub evidence: Evidence,
}

/// A documented report frame of a legacy device.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameRule {
    /// USB report ID.
    pub report_id: u8,
    /// Documented payload length, or `None` when not documented.
    pub length: Option<usize>,
    /// What the frame carries, in one line.
    pub meaning: &'static str,
}

/// A decoded frame of a legacy device this repository can parse.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DecodedFrame {
    /// A G600 frame parsed against the documented rules. Payload contents
    /// are not interpreted: no G600 capture exists in this repository.
    G600(g600::G600Frame),
}

/// Whether the receiver `046d:c537` (the G602's bundled Nano receiver) is
/// registered in OpenLogi's receiver table.
#[must_use]
pub fn g602_receiver_registered() -> bool {
    find_receiver(LOGITECH_VENDOR_ID, 0xc537).is_some()
}

/// The registry descriptor of the G602's bundled Nano receiver, if the
/// repository registers it. `None` means "not registered", never
/// "guessed".
#[must_use]
pub fn g602_receiver() -> Option<&'static openlogi_device_registry::receiver::ReceiverDescriptor> {
    find_receiver(LOGITECH_VENDOR_ID, 0xc537)
}

/// Detect a legacy device by its four-part USB identity.
///
/// The query runs over every [`LegacyDevice::ALL`] entry's own
/// [`LegacyDevice::identity`]: a device detects only when this repository
/// confirms the identity ([`g600::G600_COLLECTION`], from the device
/// registry). Every other device reports `None` - a detected-but-
/// undocumented device would be a fabricated identity, and this function
/// re-lists no id of its own: the registry-backed identities stay the
/// single source (`legacy-devices.md` section 5). Expand [`LegacyDevice`]
/// once a capture or the registry confirms more (`docs/specs/legacy-0.3.md`).
#[must_use]
pub fn detect(
    vendor_id: u16,
    product_id: u16,
    usage_page: u16,
    usage_id: u16,
) -> Option<LegacyDevice> {
    LegacyDevice::ALL.into_iter().find(|device| {
        device.identity().is_some_and(|identity| {
            identity.vendor_id == vendor_id
                && identity.product_id == product_id
                && identity.usage_page == usage_page
                && identity.usage_id == usage_id
        })
    })
}

/// Parse a raw report frame for a legacy device.
///
/// - The G600 (the only confirmed device) is validated against the
///   documented report ids and the 154-byte onboard-profile length; see
///   [`g600::parse`]. Payload contents are not decoded: no capture exists.
/// - Every other device (G110, G500, G602, G700) is `[hypothesis]` or
///   no-data in this repository; the frame is **refused** with
///   [`LegacyError::UnconfirmedDevice`] rather than guessed.
///
/// # Errors
///
/// [`LegacyError::UnconfirmedDevice`] for any device without a confirmed
/// protocol; [`LegacyError::UnknownCode`] / [`LegacyError::BadLength`] for
/// malformed G600 frames.
pub fn parse_frame(
    device: LegacyDevice,
    report_id: u8,
    payload: &[u8],
) -> Result<DecodedFrame, LegacyError> {
    if !device.confirmed() {
        return Err(LegacyError::UnconfirmedDevice {
            device: device.id(),
            code: report_id,
        });
    }
    Ok(DecodedFrame::G600(g600::parse(report_id, payload)?))
}

/// Check a raw G600 frame against the documented rules.
///
/// Kept as a stable entry point for the 0.3 skeleton tests; the body is
/// [`g600::parse`].
///
/// # Errors
///
/// [`LegacyError::UnknownCode`] for an undocumented report id,
/// [`LegacyError::BadLength`] for a profile frame of the wrong size.
pub fn parse_g600_frame(report_id: u8, payload: &[u8]) -> Result<G600Frame, LegacyError> {
    g600::parse(report_id, payload)
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g600_identity_comes_straight_from_the_registry() {
        let identity = LegacyDevice::G600.identity().expect("G600 is registered");
        assert_eq!(identity.vendor_id, 0x046d);
        assert_eq!(identity.product_id, 0xc24a);
        assert_eq!(identity.usage_page, 0xff80);
        assert_eq!(identity.usage_id, 0x0080);
        assert_eq!(
            identity.evidence,
            Evidence::Registry("openlogi_device_registry::g600")
        );
    }

    #[test]
    fn unconfirmed_devices_have_no_identity() {
        for device in [
            LegacyDevice::G110,
            LegacyDevice::G500,
            LegacyDevice::G602,
            LegacyDevice::G700,
        ] {
            assert_eq!(
                device.identity(),
                None,
                "{} has no registry identity",
                device.id()
            );
            assert!(!device.confirmed(), "{} is not confirmed", device.id());
        }
        assert!(LegacyDevice::G600.confirmed());
    }

    #[test]
    fn detect_matches_only_the_g600_collection() {
        assert_eq!(
            detect(0x046d, 0xc24a, 0xff80, 0x0080),
            Some(LegacyDevice::G600)
        );
        // Sibling collections and other vendors are not this device.
        assert_eq!(detect(0x046d, 0xc24a, 0x0001, 0x0002), None);
        assert_eq!(detect(0xffff, 0xc24a, 0xff80, 0x0080), None);
        // The G602 is known only through its receiver, never by device id.
        assert_eq!(detect(0x046d, 0xc537, 0x0001, 0x0002), None);
    }

    #[test]
    fn g602_receiver_is_in_the_registry_table() {
        assert!(g602_receiver_registered());
        assert!(g602_receiver().is_some());
    }

    #[test]
    fn g600_frames_validate_id_and_documented_length() {
        assert_eq!(
            parse_g600_frame(0xf0, &[0x00]),
            Ok(G600Frame::ActiveProfileAndDpiSlot)
        );
        let profile = vec![0u8; G600_PROFILE_LEN];
        assert_eq!(
            parse_g600_frame(0xf3, &profile),
            Ok(G600Frame::OnboardProfile { index: 1 })
        );
        assert_eq!(
            parse_g600_frame(0xf5, &profile),
            Ok(G600Frame::OnboardProfile { index: 3 })
        );
        assert_eq!(
            parse_g600_frame(0xf4, &[0x00; 100]),
            Err(LegacyError::BadLength {
                expected: G600_PROFILE_LEN,
                got: 100
            })
        );
        assert_eq!(
            parse_g600_frame(0xf6, &profile),
            Err(LegacyError::UnknownCode {
                context: "G600 frame report id",
                code: 0xf6
            })
        );
    }

    #[test]
    fn parse_frame_wraps_g600_and_refuses_unconfirmed_devices() {
        let decoded = parse_frame(LegacyDevice::G600, 0xf0, &[0x01]);
        assert_eq!(
            decoded,
            Ok(DecodedFrame::G600(G600Frame::ActiveProfileAndDpiSlot))
        );
        for device in [
            LegacyDevice::G110,
            LegacyDevice::G500,
            LegacyDevice::G602,
            LegacyDevice::G700,
        ] {
            for code in [0x00u8, 0xf0, 0xf3, 0xf6, 0xff] {
                assert_eq!(
                    parse_frame(device, code, &[0x00; 8]),
                    Err(LegacyError::UnconfirmedDevice {
                        device: device.id(),
                        code
                    }),
                    "{} must refuse 0x{code:02x}",
                    device.id()
                );
            }
        }
    }

    #[test]
    fn report_id_constants_agree_with_the_wire() {
        assert_eq!(G600ReportId::ActiveProfile.report_id(), 0xf0);
        assert_eq!(G600ReportId::OnboardProfile1.report_id(), 0xf3);
        assert_eq!(G600ReportId::OnboardProfile2.report_id(), 0xf4);
        assert_eq!(G600ReportId::OnboardProfile3.report_id(), 0xf5);
    }

    #[test]
    fn every_device_id_round_trips_through_from_id() {
        for device in LegacyDevice::ALL {
            assert_eq!(
                LegacyDevice::from_id(device.id()),
                Some(device),
                "{} must round-trip",
                device.id()
            );
        }
        // Unknown ids are refused, never guessed.
        assert_eq!(LegacyDevice::from_id("g999"), None);
        assert_eq!(LegacyDevice::from_id(""), None);
    }

    #[test]
    fn documented_frame_rules_exist_only_for_the_g600() {
        assert_eq!(
            LegacyDevice::G600.documented_frame_rules(),
            g600::G600_FRAME_RULES
        );
        assert_eq!(LegacyDevice::G600.documented_frame_rules().len(), 4);
        for device in [
            LegacyDevice::G110,
            LegacyDevice::G500,
            LegacyDevice::G602,
            LegacyDevice::G700,
        ] {
            assert!(
                device.documented_frame_rules().is_empty(),
                "{} must carry no frame rules",
                device.id()
            );
        }
    }

    #[test]
    fn hypothesis_notes_exist_only_for_unconfirmed_devices() {
        for device in [
            LegacyDevice::G110,
            LegacyDevice::G500,
            LegacyDevice::G602,
            LegacyDevice::G700,
        ] {
            let note = device
                .hypothesis()
                .unwrap_or_else(|| panic!("{} is [hypothesis]", device.id()));
            assert!(
                note.starts_with("[hypothesis]"),
                "{} note must be an explicit [hypothesis]",
                device.id()
            );
        }
        assert_eq!(LegacyDevice::G600.hypothesis(), None);
    }

    #[test]
    fn detect_agrees_with_each_devices_own_identity() {
        // Detection is a query over the same identity table the devices
        // publish: every identity a device carries must detect as itself,
        // and nothing else may.
        for device in LegacyDevice::ALL {
            match device.identity() {
                Some(identity) => {
                    assert!(
                        device.confirmed(),
                        "{} publishes an identity but is not confirmed",
                        device.id()
                    );
                    assert_eq!(
                        detect(
                            identity.vendor_id,
                            identity.product_id,
                            identity.usage_page,
                            identity.usage_id
                        ),
                        Some(device),
                        "{}'s own identity must detect as {}",
                        device.id(),
                        device.id()
                    );
                }
                None => {
                    assert!(
                        !device.confirmed(),
                        "{} is confirmed but carries no identity",
                        device.id()
                    );
                }
            }
        }
    }

    #[test]
    fn detect_refuses_every_identity_the_repository_does_not_list() {
        // Bounded sweep of the identities this repository documents
        // anywhere (Logitech and foreign vendors, mouse and keyboard
        // collections, vendor and generic usage pages): only the registry's
        // G600 collection may detect. The sibling collections of the G710+
        // and the G602 receiver are explicit negatives.
        const VENDORS: [u16; 3] = [0x046d, 0x0461, 0xffff];
        const PRODUCTS: [u16; 7] = [0xc24a, 0xc24d, 0xc537, 0xc52b, 0xc539, 0xc548, 0x0a12];
        const USAGES: [(u16, u16); 6] = [
            (0x0001, 0x0001),
            (0x0001, 0x0002),
            (0x0001, 0x0006),
            (0xff00, 0x0001),
            (0xff80, 0x0001),
            (0xff80, 0x0080),
        ];
        for &vendor in &VENDORS {
            for &product in &PRODUCTS {
                for &(usage_page, usage_id) in &USAGES {
                    let detected = detect(vendor, product, usage_page, usage_id);
                    if (vendor, product, usage_page, usage_id) == (0x046d, 0xc24a, 0xff80, 0x0080) {
                        assert_eq!(detected, Some(LegacyDevice::G600));
                    } else {
                        assert_eq!(
                            detected, None,
                            "{vendor:04x}:{product:04x} {usage_page:04x}/{usage_id:04x} \
                             must not detect"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn unconfirmed_devices_refuse_every_report_id() {
        // A frame from an unconfirmed device is refused whatever it looks
        // like: no payload shape, no report id may sneak past the gate.
        let shapes: [&[u8]; 4] = [&[], &[0x00; 4], &[0xa5; G600_PROFILE_LEN], &[0x5a; 308]];
        for device in [
            LegacyDevice::G110,
            LegacyDevice::G500,
            LegacyDevice::G602,
            LegacyDevice::G700,
        ] {
            for code in 0u8..=0xff {
                for payload in shapes {
                    assert_eq!(
                        parse_frame(device, code, payload),
                        Err(LegacyError::UnconfirmedDevice {
                            device: device.id(),
                            code
                        }),
                        "{} must refuse report {code:#04x} with {} bytes",
                        device.id(),
                        payload.len()
                    );
                }
            }
        }
    }

    #[test]
    fn the_g600_report_id_space_is_decided_exactly() {
        // Sweep the whole 8-bit report id space: the documented ids decode
        // against the documented payload, every other id is refused with
        // UnknownCode - no silent defaults.
        let profile = vec![0x00u8; G600_PROFILE_LEN];
        for code in 0u8..=0xff {
            let decoded = parse_g600_frame(code, &profile);
            let expected = match code {
                0xf0 => Ok(G600Frame::ActiveProfileAndDpiSlot),
                0xf3 => Ok(G600Frame::OnboardProfile { index: 1 }),
                0xf4 => Ok(G600Frame::OnboardProfile { index: 2 }),
                0xf5 => Ok(G600Frame::OnboardProfile { index: 3 }),
                other => Err(LegacyError::UnknownCode {
                    context: "G600 frame report id",
                    code: other,
                }),
            };
            assert_eq!(decoded, expected, "profile payload, {code:#04x}");
            if code == 0xf0 {
                // The id-only frame accepts any payload, empty included.
                assert_eq!(
                    parse_g600_frame(0xf0, &[]),
                    Ok(G600Frame::ActiveProfileAndDpiSlot)
                );
            }
        }
    }

    #[test]
    fn profile_frames_are_length_exact() {
        for &code in &[0xf3u8, 0xf4, 0xf5] {
            for len in [0usize, 1, 153, G600_PROFILE_LEN + 1, 2 * G600_PROFILE_LEN] {
                assert_eq!(
                    parse_g600_frame(code, &vec![0u8; len]),
                    Err(LegacyError::BadLength {
                        expected: G600_PROFILE_LEN,
                        got: len
                    }),
                    "{code:#04x} must reject {len} bytes"
                );
            }
        }
    }

    #[test]
    fn evidence_dossiers_match_the_confirmation_verdict() {
        // The dossier's `confirmed` flag must agree with `LegacyDevice::confirmed`
        // device by device: the evidence is descriptive, the verdict is the gate.
        for device in LegacyDevice::ALL {
            let dossier = device.evidence();
            assert_eq!(dossier.device_id, device.id());
            assert_eq!(dossier.confirmed, device.confirmed());
            assert_eq!(dossier.hypothesis, device.hypothesis());
        }
    }

    #[test]
    fn g110_and_g500_evidence_is_empty_and_unconfirmed() {
        for device in [LegacyDevice::G110, LegacyDevice::G500] {
            let dossier = device.evidence();
            assert!(!dossier.confirmed, "{} is not confirmed", device.id());
            assert!(
                dossier.facts.is_empty(),
                "{} has no observed fact in this repository",
                device.id()
            );
            assert!(
                dossier
                    .hypothesis
                    .is_some_and(|note| note.starts_with("[hypothesis]")),
                "{} carries an explicit [hypothesis]",
                device.id()
            );
            assert!(
                !dossier.requires.is_empty(),
                "{} still requires a capture",
                device.id()
            );
        }
    }

    #[test]
    fn g602_and_g700_facts_name_real_repository_sources() {
        // Every observed fact must name a repository file; the G602 fact set
        // includes the registered receiver and the wpid/DPI refusal observed
        // in the write layer, the G700 the HID++ 1.0 ping observation.
        for device in [LegacyDevice::G602, LegacyDevice::G700] {
            let dossier = device.evidence();
            assert!(
                !dossier.facts.is_empty(),
                "{} has at least one observed fact",
                device.id()
            );
            for fact in dossier.facts {
                assert!(
                    !fact.statement.is_empty(),
                    "{} fact statement must read as an observation",
                    device.id()
                );
                assert!(
                    fact.source.starts_with("crates/"),
                    "{} fact source {:?} must be a repository path",
                    device.id(),
                    fact.source
                );
            }
        }
        // The G602 dossier must name the registered receiver and the wpid.
        let g602 = LegacyDevice::G602.evidence();
        assert!(
            g602.facts
                .iter()
                .any(|fact| fact.source == "crates/openlogi-device-registry/src/receiver.rs"),
            "the G602 receiver fact must name the receiver table"
        );
        assert!(
            g602.facts.iter().any(|fact| {
                fact.source == "crates/openlogi-device/src/write/dpi.rs"
                    && fact.statement.contains("402c")
            }),
            "the G602 wpid fact must name the write-layer observation"
        );
    }

    #[test]
    fn g700_evidence_records_the_hidpp10_observation_without_upgrading() {
        let dossier = LegacyDevice::G700.evidence();
        assert!(
            !dossier.confirmed,
            "the G700 reference observation does not confirm a protocol"
        );
        assert!(
            dossier
                .facts
                .iter()
                .any(|fact| fact.source == "crates/openlogi-device/src/inventory/tests/cache.rs"),
            "the G700 fact must name the inventory observation source"
        );
        assert!(
            !dossier.requires.is_empty(),
            "the G700 still requires a probe and registry entry"
        );
    }

    #[test]
    fn g600_is_the_only_confirmed_device_in_the_dossier() {
        let g600 = LegacyDevice::G600.evidence();
        assert!(g600.confirmed);
        assert!(g600.hypothesis.is_none());
        assert!(!g600.facts.is_empty());
        assert_eq!(
            LegacyDevice::ALL
                .into_iter()
                .filter(|device| device.evidence().confirmed)
                .count(),
            1,
            "G600 is the only confirmed device"
        );
    }

    #[test]
    fn parse_frame_g600_errors_propagate_through_the_gate() {
        // The public gate must surface the same parser verdicts as the
        // dedicated entry point: an unknown report id stays UnknownCode
        // whatever the payload looks like, profile frames stay
        // length-exact down to one byte, and the id-only frame accepts
        // any length up to and beyond the profile size.
        let payloads: [&[u8]; 3] = [&[], &[0x00u8; 8], &[0xa5u8; G600_PROFILE_LEN]];
        for payload in payloads {
            assert_eq!(
                parse_frame(LegacyDevice::G600, 0xf1, payload),
                Err(LegacyError::UnknownCode {
                    context: "G600 frame report id",
                    code: 0xf1
                }),
                "0xf1 must be refused at {} bytes",
                payload.len()
            );
        }
        assert_eq!(
            parse_frame(LegacyDevice::G600, 0xf3, &[]),
            Err(LegacyError::BadLength {
                expected: G600_PROFILE_LEN,
                got: 0
            })
        );
        assert_eq!(
            parse_frame(LegacyDevice::G600, 0xf4, &[0x00u8; 153]),
            Err(LegacyError::BadLength {
                expected: G600_PROFILE_LEN,
                got: 153
            })
        );
        // The id-only frame accepts any length, from empty to beyond
        // the profile size; the bulk payload lives on the heap.
        let bulk = vec![0xa5u8; 64 * 1024];
        for payload in [&[][..], &[0x00u8; 1], bulk.as_slice()] {
            assert_eq!(
                parse_frame(LegacyDevice::G600, 0xf0, payload),
                Ok(DecodedFrame::G600(G600Frame::ActiveProfileAndDpiSlot)),
                "0xf0 must accept {} bytes",
                payload.len()
            );
        }
    }

    #[test]
    fn from_id_refuses_every_form_but_the_exact_lowercase() {
        // Only the exact lowercase ids round-trip: case variants,
        // padding, and near-misses are unknown ids, never guesses.
        for bad in [
            "", " ", "G600", "g600 ", " g600", "G110", "g1110", "g0", "gx", "G700n",
        ] {
            assert_eq!(LegacyDevice::from_id(bad), None, "{bad:?} must be refused");
        }
    }
}
