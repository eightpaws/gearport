//! Live G710+ probe integration test - ignored by default, for the machine
//! with the connected keyboard (046d:c24d). Read-only: GET feature reports
//! only, never a set.
//!
//! `cargo test -p gearport-legacy --test g710_live -- --ignored`

#![cfg(target_os = "windows")]

use gearport_legacy::{G710LiveError, probe_g710_live};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a connected G710+; run with --ignored on hardware"]
    fn live_probe_reads_the_keyboard_read_only() {
        let snapshot = match probe_g710_live() {
            Ok(s) => s,
            Err(G710LiveError::DeviceNotFound) => {
                eprintln!("no G710+ connected - skipping");
                return;
            }
            Err(e) => panic!("probe must open the connected G710+: {e}"),
        };

        // The probe only reads ids 5, 6 and 8 - never another report.
        assert!(
            snapshot.frames.iter().all(|f| matches!(f.id, 5 | 6 | 8)),
            "the probe reads only the documented ids: {:?}",
            snapshot.frames
        );
        // Whatever the firmware answered, the snapshot records the raw frames
        // and says in notes what it could not read - absence never silent.
        println!("snapshot: {snapshot}");
    }
}
