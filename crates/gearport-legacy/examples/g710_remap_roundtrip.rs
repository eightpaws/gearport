//! Live G710+ remap round trip: backup, remap to the documented
//! G1..G6 -> F1..F6 table, then restore the exact pre-state mapping in
//! the same process.
//!
//! `cargo run -p gearport-legacy --example g710_remap_roundtrip`

use std::error::Error;

fn main() -> Result<(), Box<dyn Error>> {
    let pre = gearport_legacy::backup_live()?;
    println!("pre-state: {pre}");

    // The documented default table: G1..G6 -> F1..F6.
    let default_table = gearport_legacy::decode_gkey_mapping(&[
        0x3a, 0x00, 0x3b, 0x00, 0x3c, 0x00, 0x3d, 0x00, 0x3e, 0x00, 0x3f, 0x00,
    ])?;
    let report =
        gearport_legacy::apply_live(&[gearport_legacy::WriteIntent::Remap(default_table)])?;
    println!("{report}");
    if report.rolled_back {
        eprintln!("the remap rolled back; nothing to restore");
        return Ok(());
    }

    // Restore the exact pre-state mapping when it was readable.
    match &pre.mapping {
        Some(payload) => {
            let table = gearport_legacy::decode_gkey_mapping(payload)?;
            let restore = gearport_legacy::apply_live(&[gearport_legacy::WriteIntent::Remap(
                table,
            )])?;
            println!("{restore}");
        }
        None => println!("feature 9 was not readable; no remap restore is possible"),
    }
    Ok(())
}