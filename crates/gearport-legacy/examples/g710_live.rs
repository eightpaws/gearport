//! Live read-only run of the G710+ probe on connected hardware.
//!
//! `cargo run -p gearport-legacy --example g710_live`
//!
//! The probe opens the connected G710+ (046d:c24d, usage page 0xff00), GETs
//! the feature reports 6 (LED), 8 (backlight) and 5 (`0x0305` game mode), and
//! closes the handle. Nothing is written: the run cannot change the keyboard.
//! Layouts remain `[hypothesis]` until the USBPcap capture confirms them
//! (docs/specs/g710-protocol.md section 7).

fn main() {
    match gearport_legacy::probe_g710_live() {
        Ok(snapshot) => {
            println!("{snapshot}");
            println!("read-only: no write, no set - the keyboard is untouched");
        }
        Err(e) => {
            eprintln!("probe failed: {e}");
            std::process::exit(1);
        }
    }
}
