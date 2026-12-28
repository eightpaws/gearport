//! `openlogi receiver` — a read-only view of receiver pairing.
//!
//! `slots` is a live read of the receiver's own `0xB5` registers through
//! [`openlogi_device::list_receiver_slots`]: every slot the receiver
//! answers, paired or empty, with the device name it stores for it.
//! `pair` and `unpair` are dry-run previews: they print the exact
//! register packets the `openlogi-device` encoders
//! ([`openlogi_device::pairing::requests::ReceiverRequest`]) produce for
//! a pairing flow, and send nothing — no device is opened, no radio
//! state changes. The real pairing sessions live in the agent.
//!
//! A `slots` node counts as a receiver only when the device registry names
//! its vendor/product pair; a paired device's own node is skipped. Register
//! reads happen under [`lock_receiver_registers`], like every other
//! receiver-register consumer: a node another OpenLogi process still holds
//! is passed over instead of reading into its replies.
//!
//! Slot `device_id`s (unit ids) and stored names are private
//! (`docs/specs/devinfo-contract.md` §4): the default masks them, and
//! `--include-private` / `--redact-serial` are the explicit choices, matching
//! what `devices` does for the same fields.

use std::io::Write as _;

use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use serde::Serialize;
use serde_json::json;

use openlogi_hid::{
    BackendError, NodeInfo, ReceiverBrand, ReceiverDescriptor, ReceiverFamily, ReceiverSlot,
    find_receiver,
    host::backend,
    host_lock::RECEIVER_REGISTER_TIMEOUT,
    host_lock::lock_receiver_registers,
    list_receiver_slots,
    pairing::requests::{ReceiverRequest, RequestPayload},
    slots::MAX_SLOTS,
};

use crate::cmd::devices::{SerialPolicy, mask_serial, project_private_fields};

/// How long a discovery / lock window stays open, in seconds, when the
/// caller does not say. Mirrors the pairing flow's own window default.
const DEFAULT_WINDOW_SECONDS: u8 = 30;
/// Pairing entropy of a non-keyboard device, as the pairing flow uses it.
const POINTER_ENTROPY: u8 = 10;

#[derive(Debug, Subcommand)]
pub enum ReceiverCmd {
    /// List each connected receiver's pairing slots: the capacity the device
    /// registry records (null where it records none) and every slot the
    /// receiver reports, with its stored name. Read-only; no device is
    /// written and no pairing state changes.
    Slots(SlotsArgs),
    /// Print the packets a Bolt or Unifying pairing flow would write —
    /// discovery, pairing, cancellation — without opening any receiver.
    /// The bytes are exactly the `openlogi-device` encoders' output;
    /// nothing reaches the device, so no radio state changes.
    Pair(PairArgs),
    /// Print the single packet that removes one device from a receiver's
    /// slot, without opening any receiver. The bytes are exactly the
    /// `openlogi-device` encoders' output; nothing reaches the device.
    Unpair(UnpairArgs),
}

impl ReceiverCmd {
    /// The slot listing opens the receiver directly, like `diag` does, so
    /// macOS needs its Input Monitoring decision before the first register
    /// read. The dry runs open nothing, so they need no permission.
    pub async fn run(self) -> Result<()> {
        match self {
            Self::Slots(args) => {
                #[cfg(target_os = "macos")]
                super::input_monitoring::request().await?;
                run(args).await
            }
            Self::Pair(args) => pair(&args),
            Self::Unpair(args) => unpair(&args),
        }
    }
}

#[derive(Debug, Args)]
pub struct SlotsArgs {
    /// Emit the slot tables as one JSON document on stdout.
    #[arg(long)]
    pub json: bool,
    /// Print slot unit ids and stored device names as reported, instead of
    /// masking them. Diagnostics only; off by default.
    #[arg(long, conflicts_with = "redact_serial")]
    pub include_private: bool,
    /// Mask slot unit ids and stored names with "RED" instead of hiding
    /// them, so a reader can tell "withheld" from "empty".
    #[arg(long, conflicts_with = "include_private")]
    pub redact_serial: bool,
}

impl SlotsArgs {
    /// How this command masks the slot's private fields. Mirrors
    /// [`crate::cmd::devices`]' choice for the same slots it reports.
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

/// Which receiver family a dry run addresses: chosen on the command line,
/// never by probing hardware.
#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum FamilyArg {
    /// Logi Bolt receiver.
    Bolt,
    /// Logitech Unifying receiver.
    Unifying,
}

impl FamilyArg {
    #[must_use]
    pub fn receiver_family(self) -> ReceiverFamily {
        match self {
            Self::Bolt => ReceiverFamily::Bolt,
            Self::Unifying => ReceiverFamily::Unifying,
        }
    }
}

/// Pairing dry-run arguments shared by `pair` and `unpair`: the family
/// value, the `--dry-run` opt-in, and `--json` output.
#[derive(Debug, Args)]
pub struct PairArgs {
    /// Print the packets without sending them. Required: the live pairing
    /// path belongs to the agent, and this command never touches a device.
    #[arg(long)]
    pub dry_run: bool,
    /// The receiver family to pair.
    #[arg(value_enum)]
    pub family: FamilyArg,
    /// The device's 6-byte BTLE address, 12 hex digits (`aa:bb:...` or
    /// `aabb...`). Required for `bolt`.
    #[arg(long)]
    pub address: Option<String>,
    /// Emit the packets as one JSON document on stdout.
    #[arg(long)]
    pub json: bool,
}

/// Unpair dry-run arguments: family, slot, and output shape.
#[derive(Debug, Args)]
pub struct UnpairArgs {
    /// Print the packet without sending it. Required: the live unpair path
    /// belongs to the agent, and this command never touches a device.
    #[arg(long)]
    pub dry_run: bool,
    /// The receiver family to unpair.
    #[arg(value_enum)]
    pub family: FamilyArg,
    /// The slot to remove, `1..=MAX_SLOTS`.
    #[arg(long)]
    pub slot: u8,
    /// Emit the packet as one JSON document on stdout.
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

/// The slot fields [`SerialPolicy`] masks: the unit id and the device name
/// the receiver stores for the slot, the same pair `cmd::devices` hides for
/// its receiver rows (`devinfo-contract.md` §4).
const SLOT_PRIVATE_FIELDS: [&str; 2] = ["device_id", "name"];

/// The marker `--redact-serial` prints in place of a masked value, the same
/// string `cmd::devices` uses.
const REDACTED: &str = "<redacted>";

/// One slot's table line under a [`SerialPolicy`]: the stored name and the
/// unit id print as reported only under `Include`; `Redact` marks their
/// presence, and the default `Suppress` hides the slot's identity entirely —
/// `paired` alone says whether the slot is occupied.
#[must_use]
fn slot_detail(slot: &ReceiverSlot, policy: SerialPolicy) -> String {
    if policy == SerialPolicy::Suppress {
        return if slot.paired {
            "(private)".to_string()
        } else {
            "empty".to_string()
        };
    }
    let name = mask_serial(slot.name.clone(), policy);
    let unit = match policy {
        SerialPolicy::Include => slot.device_id.map(|id| id.to_string()),
        SerialPolicy::Redact => slot.device_id.is_some().then(|| REDACTED.to_string()),
        SerialPolicy::Suppress => None,
    };
    match (name, slot.paired, unit) {
        (Some(name), true, _) => name,
        (Some(name), false, _) => format!("{name} (offline)"),
        (None, true, Some(unit)) => format!("device unit {unit}"),
        (None, true, None) => "device unit unknown".to_string(),
        (None, false, _) => "empty".to_string(),
    }
}

/// One receiver's slot table as the JSON document's element: the typed
/// projection, then each slot's private fields rewritten under the
/// caller's [`SerialPolicy`] through the same projectors `devices` uses.
fn project_json(report: &ReceiverReport, policy: SerialPolicy) -> Result<serde_json::Value> {
    let mut value = serde_json::to_value(project(*report.descriptor, &report.slots))?;
    if let Some(slots) = value
        .get_mut("slots")
        .and_then(serde_json::Value::as_array_mut)
    {
        for slot in slots {
            *slot = project_private_fields(slot.clone(), &SLOT_PRIVATE_FIELDS, policy);
        }
    }
    Ok(value)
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

/// Outcome of opening one HID++ node during receiver discovery: an open
/// failure on one receiver skips that node (with a diagnostic) instead of
/// aborting discovery for the receivers that do open.
fn skip_open_failure<T>(node: &NodeInfo, result: Result<Option<T>, BackendError>) -> Option<T> {
    match result {
        Ok(channel) => channel,
        Err(error) => {
            eprintln!(
                "receiver {} ({}) : open failed: {error}",
                node.name,
                hex_id(node.product_id)
            );
            None
        }
    }
}

/// Enumerate the host's HID nodes, keep the ones the registry names as
/// receivers, and read each one's slot table. A node that cannot be opened
/// or whose registers another OpenLogi process still holds is passed over
/// rather than aborting the whole discovery: the remaining receivers still
/// produce a partial result.
async fn discover_receivers() -> Result<Vec<ReceiverReport>> {
    let backend = backend();
    let mut out = Vec::new();
    for node in backend.enumerate_hidpp().await? {
        let Some(descriptor) = find_receiver(node.vendor_id, node.product_id) else {
            continue;
        };
        let Some(channel) = skip_open_failure(&node, backend.open_hidpp(&node).await) else {
            continue;
        };
        let Some(_registers) = lock_receiver_registers(&node.id, RECEIVER_REGISTER_TIMEOUT).await
        else {
            eprintln!(
                "receiver {} is held by another OpenLogi process - skipped",
                node.name
            );
            continue;
        };
        match list_receiver_slots(&channel).await {
            Ok(slots) => out.push(ReceiverReport { descriptor, slots }),
            Err(error) => eprintln!(
                "receiver {} ({}) : slot read failed: {error}",
                node.name,
                hex_id(node.product_id)
            ),
        }
    }
    Ok(out)
}

/// Print the receivers, as a table or as JSON with `--json`. The slot
/// unit ids and stored names are private (`devinfo-contract.md` §4): the
/// default masks them, `--include-private` and `--redact-serial` are the
/// explicit choices.
async fn run(args: SlotsArgs) -> Result<()> {
    let receivers = discover_receivers().await?;
    let policy = args.serial_policy();

    if args.json {
        let mut stdout = std::io::stdout().lock();
        serde_json::to_writer_pretty(
            &mut stdout,
            &json!({
                "schema_version": 1,
                "count": receivers.len(),
                // `false` only when the document really carries the private
                // fields (`--include-private`); redaction still hides them.
                "private_suppressed": !matches!(policy, SerialPolicy::Include),
                "receivers": receivers
                    .iter()
                    .map(|receiver| project_json(receiver, policy))
                    .collect::<Result<Vec<_>>>()?,
            }),
        )?;
        writeln!(stdout)?;
    } else if receivers.is_empty() {
        println!("No Logitech receiver found.");
    } else {
        for receiver in &receivers {
            print_receiver(receiver, policy);
        }
    }
    Ok(())
}

/// The table form of one receiver: its registry name and capacity, then one
/// line per slot the receiver reported. The slot's private fields follow
/// the caller's [`SerialPolicy`].
fn print_receiver(report: &ReceiverReport, policy: SerialPolicy) {
    let capacity = report.descriptor.pairing_slots().map_or_else(
        || "capacity unknown".to_string(),
        |capacity| format!("capacity {capacity}"),
    );
    println!(
        "{} ({}:{}) - {}",
        openlogi_hid::receiver_display_name(report.descriptor.product_id),
        hex_id(report.descriptor.vendor_id),
        hex_id(report.descriptor.product_id),
        capacity
    );
    for slot in &report.slots {
        println!("  slot {}: {}", slot.index, slot_detail(slot, policy));
    }
}

/// The packets a Bolt pairing flow writes, in order: open the discovery
/// window, pair at the discovered address, then close the window. The
/// cancel packet is part of the flow's failure path and shown too.
#[must_use]
fn bolt_pair_packets(
    address: [u8; 6],
    timeout_seconds: u8,
) -> Vec<(&'static str, ReceiverRequest)> {
    vec![
        (
            "open discovery",
            ReceiverRequest::BoltDiscoveryStart { timeout_seconds },
        ),
        (
            "pair device (auto slot)",
            ReceiverRequest::BoltPair {
                address,
                authentication: 0,
                entropy: POINTER_ENTROPY,
            },
        ),
        ("cancel pairing", ReceiverRequest::BoltCancel),
        (
            "close discovery",
            ReceiverRequest::BoltDiscoveryStop { timeout_seconds },
        ),
    ]
}

/// The packets a Unifying pairing flow writes: open the pairing lock,
/// then close it when the session ends.
#[must_use]
fn unifying_pair_packets(timeout_seconds: u8) -> Vec<(&'static str, ReceiverRequest)> {
    vec![
        (
            "open pairing lock",
            ReceiverRequest::UnifyingLockOpen { timeout_seconds },
        ),
        ("close pairing lock", ReceiverRequest::UnifyingLockClose),
    ]
}

/// The single packet `unpair` writes for one receiver family.
#[must_use]
fn unpair_packets(family: ReceiverFamily, slot: u8) -> Vec<(&'static str, ReceiverRequest)> {
    let request = match family {
        ReceiverFamily::Bolt => ReceiverRequest::BoltUnpair { slot },
        ReceiverFamily::Unifying => ReceiverRequest::UnifyingUnpair { slot },
    };
    vec![("remove slot", request)]
}

/// One encoded packet projected for stdout: the register it targets and
/// its hex payload.
#[derive(Debug, Serialize)]
struct PacketJson {
    /// What this packet does in the flow.
    note: &'static str,
    /// The receiver register, formatted `0xc0`.
    register: String,
    /// `short` (3 bytes) or `long` (16).
    width: &'static str,
    /// The payload bytes, space-separated hex.
    payload: String,
}

impl PacketJson {
    fn new(note: &'static str, request: &ReceiverRequest) -> Self {
        let encoded = request.encode();
        let (width, bytes): (&'static str, Vec<u8>) = match encoded.payload {
            RequestPayload::Short(payload) => ("short", payload.to_vec()),
            RequestPayload::Long(payload) => ("long", payload.to_vec()),
        };
        Self {
            note,
            register: format!("{:#04x}", encoded.register),
            width,
            payload: bytes
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<Vec<_>>()
                .join(" "),
        }
    }
}

fn family_label(family: ReceiverFamily) -> &'static str {
    match family {
        ReceiverFamily::Bolt => "bolt",
        ReceiverFamily::Unifying => "unifying",
    }
}

/// Print the packet list as a table or as one JSON document with
/// `--json`. Nothing is sent: the bytes come straight from the
/// `openlogi-device` encoders.
fn print_packets(
    action: &str,
    family: ReceiverFamily,
    packets: &[(&'static str, ReceiverRequest)],
    json: bool,
) -> Result<()> {
    if json {
        let mut stdout = std::io::stdout().lock();
        serde_json::to_writer_pretty(
            &mut stdout,
            &json!({
                "schema_version": 1,
                "action": action,
                "family": family_label(family),
                "dry_run": true,
                "packets": packets
                    .iter()
                    .map(|(note, request)| PacketJson::new(note, request))
                    .collect::<Vec<_>>(),
            }),
        )?;
        writeln!(stdout)?;
        return Ok(());
    }
    println!("{} {action} dry-run (nothing sent):", family_label(family));
    for (note, request) in packets {
        let PacketJson {
            register,
            width,
            payload,
            ..
        } = PacketJson::new(note, request);
        println!("  {register} {width}: {payload}  - {note}");
    }
    Ok(())
}

fn pair(args: &PairArgs) -> Result<()> {
    if !args.dry_run {
        bail!(
            "`receiver pair` is a dry run: pass --dry-run (the live pairing session is the agent's)"
        );
    }
    let family = args.family.receiver_family();
    let address = match family {
        ReceiverFamily::Bolt => {
            let Some(text) = args.address.as_deref() else {
                bail!("bolt pairing needs --address with 12 hex digits");
            };
            let clean = text.replace([':', ' '], "");
            if clean.len() != 12 {
                bail!("--address must be 12 hex digits, got {:?}", args.address);
            }
            let mut bytes = [0u8; 6];
            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&clean[index * 2..index * 2 + 2], 16).map_err(|_| {
                    anyhow::anyhow!("--address is not valid hex: {:?}", args.address)
                })?;
            }
            bytes
        }
        ReceiverFamily::Unifying => [0u8; 6],
    };
    let packets = match family {
        ReceiverFamily::Bolt => bolt_pair_packets(address, DEFAULT_WINDOW_SECONDS),
        ReceiverFamily::Unifying => unifying_pair_packets(DEFAULT_WINDOW_SECONDS),
    };
    print_packets("pair", family, &packets, args.json)?;
    Ok(())
}

fn unpair(args: &UnpairArgs) -> Result<()> {
    if !args.dry_run {
        bail!(
            "`receiver unpair` is a dry run: pass --dry-run (the live unpair session is the agent's)"
        );
    }
    let family = args.family.receiver_family();
    if args.slot == 0 || args.slot > MAX_SLOTS {
        bail!("--slot must be between 1 and {MAX_SLOTS}");
    }
    let packets = unpair_packets(family, args.slot);
    print_packets("unpair", family, &packets, args.json)?;
    Ok(())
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

    /// The privacy flags parse on their own, and each rejects the other:
    /// `--include-private` and `--redact-serial` are opposite choices.
    #[test]
    fn slots_parses_the_privacy_flags_exclusively() {
        for flag in ["--include-private", "--redact-serial"] {
            let matches = slots_command()
                .try_get_matches_from(["receiver", "slots", flag])
                .expect("each privacy flag parses alone");
            let Some((_name, slots)) = matches.subcommand() else {
                panic!("the slots subcommand must be present");
            };
            let expected = flag == "--include-private";
            assert_eq!(slots.get_flag("include_private"), expected);
            assert_eq!(slots.get_flag("redact_serial"), !expected);
        }
        slots_command()
            .try_get_matches_from(["receiver", "slots", "--include-private", "--redact-serial"])
            .expect_err("the two privacy flags conflict");
    }

    /// The default policy suppresses; each flag selects its own.
    #[test]
    fn slots_maps_the_privacy_flags_to_a_serial_policy() {
        let default = SlotsArgs {
            json: false,
            include_private: false,
            redact_serial: false,
        };
        assert_eq!(default.serial_policy(), SerialPolicy::Suppress);
        let include = SlotsArgs {
            json: false,
            include_private: true,
            redact_serial: false,
        };
        assert_eq!(include.serial_policy(), SerialPolicy::Include);
        let redact = SlotsArgs {
            json: false,
            include_private: false,
            redact_serial: true,
        };
        assert_eq!(redact.serial_policy(), SerialPolicy::Redact);
    }

    /// The table line under the default policy shows occupancy only: a
    /// paired slot prints `(private)`, never the stored name or unit id.
    #[test]
    fn the_table_line_suppresses_slot_identity_by_default() {
        let paired = ReceiverSlot {
            index: 1,
            paired: true,
            device_id: Some(0x1122_3344),
            name: Some("G502 X LIGHTSPEED".to_string()),
        };
        assert_eq!(slot_detail(&paired, SerialPolicy::Suppress), "(private)");
        let empty = ReceiverSlot {
            index: 2,
            paired: false,
            device_id: None,
            name: None,
        };
        assert_eq!(slot_detail(&empty, SerialPolicy::Suppress), "empty");
    }

    /// `--include-private` prints the stored name; `--redact-serial` marks
    /// presence without the value.
    #[test]
    fn the_table_line_honors_include_and_redact() {
        let paired = ReceiverSlot {
            index: 1,
            paired: true,
            device_id: Some(0x1122_3344),
            name: Some("G502 X LIGHTSPEED".to_string()),
        };
        assert_eq!(
            slot_detail(&paired, SerialPolicy::Include),
            "G502 X LIGHTSPEED"
        );
        assert_eq!(slot_detail(&paired, SerialPolicy::Redact), "<redacted>");
        // Without a stored name, the unit id prints under Include and
        // marks under Redact.
        let anonymous = ReceiverSlot {
            index: 1,
            paired: true,
            device_id: Some(0x1122_3344),
            name: None,
        };
        assert_eq!(
            slot_detail(&anonymous, SerialPolicy::Include),
            "device unit 287454020"
        );
        assert_eq!(
            slot_detail(&anonymous, SerialPolicy::Redact),
            "device unit <redacted>"
        );
    }

    /// The JSON projection masks `device_id` and `name` per policy: the
    /// default nulls both, `Redact` marks them, `Include` keeps them.
    #[test]
    fn the_json_projection_masks_slot_fields_per_policy() {
        let descriptor = find_receiver(0x046d, 0xc548).expect("C548 is in the registry");
        let report = ReceiverReport {
            descriptor,
            slots: vec![ReceiverSlot {
                index: 1,
                paired: true,
                device_id: Some(0x1122_3344),
                name: Some("G502 X LIGHTSPEED".to_string()),
            }],
        };
        let suppressed = project_json(&report, SerialPolicy::Suppress).unwrap();
        assert_eq!(suppressed["slots"][0]["device_id"], serde_json::Value::Null);
        assert_eq!(suppressed["slots"][0]["name"], serde_json::Value::Null);
        let redacted = project_json(&report, SerialPolicy::Redact).unwrap();
        assert_eq!(redacted["slots"][0]["device_id"], "<redacted>");
        assert_eq!(redacted["slots"][0]["name"], "<redacted>");
        let included = project_json(&report, SerialPolicy::Include).unwrap();
        assert_eq!(included["slots"][0]["device_id"], 0x1122_3344);
        assert_eq!(included["slots"][0]["name"], "G502 X LIGHTSPEED");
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
            assert!(matches!(label, "bolt" | "unifying" | "nano" | "lightspeed"));
        }
    }

    #[test]
    fn a_receiver_that_fails_to_open_is_skipped_not_fatal() {
        let node = NodeInfo {
            id: openlogi_hid::NodeId::from("rec-1".to_owned()),
            vendor_id: 0x046d,
            product_id: 0xc548,
            usage_page: 0xff00,
            usage_id: 0x0002,
            name: "Logi Bolt Receiver".to_string(),
            manufacturer: Some("Logitech".to_string()),
            serial_number: None,
        };
        assert_eq!(
            skip_open_failure::<u32>(&node, Err(BackendError::Disconnected)),
            None,
            "ошибка открытия одного узла пропускается, а не обрывает поиск"
        );
        assert_eq!(skip_open_failure::<u32>(&node, Ok(None)), None);
        assert_eq!(skip_open_failure(&node, Ok(Some(7))), Some(7));
    }

    #[test]
    fn ids_format_as_lowercase_hex() {
        assert_eq!(hex_id(0x046d), "046d");
        assert_eq!(hex_id(0xc547), "c547");
    }

    /// The `receiver pair` command as the CLI parser sees it.
    fn receiver_command() -> clap::Command {
        ReceiverCmd::augment_subcommands(clap::Command::new("receiver"))
    }

    /// `pair` and `unpair` parse with a required family value and
    /// `--dry-run`; both accept `--json` and the address input. The first
    /// argv element is the program name, consumed like `env::args` hands it.
    #[test]
    fn pair_and_unpair_parse_with_family_and_dry_run() {
        let cases = [
            vec![
                "receiver",
                "pair",
                "bolt",
                "--dry-run",
                "--address",
                "aabbccddeeff",
            ],
            vec!["receiver", "pair", "unifying", "--dry-run"],
            vec!["receiver", "pair", "bolt", "--dry-run", "--json"],
            vec!["receiver", "unpair", "bolt", "--dry-run", "--slot", "1"],
            vec!["receiver", "unpair", "unifying", "--dry-run", "--slot", "6"],
            vec![
                "receiver",
                "unpair",
                "bolt",
                "--dry-run",
                "--slot",
                "3",
                "--json",
            ],
        ];
        for args in cases {
            receiver_command()
                .try_get_matches_from(args)
                .expect("the pairing dry-run subcommand must parse");
        }
    }

    /// The family value is required: `pair`/`unpair` without it is a parse
    /// error, not a run-time one.
    #[test]
    fn pair_and_unpair_require_a_family_value() {
        for args in [
            vec!["receiver", "pair", "--dry-run", "--address", "aabbccddeeff"],
            vec!["receiver", "unpair", "--dry-run", "--slot", "2"],
        ] {
            receiver_command()
                .try_get_matches_from(args)
                .expect_err("a family value is required by the parser");
        }
    }

    /// Without `--dry-run` the pairing commands still parse; the refusal
    /// happens at run time, where the dry-run-only contract lives.
    #[test]
    fn pair_and_unpair_parse_without_dry_run_for_the_runtime_refusal() {
        for args in [
            vec!["receiver", "pair", "bolt", "--address", "aabbccddeeff"],
            vec!["receiver", "unpair", "bolt", "--slot", "2"],
        ] {
            receiver_command()
                .try_get_matches_from(args)
                .expect("the subcommand parses; --dry-run is checked at run time");
        }
    }

    /// `pair` refuses without `--dry-run`: the live session belongs to the
    /// agent, and the CLI never touches a device.
    #[test]
    fn pair_refuses_without_dry_run() {
        let args = PairArgs {
            dry_run: false,
            family: FamilyArg::Bolt,
            address: Some("aabbccddeeff".to_string()),
            json: false,
        };
        assert!(pair(&args).is_err());
        let args = UnpairArgs {
            dry_run: false,
            family: FamilyArg::Bolt,
            slot: 2,
            json: false,
        };
        assert!(unpair(&args).is_err());
    }

    /// The Bolt dry run emits the discovery start, the pair, the cancel, and
    /// the discovery stop, in that order, at the Bolt registers the device
    /// layer owns.
    #[test]
    fn bolt_pair_packets_walk_the_bolt_registers() {
        let packets = bolt_pair_packets([0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff], 30);
        assert_eq!(packets.len(), 4);
        let registers: Vec<u8> = packets
            .iter()
            .map(|(_, request)| request.encode().register)
            .collect();
        // The device layer's Bolt discovery register is 0xc0, the pairing
        // register 0xc1; both the open and the close target discovery.
        assert_eq!(registers[0], 0xc0);
        assert_eq!(registers[1], 0xc1);
        assert_eq!(registers[2], 0xc1);
        assert_eq!(registers[3], 0xc0);
    }

    /// The Unifying dry run emits the lock open and close at the Unifying
    /// register only.
    #[test]
    fn unifying_pair_packets_walk_the_unifying_register() {
        let packets = unifying_pair_packets(30);
        assert_eq!(packets.len(), 2);
        for (_, request) in &packets {
            assert_eq!(request.encode().register, 0xb2);
        }
    }

    /// `FamilyArg` maps to the device layer's `ReceiverFamily`.
    #[test]
    fn family_arg_maps_to_device_family() {
        assert_eq!(FamilyArg::Bolt.receiver_family(), ReceiverFamily::Bolt);
        assert_eq!(
            FamilyArg::Unifying.receiver_family(),
            ReceiverFamily::Unifying
        );
    }

    /// `unpair` emits exactly one packet targeting the family's register.
    #[test]
    fn unpair_packets_are_one_packet_at_the_family_register() {
        let bolt = unpair_packets(ReceiverFamily::Bolt, 3);
        assert_eq!(bolt.len(), 1);
        assert_eq!(bolt[0].1.encode().register, 0xc1);
        let unifying = unpair_packets(ReceiverFamily::Unifying, 3);
        assert_eq!(unifying.len(), 1);
        assert_eq!(unifying[0].1.encode().register, 0xb2);
    }

    /// `unpair` refuses a slot outside the registry capacity: the device
    /// layer's `MAX_SLOTS` bounds every slot write.
    #[test]
    fn unpair_refuses_slots_outside_the_registry_capacity() {
        for slot in [0, MAX_SLOTS + 1] {
            let args = UnpairArgs {
                dry_run: true,
                family: FamilyArg::Bolt,
                slot,
                json: false,
            };
            assert!(unpair(&args).is_err());
        }
    }

    /// The packet projection renders the register in hex and the payload as
    /// space-separated lowercase bytes; the JSON document carries the
    /// dry-run marker and the family label.
    #[test]
    fn packet_projection_renders_register_and_payload() {
        let request = ReceiverRequest::BoltUnpair { slot: 3 };
        let packet = PacketJson::new("remove slot", &request);
        assert_eq!(packet.register, "0xc1");
        assert_eq!(packet.width, "long");
        assert_eq!(
            packet.payload,
            "03 03 00 00 00 00 00 00 00 00 00 00 00 00 00 00"
        );
        let document = json!({
            "schema_version": 1,
            "family": family_label(ReceiverFamily::Bolt),
            "dry_run": true,
            "packets": [packet],
        });
        assert_eq!(document["dry_run"], true);
        assert_eq!(document["family"], "bolt");
        assert_eq!(document["packets"][0]["register"], "0xc1");
    }
}
