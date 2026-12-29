//! `openlogi camera` — read and write device-level UVC image controls.
//!
//! Exercises the `openlogi-camera` UVC path (the same primitive the GUI controls
//! panel uses). Changes land in the camera's own registers, so other apps
//! (Google Meet, Zoom, OBS) see them too.

use anyhow::{Result, anyhow};
use clap::{Args, Subcommand};
use openlogi_camera::{AutoToggle, CameraControl};

use crate::cmd::devices::SerialPolicy;

#[derive(Debug, Args)]
pub struct CameraArgs {
    #[command(subcommand)]
    pub cmd: Option<CameraCmd>,
    /// Operate on the camera with this unique id (default: first Logitech).
    #[arg(long, global = true)]
    pub camera: Option<String>,
    /// Print the camera's unique id as reported, instead of masking it.
    /// Diagnostics only; off by default (`devinfo-contract.md` §4).
    #[arg(long, global = true, conflicts_with = "redact_serial")]
    pub include_private: bool,
    /// Print the camera's unique id as "<redacted>" instead of hiding it,
    /// so a reader can tell "withheld" from "absent".
    #[arg(long, global = true, conflicts_with = "include_private")]
    pub redact_serial: bool,
}

impl CameraArgs {
    /// How this command treats the camera's `unique_id`: the same
    /// [`SerialPolicy`] `devices` applies to the same field.
    #[must_use]
    fn serial_policy(&self) -> SerialPolicy {
        if self.include_private {
            SerialPolicy::Include
        } else if self.redact_serial {
            SerialPolicy::Redact
        } else {
            SerialPolicy::Suppress
        }
    }
}

/// The marker `--redact-serial` prints in place of the unique id, the same
/// string `cmd::devices` uses.
const REDACTED: &str = "<redacted>";

/// The camera's `unique_id` as the `controls for …` header prints it under a
/// [`SerialPolicy`]: the real id only under `Include`, the marker under
/// `Redact`, and a private placeholder under the default `Suppress`. The id
/// is still what selects the camera — only the printed label is masked.
#[must_use]
fn uid_label(uid: &str, policy: SerialPolicy) -> String {
    match policy {
        SerialPolicy::Include => uid.to_string(),
        SerialPolicy::Redact => REDACTED.to_string(),
        SerialPolicy::Suppress => "(private)".to_string(),
    }
}

#[derive(Debug, Subcommand)]
pub enum CameraCmd {
    /// Show each control's min/max/default/current and each auto mode's state
    /// (the default action).
    Get,
    /// Set a control to a value (or an auto toggle to 0/1); persists on the
    /// device.
    Set {
        /// zoom | pan | tilt | focus | exposure | power_line_frequency |
        /// low_light_compensation | brightness | contrast | saturation |
        /// sharpness | gain | backlight_compensation | white_balance | tint,
        /// or focus_auto | exposure_auto | white_balance_auto
        control: String,
        value: i32,
    },
}

pub fn run(args: CameraArgs) -> Result<()> {
    let policy = args.serial_policy();
    let uid = match args.camera {
        Some(id) => id,
        None => openlogi_camera::enumerate_cameras()
            .into_iter()
            .next()
            .map(|c| c.unique_id)
            .ok_or_else(|| anyhow!("no Logitech camera found"))?,
    };

    match args.cmd.unwrap_or(CameraCmd::Get) {
        CameraCmd::Get => {
            println!("controls for {}:", uid_label(&uid, policy));
            match openlogi_camera::read_camera_state(&uid) {
                Ok(state) if !state.controls.is_empty() => {
                    for (control, r) in &state.controls {
                        println!(
                            "  {}: min={} max={} default={} current={}",
                            control.name(),
                            r.min,
                            r.max,
                            r.default,
                            r.current
                        );
                    }
                    for (toggle, st) in &state.autos {
                        println!(
                            "  {}: current={} default={}",
                            toggle.name(),
                            st.current,
                            st.default
                        );
                    }
                }
                Ok(_) => println!("  (no adjustable controls, or camera not found)"),
                Err(e) => println!("  {e}"),
            }
        }
        CameraCmd::Set { control, value } => {
            let raw = control.to_ascii_lowercase();
            if let Some(toggle) = AutoToggle::ALL.iter().find(|t| t.name() == raw) {
                openlogi_camera::set_auto(&uid, *toggle, value != 0).map_err(|e| anyhow!("{e}"))?;
                println!("set {} = {}", toggle.name(), value != 0);
            } else {
                let control = parse_control(&raw)?;
                openlogi_camera::set_control(&uid, control, value).map_err(|e| anyhow!("{e}"))?;
                println!("set {} = {value}", control.name());
            }
        }
    }
    Ok(())
}

fn parse_control(raw: &str) -> Result<CameraControl> {
    CameraControl::ALL
        .into_iter()
        .find(|c| c.name() == raw)
        .ok_or_else(|| {
            let names: Vec<&str> = CameraControl::ALL
                .iter()
                .map(|c| c.name())
                .chain(AutoToggle::ALL.iter().map(|t| t.name()))
                .collect();
            anyhow!("unknown control {raw:?} ({})", names.join("|"))
        })
}

#[cfg(test)]
mod tests {
    use crate::cmd::Command;

    use super::*;

    /// The real CLI parser, for the parsing tests. `disable_help_subcommand`
    /// - как в живом `Cli`: `help` занята командой советов (AC3).
    fn camera_command() -> clap::Command {
        Command::augment_subcommands(
            clap::Command::new("openlogi").disable_help_subcommand(true),
        )
    }

    /// The privacy flags parse on their own, and each rejects the other.
    #[test]
    fn privacy_flags_parse_exclusively() {
        for flag in ["--include-private", "--redact-serial"] {
            let top = camera_command()
                .try_get_matches_from(["openlogi", "camera", "get", flag])
                .expect("each privacy flag parses alone");
            let camera = top
                .subcommand_matches("camera")
                .expect("the camera subcommand");
            let expected = flag == "--include-private";
            assert_eq!(
                camera.get_flag("include_private"),
                expected,
                "include_private state for {flag}"
            );
            assert_eq!(
                camera.get_flag("redact_serial"),
                !expected,
                "redact_serial state for {flag}"
            );
        }
        camera_command()
            .try_get_matches_from([
                "openlogi",
                "camera",
                "get",
                "--include-private",
                "--redact-serial",
            ])
            .expect_err("the two privacy flags conflict");
    }

    /// The default policy suppresses; each flag selects its own.
    #[test]
    fn privacy_flags_map_to_a_serial_policy() {
        let default = CameraArgs {
            cmd: None,
            camera: None,
            include_private: false,
            redact_serial: false,
        };
        assert_eq!(default.serial_policy(), SerialPolicy::Suppress);
        let include = CameraArgs {
            cmd: None,
            camera: None,
            include_private: true,
            redact_serial: false,
        };
        assert_eq!(include.serial_policy(), SerialPolicy::Include);
        let redact = CameraArgs {
            cmd: None,
            camera: None,
            include_private: false,
            redact_serial: true,
        };
        assert_eq!(redact.serial_policy(), SerialPolicy::Redact);
    }

    /// The header masks the unique id by default; `--include-private`
    /// prints it, `--redact-serial` marks it. The id still selects the
    /// camera — only the printed label changes.
    #[test]
    fn the_header_masks_the_unique_id_per_policy() {
        let uid = "camera-unique-id";
        assert_eq!(uid_label(uid, SerialPolicy::Suppress), "(private)");
        assert_eq!(uid_label(uid, SerialPolicy::Redact), "<redacted>");
        assert_eq!(uid_label(uid, SerialPolicy::Include), uid);
    }
}
