//! Bare-USB-identity → inventory category skeleton for standalone families.
//!
//! Wave 37, task 0.3. A [`detect`] answers, from the bare VID/PID, which
//! standalone family a device belongs to and its marketed name. It is a lookup
//! into the existing identity tables ([`crate::litra::LITRA_DEVICES`],
//! [`crate::keypad::KEYPADS`]), never a parallel table: the tables stay the
//! single source and `[Keypad]`'s kind decision remains owned by the direct
//! path (`openlogi-device`'s `direct_identity_kind`).
//!
//! The skeleton answers the category and the name and nothing else. A
//! confirmed protocol's writes live where they already live - the Litra
//! `0x1990` writer in `openlogi-hid`, the keypad's LCD vendor channel in
//! `openlogi-device` - and an unconfirmed identity must never grow a write
//! path from here.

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
    use super::{Category, Detected, detect};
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
}
