//! Compatibility re-exports for semantic keyboard-backlight types.
//!
//! The pure domain types live in `gearport-core`; HID++ conversion and
//! transport remain in this crate's write layer.

pub use gearport_core::hid::backlight::{
    BacklightChange, BacklightControls, BacklightDuration, BacklightDurationError, BacklightMode,
    BacklightState, BacklightStatus,
};
