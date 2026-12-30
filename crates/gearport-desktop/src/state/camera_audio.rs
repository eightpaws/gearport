//! Host-side microphone and Logitech headset inventory cached for the
//! read-only device inspector.
//!
//! Cameras are already enumerated by the runtime's camera scan; microphones
//! and headsets come from the same `gearport-camera` host inventory the CLI
//! projects into `devices --json` (`camera_audio`). Neither touches HID++:
//! this is the OS audio/PnP view, kept in state so the inspector render path
//! never blocks on an enumeration call.

use gearport_camera::{AudioEndpointInfo, HeadsetInfo};

/// Last host enumeration of microphones and Logitech gaming headsets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CameraAudio {
    microphones: Vec<AudioEndpointInfo>,
    headsets: Vec<HeadsetInfo>,
}

impl CameraAudio {
    /// Enumerate the host's microphones and headsets. Intended to run on the
    /// background executor alongside the camera scan, never in a render path.
    #[must_use]
    #[expect(dead_code, reason = "background audio scan disabled in 0.1.2")]
    pub(crate) fn scan() -> Self {
        Self {
            microphones: gearport_camera::list_microphones(),
            headsets: gearport_camera::list_headsets(),
        }
    }

    /// Build a cache from explicit host inventories (tests and callers that
    /// already enumerated the lists elsewhere).
    #[cfg(test)]
    #[must_use]
    pub(crate) fn from_parts(
        microphones: Vec<AudioEndpointInfo>,
        headsets: Vec<HeadsetInfo>,
    ) -> Self {
        Self {
            microphones,
            headsets,
        }
    }

    /// Present capture endpoints (microphones and headset microphones).
    #[must_use]
    pub(crate) fn microphones(&self) -> &[AudioEndpointInfo] {
        &self.microphones
    }

    /// Recognized Logitech gaming headsets currently attached.
    #[must_use]
    pub(crate) fn headsets(&self) -> &[HeadsetInfo] {
        &self.headsets
    }
}
