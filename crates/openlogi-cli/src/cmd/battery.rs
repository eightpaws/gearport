//! `gearport battery health` — the first health read for a device cell.
//!
//! The verdict comes from [`openlogi_core::battery_health::evaluate`]: the CLI
//! supplies the last battery reading the device inventory carries, and the
//! module answers with its honest `Unknown` when the evidence is too thin.
//! The inventory has no terminal-voltage source yet and the CLI holds no
//! nominal cell band (the open item in `docs/reports/0.2-battery-health.md`
//! §3), so today a health read is `Unknown`: the comparison is refused, the
//! estimate fields stay `None`, nothing is invented. The voltage source and
//! the `DischargeSample` history are the agent's next step; this command is
//! the CLI seam that will carry them.
//!
//! The command reads the running agent's inventory when one is reachable —
//! its answer is the GUI's answer — and falls back to this process's own
//! enumeration, the same path [`crate::cmd::list`] uses. A device without a
//! battery reading, or no device at all, is an `Unknown` report and exit
//! success: a missing reading is a fact about the host, not a failure.

use std::{io::Write as _, process::ExitCode};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use openlogi_core::battery_health::{BatteryHealth, CellBand, HealthSource, evaluate};
use openlogi_core::device::{BatteryInfo, DeviceInventory};
use openlogi_ipc::AgentSnapshot;
use serde_json::json;

use crate::agent;

#[derive(Debug, Args)]
pub struct BatteryArgs {
    #[command(subcommand)]
    pub command: BatteryCommand,
}

#[derive(Debug, Subcommand)]
pub enum BatteryCommand {
    /// Estimate one device cell's health from the last battery reading.
    Health(HealthArgs),
}

impl BatteryCommand {
    pub async fn run(self) -> Result<ExitCode> {
        match self {
            Self::Health(args) => health(&args).await,
        }
    }
}

#[derive(Debug, Args)]
pub struct HealthArgs {
    /// Emit the health view as one JSON document on stdout.
    #[arg(long)]
    pub json: bool,
    /// Read the device whose name contains this string (case-insensitive)
    /// instead of the first device with a battery reading.
    #[arg(long, value_name = "NAME")]
    pub device: Option<String>,
}

/// One paired device's battery evidence, as the inventory carries it.
#[derive(Debug)]
struct BatteryRow<'a> {
    name: &'a str,
    battery: Option<&'a BatteryInfo>,
}

/// The health view this command prints: the device it read, the reading it
/// found (or none), and the module's verdict on them.
struct HealthView<'a> {
    device: &'a str,
    battery: Option<&'a BatteryInfo>,
    health: BatteryHealth,
}

pub async fn health(args: &HealthArgs) -> Result<ExitCode> {
    let inventories = current_inventories().await?;
    let rows = rows(&inventories);
    let chosen = match args.device.as_deref() {
        Some(query) => select_match(&rows, query)?,
        None => rows.iter().find(|row| row.battery.is_some()),
    };
    let (device, battery) = match chosen {
        Some(row) => (row.name, row.battery),
        None => ("—", None),
    };
    let view = HealthView {
        device,
        battery,
        health: health_for(battery),
    };
    if args.json {
        let mut stdout = std::io::stdout().lock();
        serde_json::to_writer(&mut stdout, &render_json(&view))?;
        writeln!(stdout)?;
    } else {
        print!("{}", render_text(&view));
    }
    Ok(ExitCode::SUCCESS)
}

/// The device inventories: the running agent's snapshot when one answers,
/// this process's own enumeration otherwise — the same provenance the
/// [`crate::cmd::list`] command reports.
async fn current_inventories() -> Result<Vec<DeviceInventory>> {
    if let Some(snapshot) = agent_snapshot().await {
        return Ok(snapshot.inventory);
    }
    eprintln!("(no agent reachable — reading hardware directly)");
    openlogi_hid::enumerate()
        .await
        .context("failed to enumerate HID++ devices")
}

/// One agent snapshot, or `None` when the CLI must read hardware itself:
/// no agent listening, a hung handshake, or a stalled snapshot call.
async fn agent_snapshot() -> Option<AgentSnapshot> {
    let client = agent::connect().await.ok()?;
    agent::snapshot(&client).await.ok()
}

fn rows(inventories: &[DeviceInventory]) -> Vec<BatteryRow<'_>> {
    inventories
        .iter()
        .flat_map(|inventory| &inventory.paired)
        .map(|paired| BatteryRow {
            name: paired.codename.as_deref().unwrap_or("Unknown device"),
            battery: paired.battery.as_ref(),
        })
        .collect()
}

/// The rows whose name contains `query`, case-insensitively; a whole-name
/// match beats a longer match (the rule [`crate::cmd::diag`] applies), and
/// several remaining matches are refused rather than picked by order. No
/// match is `None`: the caller reports the `Unknown` health view.
fn select_match<'a, 'b>(
    rows: &'b [BatteryRow<'a>],
    query: &str,
) -> Result<Option<&'b BatteryRow<'a>>> {
    let needle = query.to_lowercase();
    let matches: Vec<&BatteryRow<'a>> = rows
        .iter()
        .filter(|row| row.name.to_lowercase().contains(&needle))
        .collect();
    match matches.as_slice() {
        [] => Ok(None),
        [only] => Ok(Some(only)),
        several => {
            let exact: Vec<&&BatteryRow> = several
                .iter()
                .filter(|row| row.name.to_lowercase() == needle)
                .collect();
            match exact.as_slice() {
                [only] => Ok(Some(only)),
                _ => bail!(
                    "several online devices match `{query}`:\n{}\n  \
                     pass a longer or exact name to choose one.",
                    matches
                        .iter()
                        .map(|row| format!("    - {}", row.name))
                        .collect::<Vec<_>>()
                        .join("\n")
                ),
            }
        }
    }
}

/// The health estimate for one cell reading. The verdict depends on a
/// terminal voltage the inventory does not carry and on a discharge history
/// it does not keep, so today every read is the module's honest `Unknown`:
/// the comparison is refused, the estimate fields stay `None`, and the CLI
/// invents no band and no nominal value. The band and the `DischargeSample`
/// history are the agent's next step (`docs/reports/0.2-battery-health.md`
/// §3); this command is the CLI seam that will carry them.
fn health_for(battery: Option<&BatteryInfo>) -> BatteryHealth {
    evaluate(
        battery.and_then(|battery| battery.percentage).unwrap_or(0),
        None,
        // A zero-width band is the module's own "no band to compare" input:
        // it refuses the verdict exactly like a missing voltage would.
        CellBand {
            full_mv: 0,
            empty_mv: 0,
        },
        &[],
        HealthSource::Device,
    )
}

fn render_text(view: &HealthView) -> String {
    // `write!`/`writeln!` on a `String` never fail; `let _` discards the
    // `fmt::Result` the trait requires, the same shape `cmd::list`'s Display
    // impls use.
    use std::fmt::Write as _;
    let mut out = String::new();
    let _ = writeln!(out, "device: {}", view.device);
    match view.battery {
        Some(battery) => {
            match battery.percentage {
                Some(percentage) => {
                    let _ = writeln!(out, "  level: {percentage}%");
                }
                None => {
                    let _ = out.write_str("  level: unknown (no percentage reported)\n");
                }
            }
            let _ = writeln!(out, "  bucket: {}", lowercase(&battery.level));
            let _ = writeln!(out, "  status: {}", lowercase(&battery.status));
        }
        None => {
            let _ = out.write_str("  level: no reading — the device reported no battery\n");
        }
    }
    let _ = writeln!(out, "  health: {}", lowercase(&view.health.verdict));
    if view.health.verdict == openlogi_core::battery_health::BatteryHealthVerdict::Unknown {
        let _ = out.write_str(
            "  note: unknown — the inventory carries no terminal voltage and the CLI \
             holds no cell band; a health comparison needs both\n        \
             (docs/reports/0.2-battery-health.md).\n",
        );
    }
    out
}

fn render_json(view: &HealthView) -> serde_json::Value {
    json!({
        "device": view.device,
        "battery": view.battery,
        "health": view.health,
    })
}

/// Lowercase the `Debug` spelling of a firmware bucket, the display rule
/// [`crate::cmd::list`] applies to the same enums.
fn lowercase<T: std::fmt::Debug>(value: &T) -> String {
    format!("{value:?}").to_lowercase()
}

#[cfg(test)]
mod tests {
    use openlogi_core::battery_health::{BatteryHealthVerdict, HealthSource};
    use openlogi_core::device::{BatteryInfo, BatteryLevel, BatteryStatus};

    use super::{BatteryRow, HealthView, health_for, render_json, render_text, select_match};

    fn reading(percentage: Option<u8>) -> BatteryInfo {
        BatteryInfo {
            percentage,
            level: BatteryLevel::Low,
            status: BatteryStatus::Discharging,
        }
    }

    /// A leaked cell reading: `BatteryRow`/`HealthView` borrow their reading,
    /// and the test rows stay self-contained without lifetimes.
    fn leaked(percentage: Option<u8>) -> &'static BatteryInfo {
        Box::leak(Box::new(reading(percentage)))
    }

    fn text_view(percentage: Option<u8>) -> HealthView<'static> {
        let battery = leaked(percentage);
        HealthView {
            device: "MX Master 3S",
            battery: Some(battery),
            health: health_for(Some(battery)),
        }
    }

    fn row(name: &'static str, percentage: Option<u8>) -> BatteryRow<'static> {
        BatteryRow {
            name,
            battery: percentage.is_some().then(|| leaked(percentage)),
        }
    }

    #[test]
    fn a_level_reading_without_a_voltage_stays_unknown() {
        let health = health_for(Some(&reading(Some(42))));
        assert_eq!(health.verdict, BatteryHealthVerdict::Unknown);
        assert_eq!(health.level_pct, 42);
        assert_eq!(health.voltage_mv, None);
        assert_eq!(health.est_capacity_pct, None);
        assert_eq!(health.est_cycles, 0);
        assert_eq!(health.source, HealthSource::Device);
    }

    #[test]
    fn a_missing_reading_is_an_unknown_with_no_level() {
        let health = health_for(None);
        assert_eq!(health.verdict, BatteryHealthVerdict::Unknown);
        assert_eq!(health.level_pct, 0);
        assert_eq!(health.voltage_mv, None);
        assert_eq!(health.est_capacity_pct, None);
    }

    #[test]
    fn the_text_report_marks_the_unknown_verdict_honestly() {
        let text = render_text(&text_view(Some(42)));
        assert!(text.contains("device: MX Master 3S"), "{text}");
        assert!(text.contains("level: 42%"), "{text}");
        assert!(text.contains("health: unknown"), "{text}");
        assert!(text.contains("no terminal voltage"), "{text}");
        // The note never claims a percentage the device did not report.
        let no_reading = render_text(&HealthView {
            device: "MX Master 3S",
            battery: None,
            health: health_for(None),
        });
        assert!(no_reading.contains("no reading"), "{no_reading}");
        assert!(no_reading.contains("health: unknown"), "{no_reading}");
    }

    #[test]
    fn the_json_view_carries_the_device_the_reading_and_the_health() {
        let value = render_json(&text_view(Some(42)));
        assert_eq!(value["device"], "MX Master 3S");
        assert_eq!(value["battery"]["percentage"], 42);
        assert_eq!(value["battery"]["level"], "low");
        assert_eq!(value["battery"]["status"], "discharging");
        assert_eq!(value["health"]["verdict"], "unknown");
        assert!(value["health"]["voltage_mv"].is_null());
        assert!(value["health"]["est_capacity_pct"].is_null());
        // A missing reading is `null`, never a fabricated zero.
        let none = render_json(&HealthView {
            device: "MX Master 3S",
            battery: None,
            health: health_for(None),
        });
        assert!(none["battery"].is_null());
    }

    #[test]
    fn a_unique_substring_match_is_chosen() {
        let rows = vec![row("MX Master 3S", Some(42)), row("MX Keys", None)];
        let chosen = select_match(&rows, "master").expect("one match parses");
        assert_eq!(chosen.expect("a match is present").name, "MX Master 3S");
    }

    #[test]
    fn an_exact_name_beats_the_longer_matches() {
        let rows = vec![row("MX Master 3S", None), row("MX Master 3S for Mac", None)];
        let chosen = select_match(&rows, "mx master 3s").expect("parses");
        assert_eq!(chosen.expect("a match is present").name, "MX Master 3S");
    }

    #[test]
    fn several_matches_are_refused_not_picked_by_order() {
        let rows = vec![row("MX Master 3S", None), row("MX Keys", None)];
        let error = select_match(&rows, "mx").expect_err("ambiguous match is refused");
        assert!(error.to_string().contains("MX Master 3S"), "{error}");
        assert!(error.to_string().contains("MX Keys"), "{error}");
    }

    #[test]
    fn no_match_is_not_an_error_but_an_empty_choice() {
        let rows = vec![row("MX Master 3S", None)];
        let chosen = select_match(&rows, "G Pro").expect("parses");
        assert!(chosen.is_none());
    }
}
