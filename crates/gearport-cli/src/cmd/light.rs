//! `gearport light` — discovery and manual control for standalone lights.
//!
//! The CLI intentionally uses the same Litra driver as the agent. It is a
//! small hardware-facing surface for validating discovery, the HID++ `0x1990`
//! read-back and the raw fallback before exercising the GPUI panel.

use anyhow::{Context, Result, anyhow};
use clap::{Args, Subcommand};
use gearport_core::device::{LightCapabilities, LightState, StandaloneDevice};
use gearport_device_registry::category;
use gearport_hid::{LightCommand, LitraModel, find_litra};

use crate::cmd::devices::SerialPolicy;

#[derive(Debug, Subcommand)]
pub enum LightCmd {
    /// List recognized standalone lights and their advertised controls.
    List(ListArgs),
    /// Read-only: resolve a bare USB identity against the family tables, or
    /// every recognized light the host lists, and print the confirmed
    /// read/control verdict for each.
    Detect(DetectArgs),
    /// Read a light's state back from the light itself.
    Status(DeviceArgs),
    /// Turn a light on. Requires `--confirm`; without it only the dry-run
    /// plan is printed.
    On(ConfirmDeviceArgs),
    /// Turn a light off. Requires `--confirm`; without it only the dry-run
    /// plan is printed.
    Off(ConfirmDeviceArgs),
    /// Print the dry-run plan a write would carry — channel, exact raw
    /// report, ranges — without touching the light.
    #[command(subcommand, visible_alias = "describe")]
    Plan(PlanControl),
    /// Set normalized brightness or native lumens.
    Brightness(BrightnessArgs),
    /// Set colour temperature in Kelvin.
    Temperature(TemperatureArgs),
}

#[derive(Debug, Args)]
pub struct DetectArgs {
    /// Bare USB vendor id for a one-off registry lookup, e.g. `046d`
    /// (hex or decimal). Given with `--pid`, or neither.
    #[arg(long, requires = "pid", value_parser = parse_hex_u16)]
    vid: Option<u16>,
    /// Bare USB product id for a one-off registry lookup, e.g. `c900`
    /// (hex or decimal). Given with `--vid`, or neither.
    #[arg(long, requires = "vid", value_parser = parse_hex_u16)]
    pid: Option<u16>,
}

/// A bare USB id as the identity tables record it: hexadecimal (`c900`),
/// with an optional `0x` prefix, or plain decimal.
fn parse_hex_u16(text: &str) -> Result<u16, String> {
    let trimmed = text.trim();
    let stripped = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"));
    let result = match stripped {
        Some(hex) => u16::from_str_radix(hex, 16),
        None if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) => {
            trimmed.parse::<u16>()
        }
        None => u16::from_str_radix(trimmed, 16),
    };
    result.map_err(|error| {
        format!("'{text}' is not a valid USB id (hex `c900`, `0xc900` or decimal 51456): {error}")
    })
}

#[derive(Debug, Args)]
pub struct DeviceArgs {
    /// Case-insensitive substring of the light name or identity.
    #[arg(long)]
    device: Option<String>,
}

/// `light list` privacy flags: the light's identity (serial when the
/// backend exposes one, otherwise an ephemeral OS-node identity) is private
/// by default (`devinfo-contract.md` §4). Same choices as `receiver slots`
/// and `devices`.
#[derive(Debug, Args)]
pub struct ListArgs {
    /// Print the light identity as reported, instead of hiding it.
    /// Diagnostics only; off by default.
    #[arg(long, conflicts_with = "redact_serial")]
    pub include_private: bool,
    /// Mask the identity with `<redacted>` instead of hiding it, so a
    /// reader can tell "withheld" from "empty".
    #[arg(long, conflicts_with = "include_private")]
    pub redact_serial: bool,
}

impl ListArgs {
    /// How this command masks the identity. Mirrors [`SerialPolicy`]: the
    /// default suppresses, the two flags are opposite explicit choices.
    #[must_use]
    pub(crate) fn serial_policy(&self) -> SerialPolicy {
        if self.include_private {
            SerialPolicy::Include
        } else if self.redact_serial {
            SerialPolicy::Redact
        } else {
            SerialPolicy::Suppress
        }
    }
}

/// A light selection together with the explicit `--confirm` gate. The write
/// commands carry this so that, without `--confirm`, they print the dry-run
/// plan and touch no light; only `--confirm` sends bytes.
#[derive(Debug, Args)]
pub struct ConfirmDeviceArgs {
    #[command(flatten)]
    device: DeviceArgs,
    /// Perform the write. Without it the command prints the dry-run plan and
    /// writes nothing.
    #[arg(long)]
    confirm: bool,
}

/// The dry-run plan selector: the same control as a write command, resolved
/// against the light and described without sending anything.
#[derive(Debug, Subcommand)]
pub enum PlanControl {
    /// Describe turning a light on.
    On(ConfirmDeviceArgs),
    /// Describe turning a light off.
    Off(ConfirmDeviceArgs),
    /// Describe a brightness write.
    Brightness(BrightnessArgs),
    /// Describe a temperature write.
    Temperature(TemperatureArgs),
}

#[derive(Debug, Args)]
pub struct BrightnessArgs {
    #[command(flatten)]
    device: DeviceArgs,
    /// Normalized brightness from 0 to 100 percent.
    #[arg(long, conflicts_with = "lumens", value_parser = clap::value_parser!(u8).range(0..=100))]
    percent: Option<u8>,
    /// Native brightness in lumens.
    #[arg(long, conflicts_with = "percent")]
    lumens: Option<u16>,
    /// Perform the write. Without it the command prints the dry-run plan.
    #[arg(long)]
    confirm: bool,
}

#[derive(Debug, Args)]
pub struct TemperatureArgs {
    #[command(flatten)]
    device: DeviceArgs,
    /// Colour temperature in Kelvin.
    #[arg(long)]
    kelvin: u16,
    /// Perform the write. Without it the command prints the dry-run plan.
    #[arg(long)]
    confirm: bool,
}

impl LightCmd {
    pub async fn run(self) -> Result<()> {
        match self {
            Self::List(args) => list(args).await,
            Self::Detect(args) => detect(args).await,
            Self::Status(args) => status(args.device.as_deref()).await,
            Self::On(args) => set_power(args, true).await,
            Self::Off(args) => set_power(args, false).await,
            Self::Plan(control) => plan(control).await,
            Self::Brightness(args) => set_brightness(args).await,
            Self::Temperature(args) => set_temperature(args).await,
        }
    }
}

/// Standalone devices that are lights; other standalone families share the scan.
async fn standalone() -> Result<Vec<StandaloneDevice>> {
    let devices = gearport_hid::enumerate_standalone()
        .await
        .context("failed to enumerate standalone HID devices")?;
    Ok(devices
        .into_iter()
        .filter(|device| device.light_capabilities.is_some())
        .collect())
}

/// Read-only identity detection for `light`: a bare USB VID/PID, or every
/// recognized light the host lists. Prints the family name, the category and
/// the confirmed read/control verdict from the single owner of that decision
/// (`gearport-device-registry`'s `category::detect`); the control commands
/// themselves stay in the driver layer. A `DryRun` verdict (identity confirmed,
/// no HID++ read/write — e.g. the keypad) prints a plan and writes nothing.
async fn detect(args: DetectArgs) -> Result<()> {
    if let (Some(vid), Some(pid)) = (args.vid, args.pid) {
        print_detection(vid, pid);
        return Ok(());
    }
    // No explicit identity: walk the host's standalone devices.
    let devices = gearport_hid::enumerate_standalone()
        .await
        .context("failed to enumerate standalone HID devices")?;
    let lights: Vec<&StandaloneDevice> = devices
        .iter()
        .filter(|device| device.light_capabilities.is_some())
        .collect();
    if lights.is_empty() {
        println!("No recognized standalone lights found.");
        return Ok(());
    }
    for device in lights {
        print_detection(device.address.vendor_id, device.address.product_id);
    }
    Ok(())
}

/// One detected line: identity, category, name, and the verdict word.
/// Pure for tests: the `list`/`detect` command only prints what this returns.
fn detect_line(vendor_id: u16, product_id: u16) -> String {
    match category::detect(vendor_id, product_id) {
        Some(detected) => {
            let name = detected.name;
            let category = detected.category;
            let control = detected.control();
            format!(
                "{:04x}:{:04x} - {} ({}) [{}]",
                vendor_id,
                product_id,
                name,
                category.as_str(),
                control.as_str()
            )
        }
        None => format!(
            "{vendor_id:04x}:{product_id:04x} - не опознано ни одной семьёй; вердикта нет \
             (таблицы `category::detect` не называют эту пару). \
             Чтение/запись не подключены: только `gearport light list`.",
        ),
    }
}

fn print_detection(vendor_id: u16, product_id: u16) {
    println!("{}", detect_line(vendor_id, product_id));
}

/// The `light list` identity column under a [`SerialPolicy`]: the serial
/// (or transient node identity) is private by default — same marker set as
/// `receiver slots` (`(private)` / `<redacted>`); `--include-private`
/// prints it as reported for diagnostics.
fn list_identity(identity: &str, policy: SerialPolicy) -> String {
    match policy {
        SerialPolicy::Include => identity.to_string(),
        SerialPolicy::Redact => "<redacted>".to_string(),
        SerialPolicy::Suppress => "(private)".to_string(),
    }
}

async fn list(args: ListArgs) -> Result<()> {
    let devices = standalone().await?;
    if devices.is_empty() {
        println!("No supported standalone lights found.");
        return Ok(());
    }
    let policy = args.serial_policy();
    for device in devices {
        let address = &device.address;
        println!(
            "{} — {} ({:04x}:{:04x} usage {:04x}:{:04x})",
            device.display_name,
            list_identity(&address.identity, policy),
            address.vendor_id,
            address.product_id,
            address.usage_page,
            address.usage_id,
        );
        if let Some(caps) = device.light_capabilities {
            if let Some(range) = caps.brightness {
                println!(
                    "  brightness: {}–{} {:?}",
                    range.min(),
                    range.max(),
                    range.unit()
                );
            }
            if let Some(range) = caps.temperature {
                println!(
                    "  temperature: {}–{} K step {}",
                    range.min(),
                    range.max(),
                    range.step()
                );
            }
            println!("  power: {}", if caps.power { "yes" } else { "no" });
        }
    }
    Ok(())
}

async fn status(query: Option<&str>) -> Result<()> {
    let devices = standalone().await?;
    let device = select(&devices, query)?;
    let state = gearport_hid::read_litra_state(&device.route(), litra_model(device)?)
        .await
        .context("failed to read the light")?;
    print_state(device, state.as_ref());
    Ok(())
}

/// Print what the light reports, or that it is reached only through its raw
/// report, which reads nothing back.
fn print_state(device: &StandaloneDevice, state: Option<&LightState>) {
    match state {
        Some(state) => {
            println!("{}:", device.display_name);
            for line in describe_state(state) {
                println!("  {line}");
            }
        }
        None => println!(
            "{}: reached only through its raw report, which reads nothing back",
            device.display_name
        ),
    }
}

/// One line per control of `state`.
fn describe_state(state: &LightState) -> Vec<String> {
    let mut lines = vec![format!("power: {}", if state.on { "on" } else { "off" })];
    if let (Some(range), Some(value)) = (state.capabilities.brightness, state.brightness) {
        let limit = state.brightness_limit.map_or_else(String::new, |limit| {
            format!(", limited to {limit} lm right now")
        });
        lines.push(format!(
            "brightness: {value} lm ({}–{} lm){limit}",
            range.min(),
            range.max()
        ));
    }
    if let (Some(range), Some(value)) = (state.capabilities.temperature, state.temperature_kelvin) {
        lines.push(format!(
            "temperature: {value} K ({}–{} K step {})",
            range.min(),
            range.max(),
            range.step()
        ));
    }
    lines
}

async fn set_power(args: ConfirmDeviceArgs, enabled: bool) -> Result<()> {
    let devices = standalone().await?;
    let device = select(&devices, args.device.device.as_deref())?;
    let command = LightCommand::Power(enabled);
    if !args.confirm {
        return print_plan(device, command);
    }
    apply(device, command).await
}

async fn set_brightness(args: BrightnessArgs) -> Result<()> {
    let command = brightness_command(args.percent, args.lumens)?;
    let devices = standalone().await?;
    let device = select(&devices, args.device.device.as_deref())?;
    if !args.confirm {
        return print_plan(device, command);
    }
    apply(device, command).await
}

/// The command for `--percent` or `--lumens`.
///
/// Lumens are not checked here: the driver checks them against the range the
/// light reports over HID++, or the model's static range when only the raw
/// report reaches it, and a light can report a wider range than the static one.
fn brightness_command(percent: Option<u8>, lumens: Option<u16>) -> Result<LightCommand> {
    match (percent, lumens) {
        (Some(percent), None) => Ok(LightCommand::BrightnessPercent(percent)),
        (None, Some(lumens)) => Ok(LightCommand::BrightnessNative(lumens)),
        (None, None) => Err(anyhow!("pass either --percent or --lumens")),
        (Some(_), Some(_)) => unreachable!("clap enforces the argument conflict"),
    }
}

async fn set_temperature(args: TemperatureArgs) -> Result<()> {
    let devices = standalone().await?;
    let device = select(&devices, args.device.device.as_deref())?;
    let command = LightCommand::TemperatureKelvin(args.kelvin);
    if !args.confirm {
        return print_plan(device, command);
    }
    apply(device, command).await
}

/// The dry-run plan for a light write: the same command a confirmed write
/// would send, resolved for `device`, without touching the light. Nothing is
/// encoded against hardware; the byte report comes from the driver's own
/// [`gearport_hid::write::encode_command`], so the plan is exactly what a
/// `--confirm` write would place on the wire.
fn print_plan(device: &StandaloneDevice, command: LightCommand) -> Result<()> {
    let model = litra_model(device)?;
    let caps = device.light_capabilities;
    for line in plan_text(model, caps, command) {
        println!("{line}");
    }
    println!("  (dry-run: nothing written; re-run with --confirm to send it)");
    Ok(())
}

/// The `Plan` subcommand: resolve the target light, then print its dry-run
/// plan. The `--confirm` flag is accepted but ignored — a plan never writes.
async fn plan(control: PlanControl) -> Result<()> {
    // A single match keeps the query and the command together: the query is
    // cloned so it outlives `control`, and `control` is consumed here.
    let (device_query, command) = match control {
        PlanControl::On(args) => (args.device.device.clone(), LightCommand::Power(true)),
        PlanControl::Off(args) => (args.device.device.clone(), LightCommand::Power(false)),
        PlanControl::Brightness(args) => (
            args.device.device.clone(),
            brightness_command(args.percent, args.lumens)?,
        ),
        PlanControl::Temperature(args) => (
            args.device.device.clone(),
            LightCommand::TemperatureKelvin(args.kelvin),
        ),
    };
    let devices = standalone().await?;
    let device = select(&devices, device_query.as_deref())?;
    print_plan(device, command)
}

/// Describe a Litra write as dry-run text. Pure: it takes the model, the
/// capabilities the enumeration advertised, and the semantic command, and
/// returns one line per facet of the plan. The raw report is produced by the
/// driver's own encoder, so the plan cannot drift from what `apply` sends.
fn plan_text(
    model: LitraModel,
    caps: Option<LightCapabilities>,
    command: LightCommand,
) -> Vec<String> {
    let mut lines = vec![format!("{}:", model.name())];
    lines.push(format!(
        "  control: {} -> {}",
        describe_command(command),
        command_label(command)
    ));
    lines.push(format!("  channel: {}", channel_label()));
    // The encoded report is exactly what `apply` sends for this command, so a
    // plan that encodes cleanly is a plan the driver accepts.
    match gearport_hid::write::encode_litra_command(model, command) {
        Ok(report) => {
            let hex: Vec<String> = report.iter().map(|byte| format!("{byte:02x}")).collect();
            lines.push(format!(
                "  raw report: {} ({} bytes)",
                hex.join(" "),
                report.len()
            ));
        }
        Err(error) => lines.push(format!("  rejected by the driver: {error}")),
    }
    if let Some(caps) = caps {
        if let Some(range) = caps.brightness {
            lines.push(format!(
                "  brightness range: {}–{} {:?} step {}",
                range.min(),
                range.max(),
                range.unit(),
                range.step()
            ));
        }
        if let Some(range) = caps.temperature {
            lines.push(format!(
                "  temperature range: {}–{} K step {}",
                range.min(),
                range.max(),
                range.step()
            ));
        }
    }
    lines
}

/// A short label for the semantic command, for the plan control line.
fn command_label(command: LightCommand) -> &'static str {
    match command {
        LightCommand::Power(true) => "power on",
        LightCommand::Power(false) => "power off",
        LightCommand::BrightnessPercent(_) => "set brightness",
        LightCommand::BrightnessNative(_) => "set brightness (native)",
        LightCommand::TemperatureKelvin(_) => "set colour temperature",
    }
}

/// Which channel a confirmed write rides, named for the plan. Power,
/// brightness and temperature all go over HID++ `0x1990 Illumination` with
/// the raw report as the fallback that reads nothing back.
fn channel_label() -> &'static str {
    "HID++ 0x1990 Illumination (set function) with raw report fallback"
}

/// Describe the semantic control being written, with the value it carries,
/// for the plan control line.
fn describe_command(command: LightCommand) -> String {
    match command {
        LightCommand::Power(enabled) => format!("power {}", if enabled { "on" } else { "off" }),
        LightCommand::BrightnessPercent(percent) => format!("brightness {percent}%"),
        LightCommand::BrightnessNative(lumens) => format!("brightness {lumens} lm"),
        LightCommand::TemperatureKelvin(kelvin) => format!("temperature {kelvin} K"),
    }
}

fn litra_model(device: &StandaloneDevice) -> Result<LitraModel> {
    find_litra(
        device.address.vendor_id,
        device.address.product_id,
        device.address.usage_page,
        device.address.usage_id,
    )
    .map(|descriptor| descriptor.model)
    .ok_or_else(|| {
        anyhow!(
            "unsupported light product {:04x}",
            device.address.product_id
        )
    })
}

async fn apply(device: &StandaloneDevice, command: LightCommand) -> Result<()> {
    let state = gearport_hid::apply_litra(&device.route(), litra_model(device)?, command)
        .await
        .context("failed to write the light command")?;
    print_state(device, state.as_ref());
    Ok(())
}

fn select<'a>(
    devices: &'a [StandaloneDevice],
    query: Option<&str>,
) -> Result<&'a StandaloneDevice> {
    let Some(query) = query else {
        return match devices {
            [] => Err(anyhow!("no supported standalone light found")),
            [device] => Ok(device),
            _ => Err(anyhow!(
                "multiple standalone lights found; select one with --device"
            )),
        };
    };
    let query = query.to_ascii_lowercase();
    let mut matches = devices.iter().filter(|device| {
        device.display_name.to_ascii_lowercase().contains(&query)
            || device
                .address
                .identity
                .to_ascii_lowercase()
                .contains(&query)
    });
    let Some(device) = matches.next() else {
        return Err(anyhow!("no standalone light matches --device {query}"));
    };
    if matches.next().is_some() {
        return Err(anyhow!(
            "multiple standalone lights match --device {query}; use a more specific value"
        ));
    }
    Ok(device)
}

#[cfg(test)]
mod tests {
    use super::{
        BrightnessArgs, ConfirmDeviceArgs, DetectArgs, DeviceArgs, LightCmd, LightCommand,
        ListArgs, PlanControl, TemperatureArgs, brightness_command, describe_state, detect_line,
        select,
    };
    use crate::cmd::Command;
    use gearport_core::device::{
        DeviceKind, LightCapabilities, LightState, LightValueRange, LightValueUnit,
        RawDeviceAddress, StandaloneDevice,
    };

    fn device(name: &str) -> StandaloneDevice {
        StandaloneDevice {
            address: RawDeviceAddress {
                vendor_id: 0x046d,
                product_id: 0xc900,
                usage_page: 0xff43,
                usage_id: 0x0202,
                identity: "serial:test".into(),
            },
            display_name: name.into(),
            manufacturer: Some("Logi".into()),
            serial_number: Some("test".into()),
            unit_id: [0; 4],
            kind: DeviceKind::Light,
            online: true,
            capabilities: None,
            light_capabilities: None,
            driver_id: "litra".into(),
            registry_model_id: None,
        }
    }

    #[test]
    fn selection_requires_disambiguation_and_supports_name_queries() {
        let devices = vec![device("Litra Glow"), device("Litra Beam")];
        select(&devices, None).expect_err("two lights and no --device must be ambiguous");
        assert_eq!(
            select(&devices, Some("beam"))
                .expect("matching device")
                .display_name,
            "Litra Beam"
        );
        select(&devices, Some("litra"))
            .expect_err("a --device query matching both lights must be ambiguous");
        assert_eq!(
            select(&devices[..1], None)
                .expect("single device")
                .display_name,
            "Litra Glow"
        );
    }

    #[test]
    fn lumens_outside_the_static_range_reach_the_driver() {
        // The Glow's static range is 20–250 lm; a light that reports more is
        // checked by the driver against its own range.
        assert_eq!(
            brightness_command(None, Some(280)).expect("a native command"),
            LightCommand::BrightnessNative(280)
        );
        assert_eq!(
            brightness_command(Some(40), None).expect("a percent command"),
            LightCommand::BrightnessPercent(40)
        );
        brightness_command(None, None).expect_err("one of the two is required");
    }

    #[test]
    fn a_read_back_state_describes_each_control_and_the_limit() {
        let brightness =
            LightValueRange::new(20, 250, 1, LightValueUnit::Lumens).expect("valid range");
        let temperature =
            LightValueRange::new(2700, 6500, 100, LightValueUnit::Kelvin).expect("valid range");
        let mut state = LightState {
            capabilities: LightCapabilities {
                power: true,
                brightness: Some(brightness),
                temperature: Some(temperature),
                color: false,
                zones: false,
            },
            on: true,
            brightness: Some(136),
            temperature_kelvin: Some(4600),
            brightness_limit: None,
        };
        assert_eq!(
            describe_state(&state),
            [
                "power: on",
                "brightness: 136 lm (20–250 lm)",
                "temperature: 4600 K (2700–6500 K step 100)",
            ]
        );

        state.on = false;
        state.brightness_limit = Some(150);
        state.capabilities.temperature = None;
        state.temperature_kelvin = None;
        assert_eq!(
            describe_state(&state),
            [
                "power: off",
                "brightness: 136 lm (20–250 lm), limited to 150 lm right now",
            ]
        );
    }

    use clap::Parser;

    /// Parse the `gearport light` control surface through the real CLI tree:
    /// each case is exactly the arguments the user would type.
    fn parse_light(args: &[&str]) -> Result<Command, clap::Error> {
        let mut command_line = vec!["gearport", "light"];
        command_line.extend(args);
        crate::Cli::try_parse_from(command_line).map(|cli| cli.cmd.expect("subcommand present"))
    }

    /// `light detect` parses bare, with a VID/PID pair, and rejects a
    /// half-given identity: a bare Litra lookup must not guess the VID.
    #[test]
    fn light_detect_parses_and_needs_both_ids_together() {
        use Command::Light;

        assert!(matches!(
            parse_light(&["detect"]),
            Ok(Light(LightCmd::Detect(DetectArgs {
                vid: None,
                pid: None
            })))
        ));
        assert!(matches!(
            parse_light(&["detect", "--vid", "046d", "--pid", "c900"]),
            Ok(Light(LightCmd::Detect(DetectArgs {
                vid: Some(0x046d),
                pid: Some(0xc900)
            })))
        ));
        parse_light(&["detect", "--vid", "046d"]).expect_err("--vid without --pid fails");
        parse_light(&["detect", "--pid", "c900"]).expect_err("--pid without --vid fails");
    }

    /// The verdict line comes from the registry tables — the single owner:
    /// a Litra line is `illumination`, the keypad line is `dry-run`, and an
    /// unclaimed pair states that no verdict exists instead of guessing.
    #[test]
    fn detect_lines_carry_the_registry_verdict_and_nothing_invented() {
        // Litra: HID++ 0x1990 confirmed — the only Illumination verdict.
        assert_eq!(
            detect_line(0x046d, 0xc900),
            "046d:c900 - Litra Glow (light) [illumination]"
        );
        // Keypad: identity confirmed, no HID++ read/write — dry-run.
        assert_eq!(
            detect_line(0x046d, 0xc354),
            "046d:c354 - MX Creative Keypad (keypad) [dry-run]"
        );
        // Unknown identity: no verdict, and the line says so.
        let unknown = detect_line(0x046d, 0x0000);
        assert!(unknown.contains("046d:0000"), "{}", unknown);
        assert!(unknown.contains("вердикта нет"), "{}", unknown);
    }

    /// Every Litra control the CLI exposes parses into its command: the
    /// read-only scan and status, power on/off, and temperature.
    #[test]
    fn light_control_surface_parses_into_commands() {
        use Command::Light;

        assert!(matches!(
            parse_light(&["list"]),
            Ok(Light(LightCmd::List(ListArgs {
                include_private: false,
                redact_serial: false,
            })))
        ));
        assert!(matches!(
            parse_light(&["list", "--include-private"]),
            Ok(Light(LightCmd::List(ListArgs {
                include_private: true,
                redact_serial: false,
            })))
        ));
        assert!(matches!(
            parse_light(&["list", "--redact-serial"]),
            Ok(Light(LightCmd::List(ListArgs {
                include_private: false,
                redact_serial: true,
            })))
        ));
        parse_light(&["list", "--include-private", "--redact-serial"])
            .expect_err("the two privacy flags conflict");
        assert!(matches!(
            parse_light(&["on"]),
            Ok(Light(LightCmd::On(ConfirmDeviceArgs {
                device: DeviceArgs { device: None },
                confirm: false,
            })))
        ));
        assert!(matches!(
            parse_light(&["off", "--device", "beam", "--confirm"]),
            Ok(Light(LightCmd::Off(ConfirmDeviceArgs {
                device: DeviceArgs { device: Some(_) },
                confirm: true,
            })))
        ));
        assert!(matches!(
            parse_light(&["status"]),
            Ok(Light(LightCmd::Status(DeviceArgs { device: None })))
        ));
        let temperature = parse_light(&["temperature", "--kelvin", "4600", "--device", "glow"])
            .expect("temperature parses");
        match temperature {
            Command::Light(LightCmd::Temperature(TemperatureArgs {
                kelvin,
                device: DeviceArgs {
                    device: Some(query),
                },
                confirm: false,
            })) => {
                assert_eq!(kelvin, 4600);
                assert_eq!(query, "glow");
            }
            other => panic!("expected Light, got {other:?}"),
        }
    }

    /// The `--confirm` gate is the default contract for the whole write set:
    /// every write command parses bare with `confirm: false`, and only an
    /// explicit `--confirm` flips it (a complement to
    /// `light_control_surface_parses_into_commands`, which checks the shape).
    #[test]
    fn light_writes_default_to_dry_run_and_confirm_is_opt_in() {
        /// The write command `args` names, and the gate it carries.
        fn write_gate(args: &[&str]) -> (&'static str, bool) {
            match parse_light(args).expect("light write command parses") {
                Command::Light(LightCmd::On(cmd)) => ("on", cmd.confirm),
                Command::Light(LightCmd::Off(cmd)) => ("off", cmd.confirm),
                Command::Light(LightCmd::Brightness(cmd)) => ("brightness", cmd.confirm),
                Command::Light(LightCmd::Temperature(cmd)) => ("temperature", cmd.confirm),
                other => panic!("expected a light write command, got {other:?}"),
            }
        }
        // Bare write commands: the gate is closed, only the plan runs.
        for args in [
            vec!["on"],
            vec!["off"],
            vec!["brightness", "--percent", "1"],
            vec!["temperature", "--kelvin", "4600"],
        ] {
            let (name, confirm) = write_gate(&args);
            assert!(!confirm, "`{name}` must default to the dry run");
        }
        // Only `--confirm` opens the write.
        for args in [
            vec!["on", "--confirm"],
            vec!["off", "--confirm"],
            vec!["brightness", "--percent", "1", "--confirm"],
            vec!["temperature", "--kelvin", "4600", "--confirm"],
        ] {
            let (name, confirm) = write_gate(&args);
            assert!(confirm, "`{name} --confirm` must open the write");
        }
    }

    /// The visible side of the gate is the help text: for every write
    /// command it must name `--confirm` and the default mode (dry run),
    /// and never claim that the bare command touches the light.
    #[test]
    fn light_write_help_never_promises_a_write_without_confirm() {
        for args in [
            vec!["on"],
            vec!["off"],
            vec!["brightness", "--percent", "1"],
            vec!["temperature", "--kelvin", "4600"],
        ] {
            let mut command_line = vec!["gearport", "light"];
            command_line.extend(args.iter().copied());
            command_line.push("--help");
            let error = crate::Cli::try_parse_from(command_line)
                .expect_err("--help ends in the rendered help");
            let help = error.to_string();
            assert!(
                help.contains("--confirm"),
                "{} help must name the gate: {help}",
                args.join(" ")
            );
            assert!(
                help.contains("dry-run"),
                "{} help must name the dry run: {help}",
                args.join(" ")
            );
            assert!(
                !help.to_ascii_lowercase().contains("touches the light"),
                "{} help must not claim the bare command writes: {help}",
                args.join(" ")
            );
        }
    }

    /// The `plan` subcommand parses each control of the write surface into a
    /// plan; `--confirm` on a plan changes nothing — a plan never writes.
    #[test]
    fn light_plan_parses_each_control() {
        use Command::Light;

        assert!(matches!(
            parse_light(&["plan", "on"]),
            Ok(Light(LightCmd::Plan(PlanControl::On(ConfirmDeviceArgs {
                device: DeviceArgs { device: None },
                confirm: false,
            }))))
        ));
        assert!(matches!(
            parse_light(&["plan", "off", "--confirm"]),
            Ok(Light(LightCmd::Plan(PlanControl::Off(ConfirmDeviceArgs {
                device: DeviceArgs { device: None },
                confirm: true,
            }))))
        ));
        assert!(matches!(
            parse_light(&["plan", "brightness", "--percent", "50", "--device", "glow"]),
            Ok(Light(LightCmd::Plan(PlanControl::Brightness(
                BrightnessArgs {
                    percent: Some(50),
                    lumens: None,
                    device: DeviceArgs { device: Some(_) },
                    confirm: false,
                }
            ))))
        ));
    }

    /// The dry-run plan carries the exact report the driver would send: each
    /// line of `plan_text` for the confirmed controls of Litra, and the
    /// plan rejects what the encoder rejects. The report bytes are the same
    /// ones `apply` writes, because the plan reads them from the driver's own
    /// `encode_command` — one source for both.
    #[test]
    fn plan_text_shows_the_exact_report_a_confirmed_write_would_send() {
        let glow = device("Litra Glow");
        let model = super::litra_model(&glow).expect("the fixture is a Glow");
        let caps = LightCapabilities {
            power: true,
            brightness: Some(
                LightValueRange::new(20, 250, 1, LightValueUnit::Lumens).expect("valid"),
            ),
            temperature: Some(
                LightValueRange::new(2700, 6500, 100, LightValueUnit::Kelvin).expect("valid"),
            ),
            color: false,
            zones: false,
        };

        let on = super::plan_text(model, Some(caps), LightCommand::Power(true));
        assert!(on[0].starts_with("Litra Glow:"), "{}", on[0]);
        assert!(on.iter().any(|line| line.contains("0x1990")), "{on:?}");
        // The raw report of a power-on: the fixed-width 20-byte Litra frame.
        assert!(
            on.iter()
                .any(|line| line.contains("11 ff 04 1c 01") && line.contains("20 bytes")),
            "{on:?}"
        );

        let temperature =
            super::plan_text(model, Some(caps), LightCommand::TemperatureKelvin(4600));
        assert!(
            temperature
                .iter()
                .any(|line| line.contains("11 ff 04 9c 11 f8")),
            "{temperature:?}"
        );

        // A value the driver rejects shows the rejection, never a plan.
        let invalid = super::plan_text(model, Some(caps), LightCommand::TemperatureKelvin(2750));
        assert!(
            invalid.iter().any(|line| line.contains("rejected")),
            "{invalid:?}"
        );
    }

    /// Brightness accepts exactly one of the two scales: percent is bounded
    /// by the parser, while a missing or conflicting scale fails the command
    /// builder before any hardware is touched.
    #[test]
    fn light_brightness_accepts_one_scale_and_rejects_the_other() {
        match parse_light(&["brightness", "--percent", "50"]).expect("percent parses") {
            Command::Light(LightCmd::Brightness(args)) => {
                assert_eq!(args.percent, Some(50));
                assert_eq!(args.lumens, None);
                assert!(args.device.device.is_none());
            }
            other => panic!("expected Light, got {other:?}"),
        }

        match parse_light(&["brightness", "--lumens", "200"]).expect("lumens parse") {
            Command::Light(LightCmd::Brightness(BrightnessArgs {
                percent: None,
                lumens: Some(200),
                ..
            })) => {}
            other => panic!("expected Light, got {other:?}"),
        }

        match parse_light(&["brightness"]).expect("bare brightness parses") {
            Command::Light(LightCmd::Brightness(BrightnessArgs {
                percent: None,
                lumens: None,
                ..
            })) => {}
            other => panic!("expected Light, got {other:?}"),
        }
        brightness_command(None, None).expect_err("a missing scale fails the command builder");
        parse_light(&["brightness", "--percent", "50", "--lumens", "200"])
            .expect_err("the two scales conflict");
        parse_light(&["brightness", "--percent", "101"]).expect_err("percent above 100 fails");
    }

    /// The `light list` identity column is private by default: the serial
    /// (or transient identity) never prints without an explicit flag;
    /// `--include-private` shows it, `--redact-serial` marks presence
    /// (wave46 F-3). Same policy shape as `receiver slots`.
    #[test]
    fn list_identity_is_masked_by_default_and_honors_the_flags() {
        use crate::cmd::devices::SerialPolicy;
        assert_eq!(
            super::list_identity("ABC123", SerialPolicy::Suppress),
            "(private)"
        );
        assert_eq!(
            super::list_identity("ABC123", SerialPolicy::Redact),
            "<redacted>"
        );
        assert_eq!(
            super::list_identity("ABC123", SerialPolicy::Include),
            "ABC123"
        );
    }

    /// The `light list` flags map one-to-one onto the shared
    /// [`SerialPolicy`]: default suppresses, each flag selects its own.
    #[test]
    fn list_args_map_the_privacy_flags_to_a_serial_policy() {
        use crate::cmd::devices::SerialPolicy;
        assert_eq!(
            ListArgs {
                include_private: false,
                redact_serial: false
            }
            .serial_policy(),
            SerialPolicy::Suppress
        );
        assert_eq!(
            ListArgs {
                include_private: true,
                redact_serial: false
            }
            .serial_policy(),
            SerialPolicy::Include
        );
        assert_eq!(
            ListArgs {
                include_private: false,
                redact_serial: true
            }
            .serial_policy(),
            SerialPolicy::Redact
        );
    }

    #[test]
    fn usb_ids_accept_hex_prefix_and_decimal() {
        assert_eq!(super::parse_hex_u16("c900").unwrap(), 0xc900);
        assert_eq!(super::parse_hex_u16("0xc900").unwrap(), 0xc900);
        assert_eq!(super::parse_hex_u16("0X046D").unwrap(), 0x046d);
        assert_eq!(super::parse_hex_u16("046d").unwrap(), 0x046d);
        assert_eq!(super::parse_hex_u16("51456").unwrap(), 51456);
        assert_eq!(super::parse_hex_u16("65535").unwrap(), 65535);
        super::parse_hex_u16("0x10000").expect_err("out of range hex");
        super::parse_hex_u16("70000").expect_err("out of range decimal");
        super::parse_hex_u16("zzzz").expect_err("not a number");
    }
}
