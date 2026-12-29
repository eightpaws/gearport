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
use openlogi_device_registry::{
    LOGITECH_VENDOR_ID, g600 as g600_registry, receiver::find_receiver,
};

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
/// Only the G600 is confirmed in this repository; every other answer is
/// `None` by design - a detected-but-undocumented device would be a
/// fabricated identity. Expand this once a capture or the registry
/// confirms more (see `docs/specs/legacy-0.3.md`).
///
/// [`openlogi_device_registry::g600::matches_g600`]
#[must_use]
pub fn detect(
    vendor_id: u16,
    product_id: u16,
    usage_page: u16,
    usage_id: u16,
) -> Option<LegacyDevice> {
    if g600_registry::matches_g600(vendor_id, product_id, usage_page, usage_id) {
        return Some(LegacyDevice::G600);
    }
    None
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
}
