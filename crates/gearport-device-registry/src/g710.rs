//! Logitech G710+ keyboard raw-HID identity.
//!
//! The G710+ answers no HID++ request at all: it is raw-HID over a second
//! USB interface whose vendor feature-report collection carries usage page
//! `0xff00` (LGS manifest `Device_Manifest.xml`:
//! `usagepage="0xff00" pid="0xc24d" vid="0x046d"`). Its configuration lives
//! in vendor feature reports read and written over that interface; the
//! opening, read, and write mechanics belong to the device layer, and the
//! byte-level protocol to `gearport-legacy`. This module records only the
//! identity facts an enumerator needs: which USB tuple is a G710+ and the
//! driver-family identifier its inventory rows carry.
//!
//! The second interface's `usage_id` is not yet confirmed: it is absent
//! from the LGS manifest and the USBPcap capture that will pin it down is
//! still open (`g710-hidpp10-ids.md` § 1, строка 8;
//! `docs/specs/g710-hidpp10-ids.md` § 9). Until then matching is by
//! `(vendor_id, product_id, usage_page)` only, and `G710_USAGE_ID` keeps
//! the same placeholder the device fixture does (`usage_id: 0` in
//! `fixtures/devices/g710-001/profile.json`).

use crate::LOGITECH_VENDOR_ID;

/// Stable driver-family identifier carried by standalone G710+ inventory.
///
/// Must stay equal to the `driver_id` in the `g710-001` device fixture.
pub const G710_DRIVER_ID: &str = "g710-legacy";
/// G710+ USB product ID.
pub const G710_PRODUCT_ID: u16 = 0xc24d;
/// Usage page of the G710+'s vendor feature-report collection.
pub const G710_USAGE_PAGE: u16 = 0xff00;
/// Usage ID of the G710+'s vendor feature-report collection.
///
/// A placeholder, not a measured fact: the real value awaits a USBPcap
/// capture. See the module docs.
pub const G710_USAGE_ID: u16 = 0x0000;
/// Marketed product name.
pub const G710_NAME: &str = "Logitech G710+ Gaming Keyboard";

/// An HID collection tuple that identifies a G710+.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct G710Collection {
    /// USB vendor ID.
    pub vendor_id: u16,
    /// USB product ID.
    pub product_id: u16,
    /// Usage page of the collection.
    pub usage_page: u16,
}

impl G710Collection {
    /// The vendor feature-report collection of the Logitech G710+.
    #[must_use]
    pub const fn logitech() -> Self {
        Self {
            vendor_id: LOGITECH_VENDOR_ID,
            product_id: G710_PRODUCT_ID,
            usage_page: G710_USAGE_PAGE,
        }
    }
}

/// Whether the G710+'s vendor feature-report collection is this tuple.
///
/// Deliberately ignores `usage_id` until the capture confirms it (see the
/// module docs); a tuple with any other usage page, product ID, or vendor
/// does not match, even on the same product family.
#[must_use]
pub fn matches_g710(collection: G710Collection) -> bool {
    collection == G710Collection::logitech()
}

#[cfg(test)]
mod tests {
    use super::{G710Collection, G710_DRIVER_ID, G710_NAME, G710_USAGE_ID, matches_g710};

    /// The fixture the identity must agree with.
    const FIXTURE_DRIVER_ID: &str = "g710-legacy";

    #[test]
    fn the_logitech_g710_plus_collection_matches() {
        assert!(matches_g710(G710Collection::logitech()));
        assert_eq!(
            G710Collection::logitech(),
            G710Collection {
                vendor_id: 0x046d,
                product_id: 0xc24d,
                usage_page: 0xff00,
            }
        );
    }

    #[test]
    fn only_the_vendor_page_of_the_second_interface_matches() {
        // The standard 6KRO keyboard collection of the same device.
        let keyboard = G710Collection {
            vendor_id: 0x046d,
            product_id: 0xc24d,
            usage_page: 0x0001,
        };
        assert!(!matches_g710(keyboard));
        // Another product family.
        let g600 = G710Collection {
            vendor_id: 0x046d,
            product_id: 0xc24a,
            usage_page: 0xff00,
        };
        assert!(!matches_g710(g600));
        // Another vendor.
        let other_vendor = G710Collection {
            vendor_id: 0xffff,
            product_id: 0xc24d,
            usage_page: 0xff00,
        };
        assert!(!matches_g710(other_vendor));
    }

    #[test]
    fn identity_constants_agree_with_the_device_fixture() {
        // fixtures/devices/g710-001/profile.json: driver_id and name.
        assert_eq!(G710_DRIVER_ID, FIXTURE_DRIVER_ID);
        assert_eq!(G710_NAME, "Logitech G710+ Gaming Keyboard");
        // usage_id stays the fixture's placeholder until the capture lands.
        assert_eq!(G710_USAGE_ID, 0x0000);
    }
}