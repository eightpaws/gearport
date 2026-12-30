//! `gearport diag dpi` — DPI write round-trip.

use std::fmt;

use anyhow::{Context, Result};
use clap::Args;
use gearport_hid::DpiCapabilities;
use gearport_hid::write::WriteError;

use crate::cmd::diag::select_device;

#[derive(Debug, Args)]
pub struct DpiArgs {
    /// DPI to set during the test. Must be one of the values reported by the
    /// device's HID++ AdjustableDpi feature.
    #[arg(long)]
    pub target: Option<u16>,

    /// Run against the device whose name contains this string
    /// (case-insensitive) instead of auto-selecting. Useful when several
    /// devices are paired (e.g. a mouse and a keyboard over Bluetooth).
    #[arg(long, value_name = "NAME")]
    pub device: Option<String>,
}

pub async fn run(args: DpiArgs) -> Result<()> {
    // 0x2201 AdjustableDpi / 0x2202 ExtendedAdjustableDpi — auto-skip devices
    // (keyboards) that expose neither. Newer mice ship only 0x2202.
    let (route, name) = select_device(args.device.as_deref(), &[0x2201, 0x2202]).await?;
    println!("device: {name} ({route})");

    let info = gearport_hid::get_dpi_info(&route)
        .await
        .context("read DPI capabilities")?;
    let before = info.current;
    println!("  current DPI: {before}");
    println!("  supported DPI: {}", DpiSummaryDisplay(&info.capabilities));

    let target = match args.target {
        Some(target) => {
            let target = target.into();
            if !info.capabilities.contains(target) {
                anyhow::bail!(
                    "target {target} is not in the device-reported DPI list ({})",
                    DpiSummaryDisplay(&info.capabilities)
                );
            }
            target
        }
        None => info
            .capabilities
            .adjacent_test_target(before)
            .context("device reports fewer than two DPI values; pass --target to choose one")?,
    };
    if target == before {
        println!(
            "  target {target} equals current — pick a different --target to exercise the write"
        );
        return Ok(());
    }

    println!("  writing DPI: {target}");
    match verify_round_trip(&route, before, target, &info.capabilities).await {
        Ok(()) => {
            println!("  restoring DPI: {before}");
            gearport_hid::set_dpi(&route, before)
                .await
                .context("restore DPI")?;
            println!("✓ DPI round-trip OK");
            Ok(())
        }
        Err(error) => {
            // Every error path after the write attempt restores the
            // original DPI: the device must not be left holding the test
            // value. The restore is best effort — a failure there is
            // reported but never replaces the original error.
            println!("  restoring DPI: {before}");
            if let Err(restore_error) = gearport_hid::set_dpi(&route, before).await {
                eprintln!("  (restore also failed: {restore_error})");
            }
            Err(error)
        }
    }
}

/// Write `target`, read the value back, and judge the result. Returns
/// `Ok(())` when the device honoured the write — possibly snapped to
/// another supported value (`target == before` is refused earlier by
/// `run`, so a no-op write is a fault here); `Err` otherwise, and the
/// caller restores `before` on every such exit.
async fn verify_round_trip(
    route: &gearport_hid::DeviceRoute,
    before: gearport_hid::Dpi,
    target: gearport_hid::Dpi,
    capabilities: &DpiCapabilities,
) -> Result<()> {
    let after = match gearport_hid::set_dpi(route, target).await {
        Ok(()) => gearport_hid::get_dpi(route)
            .await
            .context("read DPI after write")?,
        // The write path already re-wrote once and reports the value the
        // device kept; whether that is a fault is decided below, and a device
        // that snapped to another supported value still gets restored.
        Err(WriteError::DpiNotApplied { actual, .. }) => actual,
        Err(error) => return Err(error).context("write DPI"),
    };
    println!("  read-back DPI: {after}");
    if after != target && capabilities.contains(after) {
        println!("  note: device snapped {target} → {after}");
    }
    judge_round_trip(before, after, target, capabilities)
}

/// The read-back check as a pure decision: the device honoured the write
/// when it reports `target` or snapped to another value in its supported
/// list; a no-op write (`after == before`) or an off-list read-back is a
/// fault. (`target != before` is guaranteed by the caller.)
fn judge_round_trip(
    before: gearport_hid::Dpi,
    after: gearport_hid::Dpi,
    target: gearport_hid::Dpi,
    capabilities: &DpiCapabilities,
) -> Result<()> {
    if after == before {
        anyhow::bail!("DPI write failed: requested {target}, device still reports {before}");
    }
    if after != target && !capabilities.contains(after) {
        anyhow::bail!(
            "DPI write failed: requested {target}, device reports {after} \
             which is not in its supported list"
        );
    }
    Ok(())
}

struct DpiSummaryDisplay<'a>(&'a DpiCapabilities);

impl fmt::Display for DpiSummaryDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let capabilities = self.0;
        let values = capabilities.values();
        if values.len() <= 12 {
            let mut separator = "";
            for value in values {
                write!(f, "{separator}{value}")?;
                separator = ", ";
            }
            return Ok(());
        }
        write!(
            f,
            "{}..{} (step ≈ {}, {} values)",
            capabilities.min(),
            capabilities.max(),
            capabilities.step_hint(),
            values.len()
        )
    }
}

#[cfg(test)]
mod summarize_dpi_tests {
    use gearport_hid::DpiCapabilities;

    use super::DpiSummaryDisplay;

    #[test]
    fn lists_values_verbatim_at_the_twelve_value_boundary() {
        let values: Vec<u16> = (1..=12).map(|n| n * 100).collect();
        let caps = DpiCapabilities::new(values).expect("non-empty");

        assert_eq!(
            DpiSummaryDisplay(&caps).to_string(),
            "100, 200, 300, 400, 500, 600, 700, 800, 900, 1000, 1100, 1200"
        );
    }

    #[test]
    fn switches_to_a_range_summary_past_twelve_values() {
        let values: Vec<u16> = (1..=13).map(|n| n * 100).collect();
        let caps = DpiCapabilities::new(values).expect("non-empty");

        assert_eq!(
            DpiSummaryDisplay(&caps).to_string(),
            "100..1300 (step ≈ 100, 13 values)"
        );
    }
}

#[cfg(test)]
mod judge_tests {
    use gearport_hid::{Dpi, DpiCapabilities};

    use super::judge_round_trip;

    /// The capabilities the judge accepts a snapped value against.
    fn caps() -> DpiCapabilities {
        DpiCapabilities::new(vec![400, 800, 1600]).expect("non-empty list")
    }

    /// A read-back equal to the target is a success.
    #[test]
    fn an_exact_readback_passes() {
        judge_round_trip(Dpi::new(400), Dpi::new(800), Dpi::new(800), &caps()).unwrap();
    }

    /// A device that snapped to another supported value is a success —
    /// `run` restores the original afterwards.
    #[test]
    fn a_snap_to_a_supported_value_passes() {
        judge_round_trip(Dpi::new(400), Dpi::new(1600), Dpi::new(800), &caps()).unwrap();
    }

    /// A no-op write — the device still reports `before` — is a fault the
    /// caller must recover from by restoring.
    #[test]
    fn a_noop_write_fails() {
        let error = judge_round_trip(Dpi::new(400), Dpi::new(400), Dpi::new(800), &caps())
            .expect_err("a no-op write must fail");
        assert!(error.to_string().contains("device still reports 400"));
    }

    /// A read-back outside the supported list is a fault — again one the
    /// caller restores from, never a silent pass.
    #[test]
    fn an_off_list_readback_fails() {
        let error = judge_round_trip(Dpi::new(400), Dpi::new(1234), Dpi::new(800), &caps())
            .expect_err("an off-list read-back must fail");
        assert!(error.to_string().contains("not in its supported list"));
    }
}
