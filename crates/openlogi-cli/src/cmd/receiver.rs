//! `openlogi receiver slots` — a read-only listing of receiver pairing slots.
//!
//! The slot table is a live read of the receiver's own `0xB5` registers
//! through [`openlogi_device::list_receiver_slots`]: every slot the receiver
//! answers, paired or empty, with the device name it stores for it. Nothing
//! here opens a device for writing — the receiver is addressed at its own
//! index, only the pairing-register family answers, and no radio state is
//! touched.
//!
//! A node counts as a receiver only when the device registry names its
//! vendor/product pair; a paired device's own node is skipped. Register
//! reads happen under [`lock_receiver_registers`], like every other
//! receiver-register consumer: a node another OpenLogi process still holds
//! is passed over instead of reading into its replies.

use std::io::Write as _;

use anyhow::Result;
use clap::{Args, Subcommand};
use serde::Serialize;
use serde_json::json;

use openlogi_hid::{
    ReceiverBrand, ReceiverDescriptor, ReceiverSlot, find_receiver, host::backend,
    host_lock::RECEIVER_REGISTER_TIMEOUT, host_lock::lock_receiver_registers,
    list_receiver_slots,
};

#[derive(Debug, Subcommand)]
pub enum ReceiverCmd {
    /// List each connected receiver's pairing slots: the capacity the device
    /// registry records (null where it records none) and every slot the
    /// receiver reports, with its stored name. Read-only; no device is
    /// written and no pairing state changes.
    Slots(SlotsArgs),
}

impl ReceiverCmd {
    /// The listing opens the receiver directly, like `diag` does, so macOS
    /// needs its Input Monitoring decision before the first register read.
    pub async fn run(self) -> Result<()> {
        #[cfg(target_os = "macos")]
        super::input_monitoring::request().await?;

        match self {
            Self::Slots(args) => run(args).await,
        }
    }
}

#[derive(Debug, Args)]
pub struct SlotsArgs {
    /// Emit the slot tables as one JSON document on stdout.
    #[arg(long)]
    pub json: bool,
}

/// One receiver's slot table, projected for stdout. The registry supplies
/// the name, the brand, and the capacity; the receiver's registers supply
/// the slots.
#[derive(Debug, Serialize)]
struct ReceiverJson {
    /// Registry display name, e.g. "Logi Bolt Receiver".
    name: String,
    /// USB vendor id, formatted `046d`.
    vendor_id: String,
    /// USB product id, formatted `c548`.
    product_id: String,
    /// Registry marketing family, lowercase (`bolt`, `unifying`, `nano`,
    /// `lightspeed`).
    brand: &'static str,
    /// How many devices the receiver can pair, `null` where the registry
    /// records no count (Nano, Lightspeed).
    capacity: Option<u8>,
    /// The slots the receiver reported, in slot order.
    slots: Vec<SlotJson>,
}

/// One pairing slot, projected from [`ReceiverSlot`] without changing the
/// device layer's vocabulary.
#[derive(Debug, Serialize)]
struct SlotJson {
    /// 1-based slot index.
    index: u8,
    /// Whether a device occupies this slot right now.
    paired: bool,
    /// The slot's unit id, `null` for an unidentifiable or empty slot.
    device_id: Option<u32>,
    /// The device name the receiver stored, when it answered one.
    name: Option<String>,
}

impl From<&ReceiverSlot> for SlotJson {
    fn from(slot: &ReceiverSlot) -> Self {
        Self {
            index: slot.index,
            paired: slot.paired,
            device_id: slot.device_id,
            name: slot.name.clone(),
        }
    }
}

/// USB ids, the lowercase hex shape the rest of the CLI prints.
#[must_use]
fn hex_id(value: u16) -> String {
    format!("{value:04x}")
}

/// The registry's brand as the lowercase label this command reports, the
/// same vocabulary `devices` uses for receiver rows.
#[must_use]
fn brand_label(brand: ReceiverBrand) -> &'static str {
    match brand {
        ReceiverBrand::Bolt => "bolt",
        ReceiverBrand::Unifying => "unifying",
        ReceiverBrand::Nano => "nano",
        ReceiverBrand::Lightspeed => "lightspeed",
    }
}

/// Project one receiver and its reported slots into the JSON document shape.
#[must_use]
fn project(descriptor: ReceiverDescriptor, slots: &[ReceiverSlot]) -> ReceiverJson {
    ReceiverJson {
        name: openlogi_hid::receiver_display_name(descriptor.product_id).to_string(),
        vendor_id: hex_id(descriptor.vendor_id),
        product_id: hex_id(descriptor.product_id),
        brand: brand_label(descriptor.brand),
        capacity: descriptor.pairing_slots(),
        slots: slots.iter().map(SlotJson::from).collect(),
    }
}

/// Every connected receiver and the slot table its registers report.
struct ReceiverReport {
    descriptor: &'static ReceiverDescriptor,
    slots: Vec<ReceiverSlot>,
}

/// Enumerate the host's HID nodes, keep the ones the registry names as
/// receivers, and read each one's slot table. A node whose registers another
/// OpenLogi process still holds is passed over rather than read into.
async fn discover_receivers() -> Result<Vec<ReceiverReport>> {
    let backend = backend();
    let mut out = Vec::new();
    for node in backend.enumerate_hidpp().await? {
        let Some(descriptor) = find_receiver(node.vendor_id, node.product_id) else {
            continue;
        };
        let Some(channel) = backend.open_hidpp(&node).await? else {
            continue;
        };
        let Some(_registers) =
            lock_receiver_registers(&node.id, RECEIVER_REGISTER_TIMEOUT).await
        else {
            eprintln!(
                "receiver {} is held by another OpenLogi process - skipped",
                node.name
            );
            continue;
        };
        match list_receiver_slots(&channel).await {
            Ok(slots) => out.push(ReceiverReport {
                descriptor,
                slots,
            }),
            Err(error) => eprintln!(
                "receiver {} ({}) : slot read failed: {error}",
                node.name,
                hex_id(node.product_id)
            ),
        }
    }
    Ok(out)
}

/// Print the receivers, as a table or as JSON with `--json`.
async fn run(args: SlotsArgs) -> Result<()> {
    let receivers = discover_receivers().await?;

    if args.json {
        let mut stdout = std::io::stdout().lock();
        serde_json::to_writer_pretty(
            &mut stdout,
            &json!({
                "schema_version": 1,
                "count": receivers.len(),
                "receivers": receivers
                    .iter()
                    .map(|receiver| project(*receiver.descriptor, &receiver.slots))
                    .collect::<Vec<_>>(),
            }),
        )?;
        writeln!(stdout)?;
    } else if receivers.is_empty() {
        println!("No Logitech receiver found.");
    } else {
        for receiver in &receivers {
            print_receiver(receiver);
        }
    }
    Ok(())
}

/// The table form of one receiver: its registry name and capacity, then one
/// line per slot the receiver reported.
fn print_receiver(report: &ReceiverReport) {
    let capacity = report
        .descriptor
        .pairing_slots()
        .map_or_else(|| "capacity unknown".to_string(), |capacity| format!("capacity {capacity}"));
    println!(
        "{} ({}:{}) - {}",
        openlogi_hid::receiver_display_name(report.descriptor.product_id),
        hex_id(report.descriptor.vendor_id),
        hex_id(report.descriptor.product_id),
        capacity
    );
    for slot in &report.slots {
        let detail = match (&slot.name, slot.paired, slot.device_id) {
            (Some(name), true, _) => name.clone(),
            (Some(name), false, _) => format!("{name} (offline)"),
            (None, true, Some(id)) => format!("device unit {id}"),
            (None, true, None) => "device unit unknown".to_string(),
            (None, false, _) => "empty".to_string(),
        };
        println!("  slot {}: {detail}", slot.index);
    }
}

#[cfg(test)]
mod tests {
    use clap::Subcommand;

    use super::*;

    /// The `receiver slots` command as the CLI parser sees it, for the
    /// parsing tests.
    fn slots_command() -> clap::Command {
        ReceiverCmd::augment_subcommands(clap::Command::new("receiver"))
    }

    /// `receiver slots` parses with and without `--json`, and nothing else
    /// joins it: no device filter, no write flag, no positional argument.
    /// The first argv element is the program name, consumed like `env::args`
    /// hands it.
    #[test]
    fn slots_parses_with_only_the_json_flag() {
        for (args, json_flag) in [
            (vec!["receiver", "slots"], false),
            (vec!["receiver", "slots", "--json"], true),
        ] {
            let matches = slots_command()
                .try_get_matches_from(args)
                .expect("receiver slots parses");
            let Some((_name, slots)) = matches.subcommand() else {
                panic!("the slots subcommand must be present");
            };
            assert_eq!(slots.get_flag("json"), json_flag);
        }
    }

    #[test]
    fn slots_rejects_a_device_filter_and_other_options() {
        for extra in [["--device"], ["--all-slots"], ["--write"], ["G502 X"]] {
            let mut args = vec!["receiver", "slots"];
            args.extend(extra);
            slots_command()
                .try_get_matches_from(args)
                .expect_err("an unknown slot argument must be rejected");
        }
    }

    /// A Lightspeed receiver (C547) has no recorded capacity; the projection
    /// keeps it `null` instead of guessing six.
    #[test]
    fn a_lightspeed_receiver_projects_null_capacity_and_its_slots() {
        let descriptor = find_receiver(0x046d, 0xc547).expect("C547 is in the registry");
        let projection = project(
            *descriptor,
            &[
                ReceiverSlot {
                    index: 1,
                    paired: true,
                    device_id: Some(0x1122_3344),
                    name: Some("G502 X LIGHTSPEED".to_string()),
                },
                ReceiverSlot {
                    index: 2,
                    paired: false,
                    device_id: None,
                    name: None,
                },
            ],
        );
        assert_eq!(projection.brand, "lightspeed");
        assert_eq!(projection.capacity, None);
        assert_eq!(projection.product_id, "c547");
        assert_eq!(projection.vendor_id, "046d");
        assert_eq!(projection.slots.len(), 2);
        assert!(projection.slots[0].paired);
        assert_eq!(projection.slots[0].device_id, Some(0x1122_3344));
        assert!(!projection.slots[1].paired);
        assert_eq!(projection.slots[1].device_id, None);
    }

    /// A Bolt receiver records six slots; the capacity rides in the same
    /// document as the slots.
    #[test]
    fn a_bolt_receiver_projects_the_registry_capacity() {
        let descriptor = find_receiver(0x046d, 0xc548).expect("C548 is in the registry");
        let projection = project(
            *descriptor,
            &[ReceiverSlot {
                index: 1,
                paired: true,
                device_id: Some(1),
                name: None,
            }],
        );
        assert_eq!(projection.brand, "bolt");
        assert_eq!(projection.capacity, Some(6));
        assert_eq!(projection.name, "Logi Bolt Receiver");
        let value = json!(projection);
        let slots = value
            .get("slots")
            .and_then(serde_json::Value::as_array)
            .expect("slots serializes as an array");
        assert_eq!(slots.len(), 1);
    }

    /// Every registry family has a lowercase brand label; none falls
    /// through.
    #[test]
    fn brand_labels_cover_every_registry_family() {
        for descriptor in openlogi_hid::RECEIVERS {
            let label = brand_label(descriptor.brand);
            assert!(matches!(
                label,
                "bolt" | "unifying" | "nano" | "lightspeed"
            ));
        }
    }

    #[test]
    fn ids_format_as_lowercase_hex() {
        assert_eq!(hex_id(0x046d), "046d");
        assert_eq!(hex_id(0xc547), "c547");
    }
}