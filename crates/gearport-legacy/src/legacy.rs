//! 0.3 skeleton: identity detection and frame rules for the LGS-era Logitech
//! devices beyond the G710+ (G110, G500, G600, G602, G700).
//!
//! Evidence discipline (root AGENTS.md, `.agents/rules/rust.md`):
//!
//! - The G600 is the only device in this list with a confirmed identity in
//!   this repository ([`openlogi_device_registry::g600`], sourced from
//!   libratbag's `driver-logitech-g600.c`). Its report ids and the 154-byte
//!   onboard-profile length are documented in that module's docs.
//! - G110, G500, G602, and G700 have **no protocol data** in this
//!   repository. Identity and frame layouts for them are therefore
//!   explicitly `[hypothesis]` or missing; this module never invents bytes.
//!   The G602 is only known through its bundled Nano receiver
//!   (`046d:c537`, [`openlogi_device_registry::receiver`]); the device
//!   collection itself is unconfirmed.
//!
//! See `docs/specs/legacy-0.3.md` for the specification stub and
//! `fixtures/raw-hid/legacy-0.3/records.json` for the recorded no-data
//! specimens.

use crate::LegacyError;
use openlogi_device_registry::{LOGITECH_VENDOR_ID, g600, receiver::find_receiver};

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

/// G600 vendor collection on the second interface, straight from the
/// registry (the single source of device IDs in this repository).
pub const G600_COLLECTION: DeviceIdentity = DeviceIdentity {
    vendor_id: LOGITECH_VENDOR_ID,
    product_id: g600::G600_PRODUCT_ID,
    usage_page: g600::G600_USAGE_PAGE,
    usage_id: g600::G600_USAGE_ID,
    evidence: Evidence::Registry("openlogi_device_registry::g600"),
};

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

/// Frame rules documented for the G600 (libratbag `driver-logitech-g600.c`,
/// as recorded in `openlogi-device-registry`'s G600 docs). Payload contents
/// are not decoded here: the bytes live outside this repository.
pub const G600_FRAME_RULES: &[FrameRule] = &[
    FrameRule {
        report_id: 0xf0,
        length: None,
        meaning: "active profile and DPI slot",
    },
    FrameRule {
        report_id: 0xf3,
        length: Some(154),
        meaning: "onboard profile 1",
    },
    FrameRule {
        report_id: 0xf4,
        length: Some(154),
        meaning: "onboard profile 2",
    },
    FrameRule {
        report_id: 0xf5,
        length: Some(154),
        meaning: "onboard profile 3",
    },
];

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

/// Whether the receiver `046d:c537` (the G602's bundled Nano receiver) is
/// registered in OpenLogi's receiver table.
#[must_use]
pub fn g602_receiver_registered() -> bool {
    find_receiver(LOGITECH_VENDOR_ID, 0xc537).is_some()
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
    if g600::matches_g600(vendor_id, product_id, usage_page, usage_id) {
        return Some(LegacyDevice::G600);
    }
    None
}

/// Check a raw G600 frame against the documented rules.
///
/// The report id must be one of `0xf0`, `0xf3`, `0xf4`, `0xf5`; the three
/// profile frames must carry exactly 154 bytes (the documented onboard
/// profile length). Contents are not decoded - that is the next capture's
/// job (`docs/specs/legacy-0.3.md` section 2).
///
/// # Errors
///
/// [`LegacyError::UnknownCode`] for an undocumented report id,
/// [`LegacyError::BadLength`] for a profile frame of the wrong size.
pub fn parse_g600_frame(report_id: u8, payload: &[u8]) -> Result<G600Frame, LegacyError> {
    match report_id {
        0xf0 => Ok(G600Frame::ActiveProfileAndDpiSlot),
        0xf3..=0xf5 => {
            const PROFILE_LEN: usize = 154;
            if payload.len() != PROFILE_LEN {
                return Err(LegacyError::BadLength {
                    expected: PROFILE_LEN,
                    got: payload.len(),
                });
            }
            Ok(G600Frame::OnboardProfile {
                index: report_id - 0xf2,
            })
        }
        other => Err(LegacyError::UnknownCode {
            context: "G600 frame report id",
            code: other,
        }),
    }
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
        }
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
    }

    #[test]
    fn g600_frames_validate_id_and_documented_length() {
        assert_eq!(
            parse_g600_frame(0xf0, &[0x00]),
            Ok(G600Frame::ActiveProfileAndDpiSlot)
        );
        let profile = vec![0u8; 154];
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
                expected: 154,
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
}
