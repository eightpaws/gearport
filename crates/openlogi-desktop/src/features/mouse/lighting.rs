//! Mouse "подсветка" — a pure verdict on the lighting a mouse reports.
//!
//! A gaming mouse reaches light in one of two ways. RGB (HID++ `0x8070` /
//! `0x8071` / `0x8080` / `0x8081`) gives the full effect engine the Lighting
//! tab drives. A plain `0x1982` Backlight is the timer card on the Device
//! tab. A mouse that reports neither — a G502 X Lightspeed has neither — gets
//! the honest "unsupported" note instead of a silent nothing.
//!
//! DPI actions carry their own gate next to it: cycling or setting DPI runs
//! through the agent's `set_dpi` path, which the sensor registers
//! (`0x2201` / `0x2202`) satisfy on their own. A mouse without the
//! `0x1b04` gesture table but with a sensor (the G502 X's case) can still
//! toggle and step its DPI, so the action stays assignable.

use openlogi_core::device::Capabilities;

/// What a mouse reports of things its settings can adjust: RGB, a plain
/// `0x1982` backlight timer, or nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseLighting {
    /// RGB colour and effect engine — the Lighting tab's palette.
    Rgb,
    /// A `0x1982` backlight timer — the Device tab's card.
    Backlight,
    /// No light control the software can speak to.
    #[default]
    Unsupported,
}

impl MouseLighting {
    /// The verdict from a device's measured or presumed [`Capabilities`].
    #[must_use]
    pub fn from_caps(caps: &Capabilities) -> Self {
        match (caps.lighting, caps.backlight) {
            (true, _) => Self::Rgb,
            (false, true) => Self::Backlight,
            _ => Self::Unsupported,
        }
    }

    /// Whether the app can drive any light on this device.
    #[must_use]
    pub fn supported(self) -> bool {
        !matches!(self, Self::Unsupported)
    }
}

/// Whether the DPI actions (toggle, cycle, presets) make sense on a device:
/// its sensor registers (`0x2201` / `0x2202`) let the agent write DPI, or the
/// `0x1b04` walker found gesture-level DPI controls. A G502 X Lightspeed
/// answers `0x2202` without `0x1b04`, so its DPI actions stay usable.
#[must_use]
pub fn dpi_actions_supported(caps: &Capabilities) -> bool {
    caps.dpi_gestures || caps.pointer
}

#[cfg(test)]
mod tests {
    use openlogi_core::device::Capabilities;

    use super::{MouseLighting, dpi_actions_supported};

    fn caps(light: bool, backlight: bool) -> Capabilities {
        Capabilities {
            lighting: light,
            backlight,
            ..Capabilities::default()
        }
    }

    fn caps_with_pointer(dpi_gestures: bool, pointer: bool) -> Capabilities {
        Capabilities {
            pointer,
            dpi_gestures,
            ..Capabilities::default()
        }
    }

    #[test]
    fn rgb_beats_the_backlight_timer() {
        assert_eq!(
            MouseLighting::from_caps(&caps(true, true)),
            MouseLighting::Rgb
        );
    }

    #[test]
    fn a_backlight_device_gets_its_timer_card() {
        assert_eq!(
            MouseLighting::from_caps(&caps(false, true)),
            MouseLighting::Backlight
        );
    }

    #[test]
    fn a_mouse_with_neither_gets_the_unsupported_verdict() {
        assert_eq!(MouseLighting::default(), MouseLighting::Unsupported);
        assert_eq!(
            MouseLighting::from_caps(&caps(false, false)),
            MouseLighting::Unsupported
        );
    }

    #[test]
    fn supported_matches_the_verdict() {
        assert!(MouseLighting::Rgb.supported());
        assert!(MouseLighting::Backlight.supported());
        assert!(!MouseLighting::Unsupported.supported());
    }

    #[test]
    fn a_sensor_register_alone_keeps_the_dpi_actions() {
        // The G502 X case: no 0x1b04 gestures, 0x2202 writes still work.
        assert!(dpi_actions_supported(&caps_with_pointer(false, true)));
        // A gesture table alone (no sensor) is also enough.
        assert!(dpi_actions_supported(&caps_with_pointer(true, false)));
        // Neither: the actions have nothing to write.
        assert!(!dpi_actions_supported(&caps_with_pointer(false, false)));
        assert!(dpi_actions_supported(&caps_with_pointer(true, true)));
    }
}
