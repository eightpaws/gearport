//! Creates the uinput devices Gearport uses on Linux.
//!
//! Their names, and the check that recognizes them, live in
//! [`gearport_core::uinput`] so the permissions probe can use them without
//! linking evdev; they are re-exported here for the hook and the injector.

use std::io;

use evdev::uinput::{VirtualDevice, VirtualDeviceBuilder};
pub use gearport_core::uinput::{Device, is_own_device};

/// Start a uinput builder for `device` that already carries its name.
///
/// # Errors
///
/// Returns the error from opening `/dev/uinput`.
pub fn builder(device: Device) -> io::Result<VirtualDeviceBuilder<'static>> {
    Ok(VirtualDevice::builder()?.name(device.name()))
}
