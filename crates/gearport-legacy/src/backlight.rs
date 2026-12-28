//! Feature 8: backlight brightness cache. [hypothesis]
//!
//! Per jk8978/logitech-g710-macos and K900/g710 cited in
//! `g710-hidpp10-ids.md` (row 5), feature 8 brightness GET always returns the
//! firmware default and ignores SET_REPORT; the kernel module works around
//! it with `HID_QUIRK_NOGET` and a driver-side cache. The same cache lives
//! host-side here: brightness the app has set is remembered, and a GET
//! response is treated as the default until a local set updates it.
//!
//! Decode-only contract: this crate never issues GET or SET itself; the cache
//! records what the caller observed or set, it does not touch the device.

use super::led::LedBits;

/// Default brightness the firmware reports on a feature 8 GET, before any
/// local set has been observed. The exact default level is unconfirmed by
/// capture (g710-hidpp10-ids.md, row 5); the cache therefore starts at the
/// neutral 0x00 and lets the first local set decide.
pub const DEFAULT_BRIGHTNESS: u8 = 0x00;

/// Host-side brightness cache for feature 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BacklightCache {
    brightness: u8,
    set_seen: bool,
}

impl BacklightCache {
    /// A cache with no set observed: brightness reads as the firmware
    /// default.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            brightness: DEFAULT_BRIGHTNESS,
            set_seen: false,
        }
    }

    /// Current brightness, per the cache: the value the host last set, or
    /// the firmware default when nothing was ever set.
    #[must_use]
    pub const fn brightness(&self) -> u8 {
        self.brightness
    }

    /// Whether a local brightness set has been observed yet.
    #[must_use]
    pub const fn set_seen(&self) -> bool {
        self.set_seen
    }

    /// Record the brightness the host just set (issue #2729 plan: switching
    /// an M layer must switch the LED colour, so the cache must follow every
    /// local change).
    pub const fn record_set(&mut self, brightness: u8) {
        self.brightness = brightness;
        self.set_seen = true;
    }

    /// Record a decoded feature 6 LED nibble as the observed brightness.
    pub const fn record_led_nibble(&mut self, bits: LedBits) {
        self.brightness = bits.bits();
    }
}

impl Default for BacklightCache {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_cache_reads_default() {
        let cache = BacklightCache::new();
        assert_eq!(cache.brightness(), DEFAULT_BRIGHTNESS);
        assert!(!cache.set_seen());
    }

    #[test]
    fn default_impl_matches_new() {
        assert_eq!(BacklightCache::default(), BacklightCache::new());
    }

    #[test]
    fn record_set_makes_the_value_authoritative() {
        let mut cache = BacklightCache::new();
        cache.record_set(0x03);
        assert_eq!(cache.brightness(), 0x03);
        assert!(cache.set_seen());
    }

    #[test]
    fn last_set_wins() {
        let mut cache = BacklightCache::new();
        cache.record_set(0x02);
        cache.record_set(0x05);
        assert_eq!(cache.brightness(), 0x05);
    }

    #[test]
    fn recorded_nibble_overwrites_brightness() {
        // Decode the nibble the documented way (0x40 >> 4 = 0x04) instead of
        // constructing the private tuple field.
        let bits = crate::led::decode_leds(&[0x40]).expect("feature 6 byte decodes");
        let mut cache = BacklightCache::new();
        cache.record_set(0x09);
        cache.record_led_nibble(bits);
        assert_eq!(cache.brightness(), 0x04);
        assert!(cache.set_seen());
    }
}
