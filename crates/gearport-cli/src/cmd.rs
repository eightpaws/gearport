use std::process::ExitCode;

use anyhow::Result;
use clap::Subcommand;

pub mod advice;
pub mod api;
pub mod assets;
pub mod backlight;
pub mod battery;
pub mod camera;
pub mod devices;
pub mod diag;
pub mod fixture;
pub mod g710;
pub mod guard;
#[cfg(target_os = "macos")]
mod input_monitoring;
pub mod light;
pub mod list;
pub mod mcp;
pub mod mic;
pub mod migrate;
pub mod receiver;
pub mod snapshot;

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Versioned JSON automation through the running agent (no hardware fallback).
    Api(api::ApiArgs),
    /// Serve MCP (Model Context Protocol) requests over stdio for AI-agent
    /// control: read-only inspection tools plus confirmation-gated config
    /// writes. One JSON-RPC message per line on stdin, answers on stdout.
    Mcp,
    /// List connected Logitech HID++ devices.
    List(list::ListArgs),
    /// Read-only inspector: every receiver, paired, standalone and camera
    /// device, as a table or with `--json`.
    Devices(devices::DevicesArgs),
    /// Read or persistently set the keyboard backlight (HID++ 0x1982).
    Backlight(backlight::BacklightArgs),
    /// Health read of a device cell's battery, from the agent's inventory.
    Battery(battery::BatteryArgs),
    /// List capture endpoints and set their volume/mute (Core Audio
    /// endpoints, live and system-wide).
    Mic(mic::MicArgs),
    /// Capture one frame from a Logitech webcam to a PNG.
    Snapshot(snapshot::SnapshotArgs),
    /// Read or write device-level UVC image controls on a webcam.
    Camera(camera::CameraArgs),
    /// Manage assets fetched from Gearport's asset mirrors.
    #[command(subcommand)]
    Assets(assets::AssetsCmd),
    /// Real-device round-trip smoke tests against the HID++ write path.
    #[command(subcommand)]
    Diag(diag::DiagCmd),
    /// Record and validate privacy-safe device fixtures.
    #[command(subcommand)]
    Fixture(fixture::FixtureCmd),
    /// Inspect and control standalone Logitech lights.
    #[command(subcommand)]
    Light(light::LightCmd),
    /// Read-only detection of the Logitech sources Gearport migrates from.
    #[command(subcommand)]
    Migrate(migrate::MigrateCmd),
    /// Inspect the receivers: live pairing slots, and dry-run previews of
    /// the packets a pairing flow would write.
    #[command(subcommand)]
    Receiver(receiver::ReceiverCmd),
    /// Live control of the G710+ (046d:c24d) legacy keyboard: reads,
    /// writes with backup and rollback, on the raw-HID vendor channel.
    #[command(subcommand)]
    G710(g710::G710Cmd),
    /// Block the vendor's auto-install software (WP14/WP20 contract):
    /// status (read-only), and apply and rollback of the registry
    /// policies, dry-run by default — writes only with `--confirm`.
    Guard(guard::GuardArgs),
    /// Ответы на частые вопросы по устройствам из базы в репозитории.
    #[command(visible_alias = "help")]
    Advice(advice::AdviceArgs),
}

impl Command {
    /// Dispatch the parsed subcommand and report the process exit status.
    ///
    /// `list` distinguishes nothing connected; `api` emits its own JSON errors.
    /// Other subcommands either succeed or fail outright.
    pub async fn run(self) -> Result<ExitCode> {
        match self {
            Self::Api(command) => return api::run(command).await,
            // The MCP server owns stdin/stdout for its whole session; nothing
            // else may print on either channel while it runs.
            Self::Mcp => return mcp::run().await,
            Self::List(args) => return list::run(args).await,
            Self::Devices(args) => return devices::run(args).await,
            Self::Backlight(args) => backlight::run(args).await?,
            Self::Battery(args) => return args.command.run().await,
            // Audio endpoint volume/mute writes go through MMDevice COM on
            // the calling thread — no async runtime needed.
            Self::Mic(args) => mic::run(args)?,
            // Camera capture is blocking AVFoundation — no need for the async runtime.
            Self::Snapshot(args) => snapshot::run(args)?,
            // UVC control transfers are blocking IOKit — no async runtime needed.
            Self::Camera(args) => camera::run(args)?,
            // `assets sync` is blocking HTTP — no need for the async runtime.
            Self::Assets(cmd) => cmd.run()?,
            Self::Diag(cmd) => cmd.run().await?,
            Self::Fixture(cmd) => cmd.run().await?,
            Self::Light(cmd) => cmd.run().await?,
            Self::Migrate(cmd) => return cmd.run(),
            Self::Receiver(cmd) => return cmd.run().await,
            // Live G710+ control: synchronous raw-HID transport, no async
            // runtime needed (the session drives its own futures).
            Self::G710(cmd) => cmd.run()?,
            Self::Guard(args) => guard::run(args)?,
            Self::Advice(args) => advice::run(&args)?,
        }
        Ok(ExitCode::SUCCESS)
    }
}
