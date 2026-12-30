//! `gearport diag mouse-buttons` — print which HID++ `0x8110` slot each
//! button of a G-series mouse lands on, the data a `GamingLayout` needs,
//! or `--slots`: dump the G502 X slot table straight from Gearport's
//! binding catalog, read-only — no device, no host mode, no writes.

use std::fmt::{self, Write as _};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Args;
use gearport_core::binding::{G502_X_LIGHTSPEED, GamingLayout};
use gearport_hid::ButtonSpyError;

use crate::cmd::diag::select_device;

/// A read-only table of the G502 X `0x8110` slots, straight from the
/// binding catalog: slot index, the G-number G HUB prints
/// (slot `n` is `g{n + 1}`), the button, and whether the slot reports in
/// host mode. Nothing is read from or written to a device.
pub fn slot_table(layout: &GamingLayout) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "G502 X LIGHTSPEED — 0x8110 slot table (read-only)");
    for (index, slot) in layout.slots.iter().enumerate() {
        let g_number = index + 1;
        let _ = writeln!(
            out,
            "  slot {index} (g{g_number}): {:<16} {}",
            slot.button.label(),
            if slot.host_silent {
                "host mode"
            } else {
                "native"
            }
        );
    }
    out
}

#[derive(Debug, Args)]
pub struct MouseButtonsArgs {
    /// Run against the device whose name contains this string
    /// (case-insensitive) instead of auto-selecting.
    #[arg(long, value_name = "NAME", conflicts_with = "slots")]
    pub device: Option<String>,

    /// How long to listen for presses, in seconds. The spy stops afterwards.
    #[arg(long, value_name = "SECS", default_value_t = 60)]
    pub duration: u64,

    /// Print the G502 X `0x8110` slot table from Gearport's binding
    /// catalog instead of watching a live mouse. Read-only: no device
    /// access, no host mode, nothing written anywhere.
    #[arg(long)]
    pub slots: bool,
}

pub async fn run(args: MouseButtonsArgs) -> Result<()> {
    if args.slots {
        print!("{}", slot_table(&G502_X_LIGHTSPEED));
        return Ok(());
    }
    // The agent arms host mode on a G-series mouse whenever it connects or
    // wakes, and the watch holds host mode itself: they cannot share it.
    let _agent_lock = crate::agent::exclude().await?;
    // 0x8110 = MouseButtonSpy, the G-series button report.
    let (route, name) = select_device(args.device.as_deref(), &[0x8110]).await?;
    println!("device: {name} ({route})");

    let mut watch = match gearport_hid::watch_button_spy(&route).await {
        Ok(watch) => watch,
        Err(ButtonSpyError::HostMode) => bail!(
            "the mouse is in host mode, so G HUB or another program owns its button spy; \
             quit it, then run this again. If the mouse stays in host mode, \
             switch it off and on"
        ),
        Err(error) => return Err(error).context("start the HID++ 0x8110 button spy"),
    };
    println!("  slots: {}", watch.mapping().len());
    println!("  host-mode mapping: {}", MappingDisplay(watch.mapping()));
    if watch.holds_host_mode() {
        println!(
            "  host mode is on until the watch ends: a slot mapped to 0 sends nothing; \
             if you interrupt the command, switch the mouse off and on"
        );
    }
    println!(
        "  press and release each button, one at a time ({} s)",
        args.duration
    );

    let deadline = tokio::time::sleep(Duration::from_secs(args.duration));
    tokio::pin!(deadline);
    loop {
        tokio::select! {
            () = &mut deadline => break,
            mask = watch.next() => {
                let Some(mask) = mask else {
                    eprintln!("  the button spy's report stream closed");
                    break;
                };
                println!("  {mask:#06x}  {}", HeldSlots(mask));
            }
        }
    }
    let restores_onboard = watch.holds_host_mode();
    watch
        .stop()
        .await
        .context("stop the HID++ 0x8110 button spy")?;
    if restores_onboard {
        println!("  spy stopped, onboard mode restored");
    } else {
        println!("  spy stopped");
    }
    Ok(())
}

/// The slots a spy mask holds, with the G number G HUB prints for each:
/// slot `n` is `G{n + 1}`.
struct HeldSlots(u16);

impl fmt::Display for HeldSlots {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0 == 0 {
            return write!(f, "released");
        }
        let mut separator = "";
        for slot in (0..u16::BITS).filter(|slot| self.0 & (1 << slot) != 0) {
            write!(f, "{separator}slot {slot} (G{})", slot + 1)?;
            separator = ", ";
        }
        Ok(())
    }
}

/// One host-mode HID button per slot, as hex.
struct MappingDisplay<'a>(&'a [u8]);

impl fmt::Display for MappingDisplay<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.0.is_empty() {
            return write!(f, "-");
        }
        let mut separator = "";
        for code in self.0 {
            write!(f, "{separator}{code:02x}")?;
            separator = " ";
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_slots_name_each_slot_and_its_g_number() {
        assert_eq!(HeldSlots(0x0020).to_string(), "slot 5 (G6)");
        assert_eq!(HeldSlots(0x0401).to_string(), "slot 0 (G1), slot 10 (G11)");
        assert_eq!(HeldSlots(0x8000).to_string(), "slot 15 (G16)");
        assert_eq!(HeldSlots(0).to_string(), "released");
    }

    #[test]
    fn the_mapping_prints_one_hex_byte_per_slot() {
        assert_eq!(
            MappingDisplay(&[1, 2, 3, 4, 5, 0, 16]).to_string(),
            "01 02 03 04 05 00 10"
        );
        assert_eq!(MappingDisplay(&[]).to_string(), "-");
    }

    /// Левый клик и остальные «нативные» кнопки не требуют хост-режима;
    /// хост-режим нужен G6-G9 и тилт-колесу.
    #[test]
    fn the_slot_table_marks_the_host_silent_slots() {
        let table = slot_table(&G502_X_LIGHTSPEED);
        let slot_lines: Vec<&str> = table.lines().filter(|l| l.starts_with("  slot")).collect();
        // Один на каждый 0x8110 слот G502 X (модели 0409f/1409f)
        assert_eq!(slot_lines.len(), 11);
        assert!(slot_lines[0].contains("Left Click") && slot_lines[0].contains("native"));
        assert!(slot_lines[3].contains("Back") && slot_lines[3].contains("native"));
        assert!(
            slot_lines[4].contains("G6") && slot_lines[4].contains("host mode"),
            "{slot_lines:?}"
        );
        assert_eq!(
            slot_lines
                .iter()
                .filter(|l| l.contains("host mode"))
                .count(),
            6
        );
    }

    /// Г-номера G HUB: номер слота + 1, от `g1` до `g11`.
    #[test]
    fn the_slot_table_numbers_each_slot_plus_one() {
        let table = slot_table(&G502_X_LIGHTSPEED);
        assert!(table.starts_with("G502 X LIGHTSPEED"));
        assert!(table.contains("slot 0 (g1)"));
        assert!(table.contains("slot 10 (g11)"));
        assert!(!table.contains("g12"), "11 слотов, номер 12 не существует");
    }
}
