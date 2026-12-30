//! `openlogi receiver` — a view of receiver pairing: read-only slots,
//! dry-run previews, and — with an explicit `--confirm` — live pairing
//! sessions through the `openlogi-device` pairing layer.
//!
//! `slots` is a live read of the receiver's own `0xB5` registers through
//! [`openlogi_device::list_receiver_slots`]: every slot the receiver
//! answers, paired or empty, with the device name it stores for it.
//! `pair` and `unpair` without `--confirm` are dry-run previews: they
//! print the exact register packets the `openlogi-device` encoders
//! ([`openlogi_device::pairing::requests::ReceiverRequest`]) produce for
//! a pairing flow, and send nothing — no device is opened, no radio
//! state changes. `pair`/`unpair --confirm` drive a real session through
//! [`openlogi_device::pairing::run_pairing`] /
//! [`openlogi_device::pairing::unpair`].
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

use std::{io::Write as _, process::ExitCode};

use anyhow::{Result, bail};
use clap::{Args, Subcommand};
use serde::Serialize;
use serde_json::json;
use tokio::sync::mpsc;
use tokio::task::JoinError;

use openlogi_device::DeviceRoute;
use openlogi_device::pairing::heal as pairing_heal;
use openlogi_device::pairing::unpair as pairing_unpair;
use openlogi_device::pairing::{
    DiscoveredDevice, PairingCommand, PairingError, PairingEvent, PairingReceiver, PasskeyMethod,
    ReceiverSelector, list_pairing_receivers, run_pairing,
};
use openlogi_hid::{
    BackendError, HealReport, NodeInfo, ReceiverBrand, ReceiverDescriptor, ReceiverFamily,
    ReceiverSlot, find_receiver,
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
/// The named failure for a `Pair` the live session can no longer accept
/// (finding cli-F5): the command channel is closed only after the
/// session task ends, so an undelivered Pair is a session error, never
/// a silent loss and never a misleading Timeout.
const SESSION_LOST: &str = "сессия Pairing уже закрыта: команда Pair не доставлена";

#[derive(Debug, Subcommand)]
pub enum ReceiverCmd {
    /// List each connected receiver's pairing slots: the capacity the device
    /// registry records (null where it records none) and every slot the
    /// receiver reports, with its stored name. Read-only; no device is
    /// written and no pairing state changes.
    Slots(SlotsArgs),
    /// Print the packets a Bolt or Unifying pairing flow would write —
    /// discovery, pairing, cancellation — without opening any receiver
    /// (`--dry-run`), or drive a live pairing session (`--confirm`). The
    /// bytes are exactly the `openlogi-device` encoders' output.
    Pair(PairArgs),
    /// Remove one device from a receiver's slot: preview the packet
    /// (`--dry-run`) or free the slot for real (`--confirm`).
    Unpair(UnpairArgs),
    /// Release a stuck receiver slot: preview the confirmed packets
    /// (`--dry-run`), or cancel a stuck phase, free the slot, rescan the
    /// receiver and print the slot snapshot (`--confirm`).
    Heal(HealArgs),
}

impl ReceiverCmd {
    /// The slot listing opens the receiver directly, like `diag` does, so
    /// macOS needs its Input Monitoring decision before the first register
    /// read. The dry runs open nothing, so they need no permission; the live
    /// sessions open a receiver, so they ask it for permission too.
    pub async fn run(self) -> Result<ExitCode> {
        match self {
            Self::Slots(args) => {
                #[cfg(target_os = "macos")]
                super::input_monitoring::request().await?;
                run(args).await?;
                Ok(ExitCode::SUCCESS)
            }
            Self::Pair(args) => {
                if args.confirm {
                    #[cfg(target_os = "macos")]
                    super::input_monitoring::request().await?;
                }
                pair(&args).await
            }
            Self::Unpair(args) => {
                if args.confirm {
                    #[cfg(target_os = "macos")]
                    super::input_monitoring::request().await?;
                }
                unpair(&args).await
            }
            Self::Heal(args) => {
                if args.confirm {
                    #[cfg(target_os = "macos")]
                    super::input_monitoring::request().await?;
                }
                heal(&args).await
            }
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
    /// Mask slot unit ids and stored names with the `<redacted>` marker
    /// instead of hiding them, so a reader can tell "withheld" from
    /// "empty" - the same marker `devices` prints.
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

/// Pairing arguments shared by `pair` and `unpair`: the family value, the
/// output mode (`--dry-run` preview or `--confirm` live session), and
/// `--json` output.
#[derive(Debug, Args)]
pub struct PairArgs {
    /// Preview: print the packets without sending them. Nothing reaches the
    /// device.
    #[arg(long)]
    pub dry_run: bool,
    /// Live: run a real pairing session against the receiver. The receiver's
    /// registers are written; the radio state changes. Exclusive with
    /// `--dry-run`.
    #[arg(long, conflicts_with = "dry_run")]
    pub confirm: bool,
    /// The receiver family to pair.
    #[arg(value_enum)]
    pub family: FamilyArg,
    /// The device's 6-byte BTLE address, 12 hex digits (`aa:bb:...` or
    /// `aabb...`). Required for `bolt`.
    #[arg(long)]
    pub address: Option<String>,
    /// Emit the result as one JSON document on stdout.
    #[arg(long)]
    pub json: bool,
}

/// Unpair arguments: family, slot, and output mode (`--dry-run` preview or
/// `--confirm` live session).
#[derive(Debug, Args)]
pub struct UnpairArgs {
    /// Preview: print the packet without sending it. Nothing reaches the
    /// device.
    #[arg(long)]
    pub dry_run: bool,
    /// Live: remove the device from the receiver's slot for real. The
    /// receiver's registers are written; the slot is freed. Exclusive with
    /// `--dry-run`.
    #[arg(long, conflicts_with = "dry_run")]
    pub confirm: bool,
    /// The receiver family to unpair from.
    #[arg(value_enum)]
    pub family: FamilyArg,
    /// The slot to remove, `1..=MAX_SLOTS`.
    #[arg(long)]
    pub slot: u8,
    /// Emit the result as one JSON document on stdout.
    #[arg(long)]
    pub json: bool,
}

/// Heal arguments: family, slot, and output mode (`--dry-run` preview or
/// `--confirm` live session).
#[derive(Debug, Args)]
pub struct HealArgs {
    /// Preview: print the packets without sending them. Nothing reaches the
    /// device.
    #[arg(long)]
    pub dry_run: bool,
    /// Live: release a stuck phase, free the stuck slot, rescan the receiver
    /// and print the slot snapshot. The receiver's registers are written;
    /// the radio state changes. Exclusive with `--dry-run`.
    #[arg(long, conflicts_with = "dry_run")]
    pub confirm: bool,
    /// The receiver family to heal.
    #[arg(value_enum)]
    pub family: FamilyArg,
    /// The stuck slot to free, `1..=MAX_SLOTS`.
    #[arg(long)]
    pub slot: u8,
    /// Emit the result as one JSON document on stdout.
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

/// Why a discovered receiver node could not contribute a slot table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ProblemKind {
    /// Another process holds the receiver - Logi G HUB (`lghub_agent`) or a
    /// second OpenLogi process - so nothing else can open it or read its
    /// registers.
    Busy,
    /// The receiver was opened and is not held, but the slot registers did
    /// not answer.
    Unreadable,
}

/// One discovered receiver node that could not contribute a slot table:
/// the name and USB ids to identify it, and why the read failed. Each
/// problem rides into the JSON document with its hint, so a consumer that
/// sees `count: 0` still sees what happened.
#[derive(Clone, Debug)]
struct ReceiverProblem {
    name: String,
    product_id: u16,
    kind: ProblemKind,
}

/// The user-visible hint for a held receiver: the usual holder is Logi G HUB.
const HUB_HINT: &str =
    "ресивер занят другим процессом - останови Logi G HUB (lghub) и повтори команду";
/// The generic hint when the cause is not occupancy.
const GENERIC_HINT: &str = "не удалось прочитать слоты ресивера - проверь, \
    что ресивер подключён и распознаётся, и повтори команду";

impl ReceiverProblem {
    /// The text a consumer shows: name the holder for `Busy`, keep it
    /// generic for anything else.
    #[must_use]
    fn hint(&self) -> &'static str {
        match self.kind {
            ProblemKind::Busy => HUB_HINT,
            ProblemKind::Unreadable => GENERIC_HINT,
        }
    }
}

/// The document-wide hint: the distinct hints of every problem, in
/// discovery order, or `None` when every read succeeded.
#[must_use]
fn problems_hint(problems: &[ReceiverProblem]) -> Option<String> {
    let mut seen: Vec<&str> = Vec::new();
    for problem in problems {
        let hint = problem.hint();
        if !seen.contains(&hint) {
            seen.push(hint);
        }
    }
    if seen.is_empty() {
        None
    } else {
        Some(seen.join("; "))
    }
}

/// The `receiver slots` JSON document: the projection of each readable
/// receiver, every skipped node as a `problems` entry with its own hint,
/// and the document-wide `hint` covering the problems (null when none).
fn slots_json(
    receivers: &[ReceiverReport],
    problems: &[ReceiverProblem],
    policy: SerialPolicy,
) -> Result<serde_json::Value> {
    let receivers_json: Vec<serde_json::Value> = receivers
        .iter()
        .map(|report| project_json(report, policy))
        .collect::<Result<Vec<_>>>()?;
    let problems_json: Vec<serde_json::Value> = problems
        .iter()
        .map(|problem| {
            json!({
                "name": problem.name,
                "product_id": hex_id(problem.product_id),
                "kind": match problem.kind {
                    ProblemKind::Busy => "busy",
                    ProblemKind::Unreadable => "unreadable",
                },
                "hint": problem.hint(),
            })
        })
        .collect();
    Ok(json!({
        "schema_version": 1,
        "count": receivers_json.len(),
        // `false` only when the document really carries the private
        // fields (`--include-private`); redaction still hides them.
        "private_suppressed": !matches!(policy, SerialPolicy::Include),
        "receivers": receivers_json,
        "problems": problems_json,
        "hint": problems_hint(problems),
    }))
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
/// failure on one receiver is recorded as a problem (with a diagnostic)
/// instead of aborting discovery for the receivers that do open.
fn skip_open_failure<T>(
    node: &NodeInfo,
    result: Result<Option<T>, BackendError>,
    problems: &mut Vec<ReceiverProblem>,
) -> Option<T> {
    match result {
        Ok(channel) => channel,
        Err(error) => {
            eprintln!(
                "receiver {} ({}) : open failed: {error}",
                node.name,
                hex_id(node.product_id)
            );
            problems.push(ReceiverProblem {
                name: node.name.clone(),
                product_id: node.product_id,
                kind: ProblemKind::Busy,
            });
            None
        }
    }
}

/// Enumerate the host's HID nodes, keep the ones the registry names as
/// receivers, and read each one's slot table. A node that cannot be opened
/// (the receiver is held, e.g. by `lghub_agent`) or whose registers another
/// OpenLogi process still holds is passed over rather than aborting the
/// whole discovery; each skip is recorded as a problem the JSON document
/// reports instead of silently showing `count: 0`.
async fn discover_receivers() -> Result<(Vec<ReceiverReport>, Vec<ReceiverProblem>)> {
    let backend = backend();
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for node in backend.enumerate_hidpp().await? {
        let Some(descriptor) = find_receiver(node.vendor_id, node.product_id) else {
            continue;
        };
        let Some(channel) =
            skip_open_failure(&node, backend.open_hidpp(&node).await, &mut problems)
        else {
            continue;
        };
        let Some(_registers) = lock_receiver_registers(&node.id, RECEIVER_REGISTER_TIMEOUT).await
        else {
            eprintln!(
                "receiver {} is held by another process - skipped",
                node.name
            );
            problems.push(ReceiverProblem {
                name: node.name.clone(),
                product_id: node.product_id,
                kind: ProblemKind::Busy,
            });
            continue;
        };
        match list_receiver_slots(&channel).await {
            Ok(slots) => out.push(ReceiverReport { descriptor, slots }),
            Err(error) => {
                eprintln!(
                    "receiver {} ({}) : slot read failed: {error}",
                    node.name,
                    hex_id(node.product_id)
                );
                problems.push(ReceiverProblem {
                    name: node.name.clone(),
                    product_id: node.product_id,
                    kind: ProblemKind::Unreadable,
                });
            }
        }
    }
    Ok((out, problems))
}

/// Print the receivers, as a table or as JSON with `--json`. The slot
/// unit ids and stored names are private (`devinfo-contract.md` §4): the
/// default masks them, `--include-private` and `--redact-serial` are the
/// explicit choices. Observations that could not be read are reported as
/// problems with a hint, so an empty table never looks like a silent none.
async fn run(args: SlotsArgs) -> Result<()> {
    let (receivers, problems) = discover_receivers().await?;
    let policy = args.serial_policy();

    if args.json {
        let mut stdout = std::io::stdout().lock();
        serde_json::to_writer_pretty(&mut stdout, &slots_json(&receivers, &problems, policy)?)?;
        writeln!(stdout)?;
    } else {
        for problem in &problems {
            eprintln!(
                "{} ({}): {}",
                problem.name,
                hex_id(problem.product_id),
                problem.hint()
            );
        }
        if receivers.is_empty() {
            if problems.is_empty() {
                println!("No Logitech receiver found.");
            }
        } else {
            for receiver in &receivers {
                print_receiver(receiver, policy);
            }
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

/// The confirmed `receiver heal` packets in write order: the cancel of a
/// stuck phase, then the slot removal. The rescan (`--confirm`) is a read
/// and prints no packet.
#[must_use]
fn heal_packets(family: ReceiverFamily, slot: u8) -> Vec<(&'static str, ReceiverRequest)> {
    let (cancel, unpair) = match family {
        ReceiverFamily::Bolt => (ReceiverRequest::BoltCancel, ReceiverRequest::BoltUnpair { slot }),
        ReceiverFamily::Unifying => (
            ReceiverRequest::UnifyingLockClose,
            ReceiverRequest::UnifyingUnpair { slot },
        ),
    };
    vec![("снять блокировку", cancel), ("освободить слот", unpair)]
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

/// The JSON document a live `pair`/`unpair` session ends with: `paired`
/// and the slot on success, a named `error` on failure. `action` says which
/// command produced it, so one consumer reads both sessions.
#[derive(Debug, Serialize)]
struct LiveResultJson {
    /// `pair` or `unpair`.
    action: &'static str,
    /// `true` when a device was paired into `slot`.
    paired: bool,
    /// The slot the device landed in, `null` when nothing paired.
    slot: Option<u8>,
    /// The failure message, `null` on success.
    error: Option<String>,
}

/// Prints one live result as JSON and returns the exit status: a failure is
/// a nonzero status with a named error, never a silent success.
fn print_live_result(result: &LiveResultJson) -> ExitCode {
    match serde_json::to_string_pretty(result) {
        Ok(document) => println!("{document}"),
        Err(error) => eprintln!("не удалось напечатать результат: {error}"),
    }
    if result.error.is_some() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// The friendly failure message for a pairing error. A receiver held by
/// another process (Logi G HUB / lghub, a second agent) surfaces as a
/// register or transport failure — name the holder instead of a raw string.
#[must_use]
fn pairing_error_message(error: &PairingError) -> String {
    match error {
        PairingError::Hid(_) | PairingError::Register(_) => format!(
            "ресивер занят или заблокирован: {error}; \
             освободи его от Logi G HUB (lghub) и других держателей и повтори"
        ),
        PairingError::ReceiverNotFound => {
            "ресивер не найден: проверь, что поддерживаемый ресивер подключён и распознаётся"
                .to_string()
        }
        PairingError::Timeout => "ресивер не ответил за отведённое время сессии".to_string(),
        other => other.to_string(),
    }
}

/// Prints one live failure: a named error, JSON or text, nonzero status.
fn live_failure_message(json: bool, action: &'static str, message: &str) -> ExitCode {
    if json {
        print_live_result(&LiveResultJson {
            action,
            paired: false,
            slot: None,
            error: Some(message.to_string()),
        })
    } else {
        eprintln!("{message}");
        ExitCode::FAILURE
    }
}

fn live_failure(json: bool, action: &'static str, error: &PairingError) -> ExitCode {
    live_failure_message(json, action, &pairing_error_message(error))
}

/// What a finished pairing session task means (w7-2): the failure to
/// report. A `JoinError` — a task that panicked or was cancelled — is a
/// named session failure, never the silent `Timeout` a swallowed join
/// error used to become.
#[derive(Debug)]
enum SessionEnd {
    /// The session task ended with a `PairingError`.
    Pairing(PairingError),
    /// The session task panicked or was cancelled; the failure names the
    /// crash.
    Crash(String),
    /// Nothing failed; the caller reports the `Timeout` fallback.
    Clean,
}

/// Resolve a finished session task into [`SessionEnd`] (w7-2). The
/// task's own `PairingError` is reported as-is; a task that panicked or
/// was cancelled becomes a named [`SessionEnd::Crash`], never the
/// silent `Timeout` a dropped `JoinError` used to become.
#[must_use]
fn resolve_session_end(
    joined: std::result::Result<std::result::Result<(), PairingError>, JoinError>,
    event_failure: Option<PairingError>,
) -> SessionEnd {
    match joined {
        Ok(Ok(())) => match event_failure {
            Some(error) => SessionEnd::Pairing(error),
            None => SessionEnd::Clean,
        },
        Ok(Err(error)) => SessionEnd::Pairing(error),
        Err(join_error) => SessionEnd::Crash(join_error_message(&join_error)),
    }
}

/// The named failure for a session task that ended without a result
/// (finding w7-2): the task panicked or was cancelled - a crash, never
/// the silent `Timeout` a dropped `JoinError` used to become.
#[must_use]
fn join_error_message(join_error: &JoinError) -> String {
    if join_error.is_panic() {
        format!("сессия Pairing прервана паникой: {join_error}")
    } else {
        format!("сессия Pairing прервана: {join_error}")
    }
}

/// The receiver a live session runs against: connected, matching `family`,
/// with a readable unique ID. `None` means the register phase is held.
async fn find_pairing_receiver(
    family: ReceiverFamily,
) -> std::result::Result<PairingReceiver, PairingError> {
    let receivers = list_pairing_receivers(&*backend()).await?;
    receivers
        .into_iter()
        .find(|receiver| receiver.family == family)
        .ok_or(PairingError::ReceiverNotFound)
}

/// A parse error, not a run-time one: 12 ASCII hex digits, optionally
/// colon- or space-separated. Anything else — wrong length, non-ASCII
/// characters, non-hex digits — is a named error, never a panic: the
/// parsing below indexes bytes, which panics inside multibyte
/// characters unless the input is checked first.
fn bolt_address(text: &str) -> Result<[u8; 6]> {
    let clean: String = text.chars().filter(|c| !matches!(c, ':' | ' ')).collect();
    if clean.len() != 12 {
        bail!("--address должен быть 12 hex-символов, получено: {text:?}");
    }
    if !clean.is_ascii() || !clean.bytes().all(|b| b.is_ascii_hexdigit()) {
        bail!("--address не является корректным hex: {text:?}");
    }
    let mut bytes = [0u8; 6];
    for (index, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&clean[index * 2..index * 2 + 2], 16)
            .map_err(|_| anyhow::anyhow!("--address не является корректным hex: {text:?}"))?;
    }
    Ok(bytes)
}

/// Prints a Bolt discovery event: the device name and its 6-byte address.
fn report_bolt_progress(device: &DiscoveredDevice) {
    println!(
        "найдено устройство {:?} ({})",
        device.name,
        device
            .address
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<Vec<_>>()
            .join(":")
    );
}

/// Delivers one discovered device into a live session as a `Pair`
/// command. A closed channel means the session task already ended:
/// the Pair is then returned as a named failure for the user, never
/// dropped silently and never reported as a Timeout (finding
/// cli-F5, `docs/reports/bugs-summary.md`).
fn send_pair(
    device: DiscoveredDevice,
    command_tx: &mpsc::UnboundedSender<PairingCommand>,
) -> std::result::Result<(), &'static str> {
    match command_tx.send(PairingCommand::Pair(device)) {
        Ok(()) => Ok(()),
        Err(_) => Err(SESSION_LOST),
    }
}

/// A live pairing session: drives the `openlogi-device` flow, forwards the
/// user's Bolt device pick, and reports the slot or a named failure.
async fn live_pair(args: &PairArgs) -> Result<ExitCode> {
    let family = args.family.receiver_family();
    let address = match family {
        ReceiverFamily::Bolt => {
            let Some(text) = args.address.as_deref() else {
                bail!("bolt pairing needs --address with 12 hex digits");
            };
            bolt_address(text)?
        }
        ReceiverFamily::Unifying => [0u8; 6],
    };
    let receiver = match find_pairing_receiver(family).await {
        Ok(receiver) => receiver,
        Err(error) => return Ok(live_failure(args.json, "pair", &error)),
    };
    let Some(uid) = receiver.uid.as_deref() else {
        // The uid read failed: the register phase is held elsewhere.
        let error = PairingError::Register(
            "ресивер: не удаётся прочитать ID — регистры держит другой процесс".to_string(),
        );
        return Ok(live_failure(args.json, "pair", &error));
    };
    let selector = ReceiverSelector::ReceiverUid {
        product_id: receiver.product_id,
        uid: uid.to_string(),
    };

    let (command_tx, command_rx) = mpsc::unbounded_channel();
    let (event_tx, mut event_rx) = mpsc::unbounded_channel();
    let handle =
        tokio::spawn(async move { run_pairing(&*backend(), selector, command_rx, event_tx).await });

    let mut slot = None;
    let mut failure = None;
    // The session drops the event sender when it ends, so the channel
    // closing terminates the loop.
    while let Some(event) = event_rx.recv().await {
        match event {
            PairingEvent::Searching => {
                if !args.json {
                    println!("открываю окно поиска Pairing...");
                }
            }
            PairingEvent::DeviceFound(device) => {
                if !args.json && (family == ReceiverFamily::Unifying || device.address == address) {
                    report_bolt_progress(&device);
                }
                if family == ReceiverFamily::Bolt && device.address == address {
                    // An undelivered Pair is a named session failure,
                    // never a silent loss and never a Timeout (finding
                    // cli-F5): the channel closes with the session task.
                    if let Err(message) = send_pair(device, &command_tx) {
                        return Ok(live_failure_message(args.json, "pair", message));
                    }
                }
            }
            PairingEvent::Passkey(method) => {
                if !args.json {
                    match &method {
                        PasskeyMethod::Keyboard(digits) => {
                            println!("введи код {digits} на клавиатуре устройства");
                        }
                        PasskeyMethod::Pointer { passkey, .. } => {
                            println!("код устройства: {passkey} — выполни клики");
                        }
                    }
                }
            }
            PairingEvent::Paired { slot: paired_slot } => slot = Some(paired_slot),
            PairingEvent::Failed(error) => failure = Some(error),
        }
    }
    // The event channel closes when the session ends; resolve its result.
    // A task that panicked or was cancelled is a named session failure,
    // never a silent Timeout (w7-2).
    let end = resolve_session_end(handle.await, failure);
    if let Some(slot) = slot {
        let exit_code = if args.json {
            print_live_result(&LiveResultJson {
                action: "pair",
                paired: true,
                slot: Some(slot),
                error: None,
            })
        } else {
            println!("устройство сопряжено, слот {slot}");
            ExitCode::SUCCESS
        };
        Ok(exit_code)
    } else {
        let message = match end {
            SessionEnd::Pairing(error) => pairing_error_message(&error),
            SessionEnd::Crash(cause) => cause,
            SessionEnd::Clean => pairing_error_message(&PairingError::Timeout),
        };
        Ok(live_failure_message(args.json, "pair", &message))
    }
}

/// A live unpair session: frees one slot of a connected receiver.
async fn live_unpair(args: &UnpairArgs) -> Result<ExitCode> {
    if args.slot == 0 || args.slot > MAX_SLOTS {
        bail!("--slot должен быть между 1 и {MAX_SLOTS}");
    }
    let family = args.family.receiver_family();
    let receiver = match find_pairing_receiver(family).await {
        Ok(receiver) => receiver,
        Err(error) => return Ok(live_failure(args.json, "unpair", &error)),
    };
    let Some(uid) = receiver.uid.clone() else {
        let error = PairingError::Register(
            "ресивер: не удаётся прочитать ID — регистры держит другой процесс".to_string(),
        );
        return Ok(live_failure(args.json, "unpair", &error));
    };
    let route = match family {
        ReceiverFamily::Bolt => DeviceRoute::Bolt {
            receiver_uid: uid,
            slot: args.slot,
        },
        ReceiverFamily::Unifying => DeviceRoute::Unifying {
            receiver_uid: uid,
            slot: args.slot,
        },
    };
    match pairing_unpair(&*backend(), &route).await {
        Ok(()) => {
            let exit_code = if args.json {
                print_live_result(&LiveResultJson {
                    action: "unpair",
                    paired: false,
                    slot: Some(args.slot),
                    error: None,
                })
            } else {
                println!("слот {} освобождён", args.slot);
                ExitCode::SUCCESS
            };
            Ok(exit_code)
        }
        Err(error) => Ok(live_failure(args.json, "unpair", &error)),
    }
}

/// `receiver pair`: a dry-run preview (`--dry-run`) or a live session
/// (`--confirm`); without a named mode the command refuses with a nonzero
/// status.
async fn pair(args: &PairArgs) -> Result<ExitCode> {
    if !args.dry_run && !args.confirm {
        bail!(
            "`receiver pair` пишет в ресивер: передай --dry-run (предпросмотр) \
             или --confirm (живая сессия)"
        );
    }
    if args.confirm {
        return live_pair(args).await;
    }
    let family = args.family.receiver_family();
    let address = match family {
        ReceiverFamily::Bolt => {
            let Some(text) = args.address.as_deref() else {
                bail!("bolt pairing needs --address with 12 hex digits");
            };
            bolt_address(text)?
        }
        ReceiverFamily::Unifying => [0u8; 6],
    };
    let packets = match family {
        ReceiverFamily::Bolt => bolt_pair_packets(address, DEFAULT_WINDOW_SECONDS),
        ReceiverFamily::Unifying => unifying_pair_packets(DEFAULT_WINDOW_SECONDS),
    };
    print_packets("pair", family, &packets, args.json)?;
    Ok(ExitCode::SUCCESS)
}

/// `receiver unpair`: a dry-run preview (`--dry-run`) or a live session
/// (`--confirm`); without a named mode the command refuses with a nonzero
/// status.
async fn unpair(args: &UnpairArgs) -> Result<ExitCode> {
    if !args.dry_run && !args.confirm {
        bail!(
            "`receiver unpair` пишет в ресивер: передай --dry-run (предпросмотр) \
             или --confirm (живая сессия)"
        );
    }
    if args.confirm {
        return live_unpair(args).await;
    }
    let family = args.family.receiver_family();
    if args.slot == 0 || args.slot > MAX_SLOTS {
        bail!("--slot должен быть между 1 и {MAX_SLOTS}");
    }
    let packets = unpair_packets(family, args.slot);
    print_packets("unpair", family, &packets, args.json)?;
    Ok(ExitCode::SUCCESS)
}

/// `receiver heal`: a dry-run preview (`--dry-run`) or a live heal
/// (`--confirm`); without a named mode the command refuses with a nonzero
/// status. The dry run prints only the confirmed packets the live `heal`
/// writes; the rescan (`--confirm` only) is a read and prints nothing.
async fn heal(args: &HealArgs) -> Result<ExitCode> {
    if !args.dry_run && !args.confirm {
        bail!(
            "`receiver heal` пишет в ресивер: передай --dry-run (предпросмотр) \
             или --confirm (живая сессия)"
        );
    }
    if args.confirm {
        return live_heal(args).await;
    }
    if args.slot == 0 || args.slot > MAX_SLOTS {
        bail!("--slot должен быть между 1 и {MAX_SLOTS}");
    }
    let family = args.family.receiver_family();
    let packets = heal_packets(family, args.slot);
    print_packets("heal", family, &packets, args.json)?;
    Ok(ExitCode::SUCCESS)
}

/// `receiver heal --confirm`: release a stuck phase, free the stuck slot,
/// rescan the receiver and print the slot snapshot. The snapshot's unit ids
/// and names stay masked, like `receiver slots`.
async fn live_heal(args: &HealArgs) -> Result<ExitCode> {
    if args.slot == 0 || args.slot > MAX_SLOTS {
        bail!("--slot должен быть между 1 и {MAX_SLOTS}");
    }
    let family = args.family.receiver_family();
    let receiver = match find_pairing_receiver(family).await {
        Ok(receiver) => receiver,
        Err(error) => return Ok(live_failure(args.json, "heal", &error)),
    };
    let Some(uid) = receiver.uid.clone() else {
        let error = PairingError::Register(
            "ресивер: не удаётся прочитать ID - регистры держит другой процесс".to_string(),
        );
        return Ok(live_failure(args.json, "heal", &error));
    };
    let route = match family {
        ReceiverFamily::Bolt => DeviceRoute::Bolt {
            receiver_uid: uid,
            slot: args.slot,
        },
        ReceiverFamily::Unifying => DeviceRoute::Unifying {
            receiver_uid: uid,
            slot: args.slot,
        },
    };
    match pairing_heal(&*backend(), &route).await {
        Ok(report) => {
            let exit_code = if args.json {
                print_heal_result(&report, family)
            } else {
                println!("слот {} освобождён", report.slot);
                for slot in &report.slots {
                    println!(
                        "  {}: {}",
                        slot.index,
                        slot_detail(slot, SerialPolicy::Suppress)
                    );
                }
                ExitCode::SUCCESS
            };
            Ok(exit_code)
        }
        Err(error) => Ok(live_failure(args.json, "heal", &error)),
    }
}

/// The `receiver heal --json` document: the healed slot, its family, the
/// rescan with masked slot fields, and the failure message (`null` on
/// success). Field masking follows `receiver slots`.
#[derive(Debug, Serialize)]
struct HealJson {
    /// `heal`.
    action: &'static str,
    /// The receiver family the heal addressed, lowercase.
    family: &'static str,
    /// The slot the heal freed.
    slot: u8,
    /// Every receiver slot after the heal, unit ids and names masked.
    slots: Vec<serde_json::Value>,
    /// The failure message, `null` on success.
    error: Option<String>,
}

/// Prints one heal result as JSON and returns the exit status: a failure is
/// a nonzero status with a named error, never a silent success.
fn print_heal_result(report: &HealReport, family: ReceiverFamily) -> ExitCode {
    let document = HealJson {
        action: "heal",
        family: family_label(family),
        slot: report.slot,
        slots: report
            .slots
            .iter()
            .map(|slot| {
                let value = match serde_json::to_value(SlotJson::from(slot)) {
                    Ok(value) => value,
                    Err(error) => {
                        eprintln!("не удалось напечатать слот: {error}");
                        return serde_json::Value::Null;
                    }
                };
                project_private_fields(
                    value,
                    &SLOT_PRIVATE_FIELDS,
                    SerialPolicy::Suppress,
                )
            })
            .collect(),
        error: None,
    };
    match serde_json::to_string_pretty(&document) {
        Ok(rendered) => println!("{rendered}"),
        Err(error) => {
            eprintln!("не удалось напечатать результат хила: {error}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use clap::Subcommand;
    use tokio::task::JoinHandle;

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
        let mut problems = Vec::new();
        assert_eq!(
            skip_open_failure::<u32>(&node, Err(BackendError::Disconnected), &mut problems),
            None,
            "ошибка открытия одного узла пропускается, а не обрывает поиск"
        );
        assert_eq!(problems.len(), 1, "открытый сбой записан как проблема");
        assert_eq!(problems[0].name, "Logi Bolt Receiver");
        assert_eq!(problems[0].product_id, 0xc548);
        assert_eq!(problems[0].kind, ProblemKind::Busy);
        assert!(problems[0].hint().contains("Logi G HUB"));
        assert_eq!(
            skip_open_failure::<u32>(&node, Ok(None), &mut problems),
            None
        );
        assert_eq!(
            skip_open_failure(&node, Ok(Some(7)), &mut problems),
            Some(7)
        );
    }

    /// The document-wide hint: empty for no problems, each distinct kind's
    /// text once, and the busy hint names Logi G HUB.
    #[test]
    fn problems_hint_formats_busy_and_generic_messages() {
        let busy = ReceiverProblem {
            name: "Logi Bolt Receiver".to_string(),
            product_id: 0xc548,
            kind: ProblemKind::Busy,
        };
        let unreadable = ReceiverProblem {
            name: "Unifying Receiver".to_string(),
            product_id: 0xc532,
            kind: ProblemKind::Unreadable,
        };
        assert_eq!(problems_hint(&[]), None, "нет проблем - нет подсказки");
        let busy_only = problems_hint(&[busy.clone(), busy.clone()]).expect("подсказка есть");
        assert!(busy_only.contains("Logi G HUB"), "{busy_only}");
        assert_eq!(busy_only.matches("ресивер занят").count(), 1, "{busy_only}");
        let both = problems_hint(&[busy, unreadable]).expect("подсказка есть");
        assert!(both.contains("Logi G HUB"), "{both}");
        assert!(both.contains("подключён"), "{both}");
    }

    /// The JSON document carries `count`, the `problems` array with a
    /// per-entry hint, and the document-wide `hint`; a receiver held by
    /// `lghub`-class holders yields `kind: "busy"` plus the G HUB
    /// suggestion, never a bare `count: 0`.
    #[test]
    fn slots_json_reports_problems_and_hints() {
        let descriptor = find_receiver(0x046d, 0xc548).expect("C548 is in the registry");
        let report = ReceiverReport {
            descriptor,
            slots: vec![ReceiverSlot {
                index: 1,
                paired: false,
                device_id: None,
                name: None,
            }],
        };
        let problems = vec![ReceiverProblem {
            name: "Logi Bolt Receiver".to_string(),
            product_id: 0xc548,
            kind: ProblemKind::Busy,
        }];
        let document = slots_json(&[], &problems, SerialPolicy::Suppress).unwrap();
        assert_eq!(document["count"], 0);
        assert_eq!(document["problems"].as_array().unwrap().len(), 1);
        assert_eq!(document["problems"][0]["kind"], "busy");
        assert!(
            document["problems"][0]["hint"]
                .as_str()
                .unwrap()
                .contains("Logi G HUB")
        );
        assert!(document["hint"].as_str().unwrap().contains("Logi G HUB"));
        // The readable-receiver path keeps its worked document: one
        // receiver, an empty problems list, and no document hint.
        let ok = slots_json(&[report], &[], SerialPolicy::Suppress).unwrap();
        assert_eq!(ok["count"], 1);
        assert_eq!(ok["problems"], serde_json::Value::Array(vec![]));
        assert_eq!(ok["hint"], serde_json::Value::Null);
        assert_eq!(ok["private_suppressed"], true);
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

    /// `pair` and `unpair` without a named mode refuse at run time: the exit
    /// status names the two legal modes and never touches a device.
    #[tokio::test]
    async fn pair_and_unpair_refuse_without_confirm_or_dry_run() {
        let args = PairArgs {
            dry_run: false,
            confirm: false,
            family: FamilyArg::Bolt,
            address: Some("aabbccddeeff".to_string()),
            json: false,
        };
        let error = pair(&args).await.unwrap_err();
        assert!(error.to_string().contains("--confirm"));
        assert!(error.to_string().contains("--dry-run"));
        let args = UnpairArgs {
            dry_run: false,
            confirm: false,
            family: FamilyArg::Bolt,
            slot: 2,
            json: false,
        };
        let error = unpair(&args).await.unwrap_err();
        assert!(error.to_string().contains("--confirm"));
    }

    /// `--confirm` and `--dry-run` parse; the pairing subcommands require a
    /// family value and the slot for `unpair`.
    #[test]
    fn pair_and_unpair_parse_with_confirm() {
        for args in [
            vec!["receiver", "pair", "unifying", "--confirm", "--json"],
            vec!["receiver", "unpair", "bolt", "--confirm", "--slot", "3"],
        ] {
            receiver_command()
                .try_get_matches_from(args)
                .expect("--confirm parses for both subcommands");
        }
        receiver_command()
            .try_get_matches_from(["receiver", "pair", "bolt", "--confirm", "--address"])
            .unwrap_err();
        // Same for `--confirm` + `--dry-run`: clap refuses the conflict.
        receiver_command()
            .try_get_matches_from(["receiver", "pair", "bolt", "--confirm", "--dry-run"])
            .unwrap_err();
    }

    /// `bolt_address` accepts the documented shapes and rejects anything
    /// else with a named error — never a panic: the byte-indexed parse
    /// must be gated on ASCII hex before any slice is taken (wave46 F-2).
    #[test]
    fn bolt_address_parses_the_documented_shapes() {
        assert_eq!(
            bolt_address("aabbccddeeff").expect("bare hex parses"),
            [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]
        );
        assert_eq!(
            bolt_address("AA:BB:CC:DD:EE:FF").expect("colon-separated parses"),
            [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]
        );
        assert_eq!(
            bolt_address("aa:bb:cc:dd:ee:ff").expect("lowercase colon-separated parses"),
            [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]
        );
        assert_eq!(
            bolt_address("aa bb cc dd ee ff").expect("space-separated parses"),
            [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]
        );
        let too_long = bolt_address("aabbccddeeff00").expect_err("14 digits are too long");
        assert!(
            too_long.to_string().contains("12"),
            "the error names the length rule: {too_long}"
        );
    }

    /// Wrong lengths, non-ASCII look-alikes, and mixed encodings are all
    /// named errors; a multi-byte input that reaches the slice would
    /// panic instead (the wave46 F-2 reproduction).
    #[test]
    fn bolt_address_rejects_wrong_length_and_non_ascii_instead_of_panicking() {
        // The F-2 reproduction: 12 BYTES of mixed ASCII + Cyrillic
        // ('a' + 5×'у' + 'b'); the byte-indexed slice boundary lands
        // inside a character, so the old code panicked here.
        let mixed: String = [
            'a', '\u{443}', '\u{443}', '\u{443}', '\u{443}', '\u{443}', 'b',
        ]
        .into_iter()
        .collect();
        assert_eq!(
            mixed.len(),
            12,
            "the reproduction is exactly 12 UTF-8 bytes"
        );
        assert!(
            bolt_address(&mixed).is_err(),
            "mixed ASCII+Cyrillic must be an error"
        );
        // 12 Cyrillic homoglyph-looking characters: not hex.
        let cyrillic = "а\u{435}іоаеіоае";
        assert!(
            bolt_address(cyrillic).is_err(),
            "Cyrillic text must be an error"
        );
        // Wrong lengths.
        assert!(
            bolt_address("aabbccddeef").is_err(),
            "11 digits must be an error"
        );
        assert!(
            bolt_address("aabbccddeeff0").is_err(),
            "13 digits must be an error"
        );
        assert!(bolt_address("").is_err(), "empty input must be an error");
        // Non-hex ASCII.
        assert!(
            bolt_address("aabbccddeeffg").is_err(),
            "'g' is not a hex digit"
        );
    }

    /// The error text names the offending value for both failure classes.
    #[test]
    fn bolt_address_errors_are_named_not_silent() {
        let short = bolt_address("aabbcc").expect_err("short input is an error");
        assert!(
            short.to_string().contains("aabbcc"),
            "the error quotes the input: {short}"
        );
        let mixed = bolt_address("аа:аа:аа:аа").expect_err("Cyrillic is an error");
        assert!(
            mixed.to_string().contains("аа"),
            "the error quotes the input: {mixed}"
        );
    }

    /// The exit status is nonzero when the receiver is held by another
    /// process (lghub, a second agent) and named in the failure message; the
    /// JSON document carries the same error.
    #[test]
    fn busy_receiver_failure_message_is_named_not_raw() {
        let error = PairingError::Register(
            "the receiver's registers are held by another OpenLogi process".to_string(),
        );
        let message = pairing_error_message(&error);
        assert!(message.contains("ресивер занят"), "{message}");
        assert!(message.contains("lghub"), "{message}");
        let result = LiveResultJson {
            action: "pair",
            paired: false,
            slot: None,
            error: Some(message),
        };
        assert!(result.error.is_some());
        assert!(!result.paired);
        assert_eq!(result.slot, None);
        // A receiver failure is never a silent success.
        assert_ne!(print_live_result(&result), ExitCode::SUCCESS);
    }

    /// The live-result JSON shape: a successful session reports `paired` with
    /// its slot; a failure names the error and no slot.
    #[test]
    fn live_result_json_shape() {
        let success = serde_json::to_value(LiveResultJson {
            action: "unpair",
            paired: true,
            slot: Some(3),
            error: None,
        })
        .expect("live result serializes");
        assert_eq!(success["action"], "unpair");
        assert_eq!(success["paired"], true);
        assert_eq!(success["slot"], 3);
        assert_eq!(success["error"], serde_json::Value::Null);

        let failure = serde_json::to_value(LiveResultJson {
            action: "pair",
            paired: false,
            slot: None,
            error: Some("ресивер занят".to_string()),
        })
        .expect("live result serializes");
        assert_eq!(failure["paired"], false);
        assert_eq!(failure["slot"], serde_json::Value::Null);
        assert_eq!(failure["error"], "ресивер занят");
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
    #[tokio::test]
    async fn unpair_refuses_slots_outside_the_registry_capacity() {
        for slot in [0, MAX_SLOTS + 1] {
            let args = UnpairArgs {
                dry_run: true,
                confirm: false,
                family: FamilyArg::Bolt,
                slot,
                json: false,
            };
            unpair(&args).await.unwrap_err();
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

    /// w7-1: the `--redact-serial` help must name the marker the code
    /// actually prints. The masking contract is `<redacted>`
    /// (`devinfo-contract.md` §4, `devices.rs` `REDACTED`), so the help
    /// must quote the same token instead of a different one.
    #[test]
    fn the_redact_serial_help_names_the_actual_marker() {
        let mut command = slots_command();
        let help = command
            .find_subcommand_mut("slots")
            .expect("slots subcommand")
            .render_help()
            .to_string();
        assert!(
            help.contains(REDACTED),
            "the help must name the printed marker {REDACTED:?}: {help}"
        );
    }

    /// w7-2: a session task that panics is a named session crash, never
    /// the silent `Timeout` the old branch produced.
    #[tokio::test]
    async fn a_panicking_session_task_is_a_named_crash_not_a_timeout() {
        let handle: JoinHandle<std::result::Result<(), PairingError>> =
            tokio::spawn(async { panic!("сессия тесте") });
        let end = resolve_session_end(handle.await, None);
        assert!(
            matches!(end, SessionEnd::Crash(ref cause) if cause.contains("panicked")),
            "паника сессии обязана быть названа крахом: {end:?}"
        );
    }

    /// w7-2: a cancelled session task is likewise a named crash.
    #[tokio::test]
    async fn a_cancelled_session_task_is_a_named_crash_not_a_timeout() {
        let handle: JoinHandle<std::result::Result<(), PairingError>> =
            tokio::spawn(std::future::pending());
        handle.abort();
        let end = resolve_session_end(handle.await, None);
        assert!(
            matches!(end, SessionEnd::Crash(_)),
            "отмена сессии обязана быть названа крахом: {end:?}"
        );
    }

    /// w7-2: a task error and an event failure are reported verbatim; a
    /// task that ends cleanly with neither keeps the `Timeout` fallback.
    #[test]
    fn session_errors_keep_their_names_and_a_clean_end_stays_a_timeout() {
        let end = resolve_session_end(Ok(Err(PairingError::ReceiverFull)), None);
        assert!(matches!(end, SessionEnd::Pairing(PairingError::ReceiverFull)));
        let end = resolve_session_end(Ok(Ok(())), Some(PairingError::Timeout));
        assert!(matches!(end, SessionEnd::Pairing(PairingError::Timeout)));
        let end = resolve_session_end(Ok(Ok(())), None);
        assert!(matches!(end, SessionEnd::Clean));
        let msg = pairing_error_message(&PairingError::Timeout);
        assert_eq!(msg, "ресивер не ответил за отведённое время сессии");
    }

    /// finding cli-F5 (`docs/reports/bugs-summary.md`): a `Pair` the
    /// session can no longer accept fails loudly with a named message -
    /// never a silent loss, never a Timeout.
    #[tokio::test]
    async fn a_lost_pair_fails_loudly_instead_of_vanishing() {
        // The session ends: the command channel closes.
        let (command_tx, command_rx) = mpsc::unbounded_channel();
        drop(command_rx);
        let device = DiscoveredDevice {
            address: [0xaa; 6],
            authentication: 0,
            kind: openlogi_device::pairing::BoltDeviceKind::Unknown,
            name: "Test".to_string(),
        };
        assert_eq!(
            send_pair(device, &command_tx).expect_err("закрытый сессия - ошибка"),
            SESSION_LOST
        );
        // The failure is named and nonzero, not a silent Timeout.
        assert_eq!(
            live_failure_message(false, "pair", SESSION_LOST),
            ExitCode::FAILURE
        );
        // An open session still receives the Pair.
        let (command_tx, mut command_rx) = mpsc::unbounded_channel();
        let device = DiscoveredDevice {
            address: [0xbb; 6],
            authentication: 0,
            kind: openlogi_device::pairing::BoltDeviceKind::Unknown,
            name: "Test".to_string(),
        };
        send_pair(device, &command_tx).expect("открытая сессия принимает Pair");
        assert!(matches!(
            command_rx.recv().await,
            Some(PairingCommand::Pair(delivered)) if delivered.address == [0xbb; 6]
        ));
    }

    /// `receiver heal` разбирает ту же форму, что `pair`/`unpair`:
    /// обязательный `family`, `--dry-run`/`--confirm` (взаимно
    /// исключающие), `--slot`, `--json`.
    #[test]
    fn heal_parses_family_slot_and_exclusive_modes() {
        for args in [
            vec!["receiver", "heal", "bolt", "--dry-run", "--slot", "2"],
            vec!["receiver", "heal", "bolt", "--dry-run", "--slot", "3", "--json"],
            vec!["receiver", "heal", "unifying", "--confirm", "--slot", "3"],
            vec!["receiver", "heal", "unifying", "--confirm", "--slot", "6", "--json"],
        ] {
            receiver_command()
                .try_get_matches_from(args)
                .expect("heal-подкоманда обязана разбираться");
        }
        // Валидация `--slot` и `--json` отменяют режим, поэтому `--dry-run`
        // и `--confirm` не могут сосуществовать.
        let err = receiver_command()
            .try_get_matches_from(["receiver", "heal", "bolt", "--dry-run", "--confirm", "--slot", "2"])
            .expect_err("режимы исключают друг друга");
        assert!(err.to_string().contains("cannot be used with"), "{err}");
    }

    /// `heal` отказывается без режима - так же, как `pair`/`unpair`: без
    /// `--dry-run` и `--confirm` в ресивер ничего не уходит.
    #[tokio::test]
    async fn heal_refuses_without_a_named_mode() {
        let args = HealArgs {
            dry_run: false,
            confirm: false,
            family: FamilyArg::Bolt,
            slot: 2,
            json: false,
        };
        let error = heal(&args).await.unwrap_err();
        assert!(error.to_string().contains("--confirm"), "{error}");
        assert!(error.to_string().contains("--dry-run"), "{error}");
    }

    /// Диапазон слота тот же, что у `unpair`: `heal` не пишет в
    /// невидимый слот.
    #[tokio::test]
    async fn heal_refuses_slots_outside_the_registry_capacity() {
        for slot in [0, MAX_SLOTS + 1] {
            let args = HealArgs {
                dry_run: true,
                confirm: false,
                family: FamilyArg::Bolt,
                slot,
                json: false,
            };
            heal(&args).await.unwrap_err();
        }
    }

    /// `heal_packets` даёт ровно две подтверждаемые команды в порядке
    /// записи: отмена застрявшей фазы и удаление слота, адресованного
    /// регистру семьи ресивера.
    #[test]
    fn heal_packets_walk_the_confirmed_registers_in_order() {
        let bolt = heal_packets(ReceiverFamily::Bolt, 2);
        assert_eq!(bolt.len(), 2);
        assert!(matches!(bolt[0].1, ReceiverRequest::BoltCancel));
        assert!(matches!(bolt[1].1, ReceiverRequest::BoltUnpair { slot: 2 }));
        for (_, request) in &bolt {
            assert_eq!(request.encode().register, 0xc1, "Bolt-регистр");
        }
        let unifying = heal_packets(ReceiverFamily::Unifying, 2);
        assert_eq!(unifying.len(), 2);
        assert!(matches!(unifying[0].1, ReceiverRequest::UnifyingLockClose));
        assert!(matches!(unifying[1].1, ReceiverRequest::UnifyingUnpair { slot: 2 }));
        for (_, request) in &unifying {
            assert_eq!(request.encode().register, 0xb2, "Unifying-регистр");
        }
    }
}
