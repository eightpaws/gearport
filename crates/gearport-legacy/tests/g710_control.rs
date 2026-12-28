//! Live G710+ control session integration test - ignored by default, for
//! the machine with the connected keyboard (046d:c24d). Unlike
//! `g710_live.rs` (read-only), this exercises the write path: backup,
//! write, read-back verification, and restore of the pre-state.
//!
//! `cargo test -p gearport-legacy --test g710_control -- --ignored`

#![cfg(target_os = "windows")]

use gearport_legacy::{
    G710ControlError, WriteIntent, apply_live, backup_live, decode_leds, profile_intent,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs a connected G710+; run with --ignored on hardware"]
    fn a_live_session_backs_up_writes_and_restores_the_pre_state() {
        // 1. The backup reads the writable features without writing.
        let pre = match backup_live() {
            Ok(pre) => pre,
            Err(G710ControlError::DeviceNotFound) => {
                eprintln!("no G710+ connected - skipping");
                return;
            }
            Err(e) => panic!("the pre-state backup must open the connected G710+: {e}"),
        };
        println!("pre-state: {pre}");

        // 2. A safe write: the profile-layer LED for M2 (feature 6),
        //    then the pre-state again. Both runs verify through the
        //    trusted GET; the LED nibble returns to its prior value.
        let write = profile_intent(2).expect("M2 is a valid layer");
        let report = apply_live(&[write]).expect("the session must run");
        println!("{report}");
        assert!(
            !report.rolled_back,
            "a verified write must not roll back: {:?}",
            report.notes
        );

        // 3. Restore the pre-state: write back whatever feature 6 held.
        if let Some(payload) = &pre.leds {
            let bits = decode_leds(payload).expect("the pre-state LED payload decodes");
            let restore_report =
                apply_live(&[WriteIntent::Leds(bits)]).expect("the restore session must run");
            println!("{restore_report}");
            assert!(
                !restore_report.rolled_back,
                "the restore must verify too: {:?}",
                restore_report.notes
            );
        } else {
            eprintln!("feature 6 was not readable; no LED restore is possible");
        }
    }
}
