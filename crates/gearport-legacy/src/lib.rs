//! Read-only decode of the Logitech G710+ (046d:c24d) legacy raw-HID protocol.
//!
//! The G710+ predates HID++ 2.0 and answers no HID++ request: LGS talks to it
//! through vendor reports on the second USB interface (usage page `0xff00`).
//! Per `docs/specs/g710-protocol.md` and `docs/specs/g710-hidpp10-ids.md`,
//! the reports that matter are:
//!
//! - report id `3`: G1-G6 / M1-M3 / M-R key events (4 bytes),
//! - feature 6: LED state for M1-M3 and M-R (`leds << 4` in value 0),
//! - feature 8: backlight brightness, whose GET response always returns the
//!   firmware default - the effective brightness must be cached host-side,
//! - feature 9: G-key mapping, 2 bytes per key, 13 zero bytes disable the
//!   G-key to number-row mirroring,
//! - the `0x0305` report: game-mode state (Windows path).
//!
//! The read side is decode-only: it takes bytes that arrived from the device
//! and returns typed values. The write side is encoder-only ([`crate::encode`])
//! plus a dry-run writer ([`crate::writer`]): pure functions that build the
//! payload bytes for the set directions of features 6, 8, 9 and the `0x0305`
//! report, and a simulated session that plans and verifies those bytes against
//! an in-memory stand-in - so a call site can log, inspect, or test what it
//! would send without sending anything.
//!
//! [`crate::live`] is the one piece that touches hardware, and it is read-only:
//! [`crate::probe_g710_live`] opens the connected G710+ on Windows, GETs the
//! LED, backlight and game-mode feature reports, and closes the handle - no
//! write, ever. Everything else here queues no write and opens no handle; the
//! layouts stay `[hypothesis]` until the USBPcap capture (g710-hidpp10-ids.md,
//! section 5) confirms them.
//!
//! Types marked `[hypothesis]` in their docs carry a documented guess
//! whose confirmation is tracked in the spec.

#![deny(missing_docs)]

mod backlight;
mod control;
mod encode;
mod error;
mod events;
mod game_mode;
mod led;
pub mod legacy;
pub mod live;
mod mapping;
mod record;
mod session;
mod writer;

pub use backlight::{BacklightCache, DEFAULT_BRIGHTNESS};
pub use control::{
    ControlChannel, G710ControlError, G710PreState, LiveStep, LiveWriteReport, PRE_STATE_IDS,
    apply_live, backup_live, profile_intent, profile_nibble, run_session,
};
pub use encode::{
    MIRROR_DISABLE_PAYLOAD, encode_backlight, encode_game_mode, encode_gkey_mapping,
    encode_leds_value,
};
pub use error::LegacyError;
pub use events::{Key3Event, Report3};
pub use game_mode::{GAME_MODE_REPORT_LEN, GameModeState, decode_game_mode};
pub use led::{LedBits, MKeyState, decode_leds};
pub use legacy::{
    DecodedFrame, DeviceEvidence, DeviceIdentity, Evidence, EvidenceFact, FrameRule,
    G600_COLLECTION, G600_FRAME_RULES, G600_PROFILE_LEN, G600Frame, G600ReportId, LegacyDevice,
    detect, g602_receiver, g602_receiver_registered, parse_frame, parse_g600_frame,
};
pub use live::{G710LiveError, G710LiveFrame, G710LiveSnapshot, probe_g710_live};
pub use mapping::{
    FUNCTION_KEY_USAGES, GKEY_COMMANDS, GKEY_COUNT, GKeyCommand, GKeyMapping, MAPPING_ENTRY_LEN,
    MIRROR_DISABLE_LEN, RemapUsageError, decode_gkey_mapping, gkey_commands, is_mirror_disabled,
    remap_table_from_usages, validated_remap_table,
};
pub use record::{
    FEATURE_ID_BACKLIGHT, FEATURE_ID_GKEY_MAPPING, FEATURE_ID_LEDS, G710Record,
    REPORT_ID_GAME_MODE, REPORT_ID_KEY_EVENTS, decode_record, decode_report,
};
pub use session::{G710Session, G710SessionError, G710Snapshot, SessionLogEntry};
pub use writer::{
    Frame, PlannedStep, SimulatedDevice, StepOutcome, StepVerdict, WriteError, WriteIntent,
    WritePlan,
};

/// USB vendor ID shared by all Logitech devices.
pub const LOGITECH_VENDOR_ID: u16 = 0x046d;
/// USB product ID of the G710+ keyboard (G600 is 0xc24a, a different device).
pub const PRODUCT_ID: u16 = 0xc24d;
/// Usage page of the G710+ vendor collection on the second interface.
pub const USAGE_PAGE: u16 = 0xff00;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_matches_the_g710_id_registry() {
        // g710-hidpp10-ids.md, section 1: VID/PID confirmed by the LGS manifest.
        assert_eq!(LOGITECH_VENDOR_ID, 0x046d);
        assert_eq!(PRODUCT_ID, 0xc24d);
        assert_eq!(USAGE_PAGE, 0xff00);
    }
}
