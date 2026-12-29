//! Bare-USB-identity → inventory category skeleton for standalone families.
//!
//! Wave 37, task 0.3. A [`detect`] answers, from the bare VID/PID, which
//! standalone family a device belongs to and its marketed name. It is a lookup
//! into the existing identity tables ([`crate::litra::LITRA_DEVICES`],
//! [`crate::keypad::KEYPADS`]), never a parallel table: the tables stay the
//! single source and `[Keypad]`'s kind decision remains owned by the direct
//! path (`openlogi-device`'s `direct_identity_kind`).
//! The skeleton answers the category, the name, and the read/control verdict
//! ([`Control`]) and nothing else. A confirmed protocol's writes live where
//! they already live - the Litra `0x1990` writer in `openlogi-hid`, the
//! keypad's LCD vendor channel in `openlogi-device` - and an unconfirmed
//! identity must never grow a write path from here.

use crate::keypad::find_keypad;
use crate::litra::LITRA_DEVICES;

/// The inventory category of a standalone device family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    /// A light: the standalone path classifies it as `DeviceKind::Light`.
    Light,
    /// A keypad/console: the direct path classifies it as the number-pad
    /// family (`DeviceKind::Numpad`).
    Keypad,
}

impl Category {
    /// The stable lowercase label inventory output uses for this category.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Keypad => "keypad",
        }
    }
}

/// A detected standalone identity: the category it falls into and its
/// marketed name from the identity table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detected {
    /// The family category this identity falls into.
    pub category: Category,
    /// The marketed name, as the identity table records it.
    pub name: &'static str,
}

/// What a detected family's confirmed protocol surface allows.
///
/// This is the verdict on *whether* read/control is possible for an identity
/// the tables claim; the writes themselves stay with their owners (the Litra
/// `0x1990` writer in `openlogi-device`'s `write::litra`, the keypad's LCD
/// vendor channel in `openlogi-device`'s `key_display`). A family here gets a
/// verdict, never a new write path, and an unconfirmed identity the module
/// never claims gets no verdict at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Control {
    /// A confirmed HID++ read+write feature exists: Litra's `0x1990
    /// Illumination`, reached over the light's own HID node with a raw-report
    /// fallback (`docs/DECISIONS.md` 2026-10; `openlogi-hidpp`'s
    /// `IlluminationFeature`, `openlogi-device`'s `write::litra`).
    Illumination,
    /// The identity is confirmed, but no confirmed HID++ read or write
    /// exists for it: everything beyond recognizing the family is dry-run /
    /// plan. The keypad's grid keys and LCD live on a vendor report channel
    /// (input `0x13`, output `0x14`), not on a HID++ feature, so its HID++
    /// surface stays dry-run.
    DryRun,
}

impl Control {
    /// The stable lowercase label inventory output uses for this verdict.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Illumination => "illumination",
            Self::DryRun => "dry-run",
        }
    }
}

impl Detected {
    /// The read/control verdict the detected family's confirmed protocol
    /// gives.
    #[must_use]
    pub const fn control(self) -> Control {
        match self.category {
            Category::Light => Control::Illumination,
            Category::Keypad => Control::DryRun,
        }
    }
}

/// Finds the standalone family a bare USB identity (VID/PID) belongs to.
///
/// `None` for every identity no table claims - the skeleton never guesses.
/// The Litra usage tuple is part of the live raw-HID identity
/// ([`crate::litra::find_litra`]); this lookup names the family from the
/// VID/PID the way the keypad table already does, which is what the
/// host-side listings (for a light whose vendor collection the host
/// disabled) need.
#[must_use]
pub fn detect(vendor_id: u16, product_id: u16) -> Option<Detected> {
    if let Some(litra) = LITRA_DEVICES
        .iter()
        .find(|device| device.vendor_id == vendor_id && device.product_id == product_id)
    {
        return Some(Detected {
            category: Category::Light,
            name: litra.model.name(),
        });
    }
    if let Some(keypad) = find_keypad(vendor_id, product_id) {
        return Some(Detected {
            category: Category::Keypad,
            name: keypad.name,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{Category, Control, Detected, detect};
    use crate::LOGITECH_VENDOR_ID;
    use crate::keypad::KEYPADS;
    use crate::litra::LITRA_DEVICES;

    #[test]
    fn the_litra_table_claims_the_light_category() {
        for litra in LITRA_DEVICES {
            assert_eq!(
                detect(LOGITECH_VENDOR_ID, litra.product_id),
                Some(Detected {
                    category: Category::Light,
                    name: litra.model.name(),
                }),
                "{:04x}:{:04x}",
                litra.vendor_id,
                litra.product_id
            );
        }
    }

    #[test]
    fn the_keypad_table_claims_the_keypad_category() {
        for keypad in KEYPADS {
            assert_eq!(
                detect(LOGITECH_VENDOR_ID, keypad.product_id),
                Some(Detected {
                    category: Category::Keypad,
                    name: keypad.name,
                }),
                "{:04x}:{:04x}",
                keypad.vendor_id,
                keypad.product_id
            );
        }
    }

    #[test]
    fn a_mixed_identity_family_names_both_categories() {
        assert_eq!(
            detect(LOGITECH_VENDOR_ID, 0xc900),
            Some(Detected {
                category: Category::Light,
                name: "Litra Glow",
            })
        );
        assert_eq!(
            detect(LOGITECH_VENDOR_ID, 0xc901),
            Some(Detected {
                category: Category::Light,
                name: "Litra Beam",
            })
        );
        assert_eq!(
            detect(LOGITECH_VENDOR_ID, 0xc354),
            Some(Detected {
                category: Category::Keypad,
                name: "MX Creative Keypad",
            })
        );
    }

    #[test]
    fn an_unknown_identity_is_never_clamed() {
        // A Litra PID with a different usage is still a Litra product family
        // member; an unlisted PID and a foreign vendor are not.
        assert_eq!(detect(LOGITECH_VENDOR_ID, 0xc902), None);
        assert_eq!(detect(0x1234, 0xc900), None);
        assert_eq!(detect(0x046d, 0x0000), None);
    }

    #[test]
    fn category_labels_are_stable_lowercase_words() {
        assert_eq!(Category::Light.as_str(), "light");
        assert_eq!(Category::Keypad.as_str(), "keypad");
    }

    #[test]
    fn the_control_verdict_follows_the_confirmed_protocol() {
        // Litra: `0x1990 Illumination` is the confirmed read+write feature.
        for litra in LITRA_DEVICES {
            let detected = detect(LOGITECH_VENDOR_ID, litra.product_id).expect("Litra identity");
            assert_eq!(detected.control(), Control::Illumination);
        }
        // Keypad: the identity is confirmed, but no HID++ read or write is;
        // its grid and LCD live on the vendor report channel.
        let keypad = detect(LOGITECH_VENDOR_ID, 0xc354).expect("keypad identity");
        assert_eq!(keypad.control(), Control::DryRun);
    }

    #[test]
    fn an_unconfirmed_identity_gets_no_verdict() {
        // No detection, no verdict: the skeleton never names a control path
        // for an identity no table claims.
        assert!(detect(LOGITECH_VENDOR_ID, 0xc902).is_none());
    }

    #[test]
    fn control_labels_are_stable_words() {
        assert_eq!(Control::Illumination.as_str(), "illumination");
        assert_eq!(Control::DryRun.as_str(), "dry-run");
    }
}
