//! Read-only device inspector sidebar.
//!
//! The "x-ray" of the selected device: identity, connection, measured
//! capabilities, receiver slots, and the host `camera_audio` lists. Everything
//! comes from the agent snapshot already projected into [`AppState`]
//! (`DeviceRecord`, `receivers`, `camera_audio`) or the host camera/audio
//! inventory; this module never touches HID and never writes configuration.

use gpui::{
    Context, Entity, InteractiveElement as _, IntoElement, ParentElement, SharedString, Styled,
    Window, div, prelude::FluentBuilder as _, px,
};
use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::{h_flex, input::InputState, scroll::ScrollableElement as _, v_flex};
use openlogi_core::battery_health::BatteryHealth;
use openlogi_core::device::{BatteryInfo, Capabilities, DeviceKind};
use openlogi_core::hid::{DeviceRoute, LOGITECH_VENDOR_ID, ReceiverBrand};
use openlogi_device_registry::category::{self, Category, Control};

use crate::app::AppView;
use crate::features::{advice, battery_health};
use crate::state::{AppState, DeviceRecord, InspectorTab, ReceiverSlots, SlotOccupant};
use crate::ui::components::{localize_placeholder, segment, segment_track};
use crate::ui::theme::{self, Palette, Typography as _};

/// Width of the inspector sidebar, matching the binding inspector column.
pub(crate) const INSPECTOR_W: f32 = 328.;

/// One receiver slot row in the inspector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InspectorSlot {
    /// Slot number the receiver reports.
    pub number: u8,
    /// Card name or receiver-reported name, empty for an empty slot.
    pub name: String,
    /// Whether the slot is occupied.
    pub occupied: bool,
}

/// The identity-table family the inspector shows for a device: category,
/// marketed name, and the read/control verdict from the single owner of that
/// decision ([`category::detect`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct InspectorFamily {
    /// The marketed name from the identity table.
    pub name: &'static str,
    /// The family category (`Light` / `Keypad`).
    pub category: Category,
    /// The read/control verdict (`Illumination` / `DryRun`).
    pub control: Control,
}

/// Catalog key for a family category.
fn category_key(category: Category) -> &'static str {
    match category {
        Category::Light => "inspector.category_light",
        Category::Keypad => "inspector.category_keypad",
    }
}

/// Catalog key for a read/control verdict: confirmed protocol or plan only.
fn confirmation_key(control: Control) -> &'static str {
    match control {
        Control::Illumination => "inspector.confirmation_illumination",
        Control::DryRun => "inspector.confirmation_dry_run",
    }
}

/// Localized family category label.
fn category_label(category: Category) -> String {
    tr!(category_key(category)).to_string()
}

/// Localized confirmation/plan label for a family's control verdict.
fn confirmation_label(control: Control) -> String {
    tr!(confirmation_key(control)).to_string()
}

/// Identity rows for the `family` projection: category, marketed table name
/// and confirmation/plan verdict. A device no table claims says so once, with
/// "no verdict", instead of inventing a category.
fn family_rows(family: Option<InspectorFamily>) -> Vec<(&'static str, String)> {
    match family {
        Some(family) => vec![
            ("inspector.category", category_label(family.category)),
            ("inspector.family", family.name.to_string()),
            ("inspector.confirmation", confirmation_label(family.control)),
        ],
        None => vec![
            (
                "inspector.category",
                tr!("inspector.no_verdict").to_string(),
            ),
            (
                "inspector.confirmation",
                tr!("inspector.no_verdict").to_string(),
            ),
        ],
    }
}

/// Everything the inspector renders for the selected device, built once per
/// frame from the shared state without any device I/O.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct InspectorData {
    /// User-facing device name, or `None` when nothing is selected.
    pub name: Option<String>,
    /// Hardware model name, when a device is selected.
    pub model_name: Option<String>,
    /// Kind label key, rendered through `kind_label`.
    pub kind: Option<DeviceKind>,
    /// `046d:xxxx` identity, when any transport id is known.
    pub vid_pid: Option<String>,
    /// The identity-table family for the selected device - category and the
    /// read/control verdict from [`category::detect`] - `None` when the
    /// device's VID:PID belongs to no table ("нет вердикта").
    pub family: Option<InspectorFamily>,
    /// How the device is reached ("Bolt receiver · Slot 4", "UVC", ...).
    pub source: Option<String>,
    /// Masked serial, `None` when the snapshot carries none.
    pub serial: Option<String>,
    /// Firmware version when the snapshot carries one. The current device
    /// inventory has no firmware field, so this is `None` and renders as
    /// "no data" rather than a fabricated version.
    pub firmware: Option<String>,
    /// Battery reading, when the device reports one.
    pub battery: Option<String>,
    /// Health verdict over the battery reading; `None` when the device
    /// reports no battery at all.
    pub battery_health: Option<BatteryHealth>,
    /// Advice cards for the selected device from the embedded base.
    pub advice: advice::AdviceView,
    /// Channel state label ("Online" / "Offline").
    pub channel: Option<String>,
    /// Measured HID++ capabilities as stable feature names.
    pub capabilities: Vec<&'static str>,
    /// Slots of the receiver the selected device is paired to.
    pub slots: Vec<InspectorSlot>,
    /// Host cameras as `(name, occupied)` pairs (always present when listed).
    pub cameras: Vec<String>,
    /// Host capture endpoints (microphones and headset microphones).
    pub microphones: Vec<String>,
    /// Recognized Logitech gaming headsets attached to the host.
    pub headsets: Vec<String>,
}

impl InspectorData {
    /// Project the selected device and host lists from `state`.
    #[must_use]
    pub(crate) fn from_state(state: &AppState) -> Self {
        let Some(record) = state.current_record() else {
            return Self {
                cameras: camera_names(state),
                microphones: microphone_names(state),
                headsets: headset_names(state),
                ..Self::default()
            };
        };
        let firmware = None;
        let vid_pid = vid_pid(record);
        let family = usb_ids(record).and_then(|(vendor_id, product_id)| {
            category::detect(vendor_id, product_id).map(|detected| InspectorFamily {
                name: detected.name,
                category: detected.category,
                control: detected.control(),
            })
        });
        let battery_health = battery_health::health_of(record.battery.as_ref());
        let advice = advice::AdviceView::for_record(vid_pid.as_deref(), record);
        Self {
            name: Some(record.display_name.clone()),
            model_name: Some(record.model_name.clone()),
            kind: Some(record.kind),
            vid_pid,
            family,
            source: Some(source_label(record)),
            serial: record.serial_number.as_deref().map(mask_serial),
            firmware,
            battery: record.battery.as_ref().map(battery_label),
            battery_health,
            advice,
            channel: Some(if record.is_online() {
                tr!("inspector.channel_online").to_string()
            } else {
                tr!("inspector.channel_offline").to_string()
            }),
            capabilities: record
                .capabilities
                .as_ref()
                .map_or_else(Vec::new, capability_names),
            slots: receiver_slots(state, record)
                .map_or_else(Vec::new, |receiver| slots_of(receiver, state)),
            cameras: camera_names(state),
            microphones: microphone_names(state),
            headsets: headset_names(state),
        }
    }

    /// Whether a device is selected at all.
    #[must_use]
    pub(crate) fn has_device(&self) -> bool {
        self.name.is_some()
    }
}

/// `046d:xxxx` for the device, from its route, wireless PID, or model info.
fn vid_pid(record: &DeviceRecord) -> Option<String> {
    usb_ids(record).map(|(vendor_id, product_id)| format!("{vendor_id:04x}:{product_id:04x}"))
}

/// The USB identity (Logitech vendor id + product id) a route, wireless PID,
/// or model-info lookup ultimately resolves to - the bare pair the registry
/// tables answer from. `None` when the snapshot carries no identity at all.
fn usb_ids(record: &DeviceRecord) -> Option<(u16, u16)> {
    match record.route.as_ref() {
        Some(
            DeviceRoute::Direct {
                vendor_id,
                product_id,
            }
            | DeviceRoute::RawHid {
                vendor_id,
                product_id,
                ..
            },
        ) => Some((*vendor_id, *product_id)),
        Some(DeviceRoute::Bolt { .. } | DeviceRoute::Unifying { .. }) => {
            record.wpid.map(|pid| (LOGITECH_VENDOR_ID, pid))
        }
        None => {
            if record.kind == DeviceKind::Camera {
                // Cameras carry their USB product id in the model key (the
                // registry's 4-hex pid); the vendor is Logitech.
                u16::from_str_radix(&record.model_key, 16)
                    .ok()
                    .map(|pid| (LOGITECH_VENDOR_ID, pid))
            } else {
                record
                    .wpid
                    .or_else(|| {
                        record
                            .model_info
                            .as_ref()
                            .and_then(|info| info.model_ids.iter().copied().find(|pid| *pid != 0))
                    })
                    .map(|pid| (LOGITECH_VENDOR_ID, pid))
            }
        }
    }
}

/// How the device is reached, in the words the rest of the UI uses.
fn source_label(record: &DeviceRecord) -> String {
    if record.kind == DeviceKind::Camera {
        return "UVC".to_string();
    }
    let route = route_label(record);
    let route = match receiver_slot(record) {
        Some(slot) => format!(
            "{route} · {}",
            tr!("device.receiver_slot_number", number => slot.to_string())
        ),
        None => route,
    };
    match record.driver_id.as_deref() {
        Some(driver) => format!("{route} ({driver})"),
        None => route,
    }
}

fn route_label(record: &DeviceRecord) -> String {
    match record.route.as_ref() {
        Some(DeviceRoute::Bolt { .. }) => tr!("device.bolt_receiver").to_string(),
        Some(DeviceRoute::Unifying { .. }) => match record.receiver_brand {
            Some(ReceiverBrand::Nano) => tr!("device.nano_receiver").to_string(),
            Some(ReceiverBrand::Lightspeed) => tr!("device.lightspeed_receiver").to_string(),
            Some(ReceiverBrand::Bolt | ReceiverBrand::Unifying) | None => {
                tr!("device.unifying_receiver").to_string()
            }
        },
        Some(DeviceRoute::Direct { .. } | DeviceRoute::RawHid { .. }) => {
            tr!("device.direct_connection").to_string()
        }
        None => tr!("common.unavailable").to_string(),
    }
}

fn receiver_slot(record: &DeviceRecord) -> Option<u8> {
    matches!(
        record.route,
        Some(DeviceRoute::Bolt { .. } | DeviceRoute::Unifying { .. })
    )
    .then_some(record.slot)
}

/// Mask a serial: keep only the last four characters. The full serial is a
/// private field (`devinfo-contract` §4) and never leaves the snapshot.
fn mask_serial(serial: &str) -> String {
    let trimmed = serial.trim();
    let visible: String = trimmed
        .chars()
        .rev()
        .take(4)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if visible.is_empty() {
        tr!("inspector.serial_masked").to_string()
    } else if visible.len() == trimmed.chars().count() {
        visible
    } else {
        format!("…{visible}")
    }
}

/// Stable names of the HID++ capabilities the probe measured as present.
fn capability_names(caps: &Capabilities) -> Vec<&'static str> {
    let mut names = Vec::new();
    let mut push = |on: bool, name: &'static str| {
        if on {
            names.push(name);
        }
    };
    push(caps.buttons, "buttons");
    push(caps.pointer, "pointer");
    push(caps.lighting, "lighting");
    push(caps.scroll_inversion, "scroll_inversion");
    push(caps.hires_wheel, "hires_wheel");
    push(caps.thumbwheel, "thumbwheel");
    push(caps.haptic_feedback, "haptic_feedback");
    push(caps.haptic_panel, "haptic_panel");
    push(caps.dpi_gestures, "dpi_gestures");
    push(caps.fn_lock, "fn_lock");
    push(caps.os_layout, "os_layout");
    push(caps.report_rate, "report_rate");
    push(caps.backlight, "backlight");
    push(caps.easy_switch, "easy_switch");
    push(caps.virtual_thumbwheel, "virtual_thumbwheel");
    push(caps.pointer_scaling, "pointer_scaling");
    push(caps.force_sensing, "force_sensing");
    push(caps.disable_keys, "disable_keys");
    push(caps.onboard_profiles, "onboard_profiles");
    push(caps.button_spy, "button_spy");
    push(caps.sidetone, "sidetone");
    push(caps.g_keys, "g_keys");
    push(caps.m_keys, "m_keys");
    push(caps.macro_record, "macro_record");
    push(caps.change_host, "change_host");
    names
}

/// Battery reading in the vocabulary the inspector shows.
fn battery_label(battery: &BatteryInfo) -> String {
    let level = match (battery.percentage, battery.level) {
        (Some(pct), _) => format!("{pct}%"),
        (None, level) => match level {
            openlogi_core::device::BatteryLevel::Critical => {
                tr!("inspector.battery_level_critical").to_string()
            }
            openlogi_core::device::BatteryLevel::Low => tr!("inspector.battery_level_low").to_string(),
            openlogi_core::device::BatteryLevel::Good => tr!("inspector.battery_level_good").to_string(),
            openlogi_core::device::BatteryLevel::Full => tr!("inspector.battery_level_full").to_string(),
            openlogi_core::device::BatteryLevel::Unknown => {
                tr!("inspector.battery_level_unknown").to_string()
            }
        },
    };
    match battery.status {
        openlogi_core::device::BatteryStatus::Charging
        | openlogi_core::device::BatteryStatus::ChargingSlow
        | openlogi_core::device::BatteryStatus::Full => {
            format!("{level} · {}", tr!("inspector.battery_charging"))
        }
        _ => level,
    }
}

/// The receiver the selected device is paired to, if any.
fn receiver_slots<'a>(state: &'a AppState, record: &DeviceRecord) -> Option<&'a ReceiverSlots> {
    let key = record.record_key();
    state.receivers().iter().find(|receiver| {
        receiver.slots.iter().any(|slot| match &slot.occupant {
            SlotOccupant::Empty => false,
            SlotOccupant::Device { record_key, .. } => record_key.as_deref() == Some(key.as_str()),
            SlotOccupant::OldPairing { record_key, .. } => record_key == &key,
        })
    })
}

fn slots_of(receiver: &ReceiverSlots, state: &AppState) -> Vec<InspectorSlot> {
    receiver
        .slots
        .iter()
        .map(|slot| {
            let occupied = slot.occupant != SlotOccupant::Empty;
            InspectorSlot {
                number: slot.slot,
                name: slot.occupant.display_name(state.devices()).to_string(),
                occupied,
            }
        })
        .collect()
}

fn camera_names(state: &AppState) -> Vec<String> {
    state
        .devices()
        .iter()
        .filter(|record| record.kind == DeviceKind::Camera)
        .map(|record| record.display_name.clone())
        .collect()
}

fn microphone_names(state: &AppState) -> Vec<String> {
    state
        .camera_audio()
        .microphones()
        .iter()
        .map(|endpoint| endpoint.name.clone())
        .collect()
}

fn headset_names(state: &AppState) -> Vec<String> {
    state
        .camera_audio()
        .headsets()
        .iter()
        .map(|headset| headset.name.clone())
        .collect()
}

/// The inspector sidebar for the main window's right edge.
pub(crate) fn inspector_panel(
    window: &mut Window,
    search: &Entity<InputState>,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let pal = theme::palette(cx);
    let (data, tab) = AppState::try_read(cx).map_or_else(
        || (InspectorData::default(), InspectorTab::Overview),
        |state| (InspectorData::from_state(state), state.inspector_tab()),
    );
    let title = data
        .name
        .clone()
        .unwrap_or_else(|| tr!("inspector.no_device").to_string());

    v_flex()
        .debug_selector(|| "device-inspector".into())
        .id("device-inspector")
        .w(px(INSPECTOR_W))
        .h_full()
        .flex_shrink_0()
        .border_l_1()
        .border_color(pal.border)
        .bg(pal.panel)
        .child(
            h_flex()
                .flex_shrink_0()
                .w_full()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_2()
                .border_b_1()
                .border_color(pal.border)
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_subheading()
                        .child(tr!("inspector.title_for", name => title)),
                )
                .child(
                    BaseButton::new("device-inspector-close")
                        .debug_selector(|| "device-inspector-close".into())
                        .accessibility_label(tr!("inspector.hide"))
                        .text_caption()
                        .child(tr!("inspector.hide"))
                        .on_click(|_, _, cx| {
                            AppState::apply(cx, AppState::toggle_inspector);
                        }),
                ),
        )
        .child(inspector_tabs(tab, pal))
        .child(
            v_flex()
                .id("device-inspector-body")
                .flex_1()
                .min_h_0()
                .w_full()
                .overflow_y_scrollbar()
                .p_3()
                .gap_4()
                .when(tab == InspectorTab::Overview, |column| {
                    column
                        .when(!data.has_device(), |column| {
                            column.child(
                                div()
                                    .text_body()
                                    .text_color(pal.text_muted)
                                    .child(tr!("inspector.no_device")),
                            )
                        })
                        .when(data.has_device(), |column| {
                            column.child(identity_section(&data, pal))
                        })
                        .when(data.has_device(), |column| {
                            column.child(connection_section(&data, pal))
                        })
                        .when_some(data.battery_health.as_ref(), |column, health| {
                            column.child(battery_health::battery_health_section(health, pal))
                        })
                        .when(data.has_device(), |column| {
                            column.child(capabilities_section(&data, pal))
                        })
                        .when(data.has_device(), |column| {
                            column.child(slots_section(&data, pal))
                        })
                        .child(camera_audio_section(&data, pal))
                        .child(raw_hint(pal))
                })
                .when(tab == InspectorTab::Advice, |column| {
                    // A per-render `tr!` string keeps the placeholder current
                    // across a live language switch; the helper guards
                    // redundant re-renders.
                    localize_placeholder(search, tr!("inspector.advice_search"), window, cx);
                    // The field is the single source of the query text for
                    // this frame; the cards project the device identity.
                    let query = search.read(cx).value().to_string();
                    column.child(advice::advice_panel(search, &query, &data.advice, pal))
                }),
        )
}

/// The inspector's page switcher: the device overview and the advice page.
fn inspector_tabs(active: InspectorTab, pal: Palette) -> impl IntoElement {
    h_flex()
        .flex_shrink_0()
        .w_full()
        .px_3()
        .py_2()
        .border_b_1()
        .border_color(pal.border)
        .child(
            segment_track(pal)
                .w_full()
                .child(
                    segment(
                        "inspector-tab-overview",
                        active == InspectorTab::Overview,
                        pal,
                    )
                    .debug_selector(|| "inspector-tab-overview".into())
                    .flex_1()
                    .child(tr!("inspector.tab_overview"))
                    .on_click(|_, _, cx| {
                        AppState::apply(cx, |state| {
                            state.set_inspector_tab(InspectorTab::Overview)
                        });
                    }),
                )
                .child(
                    segment("inspector-tab-advice", active == InspectorTab::Advice, pal)
                        .debug_selector(|| "inspector-tab-advice".into())
                        .flex_1()
                        .child(tr!("inspector.tab_advice"))
                        .on_click(|_, _, cx| {
                            AppState::apply(cx, |state| {
                                state.set_inspector_tab(InspectorTab::Advice)
                            });
                        }),
                ),
        )
}

fn section(
    title: SharedString,
    pal: Palette,
    rows: impl IntoIterator<Item = (String, String)>,
) -> impl IntoElement {
    v_flex()
        .w_full()
        .gap_2()
        .child(div().text_caption().text_color(pal.text_muted).child(title))
        .children(rows.into_iter().map(move |(label, value)| {
            h_flex()
                .w_full()
                .items_start()
                .gap_3()
                .child(
                    div()
                        .w(px(88.))
                        .flex_shrink_0()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(label),
                )
                .child(div().flex_1().min_w_0().text_body().child(value))
        }))
}

fn identity_section(data: &InspectorData, pal: Palette) -> impl IntoElement {
    let mut rows = vec![(
        tr!("inspector.model").to_string(),
        data.model_name.clone().unwrap_or_default(),
    )];
    rows.push((
        tr!("inspector.kind").to_string(),
        data.kind.map_or_else(
            || tr!("inspector.no_data").to_string(),
            |kind| tr!(kind.translation_key()).to_string(),
        ),
    ));
    rows.push((
        tr!("inspector.vid_pid").to_string(),
        data.vid_pid
            .clone()
            .unwrap_or_else(|| tr!("inspector.no_data").to_string()),
    ));
    rows.extend(
        family_rows(data.family)
            .into_iter()
            .map(|(key, value)| (tr!(key).to_string(), value)),
    );
    rows.push((
        tr!("inspector.source").to_string(),
        data.source
            .clone()
            .unwrap_or_else(|| tr!("inspector.no_data").to_string()),
    ));
    rows.push((
        tr!("inspector.serial").to_string(),
        data.serial
            .clone()
            .unwrap_or_else(|| tr!("inspector.no_data").to_string()),
    ));
    rows.push((
        tr!("inspector.firmware").to_string(),
        data.firmware
            .clone()
            .unwrap_or_else(|| tr!("inspector.no_data").to_string()),
    ));
    section(tr!("inspector.identification"), pal, rows)
}

fn connection_section(data: &InspectorData, pal: Palette) -> impl IntoElement {
    let mut rows = vec![(
        tr!("inspector.transport").to_string(),
        data.source
            .clone()
            .unwrap_or_else(|| tr!("inspector.no_data").to_string()),
    )];
    rows.push((
        tr!("inspector.channel").to_string(),
        data.channel
            .clone()
            .unwrap_or_else(|| tr!("inspector.no_data").to_string()),
    ));
    rows.push((
        tr!("inspector.battery").to_string(),
        data.battery
            .clone()
            .unwrap_or_else(|| tr!("inspector.no_data").to_string()),
    ));
    section(tr!("inspector.connection"), pal, rows)
}

fn capabilities_section(data: &InspectorData, pal: Palette) -> impl IntoElement {
    let list = if data.capabilities.is_empty() {
        tr!("inspector.no_data").to_string()
    } else {
        data.capabilities.join(", ")
    };
    v_flex()
        .w_full()
        .gap_2()
        .child(
            div()
                .text_caption()
                .text_color(pal.text_muted)
                .child(tr!("inspector.capabilities")),
        )
        .child(div().text_body().child(list))
}

fn slots_section(data: &InspectorData, pal: Palette) -> impl IntoElement {
    let rows: Vec<(String, String)> = if data.slots.is_empty() {
        vec![(
            tr!("inspector.receiver_slots").to_string(),
            tr!("inspector.no_data").to_string(),
        )]
    } else {
        data.slots
            .iter()
            .map(|slot| {
                let value = if slot.occupied {
                    slot.name.clone()
                } else {
                    tr!("inspector.empty_slot").to_string()
                };
                (format!("{} {}", tr!("inspector.slot"), slot.number), value)
            })
            .collect()
    };
    section(tr!("inspector.receiver_slots"), pal, rows)
}

fn camera_audio_section(data: &InspectorData, pal: Palette) -> impl IntoElement {
    let list_or_none = |items: &[String]| {
        if items.is_empty() {
            tr!("inspector.none").to_string()
        } else {
            items.join(", ")
        }
    };
    section(
        tr!("inspector.camera_audio"),
        pal,
        [
            (
                tr!("inspector.cameras").to_string(),
                list_or_none(&data.cameras),
            ),
            (
                tr!("inspector.microphones").to_string(),
                list_or_none(&data.microphones),
            ),
            (
                tr!("inspector.headsets").to_string(),
                list_or_none(&data.headsets),
            ),
        ],
    )
}

fn raw_hint(pal: Palette) -> impl IntoElement {
    div()
        .text_caption()
        .text_color(pal.text_muted)
        .child(tr!("inspector.read_only"))
}

#[cfg(test)]
mod tests {
    use openlogi_core::config::Config;
    use openlogi_core::device::{BatteryInfo, BatteryLevel, BatteryStatus, Capabilities};

    use openlogi_device_registry::category::{Category, Control};

    use super::{
        InspectorData, InspectorFamily, battery_label, capability_names, category_key,
        confirmation_key, family_rows, mask_serial,
    };
    use crate::features::advice;
    use crate::services::assets::AssetResolver;
    use crate::services::i18n::LOCALE_LOCK;
    use crate::state::tests::direct_inventory;
    use crate::state::{AppState, Sources};

    fn no_device_state() -> AppState {
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        AppState::new(Sources::in_memory(
            Config::ephemeral(),
            &AssetResolver::new(),
            commands,
        ))
    }

    #[test]
    fn no_device_selected_yields_no_name_and_empty_sections() {
        let data = InspectorData::from_state(&no_device_state());
        assert!(!data.has_device());
        assert_eq!(data.name, None);
        assert!(data.slots.is_empty());
        assert!(data.capabilities.is_empty());
        assert!(data.cameras.is_empty());
        assert!(data.microphones.is_empty());
        assert!(data.headsets.is_empty());
        assert_eq!(data.battery_health, None);
        assert!(data.advice.cards.is_empty());
        assert_eq!(data.advice.error, None);
    }

    #[test]
    fn the_inspector_tab_switches_and_announces_the_change() {
        use crate::state::{InspectorTab, StateEvent};

        let mut state = no_device_state();
        assert_eq!(state.inspector_tab(), InspectorTab::Overview);
        let events = state.set_inspector_tab(InspectorTab::Advice);
        assert!(events.contains(&StateEvent::InspectorChanged));
        assert_eq!(state.inspector_tab(), InspectorTab::Advice);
        // Setting the page that is already active announces nothing.
        assert!(state.set_inspector_tab(InspectorTab::Advice).is_empty());
        let events = state.set_inspector_tab(InspectorTab::Overview);
        assert!(events.contains(&StateEvent::InspectorChanged));
        assert_eq!(state.inspector_tab(), InspectorTab::Overview);
    }

    #[test]
    fn the_g502x_inspector_projects_advice_and_battery_health() {
        use openlogi_core::battery_health::BatteryHealthVerdict;
        use openlogi_core::device::{
            BatteryInfo, BatteryLevel, BatteryStatus, DeviceInventory, DeviceKind, PairedDevice,
            ReceiverInfo,
        };

        let resolver = AssetResolver::new();
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let inventory = DeviceInventory {
            receiver: ReceiverInfo {
                name: "Logi Bolt Receiver".into(),
                vendor_id: 0x046d,
                product_id: 0xc548,
                unique_id: Some("bolt-uid".into()),
            },
            paired: vec![PairedDevice {
                slot: 1,
                codename: Some("G502 X LS".into()),
                wpid: Some(0x409f),
                kind: DeviceKind::Mouse,
                online: true,
                battery: Some(BatteryInfo {
                    percentage: Some(64),
                    level: BatteryLevel::Good,
                    status: BatteryStatus::Discharging,
                }),
                model_info: None,
                capabilities: None,
                settings_revision: 0,
                hidpp10: true,
            }],
        };
        let state = AppState::new(Sources {
            inventories: std::slice::from_ref(&inventory),
            ..Sources::in_memory(Config::ephemeral(), &resolver, commands)
        });

        let data = InspectorData::from_state(&state);
        // The embedded base matched the mouse by its wireless vid:pid.
        assert_eq!(data.advice.error, None);
        assert!(!data.advice.cards.is_empty(), "g502x advice is embedded");
        assert!(
            data.advice.cards.iter().all(|card| card.device == "g502x"),
            "only the matched device's advice cards are shown"
        );
        assert!(
            data.advice
                .cards
                .iter()
                .any(|card| card.topic == "DPI" && !card.steps.is_empty()),
            "cards carry the topic, answer and steps"
        );
        // The advice page's search filters this same projection: a query
        // keeps the matching cards, a meaningless one keeps none.
        let filtered = advice::filter_cards(&data.advice.cards, "dpi");
        assert!(!filtered.is_empty(), "the g502x base answers a DPI query");
        assert!(
            filtered
                .iter()
                .all(|card| card.answer.to_lowercase().contains("0x2202")
                    || card.question.to_lowercase().contains("dpi")),
            "only the DPI answer survives the query"
        );
        assert!(advice::filter_cards(&data.advice.cards, "zzz-no-such-advice").is_empty());
        // The reading yields a verdict; the inventory carries no voltage, so
        // the core module honestly says `Unknown`.
        let health = data.battery_health.expect("a reading yields a verdict");
        assert_eq!(health.verdict, BatteryHealthVerdict::Unknown);
        assert_eq!(health.level_pct, 64);
    }

    #[test]
    fn serial_is_masked_to_its_last_four_characters() {
        assert_eq!(mask_serial("ABC123456789"), "…6789");
        assert_eq!(mask_serial("1234"), "1234");
    }

    #[test]
    fn capability_names_list_only_measured_features() {
        let caps = Capabilities {
            buttons: true,
            pointer: true,
            sidetone: true,
            ..Capabilities::default()
        };
        assert_eq!(
            capability_names(&caps),
            vec!["buttons", "pointer", "sidetone"]
        );
    }

    #[test]
    fn category_keys_cover_both_standalone_families() {
        assert_eq!(category_key(Category::Light), "inspector.category_light");
        assert_eq!(category_key(Category::Keypad), "inspector.category_keypad");
    }

    #[test]
    fn confirmation_keys_distinguish_confirmed_protocol_from_plan() {
        assert_eq!(
            confirmation_key(Control::Illumination),
            "inspector.confirmation_illumination"
        );
        assert_eq!(
            confirmation_key(Control::DryRun),
            "inspector.confirmation_dry_run"
        );
    }

    #[test]
    fn family_rows_render_category_family_and_confirmation() {
        let light = InspectorFamily {
            name: "Litra Glow",
            category: Category::Light,
            control: Control::Illumination,
        };
        let rows = family_rows(Some(light));
        assert_eq!(
            rows.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
            vec![
                "inspector.category",
                "inspector.family",
                "inspector.confirmation"
            ]
        );
        assert_eq!(rows[0].1, tr!("inspector.category_light").to_string());
        assert_eq!(rows[1].1, "Litra Glow");
        assert_eq!(
            rows[2].1,
            tr!("inspector.confirmation_illumination").to_string()
        );

        let keypad = InspectorFamily {
            name: "MX Creative Keypad",
            category: Category::Keypad,
            control: Control::DryRun,
        };
        let rows = family_rows(Some(keypad));
        assert_eq!(rows[0].1, tr!("inspector.category_keypad").to_string());
        assert_eq!(rows[2].1, tr!("inspector.confirmation_dry_run").to_string());
    }

    #[test]
    fn family_rows_say_no_verdict_for_an_unclaimed_identity() {
        let rows = family_rows(None);
        assert_eq!(rows.len(), 2);
        assert!(
            rows.iter()
                .all(|(_, value)| value == &tr!("inspector.no_verdict").to_string()),
            "an unclaimed identity never invents a category or verdict"
        );
    }

    #[test]
    fn the_selected_device_projects_identity_from_the_snapshot() {
        let resolver = AssetResolver::new();
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let inventory = direct_inventory([0xa3, 0x93, 0xca, 0xe0]);
        let state = AppState::new(Sources {
            inventories: std::slice::from_ref(&inventory),
            ..Sources::in_memory(Config::ephemeral(), &resolver, commands)
        });

        let data = InspectorData::from_state(&state);
        assert!(data.has_device());
        assert!(data.name.is_some());
        assert_eq!(data.vid_pid.as_deref(), Some("046d:b023"));
        assert_eq!(
            data.family, None,
            "an identity no registry table claims gets no verdict"
        );
        assert_eq!(data.firmware, None, "the snapshot carries no firmware");
        assert!(
            data.slots.is_empty(),
            "a direct device has no receiver slots"
        );
        assert!(data.capabilities.contains(&"buttons"));
        assert!(data.capabilities.contains(&"pointer"));
        assert!(data.source.is_some());
        assert!(data.channel.is_some());
    }

    #[test]
    fn a_wireless_device_takes_vid_pid_from_the_logitech_vendor_and_wpid() {
        use openlogi_core::device::{DeviceInventory, DeviceKind, PairedDevice, ReceiverInfo};

        let resolver = AssetResolver::new();
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let inventory = DeviceInventory {
            receiver: ReceiverInfo {
                name: "Logi Bolt Receiver".into(),
                vendor_id: 0x046d,
                product_id: 0xc548,
                unique_id: Some("bolt-uid".into()),
            },
            paired: vec![PairedDevice {
                slot: 1,
                codename: Some("G502 X LS".into()),
                wpid: Some(0x409f),
                kind: DeviceKind::Mouse,
                online: true,
                battery: None,
                model_info: None,
                capabilities: None,
                settings_revision: 0,
                hidpp10: true,
            }],
        };
        let state = AppState::new(Sources {
            inventories: std::slice::from_ref(&inventory),
            ..Sources::in_memory(Config::ephemeral(), &resolver, commands)
        });

        let data = InspectorData::from_state(&state);
        assert_eq!(data.vid_pid.as_deref(), Some("046d:409f"));
        // The Bolt receiver advertises six pairing slots: one occupied, five
        // empty ones still rendered.
        assert_eq!(data.slots.len(), 6);
        assert_eq!(data.slots[0].number, 1);
        assert!(data.slots[0].occupied);
        assert_eq!(data.slots[0].name, "G502 X LS");
        assert!(data.slots[1..].iter().all(|slot| !slot.occupied));
        assert!(data.source.is_some());
    }

    /// The Litra family member the task names: a standalone light the agent
    /// reads over its raw-HID node. The inspector shows what the snapshot
    /// already holds — name, `046d:c900`, the light kind — and never opens a
    /// device channel of its own.
    #[test]
    fn the_litra_light_projects_name_vid_pid_and_kind_read_only() {
        use openlogi_core::device::{DeviceKind, RawDeviceAddress, StandaloneDevice};

        let resolver = AssetResolver::new();
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let light = StandaloneDevice {
            address: RawDeviceAddress {
                vendor_id: 0x046d,
                product_id: 0xc900,
                usage_page: 0xff43,
                usage_id: 0x0202,
                identity: "serial:glow-1".into(),
            },
            display_name: "Litra Glow".into(),
            manufacturer: Some("Logitech".into()),
            serial_number: Some("glow-1".into()),
            unit_id: [0; 4],
            kind: DeviceKind::Light,
            online: true,
            capabilities: None,
            light_capabilities: None,
            driver_id: "litra".into(),
            registry_model_id: Some("8c900".into()),
        };
        let state = AppState::new(Sources {
            standalone: std::slice::from_ref(&light),
            ..Sources::in_memory(Config::ephemeral(), &resolver, commands)
        });

        let data = InspectorData::from_state(&state);
        assert!(data.has_device());
        assert_eq!(data.name.as_deref(), Some("Litra Glow"));
        assert_eq!(data.vid_pid.as_deref(), Some("046d:c900"));
        assert_eq!(data.kind, Some(DeviceKind::Light));
        let family = data.family.expect("the Litra identity has a table verdict");
        assert_eq!(family.name, "Litra Glow");
        assert_eq!(family.category, Category::Light);
        assert_eq!(family.control, Control::Illumination);
        assert!(data.source.is_some());
        assert!(data.channel.is_some());
        // The light's own HID++ capability node is not in the snapshot, so the
        // measured list stays empty; the serial is masked, and firmware stays
        // "no data" rather than a fabricated version.
        assert!(data.capabilities.is_empty());
        assert_ne!(data.serial.as_deref(), Some("glow-1"));
        assert_eq!(data.firmware, None);
        assert!(data.slots.is_empty());
    }

    /// The MX Creative Keypad is the number-pad family's representative: a
    /// direct, wired node whose identity comes from the crate's tables.
    #[test]
    fn the_keypad_projects_name_vid_pid_and_kind_read_only() {
        use openlogi_core::device::{DeviceInventory, DeviceKind, PairedDevice, ReceiverInfo};

        let resolver = AssetResolver::new();
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let inventory = DeviceInventory {
            receiver: ReceiverInfo {
                name: "MX Creative Keypad".into(),
                vendor_id: 0x046d,
                product_id: 0xc354,
                unique_id: None,
            },
            paired: vec![PairedDevice {
                slot: openlogi_core::hid::DIRECT_DEVICE_INDEX,
                codename: Some("MX Creative Keypad".into()),
                wpid: None,
                kind: DeviceKind::Numpad,
                online: true,
                battery: None,
                model_info: None,
                capabilities: None,
                settings_revision: 0,
                hidpp10: false,
            }],
        };
        let state = AppState::new(Sources {
            inventories: std::slice::from_ref(&inventory),
            ..Sources::in_memory(Config::ephemeral(), &resolver, commands)
        });

        let data = InspectorData::from_state(&state);
        assert!(data.has_device());
        assert_eq!(data.name.as_deref(), Some("MX Creative Keypad"));
        assert_eq!(data.vid_pid.as_deref(), Some("046d:c354"));
        assert_eq!(data.kind, Some(DeviceKind::Numpad));
        let family = data
            .family
            .expect("the keypad identity has a table verdict");
        assert_eq!(family.name, "MX Creative Keypad");
        assert_eq!(family.category, Category::Keypad);
        assert_eq!(family.control, Control::DryRun);
        assert!(data.source.is_some());
        assert!(data.slots.is_empty(), "a direct pad has no receiver slots");
    }

    /// A battery level reads in the current locale, so a Russian UI never
    /// mixes an English rank into «Батарея: …».
    #[test]
    fn the_battery_level_reads_in_the_current_locale() {
        let _locale = LOCALE_LOCK.lock().unwrap();
        let low = BatteryInfo {
            percentage: None,
            level: BatteryLevel::Low,
            status: BatteryStatus::Discharging,
        };
        rust_i18n::set_locale("en");
        assert_eq!(battery_label(&low), "Low");
        rust_i18n::set_locale("ru");
        assert_eq!(battery_label(&low), "Низкий");

        // A percentage reading wins over the level and needs no translation.
        rust_i18n::set_locale("ru");
        let charging = BatteryInfo {
            percentage: Some(64),
            level: BatteryLevel::Low,
            status: BatteryStatus::Charging,
        };
        assert_eq!(battery_label(&charging), "64% · заряжается");
    }
}
