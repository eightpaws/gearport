//! `gearport devices` — a read-only inspector of Logitech hardware.
//!
//! Projects the agent's (or the host's own) inventory into one flat row per
//! device: receiver, paired device, standalone device, UVC camera, or a
//! Logitech product the host lists without any HID++ node. Nothing here opens
//! a device for writing, and the feature count is a projection of the
//! capabilities the probe already measured — not a fresh read.
//!
//! The JSON projection follows `docs/specs/devinfo-contract.md`: serials are
//! suppressed by default and exposed only through the explicit `--include-private`
//! or `--redact-serial` choice (§4). `firmware` was reserved and always
//! `null` (§7); wave24 (железо 0.1, `docs/reports/hw-g502-fields.md`) fills
//! it live, read-only, for every online paired device the probe left empty.
//! wave25 (железо 0.1, `docs/reports/hw-g710-devices.md`) lists the G710+
//! (046d:c24d) too: it answers no HID++ request, so its row and its
//! LED/game-mode/backlight state come from `gearport-legacy`'s live
//! read-only probe, not from any inventory.
//! The feature count stays the probe's projection — a fresh feature-table
//! walk would answer a different question than the field asks.

use std::future::Future;
use std::io::Write as _;
use std::process::ExitCode;

use anyhow::Result;
use clap::Args;
use gearport_legacy::{G710LiveError, G710LiveSnapshot, GameModeState};
use gearport_camera::Camera;
use gearport_core::device::{
    BatteryInfo, DeviceInventory, DeviceKind, DeviceModelInfo, DeviceTransports, ModelTransport,
    PairedDevice, StandaloneDevice,
};
use gearport_hid::inventory::hid_only::HidOnlyProduct;
use gearport_hid::{DeviceRoute, FirmwareEntity, WriteError};
use gearport_ipc::AgentSnapshot;
use serde::Serialize;
use serde_json::json;

use crate::agent;

/// Private fields of the camera-audio entries, masked per [`SerialPolicy`]
/// (`docs/specs/devinfo-contract.md` §4): a camera's `unique_id`/`serial`,
/// an audio endpoint's `name`/`id`/`device_path`, a headset's `device_path`.
const CAMERA_PRIVATE_FIELDS: &[&str] = &["unique_id", "serial"];
/// The microphone friendly name rides with the endpoint's private fields:
/// Windows hands it out per endpoint and it can carry a person's name
/// (e.g. «Микрофон (Ирина)») — `docs/reports/privacy-readonly-review.md` §6.3.
/// Under [`SerialPolicy::Suppress`] it is nulled, under [`SerialPolicy::Redact`]
/// it becomes [`REDACTED`]; `--include-private` keeps it as reported.
const ENDPOINT_PRIVATE_FIELDS: &[&str] = &["name", "id", "device_path"];
/// Headset names come from the static device registry, not from the host, so
/// they stay visible; only the `device_path` is private here.
const HEADSET_PRIVATE_FIELDS: &[&str] = &["device_path"];

#[derive(Debug, Args)]
pub struct DevicesArgs {
    /// Emit the inventory as one JSON document on stdout.
    #[arg(long)]
    pub json: bool,
    /// Print device serials as they are. Diagnostics only; off by default.
    #[arg(long, conflicts_with = "redact_serial")]
    pub include_private: bool,
    /// Replace serials with "<redacted>" instead of nulling them out.
    #[arg(long, conflicts_with = "include_private")]
    pub redact_serial: bool,
}

/// How `devices --json` treats serial numbers (`devinfo-contract.md` §4).
///
/// The default hides; exposing or marking a serial is an explicit choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SerialPolicy {
    /// The default: `serial: null` on every row, `private_suppressed: true`.
    /// `null` means the document withholds the value, not that the device
    /// has none.
    Suppress,
    /// `--include-private`: the real serial string, for diagnostics.
    Include,
    /// `--redact-serial`: `"<redacted>"` where a serial exists, `null` where
    /// none does — the marker is distinguishable from "no data".
    Redact,
}

impl DevicesArgs {
    /// The JSON output's treatment of serials (see [`SerialPolicy`]).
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

/// The marker `--redact-serial` prints in place of a serial value.
const REDACTED: &str = "<redacted>";

/// One serial value under a [`SerialPolicy`]: `None` stays `null` under every
/// policy (the device reports no serial), `Some` is kept only for
/// [`SerialPolicy::Include`] and becomes [`REDACTED`] for
/// [`SerialPolicy::Redact`].
#[must_use]
pub(crate) fn mask_serial(serial: Option<String>, policy: SerialPolicy) -> Option<String> {
    match policy {
        SerialPolicy::Include => serial,
        SerialPolicy::Redact => serial.is_some().then(|| REDACTED.to_string()),
        SerialPolicy::Suppress => None,
    }
}

/// One camera-audio entry projected to a JSON value: the struct is
/// serialized whole, then each private field is rewritten per the
/// given policy (`CameraInfo`/`AudioEndpointInfo`/`HeadsetInfo` carry the
/// same field names, so one pass covers all three).
#[must_use]
pub(crate) fn project_private_fields(
    value: serde_json::Value,
    fields: &[&str],
    policy: SerialPolicy,
) -> serde_json::Value {
    if policy == SerialPolicy::Include {
        return value;
    }
    let Some(object) = value.as_object().cloned() else {
        return value;
    };
    let mut out = object;
    for field in fields {
        if let Some(entry) = out.get_mut(*field) {
            if policy == SerialPolicy::Redact {
                // `devinfo-contract.md` §4: the marker replaces a value,
                // and `null` means "no data" — an absent field stays null
                // even under redaction (same rule `mask_serial` applies).
                if !entry.is_null() {
                    *entry = json!(REDACTED);
                }
            } else {
                *entry = serde_json::Value::Null;
            }
        }
    }
    serde_json::Value::Object(out)
}

/// The `camera_audio` section of the JSON document: cameras, microphones
/// and headsets from `gearport_camera::{list_cameras, list_microphones,
/// list_headsets}`, projected under the caller's [`SerialPolicy`].
/// Empty sections serialize as empty arrays, never `null`, matching the
/// contract for enumerations.
pub(crate) fn camera_audio_sections(
    cameras: &[gearport_camera::CameraInfo],
    microphones: &[gearport_camera::AudioEndpointInfo],
    headsets: &[gearport_camera::HeadsetInfo],
    policy: SerialPolicy,
) -> Result<serde_json::Value> {
    fn row<T: Serialize>(name: &str, value: &T) -> Result<serde_json::Value> {
        serde_json::to_value(value)
            .map_err(|error| anyhow::anyhow!("{name} serialization failed: {error}"))
    }
    Ok(serde_json::json!({
        "cameras": cameras
            .iter()
            .map(|camera| {
                row("CameraInfo", camera)
                    .map(|value| project_private_fields(value, CAMERA_PRIVATE_FIELDS, policy))
            })
            .collect::<Result<Vec<_>>>()?,
        "microphones": microphones
            .iter()
            .map(|endpoint| {
                row("AudioEndpointInfo", endpoint)
                    .map(|value| project_private_fields(value, ENDPOINT_PRIVATE_FIELDS, policy))
            })
            .collect::<Result<Vec<_>>>()?,
        "headsets": headsets
            .iter()
            .map(|headset| {
                row("HeadsetInfo", headset)
                    .map(|value| project_private_fields(value, HEADSET_PRIVATE_FIELDS, policy))
            })
            .collect::<Result<Vec<_>>>()?,
    }))
}

/// One pairing slot of a receiver: its slot number, the product the receiver
/// reports for it (`codename`), and whether that link is live right now.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct ReceiverSlotEntry {
    slot: u8,
    product: Option<String>,
    online: bool,
}

/// One flat projection of any enumerable Logitech hardware.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct DeviceRow {
    /// What kind of entry this is: `receiver`, `paired`, `standalone`,
    /// `camera`, or `hid-only` (listed by the host with no HID++ node).
    category: &'static str,
    /// Best-guess device classification, lowercase (`mouse`, `keyboard`, …).
    kind: DeviceKind,
    /// USB vendor id, formatted `046d`.
    vid: String,
    /// USB product id — or, for a paired wireless device, its wireless id.
    pid: String,
    /// Product name the host or firmware reports.
    product: String,
    /// Serial number when one is exposed. Serialized as `null` under the
    /// default [`SerialPolicy::Suppress`]; the key is always present so a
    /// consumer can tell "withheld" from "absent" purely from the value.
    serial: Option<String>,
    /// How this entry connects: a receiver brand (`bolt`, `unifying`, …), a
    /// named transport (`usb`, `btle`, …), `uvc` for a camera, `raw` for a
    /// standalone device, or `unknown`.
    transport: String,
    /// Driver family, only for standalone devices.
    #[serde(skip_serializing_if = "Option::is_none")]
    driver: Option<String>,
    /// Last battery reading, when the device reports one. Serialized with the
    /// same lowercase vocabulary the agent's envelope uses, and always
    /// present (`null` when the device is offline or reports none).
    battery: Option<gearport_core::device::BatteryInfo>,
    /// Firmware version of the active `0x0003` entity, read live from an
    /// online paired device the probe left empty; `null` when the device is
    /// offline, the read failed, or nothing readable is active.
    firmware: Option<String>,
    /// How many capabilities the probe measured as present, or `0` for
    /// entries with no HID++ feature table (receivers, cameras, HID-only
    /// products).
    features_count: usize,
    /// The receiver's pairing slots, `null` on every row that is not a
    /// receiver. Each entry carries the slot number, the product the
    /// receiver reports for it, and whether the link is live. `capacity`
    /// is `null` where the registry does not record a count (Nano,
    /// Lightspeed — e.g. C547).
    slots: Option<ReceiverSlots>,
    /// The live G710+ readings (wave25, `железо` 0.1), `null` on every row
    /// that is not a G710+: the LED nibble, the lit M-key count, the game
    /// mode and the backlight report the probe read. Every reading stays a
    /// report of what the device answered, never a guess — the probe reads
    /// feature reports only and writes nothing.
    g710: Option<G710Live>,
}

/// The live G710+ readings for one row, projected from a
/// [`gearport_legacy::G710LiveSnapshot`]. The backlight byte is the GET
/// answer — the firmware default — not the installed setting
/// (`g710-protocol.md` §6); the game mode is the raw `0x0305` frame state.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct G710Live {
    /// The M1-M3/M-R LED nibble from feature 6 after the `leds << 4`
    /// shift, formatted `0x02`; `null` when the frame did not decode.
    leds: Option<String>,
    /// How many bits of the nibble are lit. The per-bit meaning of the
    /// nibble is unconfirmed by capture, so only the count is claimed.
    m_keys_lit: Option<u32>,
    /// The game mode from the `0x0305` frame: `on` or `off`; `null` when
    /// the frame did not decode (the live keyboard answers 8 bytes where
    /// the decoder wants 7 — `hw-g710-live.md`).
    game_mode: Option<&'static str>,
    /// The backlight brightness byte read from feature 8; the GET always
    /// answers the firmware default, so this is the report, not the
    /// setting.
    backlight_report: Option<u8>,
}

/// A receiver's pairing slots: the recorded capacity (or `None` where the
/// registry does not fix one) plus every slot the inventory reports, sorted
/// by slot number.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct ReceiverSlots {
    capacity: Option<u8>,
    slots: Vec<ReceiverSlotEntry>,
}

/// Print the connected Logitech inventory as a table, or as JSON with
/// `--json`. Read-only: no device is opened for writing, and an empty
/// inventory is a successful run, not an error.
pub async fn run(args: DevicesArgs) -> Result<ExitCode> {
    let (inventories, standalone, source) = collect().await?;
    let cameras = gearport_camera::enumerate_cameras();
    // A host listing without any HID++ node is the diagnostic case `list`
    // surfaces too; only pay the extra OS walk when the primary inventories
    // came up empty.
    let hid_only = if inventories.is_empty() && standalone.is_empty() && cameras.is_empty() {
        gearport_hid::enumerate_hid_only()
            .await
            .unwrap_or_else(|error| {
                eprintln!("(scan for devices without HID++ failed: {error})");
                Vec::new()
            })
    } else {
        Vec::new()
    };

    let mut rows = device_rows(&inventories, &standalone, &cameras, &hid_only);
    // wave24 (`железо` 0.1, `docs/reports/hw-g502-fields.md`): the probe's
    // inventory carries no firmware version, so read it live, once, from
    // every online paired device whose row is still empty. The read opens
    // the device directly; when the agent supplied the inventory, its
    // session owns the HID++ handles, so the enrichment stays host-side
    // (wave24-review H1).
    if host_owns_firmware_reads(source) {
        enrich_firmware(&mut rows, &inventories).await;
    }
    // wave25 (`железо` 0.1, `docs/reports/hw-g710-devices.md`): the G710+
    // (046d:c24d) answers no HID++ request, so no inventory lists it; its
    // row and live state come from the legacy read-only probe.
    if let Some(row) = g710_row_from_live()
        && !already_listed(&rows, &row)
    {
        rows.push(row);
    }

    if args.json {
        eprintln!(
            "(inventory read from the {source}; cameras, microphones and headsets read \
             from the host)"
        );
        let policy = args.serial_policy();
        let camera_audio = camera_audio_sections(
            &gearport_camera::list_cameras(),
            &gearport_camera::list_microphones(),
            &gearport_camera::list_headsets(),
            policy,
        )?;
        let mut stdout = std::io::stdout().lock();
        serde_json::to_writer_pretty(
            &mut stdout,
            &json!({
                "schema_version": 1,
                "source": source,
                "count": rows.len(),
                // `false` only when the document really carries serials
                // (`--include-private`); redaction still hides them.
                "private_suppressed": !matches!(policy, SerialPolicy::Include),
                "devices": rows
                    .iter()
                    .map(|row| with_policy(row, policy))
                    .collect::<Vec<_>>(),
                "camera_audio": camera_audio,
            }),
        )?;
        writeln!(stdout)?;
    } else {
        if source == "direct" {
            eprintln!("(no agent reachable — reading hardware directly)");
        }
        print_rows(&rows);
    }
    Ok(ExitCode::SUCCESS)
}

/// The inventory as the agent reports it, or the host's own view when no
/// agent answers. The `source` string says which one produced these rows.
async fn collect() -> Result<(Vec<DeviceInventory>, Vec<StandaloneDevice>, &'static str)> {
    if let Some(snapshot) = agent_snapshot().await {
        return Ok((snapshot.inventory, snapshot.standalone, "agent"));
    }
    let inventories = gearport_hid::enumerate().await?;
    let standalone = gearport_hid::enumerate_standalone().await?;
    Ok((inventories, standalone, "direct"))
}

/// Whether [`enrich_firmware`]'s direct device reads are this process's to
/// make. The agent's inventory comes with the agent's own HID++ session
/// holding the device handles; a second open from the CLI would race it
/// (wave24-review H1). Only the host's own (`direct`) enumeration reads
/// firmware directly.
#[must_use]
pub(crate) fn host_owns_firmware_reads(source: &str) -> bool {
    source == "direct"
}

/// One agent snapshot, or `None` when the CLI must read hardware itself —
/// no agent listening, a hung handshake, or a stalled snapshot call.
async fn agent_snapshot() -> Option<AgentSnapshot> {
    let client = agent::connect().await.ok()?;
    agent::snapshot(&client).await.ok()
}

/// Rows for everything the host shows, in the order `list` prints them:
/// each receiver and its paired devices first, then standalones, cameras,
/// and finally any HID-only products.
pub(crate) fn device_rows(
    inventories: &[DeviceInventory],
    standalone: &[StandaloneDevice],
    cameras: &[Camera],
    hid_only: &[HidOnlyProduct],
) -> Vec<DeviceRow> {
    let mut rows = Vec::new();
    for inventory in inventories {
        rows.push(receiver_row(inventory));
        rows.extend(
            inventory
                .paired
                .iter()
                .map(|paired| paired_row(inventory, paired)),
        );
    }
    rows.extend(standalone.iter().map(standalone_row));
    rows.extend(cameras.iter().map(camera_row));
    rows.extend(hid_only.iter().map(hid_only_row));
    rows
}

/// One row under a [`SerialPolicy`]: the serial is rewritten per the policy and
/// `firmware` (live, when the read filled it) is passed through. The rest of the
/// row is copied so the table path keeps its untouched values.
#[must_use]
fn with_policy(row: &DeviceRow, policy: SerialPolicy) -> DeviceRow {
    DeviceRow {
        serial: mask_serial(row.serial.clone(), policy),
        ..row.clone()
    }
}

/// Live, read-only firmware enrichment (wave24, `железо` 0.1): every online
/// paired row whose `firmware` is still empty is read once from the device
/// over its resolved route — `0x0003` `getFwInfo`
/// ([`gearport_hid::dump_firmware_entities`]). Nothing is written, and a
/// failed read leaves the row at `None`: null beats a guess.
pub(crate) async fn enrich_firmware(rows: &mut [DeviceRow], inventories: &[DeviceInventory]) {
    enrich_firmware_with(rows, inventories, |route| async move {
        gearport_hid::dump_firmware_entities(&route).await
    })
    .await;
}

/// [`enrich_firmware`] against an injected reader, the seam the tests drive
/// the routing and gating decisions through. The reader takes the route by
/// value so its future stays `'static` — a borrowed route would tie the
/// future to the loop's stack.
async fn enrich_firmware_with<R, F>(
    rows: &mut [DeviceRow],
    inventories: &[DeviceInventory],
    read: R,
) where
    R: Fn(DeviceRoute) -> F,
    F: Future<Output = Result<Vec<FirmwareEntity>, WriteError>>,
{
    // `device_rows` emits one receiver row, then one row per paired device
    // in order, so a paired row and its slot stay in lockstep with the
    // cursor below.
    let mut rows = rows.iter_mut();
    for inventory in inventories {
        // A receiver row carries no firmware of its own to fill.
        rows.next();
        for paired in &inventory.paired {
            let Some(row) = rows.next() else { return };
            // A sleeping device cannot answer; a HID++ 1.0 device has no
            // `0x0003` feature table (`diag features` skips it for the
            // same reason, #1554).
            if !paired.online || paired.hidpp10 || row.firmware.is_some() {
                continue;
            }
            // A route the device layer cannot resolve addresses no device
            // (a receiver with no UID) — never fabricate one (#1554).
            let Some(route) = DeviceRoute::for_slot(inventory, paired.slot) else {
                continue;
            };
            if let Ok(entities) = read(route).await {
                row.firmware = firmware_version(&entities);
            }
        }
    }
}

/// The firmware version string from a `0x0003` dump: the active entity,
/// rendered `{prefix}{number:02}.{revision:02}_B{build:04}` — the shape
/// `diag features` prints. `None` when nothing readable is active: a
/// dormant or unreadable entity is no version.
#[must_use]
pub(crate) fn firmware_version(entities: &[FirmwareEntity]) -> Option<String> {
    entities.iter().find_map(|entity| match entity {
        FirmwareEntity::Readable { info, .. } if info.active => Some(format!(
            "{}{:02}.{:02}_B{:04}",
            info.prefix, info.number, info.revision, info.build
        )),
        _ => None,
    })
}

fn receiver_row(inventory: &DeviceInventory) -> DeviceRow {
    DeviceRow {
        category: "receiver",
        kind: DeviceKind::Unknown,
        vid: id(inventory.receiver.vendor_id),
        pid: id(inventory.receiver.product_id),
        product: inventory.receiver.name.clone(),
        serial: inventory.receiver.unique_id.clone(),
        transport: receiver_brand(inventory.receiver.vendor_id, inventory.receiver.product_id)
            .to_string(),
        driver: None,
        battery: None,
        firmware: None,
        features_count: 0,
        slots: Some(receiver_slots(inventory)),
        g710: None,
    }
}

/// The receiver's slots from the inventory it built: one entry per paired
/// device plus the pairing capacity the device registry records
/// (`find_receiver(...).pairing_slots()`). C547 (Lightspeed) has no recorded
/// capacity — its count stays `null` and only the reported slots are listed.
fn receiver_slots(inventory: &DeviceInventory) -> ReceiverSlots {
    let capacity =
        gearport_hid::find_receiver(inventory.receiver.vendor_id, inventory.receiver.product_id)
            .and_then(gearport_device::ReceiverDescriptor::pairing_slots);
    let mut slots: Vec<ReceiverSlotEntry> = inventory
        .paired
        .iter()
        .map(|paired| ReceiverSlotEntry {
            slot: paired.slot,
            product: paired.codename.clone(),
            online: paired.online,
        })
        .collect();
    slots.sort_by_key(|entry| entry.slot);
    ReceiverSlots { capacity, slots }
}

fn paired_row(inventory: &DeviceInventory, paired: &PairedDevice) -> DeviceRow {
    DeviceRow {
        category: "paired",
        kind: paired.kind,
        vid: id(inventory.receiver.vendor_id),
        pid: paired.wpid.map_or_else(|| String::from("????"), id),
        product: paired
            .codename
            .clone()
            .unwrap_or_else(|| "Unknown device".to_string()),
        serial: paired
            .model_info
            .as_ref()
            .and_then(|model| model.serial_number.clone()),
        transport: paired_transport(paired, paired.model_info.as_ref()),
        driver: None,
        // The row's own contract (`DeviceRow::battery`: "always present
        // (`null` when the device is offline or reports none)") and
        // `devinfo-contract.md` §3 (`online: false` ⇒ `null`) both require an
        // offline device to carry no reading, but a last-good cache replay
        // can pair a sleeping device with its previous battery. The gate
        // keeps the projection honest without changing what the device
        // layer reports.
        battery: paired.online.then(|| paired.battery.clone()).flatten(),
        firmware: None,
        features_count: paired
            .capabilities
            .map_or(0, |capabilities| capability_count(&capabilities)),
        slots: None,
        g710: None,
    }
}

fn standalone_row(device: &StandaloneDevice) -> DeviceRow {
    DeviceRow {
        category: "standalone",
        kind: device.kind,
        vid: id(device.address.vendor_id),
        pid: id(device.address.product_id),
        product: device.display_name.clone(),
        serial: device.serial_number.clone(),
        transport: "raw".to_string(),
        driver: Some(device.driver_id.clone()).filter(|driver| !driver.is_empty()),
        battery: None,
        firmware: None,
        features_count: device.capabilities.as_ref().map_or(0, capability_count),
        slots: None,
        g710: None,
    }
}

fn camera_row(camera: &Camera) -> DeviceRow {
    DeviceRow {
        category: "camera",
        kind: DeviceKind::Camera,
        vid: id(camera.vendor_id),
        pid: id(camera.product_id),
        product: camera.name.clone(),
        serial: camera.serial_number.clone(),
        transport: "uvc".to_string(),
        driver: None,
        battery: None,
        firmware: None,
        features_count: 0,
        slots: None,
        g710: None,
    }
}

fn hid_only_row(product: &HidOnlyProduct) -> DeviceRow {
    DeviceRow {
        category: "hid-only",
        // The family tables name the kind for the products they claim;
        // everything else stays what the host's listing says: unknown.
        kind: product.kind.unwrap_or(DeviceKind::Unknown),
        vid: id(gearport_hid::LOGITECH_VENDOR_ID),
        pid: id(product.product_id),
        product: product.name.clone(),
        serial: None,
        transport: "no-hidpp".to_string(),
        driver: None,
        battery: None,
        firmware: None,
        features_count: 0,
        slots: None,
        g710: None,
    }
}

/// One row per device: when the host's own listing already carries the
/// same `vid`/`pid` (the `hid-only` walk runs only on a host where the
/// HID++ inventories came up empty), the live probe must not duplicate
/// it.
#[must_use]
fn already_listed(rows: &[DeviceRow], row: &DeviceRow) -> bool {
    rows.iter()
        .any(|existing| existing.vid == row.vid && existing.pid == row.pid)
}

/// The live G710+ row (wave25, `железо` 0.1): runs the read-only
/// [`gearport_legacy::probe_g710_live`] and projects the snapshot. `None`
/// when the keyboard is absent or the live transport is unavailable here —
/// a missing device never fails the command.
fn g710_row_from_live() -> Option<DeviceRow> {
    g710_row_from(gearport_legacy::probe_g710_live())
}

/// [`g710_row_from_live`] against an already-read probe answer; the seam
/// the tests drive without hardware.
fn g710_row_from(probe: Result<G710LiveSnapshot, G710LiveError>) -> Option<DeviceRow> {
    match probe {
        Ok(snapshot) => Some(g710_row(&snapshot)),
        Err(G710LiveError::DeviceNotFound | G710LiveError::Unsupported) => None,
        Err(error) => {
            eprintln!("(G710+ live probe failed: {error})");
            None
        }
    }
}

/// Project one live snapshot into a `standalone` keyboard row: every
/// reading is exactly what the device answered — `null` where a read
/// failed, never a guess (`g710-protocol.md` §6 for the backlight,
/// `hw-g710-live.md` for the game-mode length).
fn g710_row(snapshot: &G710LiveSnapshot) -> DeviceRow {
    DeviceRow {
        category: "standalone",
        kind: DeviceKind::Keyboard,
        vid: id(gearport_legacy::LOGITECH_VENDOR_ID),
        pid: id(gearport_legacy::PRODUCT_ID),
        product: snapshot.device_name.clone(),
        serial: None,
        transport: "raw".to_string(),
        driver: None,
        battery: None,
        firmware: None,
        features_count: 0,
        slots: None,
        g710: Some(G710Live {
            leds: snapshot.leds.map(|leds| format!("{:#04x}", leds.bits())),
            m_keys_lit: snapshot.m_keys.map(gearport_legacy::MKeyState::lit_count),
            game_mode: snapshot.game_mode.map(|mode| match mode {
                GameModeState::Off => "off",
                GameModeState::On => "on",
            }),
            backlight_report: snapshot.backlight_report,
        }),
    }
}

/// The receiver's family from the device registry when one matches, so a
/// receiver announces itself the way the host labels it.
#[must_use]
pub(crate) fn receiver_brand(vendor_id: u16, product_id: u16) -> &'static str {
    match gearport_hid::find_receiver(vendor_id, product_id) {
        Some(receiver) => match receiver.brand {
            gearport_hid::ReceiverBrand::Bolt => "bolt",
            gearport_hid::ReceiverBrand::Unifying => "unifying",
            gearport_hid::ReceiverBrand::Nano => "nano",
            gearport_hid::ReceiverBrand::Lightspeed => "lightspeed",
        },
        None => "unknown",
    }
}

/// How a paired device connects: when its wireless id matches a model id the
/// firmware reports, that transport is live; otherwise fall back to the
/// transports the firmware claims, or `unknown` when nothing is claimed.
#[must_use]
pub(crate) fn paired_transport(paired: &PairedDevice, model: Option<&DeviceModelInfo>) -> String {
    if let (Some(wpid), Some(model)) = (paired.wpid, model)
        && let Some(transport) = model.transport_for_product_id(wpid)
    {
        return transport_name(transport).to_string();
    }
    model.map_or_else(
        || "unknown".to_string(),
        |model| {
            transport_names(model.transports)
                .map_or_else(|| "unknown".to_string(), |names| names.join("+"))
        },
    )
}

fn transport_names(transports: DeviceTransports) -> Option<Vec<&'static str>> {
    let names: [(&'static str, bool); 4] = [
        ("usb", transports.usb),
        ("equad", transports.equad),
        ("btle", transports.btle),
        ("bluetooth", transports.bluetooth),
    ];
    let claimed: Vec<&'static str> = names
        .into_iter()
        .filter_map(|(name, enabled)| enabled.then_some(name))
        .collect();
    (!claimed.is_empty()).then_some(claimed)
}

fn transport_name(transport: ModelTransport) -> &'static str {
    match transport {
        ModelTransport::Usb => "usb",
        ModelTransport::Btle => "btle",
        ModelTransport::Equad => "equad",
        ModelTransport::Bluetooth => "bluetooth",
    }
}

/// How many capability flags the probe measured as present. Serializing the
/// flags and counting the `true`s keeps this correct when a new capability
/// is appended without touching this crate.
#[must_use]
pub(crate) fn capability_count(capabilities: &gearport_core::device::Capabilities) -> usize {
    serde_json::to_value(capabilities)
        .ok()
        .and_then(|value| {
            value.as_object().map(|fields| {
                fields
                    .values()
                    .filter(|value| value.as_bool() == Some(true))
                    .count()
            })
        })
        .unwrap_or(0)
}

fn id(value: u16) -> String {
    format!("{value:04x}")
}

fn print_rows(rows: &[DeviceRow]) {
    if rows.is_empty() {
        println!("No Logitech devices found.");
        return;
    }
    for row in rows {
        println!(
            "{:<10} {} ({}/{}) transport={}{}",
            row.category,
            row.product,
            row.vid,
            row.pid,
            row.transport,
            battery_note(row.battery.as_ref())
        );
    }
    println!("{} devices", rows.len());
}

/// The table's battery suffix, or an empty string when the device reports
/// none. The level prints in the same lowercase vocabulary as the JSON
/// projection (`devinfo-contract.md` §3) and `list` — `{:?}` alone would
/// print `Good`, `Critical`, …
fn battery_note(battery: Option<&BatteryInfo>) -> String {
    battery.map_or_else(String::new, |battery| {
        format!(
            ", battery={}",
            format!("{:?}", battery.level).to_lowercase()
        )
    })
}

#[cfg(test)]
mod tests {
    use gearport_core::device::{
        BatteryInfo, Capabilities, DeviceInventory, DeviceModelInfo, RawDeviceAddress, ReceiverInfo,
    };

    use super::*;

    fn paired() -> PairedDevice {
        PairedDevice {
            slot: 1,
            codename: Some("MX Master 3S".to_string()),
            wpid: Some(0x4082),
            kind: DeviceKind::Mouse,
            online: true,
            battery: None,
            model_info: None,
            capabilities: None,
            settings_revision: 0,
            hidpp10: false,
        }
    }

    fn receiver() -> ReceiverInfo {
        ReceiverInfo {
            name: "Logi Bolt Receiver".to_string(),
            vendor_id: 0x046d,
            product_id: 0xc548,
            unique_id: Some("uid-1".to_string()),
        }
    }

    fn model() -> DeviceModelInfo {
        DeviceModelInfo {
            entity_count: 1,
            serial_number: Some("SN1".to_string()),
            unit_id: [0; 4],
            transports: DeviceTransports {
                usb: true,
                btle: true,
                ..DeviceTransports::default()
            },
            // Slot order follows the enabled-transport order from the
            // BTLE bit (first) to the USB bit: BTLE id, USB id.
            model_ids: [0xb010, 0xc082, 0],
            extended_model_id: 0x02,
        }
    }

    fn model_for_wpid(wpid: u16) -> DeviceModelInfo {
        DeviceModelInfo {
            transports: DeviceTransports {
                usb: true,
                ..DeviceTransports::default()
            },
            model_ids: [wpid, 0, 0],
            ..model()
        }
    }

    #[test]
    fn the_capabilities_count_counts_only_true_flags() {
        let capabilities = Capabilities {
            buttons: true,
            pointer: false,
            ..Capabilities::default()
        };
        assert_eq!(capability_count(&capabilities), 1);
        assert_eq!(capability_count(&Capabilities::default()), 0);
    }

    #[test]
    fn a_wpid_matching_a_model_id_names_the_live_transport() {
        let mut paired = paired();
        // Only USB enabled: model id slot order is [usb], and 0x4082 is it.
        paired.model_info = Some(DeviceModelInfo {
            transports: DeviceTransports {
                usb: true,
                ..DeviceTransports::default()
            },
            model_ids: [0x4082, 0, 0],
            ..model()
        });
        assert_eq!(paired_transport(&paired, paired.model_info.as_ref()), "usb");
    }

    #[test]
    fn an_unmatched_wpid_falls_back_to_the_claimed_transports() {
        // 0x4082 is nowhere in the reported ids, so the enabled-transport
        // set (usb + btle) is the honest answer.
        let paired = paired();
        assert_eq!(paired_transport(&paired, Some(&model())), "usb+btle");
    }

    #[test]
    fn a_claimless_model_reports_unknown() {
        let mut paired = paired();
        paired.model_info = Some(DeviceModelInfo {
            transports: DeviceTransports::default(),
            model_ids: [0, 0, 0],
            ..model()
        });
        assert_eq!(
            paired_transport(&paired, paired.model_info.as_ref()),
            "unknown"
        );
    }

    #[test]
    fn a_missing_model_reports_unknown() {
        let paired = paired();
        assert_eq!(paired_transport(&paired, None), "unknown");
    }

    #[test]
    fn an_offline_paired_row_carries_no_battery_reading() {
        // devinfo-contract.md §3: `online: false` ⇒ `battery: null`. A
        // last-good cache replay can pair a sleeping device with its
        // previous reading; the row must not present it as live.
        let mut paired = paired();
        paired.online = false;
        paired.battery = Some(BatteryInfo {
            percentage: Some(80),
            level: gearport_core::device::BatteryLevel::Good,
            status: gearport_core::device::BatteryStatus::Discharging,
        });
        let inventory = DeviceInventory {
            receiver: receiver(),
            paired: vec![paired],
        };
        let rows = device_rows(&[inventory], &[], &[], &[]);
        assert_eq!(rows[1].battery, None);
    }

    #[test]
    fn an_online_paired_row_keeps_its_battery_reading() {
        let mut paired = paired();
        paired.battery = Some(BatteryInfo {
            percentage: Some(42),
            level: gearport_core::device::BatteryLevel::Low,
            status: gearport_core::device::BatteryStatus::Discharging,
        });
        let inventory = DeviceInventory {
            receiver: receiver(),
            paired: vec![paired],
        };
        let rows = device_rows(&[inventory], &[], &[], &[]);
        assert_eq!(
            rows[1]
                .battery
                .as_ref()
                .and_then(|battery| battery.percentage),
            Some(42)
        );
    }

    #[test]
    fn the_table_battery_suffix_is_lowercase_like_the_json() {
        // The `list` command and the JSON projection both print `good`,
        // `critical`, …; the table must not diverge into `Good`.
        let battery = BatteryInfo {
            percentage: Some(10),
            level: gearport_core::device::BatteryLevel::Critical,
            status: gearport_core::device::BatteryStatus::Discharging,
        };
        assert_eq!(battery_note(Some(&battery)), ", battery=critical");
        assert_eq!(battery_note(None), "");
    }

    #[test]
    fn the_receiver_brand_comes_from_the_registry() {
        assert_eq!(receiver_brand(0x046d, 0xc548), "bolt");
        assert_eq!(receiver_brand(0x046d, 0xc52b), "unifying");
        assert_eq!(receiver_brand(0x046d, 0xffff), "unknown");
    }

    #[test]
    fn an_empty_inventory_produces_no_rows() {
        let rows = device_rows(&[], &[], &[], &[]);
        assert!(rows.is_empty());
    }

    #[test]
    fn the_serial_policy_follows_the_cli_flags() {
        let plain = DevicesArgs {
            json: true,
            include_private: false,
            redact_serial: false,
        };
        assert_eq!(plain.serial_policy(), SerialPolicy::Suppress);
        let include = DevicesArgs {
            include_private: true,
            ..plain
        };
        assert_eq!(include.serial_policy(), SerialPolicy::Include);
        let redact = DevicesArgs {
            redact_serial: true,
            ..plain
        };
        assert_eq!(redact.serial_policy(), SerialPolicy::Redact);
    }

    #[test]
    fn only_the_hosts_own_inventory_justifies_a_direct_firmware_read() {
        // The agent holds the device's HID++ session; a direct read from
        // the CLI would race it (wave24-review H1). Only `direct` — the
        // host's own enumeration — opens devices for firmware.
        assert!(host_owns_firmware_reads("direct"));
        assert!(!host_owns_firmware_reads("agent"));
        assert!(!host_owns_firmware_reads(""));
    }

    #[test]
    fn mask_serial_keeps_known_values_only_for_include() {
        let serial = Some("SN1".to_string());
        assert_eq!(mask_serial(serial.clone(), SerialPolicy::Include), serial);
        assert_eq!(
            mask_serial(serial, SerialPolicy::Redact).as_deref(),
            Some(REDACTED)
        );
        assert_eq!(
            mask_serial(Some("SN1".to_string()), SerialPolicy::Suppress),
            None
        );
        // No reading stays null under every policy: null means "no data".
        assert_eq!(mask_serial(None, SerialPolicy::Include), None);
        assert_eq!(mask_serial(None, SerialPolicy::Redact), None);
        assert_eq!(mask_serial(None, SerialPolicy::Suppress), None);
    }

    #[test]
    fn a_serialized_row_carries_the_full_device_record() {
        let mut paired = paired();
        // 0x4082 is the only device id here, so the firmware view names USB.
        paired.model_info = Some(model_for_wpid(0x4082));
        paired.battery = Some(BatteryInfo {
            percentage: Some(80),
            level: gearport_core::device::BatteryLevel::Good,
            status: gearport_core::device::BatteryStatus::Discharging,
        });
        let inventory = DeviceInventory {
            receiver: receiver(),
            paired: vec![paired],
        };
        let rows = device_rows(&[inventory], &[], &[], &[]);
        let row = serde_json::to_value(with_policy(&rows[1], SerialPolicy::Include))
            .expect("row serializes");
        assert_eq!(row["category"], "paired");
        assert_eq!(row["kind"], "mouse");
        assert_eq!(row["vid"], "046d");
        assert_eq!(row["pid"], "4082");
        assert_eq!(row["product"], "MX Master 3S");
        assert_eq!(row["serial"], "SN1");
        assert_eq!(row["transport"], "usb");
        assert_eq!(row["battery"]["percentage"], 80);
        assert_eq!(row["battery"]["level"], "good");
        assert_eq!(row["battery"]["status"], "discharging");
        assert_eq!(row["firmware"], serde_json::Value::Null);
        assert!(row["driver"].is_null());
        assert_eq!(row["features_count"], 0);
    }

    #[test]
    fn with_policy_only_rewrites_the_serial() {
        let mut paired = paired();
        paired.model_info = Some(model_for_wpid(0x4082));
        paired.battery = Some(BatteryInfo {
            percentage: Some(42),
            level: gearport_core::device::BatteryLevel::Low,
            status: gearport_core::device::BatteryStatus::Discharging,
        });
        let inventory = DeviceInventory {
            receiver: receiver(),
            paired: vec![paired],
        };
        let rows = device_rows(&[inventory], &[], &[], &[]);
        let hidden = with_policy(&rows[1], SerialPolicy::Suppress);
        assert_eq!(hidden.serial, None);
        // The rest of the row travels untouched.
        assert_eq!(hidden.product, "MX Master 3S");
        assert_eq!(hidden.transport, "usb");
        assert!(hidden.battery.is_some());
        assert_eq!(hidden.firmware, None);
        assert_eq!(
            with_policy(&rows[1], SerialPolicy::Redact)
                .serial
                .as_deref(),
            Some(REDACTED)
        );
    }

    #[test]
    fn an_empty_inventory_serializes_to_an_empty_list_not_null() {
        let rows: Vec<DeviceRow> = device_rows(&[], &[], &[], &[]);
        let value = serde_json::to_value(&rows).expect("empty rows serialize");
        assert!(value.is_array());
        assert_eq!(value, serde_json::json!([]));
    }

    #[test]
    fn a_receiver_row_carries_the_registry_transport_and_the_paired_row_the_firmware_view() {
        let mut paired = paired();
        // 0x4082 is only on USB here, so the firmware view names it.
        paired.model_info = Some(DeviceModelInfo {
            transports: DeviceTransports {
                usb: true,
                ..DeviceTransports::default()
            },
            model_ids: [0x4082, 0, 0],
            ..model()
        });
        paired.battery = Some(BatteryInfo {
            percentage: Some(80),
            level: gearport_core::device::BatteryLevel::Good,
            status: gearport_core::device::BatteryStatus::Discharging,
        });
        let inventory = DeviceInventory {
            receiver: receiver(),
            paired: vec![paired],
        };
        let rows = device_rows(&[inventory], &[], &[], &[]);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].category, "receiver");
        assert_eq!(rows[0].product, "Logi Bolt Receiver");
        assert_eq!(rows[0].transport, "bolt");
        assert_eq!(rows[1].category, "paired");
        assert_eq!(rows[1].pid, "4082");
        assert_eq!(rows[1].transport, "usb");
        assert_eq!(
            rows[1]
                .battery
                .as_ref()
                .and_then(|battery| battery.percentage),
            Some(80)
        );
    }

    fn standalone() -> StandaloneDevice {
        StandaloneDevice {
            address: RawDeviceAddress {
                vendor_id: 0x046d,
                product_id: 0xc24a,
                usage_page: 0xff80,
                usage_id: 0x0080,
                identity: "transient".to_string(),
            },
            display_name: "G600".to_string(),
            manufacturer: None,
            serial_number: None,
            unit_id: [0; 4],
            kind: DeviceKind::Mouse,
            online: true,
            capabilities: None,
            light_capabilities: None,
            driver_id: String::new(),
            registry_model_id: None,
        }
    }

    fn camera() -> Camera {
        Camera {
            name: "Logi C310 HD WebCam".to_string(),
            unique_id: String::new(),
            serial_number: None,
            vendor_id: 0x046d,
            product_id: 0x081b,
            max_resolution: None,
            max_fps: None,
        }
    }

    #[test]
    fn a_paired_row_without_a_wire_id_or_codename_names_the_unknown_device() {
        // The row stays honest about what it does not know: no wireless id
        // and no codename, so no PID is invented and the product is named
        // "Unknown device" rather than left blank.
        let mut paired = paired();
        paired.wpid = None;
        paired.codename = None;
        let inventory = DeviceInventory {
            receiver: receiver(),
            paired: vec![paired],
        };
        let rows = device_rows(&[inventory], &[], &[], &[]);
        assert_eq!(rows[1].category, "paired");
        assert_eq!(rows[1].product, "Unknown device");
        assert_eq!(rows[1].pid, "????");
        assert_eq!(rows[1].transport, "unknown");
        assert_eq!(rows[1].features_count, 0);
    }

    #[test]
    fn a_standalone_row_keeps_the_driver_family_and_hides_an_empty_one() {
        let mut device = standalone();
        // A driver-less raw interface: the row stays a plain `raw` entry.
        let rows = device_rows(&[], &[device.clone()], &[], &[]);
        assert_eq!(rows[0].category, "standalone");
        assert_eq!(rows[0].product, "G600");
        assert_eq!(rows[0].transport, "raw");
        assert_eq!(rows[0].driver, None);
        // A named driver family rides along with the row.
        device.driver_id = "g600".to_string();
        let rows = device_rows(&[], &[device], &[], &[]);
        assert_eq!(rows[0].driver.as_deref(), Some("g600"));
    }

    #[test]
    fn a_camera_row_projects_the_uvc_entry() {
        // The live inspector on the reference PC (devinfo-live.md): the C310
        // is the host-listed UVC camera, no HID++ node and no capabilities.
        let rows = device_rows(&[], &[], &[camera()], &[]);
        assert_eq!(rows[0].category, "camera");
        assert_eq!(rows[0].kind, DeviceKind::Camera);
        assert_eq!(rows[0].vid, "046d");
        assert_eq!(rows[0].pid, "081b");
        assert_eq!(rows[0].product, "Logi C310 HD WebCam");
        assert_eq!(rows[0].transport, "uvc");
        assert_eq!(rows[0].features_count, 0);
        assert_eq!(rows[0].serial, None);
    }

    #[test]
    fn a_hid_only_row_announces_a_host_listed_product() {
        // G710+ (046d:c24d) is raw HID: the row exists, but nothing is
        // claimed on its behalf until the G710 wave recognizes it.
        let rows = device_rows(
            &[],
            &[],
            &[],
            &[HidOnlyProduct {
                product_id: 0xc24d,
                name: "G710".to_string(),
                kind: None,
            }],
        );
        assert_eq!(rows[0].category, "hid-only");
        assert_eq!(rows[0].vid, "046d");
        assert_eq!(rows[0].pid, "c24d");
        assert_eq!(rows[0].product, "G710");
        assert_eq!(rows[0].transport, "no-hidpp");
        assert_eq!(rows[0].features_count, 0);
        assert_eq!(rows[0].serial, None);
        assert_eq!(rows[0].kind, DeviceKind::Unknown);
    }

    #[test]
    fn a_listed_litra_row_carries_the_light_kind() {
        // The family tables claim the light's kind even when the host lists
        // the product without its vendor collection.
        let rows = device_rows(
            &[],
            &[],
            &[],
            &[HidOnlyProduct {
                product_id: 0xc900,
                name: "Litra Glow".to_string(),
                kind: Some(DeviceKind::Light),
            }],
        );
        assert_eq!(rows[0].category, "hid-only");
        assert_eq!(rows[0].kind, DeviceKind::Light);
    }

    #[test]
    fn a_keypad_row_keeps_the_registry_numpad_kind() {
        // The Keypad (046d:c354) is wired and answers HID++, so it usually
        // arrives as a direct-path `paired` row whose kind comes from
        // `direct_identity_kind` (gearport-device's probe). If the host
        // lists it without a HID++ node, the same registry claim must ride
        // the `hid-only` row: the tables, not the host, name it.
        let rows = device_rows(
            &[],
            &[],
            &[],
            &[HidOnlyProduct {
                product_id: 0xc354,
                name: "MX Creative Keypad".to_string(),
                kind: Some(DeviceKind::Numpad),
            }],
        );
        assert_eq!(rows[0].category, "hid-only");
        assert_eq!(rows[0].pid, "c354");
        assert_eq!(rows[0].kind, DeviceKind::Numpad);
        let json: serde_json::Value = serde_json::to_value(&rows[0]).expect("row serializes");
        assert_eq!(json["kind"], "numpad");
    }

    #[test]
    fn rows_follow_receiver_pair_standalone_camera_hid_only_order() {
        // The table order the `list` command prints, guaranteed for JSON too.
        let mut paired = paired();
        paired.model_info = Some(model_for_wpid(0x4082));
        let inventory = DeviceInventory {
            receiver: receiver(),
            paired: vec![paired],
        };
        let rows = device_rows(
            &[inventory],
            &[standalone()],
            &[camera()],
            &[HidOnlyProduct {
                product_id: 0xc24d,
                name: "G710".to_string(),
                kind: None,
            }],
        );
        let categories: Vec<&str> = rows.iter().map(|row| row.category).collect();
        assert_eq!(
            categories,
            ["receiver", "paired", "standalone", "camera", "hid-only"]
        );
    }

    fn lightspeed_inventory() -> DeviceInventory {
        DeviceInventory {
            receiver: ReceiverInfo {
                name: "Lightspeed Receiver".to_string(),
                vendor_id: 0x046d,
                product_id: 0xc547,
                unique_id: Some("4F4C5201".to_string()),
            },
            paired: {
                let mut p = paired();
                p.slot = 2;
                p.online = false;
                vec![
                    {
                        let mut q = p.clone();
                        q.slot = 1;
                        q.online = true;
                        q
                    },
                    p,
                ]
            },
        }
    }

    #[test]
    fn a_lightspeed_receiver_row_lists_paired_slots_without_a_recorded_capacity() {
        // C547 is a Lightspeed receiver: the registry records no pairing
        // capacity, so only the slots the inventory reports are listed, and
        // they are sorted by slot number even when the report is not.
        let rows = device_rows(&[lightspeed_inventory()], &[], &[], &[]);
        let slots = rows[0].slots.as_ref().expect("receiver row has slots");
        assert_eq!(slots.capacity, None, "C547 has no recorded capacity");
        let numbers: Vec<u8> = slots.slots.iter().map(|entry| entry.slot).collect();
        assert_eq!(numbers, [1, 2], "slots sorted by number");
        assert_eq!(slots.slots[0].product.as_deref(), Some("MX Master 3S"));
        assert!(slots.slots[0].online);
        assert!(!slots.slots[1].online, "the offline slot stays offline");
    }

    #[test]
    fn a_bolt_receiver_row_reports_the_recorded_pairing_capacity() {
        // C548 (Bolt): the registry fixes six pairing slots, and the row
        // carries that count alongside the reported pairings.
        let rows = device_rows(&[receiver_inventory()], &[], &[], &[]);
        let slots = rows[0].slots.as_ref().expect("receiver row has slots");
        assert_eq!(slots.capacity, Some(6));
        assert_eq!(slots.slots.len(), 1);
        assert_eq!(slots.slots[0].slot, 1);
    }

    fn receiver_inventory() -> DeviceInventory {
        DeviceInventory {
            receiver: receiver(),
            paired: vec![paired()],
        }
    }

    #[test]
    fn only_receiver_rows_carry_slots_in_json() {
        let inventory = lightspeed_inventory();
        let standalone = standalone();
        let rows = device_rows(
            &[inventory],
            &[standalone],
            &[camera()],
            &[HidOnlyProduct {
                product_id: 0xc24d,
                name: "G710".to_string(),
                kind: None,
            }],
        );
        let json: Vec<serde_json::Value> = rows
            .iter()
            .map(|row| serde_json::to_value(row).expect("row serializes"))
            .collect();
        assert_eq!(json[0]["category"], "receiver");
        assert!(json[0]["slots"]["capacity"].is_null());
        assert_eq!(json[0]["slots"]["slots"][0]["slot"], 1);
        assert_eq!(json[0]["slots"]["slots"][0]["product"], "MX Master 3S");
        assert_eq!(json[0]["slots"]["slots"][1]["online"], false);
        for row in &json[1..] {
            assert!(
                row["slots"].is_null(),
                "only receivers carry slots, got {}",
                row["category"]
            );
        }
    }

    fn camera_info() -> gearport_camera::CameraInfo {
        gearport_camera::CameraInfo {
            name: "Logi C310 HD WebCam".to_string(),
            unique_id: "capture-id-1".to_string(),
            serial: Some("SN-CAM-1".to_string()),
            vendor_id: 0x046d,
            product_id: 0x081b,
            max_resolution: Some([1280, 720]),
            max_fps: Some(30),
            usb_link: None,
            controls: Vec::new(),
        }
    }

    fn endpoint_info() -> gearport_camera::AudioEndpointInfo {
        gearport_camera::AudioEndpointInfo {
            name: "Микрофон (Realtek)".to_string(),
            id: "{0.0.1.00000000}.{endpoint}".to_string(),
            kind: gearport_camera::AudioKind::Microphone,
            direction: gearport_camera::AudioDirection::Capture,
            state: gearport_camera::AudioState::Active,
            is_default: true,
            volume_pct: Some(60),
            muted: Some(false),
            device_path: Some("HDAUDIO\\FUNC_01&VEN_10EC".to_string()),
            class: "AudioEndpoint".to_string(),
        }
    }

    fn headset_info() -> gearport_camera::HeadsetInfo {
        gearport_camera::HeadsetInfo {
            name: "G735 Gaming Headset".to_string(),
            driver_id: "logitech-gaming-headset".to_string(),
            vendor_id: 0x046d,
            product_id: 0x0ad8,
            managed: false,
            device_path: Some("\\\\?\\USB#VID_046D&PID_0AD8#ABC".to_string()),
        }
    }

    #[test]
    fn the_camera_audio_sections_carry_all_three_lists() {
        let section = camera_audio_sections(
            &[camera_info()],
            &[endpoint_info()],
            &[headset_info()],
            SerialPolicy::Include,
        )
        .expect("section serializes");
        assert_eq!(section["cameras"][0]["name"], "Logi C310 HD WebCam");
        assert_eq!(section["microphones"][0]["kind"], "microphone");
        // `--include-private` is the diagnostic escape hatch: names ride
        // along with the other private fields when the operator asked for
        // everything.
        assert_eq!(section["microphones"][0]["name"], "Микрофон (Realtek)");
        assert_eq!(
            section["headsets"][0]["driver_id"],
            "logitech-gaming-headset"
        );
        // `--include-private` keeps every private field as reported.
        assert_eq!(section["cameras"][0]["serial"], "SN-CAM-1");
        assert_eq!(
            section["headsets"][0]["device_path"],
            "\\\\?\\USB#VID_046D&PID_0AD8#ABC"
        );
    }

    #[test]
    fn private_camera_audio_fields_stay_null_by_default() {
        let section = camera_audio_sections(
            &[camera_info()],
            &[endpoint_info()],
            &[headset_info()],
            SerialPolicy::Suppress,
        )
        .expect("section serializes");
        assert_eq!(section["cameras"][0]["serial"], serde_json::Value::Null);
        assert_eq!(section["cameras"][0]["unique_id"], serde_json::Value::Null);
        // The friendly name rides with the endpoint's private fields: it
        // comes from the host and can carry a person's name (the report
        // `privacy-readonly-review.md` §6.3 case «Микрофон (Ирина)»).
        assert_eq!(section["microphones"][0]["name"], serde_json::Value::Null);
        assert_eq!(section["microphones"][0]["id"], serde_json::Value::Null);
        assert_eq!(
            section["microphones"][0]["device_path"],
            serde_json::Value::Null
        );
        assert_eq!(
            section["headsets"][0]["device_path"],
            serde_json::Value::Null
        );
        // Non-private identity survives: the headset name is registry data,
        // never host-supplied personal text.
        assert_eq!(section["cameras"][0]["name"], "Logi C310 HD WebCam");
        assert_eq!(section["headsets"][0]["name"], "G735 Gaming Headset");
    }

    #[test]
    fn redaction_marks_private_camera_audio_fields() {
        let section = camera_audio_sections(
            &[camera_info()],
            &[endpoint_info()],
            &[headset_info()],
            SerialPolicy::Redact,
        )
        .expect("section serializes");
        assert_eq!(section["cameras"][0]["serial"], REDACTED);
        assert_eq!(section["microphones"][0]["name"], REDACTED);
        assert_eq!(section["microphones"][0]["device_path"], REDACTED);
        assert_eq!(section["headsets"][0]["device_path"], REDACTED);
    }

    #[test]
    fn redaction_keeps_absent_private_fields_null_not_marked() {
        // `devinfo-contract.md` §4: `null` = «данных нет», and the marker
        // is only for a value that exists. A device without a serial must
        // not be presented as one hidden by redaction.
        let mut value = serde_json::to_value(camera_info()).expect("camera serializes");
        value["serial"] = serde_json::Value::Null;
        value["usb_link"] = serde_json::Value::Null;
        let redacted = project_private_fields(value, CAMERA_PRIVATE_FIELDS, SerialPolicy::Redact);
        assert_eq!(redacted["serial"], serde_json::Value::Null);
        // The marker never touches fields outside the contract's list.
        assert_eq!(redacted["usb_link"], serde_json::Value::Null);
    }

    #[test]
    fn empty_camera_audios_stay_empty_arrays_not_null() {
        let section = camera_audio_sections(&[], &[], &[], SerialPolicy::Suppress)
            .expect("section serializes");
        assert_eq!(section["cameras"], serde_json::json!([]));
        assert_eq!(section["microphones"], serde_json::json!([]));
        assert_eq!(section["headsets"], serde_json::json!([]));
    }

    use gearport_hid::{
        DeviceEntityType, DeviceRoute, FirmwareEntity, FirmwareEntityInfo, WriteError,
    };

    /// One `0x0003` entity as `diag features` renders it: the G502 X
    /// LIGHTSPEED's main application, `MPM17.00_B0008`.
    fn firmware_info(active: bool) -> FirmwareEntityInfo {
        FirmwareEntityInfo {
            kind: DeviceEntityType::MainApplication,
            prefix: "MPM".to_owned(),
            number: 17,
            revision: 0,
            build: 8,
            active,
            transport_pid: Some(0xc08d),
            transport_specific_info: [0xc0, 0x8d, 0, 0, 0, 0, 0],
        }
    }

    fn active_entity() -> FirmwareEntity {
        FirmwareEntity::Readable {
            index: 1,
            info: firmware_info(true),
        }
    }

    /// A G502 X LS over the C547 Lightspeed receiver, in the shape this PC
    /// reports (wave24, `docs/reports/hw-g502-fields.md`).
    fn g502_inventory(online: bool, hidpp10: bool) -> DeviceInventory {
        DeviceInventory {
            receiver: ReceiverInfo {
                name: "Lightspeed Receiver".to_string(),
                vendor_id: 0x046d,
                product_id: 0xc547,
                unique_id: Some("4F4C5201".to_string()),
            },
            paired: vec![PairedDevice {
                slot: 1,
                codename: Some("G502 X LS".to_string()),
                wpid: Some(0x409f),
                kind: DeviceKind::Mouse,
                online,
                battery: None,
                model_info: None,
                capabilities: None,
                settings_revision: 0,
                hidpp10,
            }],
        }
    }

    /// A reader that records every route it was addressed with and answers
    /// the same canned result, so the tests assert both the gating and the
    /// addressing without hardware.
    struct FirmwareProbe {
        calls: std::cell::RefCell<Vec<DeviceRoute>>,
        answer: Result<Vec<FirmwareEntity>, WriteError>,
    }

    impl Default for FirmwareProbe {
        fn default() -> Self {
            // The tests always set `answer`; the default is an empty dump,
            // which names no version.
            Self {
                calls: std::cell::RefCell::default(),
                answer: Ok(Vec::new()),
            }
        }
    }

    impl FirmwareProbe {
        fn read(
            &self,
            route: DeviceRoute,
        ) -> std::future::Ready<Result<Vec<FirmwareEntity>, WriteError>> {
            self.calls.borrow_mut().push(route);
            std::future::ready(self.answer.clone())
        }
    }

    #[test]
    fn the_active_firmware_entity_names_the_version() {
        // A dormant bootloader must not win over the running application.
        let entities = [
            FirmwareEntity::Readable {
                index: 0,
                info: firmware_info(false),
            },
            active_entity(),
        ];
        assert_eq!(
            firmware_version(&entities).as_deref(),
            Some("MPM17.00_B0008")
        );
    }

    #[test]
    fn a_dormant_or_unreadable_dump_reports_no_version() {
        // Nothing active, or nothing readable: the row stays `null` rather
        // than claiming a version the device did not name.
        let dormant = [FirmwareEntity::Readable {
            index: 0,
            info: firmware_info(false),
        }];
        assert_eq!(firmware_version(&dormant), None);
        let unreadable = [FirmwareEntity::Unreadable {
            index: 0,
            error: WriteError::FeatureUnsupported {
                feature_hex: 0x0003,
            },
        }];
        assert_eq!(firmware_version(&unreadable), None);
        assert_eq!(firmware_version(&[]), None);
    }

    #[tokio::test]
    async fn an_online_pair_with_a_resolvable_route_is_read_live_once() {
        let inventory = g502_inventory(true, false);
        // The C547 speaks the Unifying protocol, so the slot resolves to a
        // receiver route with its UID.
        assert!(matches!(
            DeviceRoute::for_slot(&inventory, 1),
            Some(DeviceRoute::Unifying { receiver_uid, slot: 1 })
                if receiver_uid == "4F4C5201"
        ));
        let probe = FirmwareProbe {
            answer: Ok(vec![active_entity()]),
            ..Default::default()
        };
        let mut rows = device_rows(std::slice::from_ref(&inventory), &[], &[], &[]);
        enrich_firmware_with(&mut rows, std::slice::from_ref(&inventory), |route| {
            probe.read(route)
        })
        .await;
        assert_eq!(probe.calls.borrow().len(), 1);
        assert_eq!(rows[1].firmware.as_deref(), Some("MPM17.00_B0008"));
        // The receiver row is never addressed.
        assert_eq!(rows[0].firmware, None);
    }

    #[tokio::test]
    async fn an_offline_pair_is_never_read_live() {
        // The row this PC reports for a sleeping G502 X: the read must not
        // even be attempted, and the row stays `null`.
        let probe = FirmwareProbe {
            answer: Ok(vec![active_entity()]),
            ..Default::default()
        };
        let inventory = g502_inventory(false, false);
        let mut rows = device_rows(std::slice::from_ref(&inventory), &[], &[], &[]);
        enrich_firmware_with(&mut rows, std::slice::from_ref(&inventory), |route| {
            probe.read(route)
        })
        .await;
        assert!(probe.calls.borrow().is_empty());
        assert_eq!(rows[1].firmware, None);
    }

    #[tokio::test]
    async fn a_hidpp10_pair_is_never_read_live() {
        // HID++ 1.0 has no `0x0003` feature table; a dump would only fail.
        let probe = FirmwareProbe {
            answer: Ok(vec![active_entity()]),
            ..Default::default()
        };
        let inventory = g502_inventory(true, true);
        let mut rows = device_rows(std::slice::from_ref(&inventory), &[], &[], &[]);
        enrich_firmware_with(&mut rows, std::slice::from_ref(&inventory), |route| {
            probe.read(route)
        })
        .await;
        assert!(probe.calls.borrow().is_empty());
        assert_eq!(rows[1].firmware, None);
    }

    #[tokio::test]
    async fn a_failed_live_read_keeps_the_row_null() {
        // The read was attempted and answered "unsupported" — the row must
        // not turn the failure into a version.
        let probe = FirmwareProbe {
            answer: Err(WriteError::FeatureUnsupported {
                feature_hex: 0x0003,
            }),
            ..Default::default()
        };
        let inventory = g502_inventory(true, false);
        let mut rows = device_rows(std::slice::from_ref(&inventory), &[], &[], &[]);
        enrich_firmware_with(&mut rows, std::slice::from_ref(&inventory), |route| {
            probe.read(route)
        })
        .await;
        assert_eq!(probe.calls.borrow().len(), 1);
        assert_eq!(rows[1].firmware, None);
    }

    #[tokio::test]
    async fn an_unresolvable_route_is_skipped_not_fabricated() {
        // A receiver with no UID: `for_slot` resolves nothing, so no read is
        // addressed (the #1554 lesson: never point a dump at the receiver).
        let probe = FirmwareProbe {
            answer: Ok(vec![active_entity()]),
            ..Default::default()
        };
        let mut inventory = g502_inventory(true, false);
        inventory.receiver.unique_id = None;
        let mut rows = device_rows(std::slice::from_ref(&inventory), &[], &[], &[]);
        enrich_firmware_with(&mut rows, std::slice::from_ref(&inventory), |route| {
            probe.read(route)
        })
        .await;
        assert!(probe.calls.borrow().is_empty());
        assert_eq!(rows[1].firmware, None);
    }

    /// A keyboard snapshot shaped like the live answer in
    /// `docs/reports/hw-g710-live.md`: one lit M key, the backlight GET
    /// default, the 8-byte game-mode frame the decoder rejects.
    fn probed_snapshot() -> G710LiveSnapshot {
        let leds = gearport_legacy::decode_leds(&[0x20]).expect("feature 6 decodes");
        G710LiveSnapshot {
            device_name: "Logitech G710 Keyboard".to_string(),
            leds: Some(leds),
            m_keys: Some(gearport_legacy::MKeyState::from_bits(leds)),
            backlight_report: Some(0x00),
            game_mode: None,
            frames: vec![],
            notes: vec!["feature 5: read-back did not decode".to_string()],
        }
    }

    #[test]
    fn the_g710_row_projects_the_probed_state() {
        // Every reading lands as reported: the LED nibble as `0x02`, the
        // lit-bit count, the game mode only when the frame decoded, and the
        // backlight GET default — no more, no less.
        let row = g710_row(&probed_snapshot());
        assert_eq!(row.category, "standalone");
        assert_eq!(row.kind, DeviceKind::Keyboard);
        assert_eq!(row.vid, "046d");
        assert_eq!(row.pid, "c24d");
        assert_eq!(row.product, "Logitech G710 Keyboard");
        assert_eq!(row.transport, "raw");
        let g710 = row.g710.expect("the G710 row carries live state");
        assert_eq!(g710.leds.as_deref(), Some("0x02"));
        assert_eq!(g710.m_keys_lit, Some(1));
        assert_eq!(g710.backlight_report, Some(0));
        // The game mode is only claimed when the frame decoded; here
        // the probe note says it did not, so the row must not invent
        // a state the device never answered with.
        assert_eq!(g710.game_mode, None);
    }

    #[test]
    fn a_missing_or_unsupported_g710_is_no_row_not_a_failure() {
        // A keyboard that is not connected, or a host the live transport
        // does not cover: the command stays green, the row simply absent.
        assert!(g710_row_from(Err(G710LiveError::DeviceNotFound)).is_none());
        assert!(g710_row_from(Err(G710LiveError::Unsupported)).is_none());
        // Any other failure is surfaced as a note, still no row.
        assert!(g710_row_from(Err(G710LiveError::Open("busy".to_string()))).is_none());
    }

    #[test]
    fn only_the_g710_row_carries_live_state_in_json() {
        // The key is always present (contract: absence is `null`), and it is
        // null on every row that is not a probed G710+.
        let rows = device_rows(&[lightspeed_inventory()], &[], &[], &[]);
        for row in &rows {
            let json = serde_json::to_value(row).expect("row serializes");
            assert!(
                json["g710"].is_null(),
                "row {} has g710 state",
                row.category
            );
        }
        let g710_json = serde_json::to_value(g710_row(&probed_snapshot())).expect("row serializes");
        assert_eq!(g710_json["category"], "standalone");
        assert_eq!(g710_json["kind"], "keyboard");
        assert_eq!(g710_json["g710"]["leds"], "0x02");
        assert_eq!(g710_json["g710"]["m_keys_lit"], 1);
        assert_eq!(g710_json["g710"]["backlight_report"], 0);
        assert!(g710_json["g710"]["game_mode"].is_null());
    }

    #[test]
    fn the_g710_row_does_not_duplicate_a_host_listed_device() {
        // On a host where the HID++ inventories came up empty, the host
        // lists the G710+ (`hid-only`) itself; the probe's row must not
        // push a second one for the same vid/pid.
        let rows = device_rows(
            &[],
            &[],
            &[],
            &[HidOnlyProduct {
                product_id: 0xc24d,
                name: "G710".to_string(),
                kind: None,
            }],
        );
        assert!(already_listed(&rows, &g710_row(&probed_snapshot())));
    }
}
