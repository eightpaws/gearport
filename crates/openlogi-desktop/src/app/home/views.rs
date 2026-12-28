//! Switchable grid, list, and carousel layouts for the Home device gallery.
//!
//! The grid and list layouts render the unified, grouped device list
//! ([`super::unified`]) covering HID++ devices, receivers, cameras and the host
//! `camera_audio` inventory. The carousel remains the compact record browser.

use crate::ui::theme::FocusRingStyle as _;
use gpui::{
    AnyElement, App, Context, ElementId, InteractiveElement, IntoElement, ParentElement, Pixels,
    Rems, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled, Window, div,
    prelude::FluentBuilder as _, px, rems, rgb,
};
use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::{
    IconName, Selectable as _, Sizable as _,
    button::{Button, ButtonGroup, ButtonVariants as _},
    h_flex,
    menu::ContextMenuExt as _,
    scroll::ScrollableElement as _,
    v_flex,
};
use openlogi_core::config::DeviceViewMode;
use openlogi_core::device::DeviceKind;

use super::unified::{self, DeviceGroup, UnifiedItem};
use super::{
    AppView, Connectivity, battery_reading, connection_summary, connection_view,
    custom_model_subtitle, device_card, device_image, device_menu, device_menu_button, device_ring,
    keyboard_glow, kind_badge,
};
use crate::app::widgets::agent_live;
use crate::state::{AppState, DeviceRecord, ReceiverSlot, SlotOccupant, StateEvents};
use crate::ui::battery::{BatteryIndicator, battery_charging_no_reading, value_label};
use crate::ui::carousel::Carousel;
use crate::ui::theme::{self, ContentWidth, Palette, SelectableStyle as _, Typography as _};

pub(super) fn device_view_switcher(
    current: DeviceViewMode,
    view: gpui::Entity<AppView>,
) -> impl IntoElement {
    /// Grid / list / carousel as one segmented control. The chosen segment
    /// takes `SelectableStyle::selected_segment` like the app's other
    /// segmented controls, which reads the theme at render time. Not a stock
    /// `Toggle`: it hovers with the fill it marks its checked state with, so a
    /// hovered mode would look selected too.
    #[derive(IntoElement)]
    struct Switcher {
        current: DeviceViewMode,
        view: gpui::Entity<AppView>,
    }

    impl RenderOnce for Switcher {
        fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
            const MODES: [DeviceViewMode; 3] = [
                DeviceViewMode::Grid,
                DeviceViewMode::List,
                DeviceViewMode::Carousel,
            ];
            let Self { current, view } = self;
            let segment = |mode: DeviceViewMode| {
                let (id, icon, tooltip) = match mode {
                    DeviceViewMode::Grid => (
                        "device-view-grid",
                        IconName::LayoutDashboard,
                        tr!("common.grid"),
                    ),
                    DeviceViewMode::List => {
                        ("device-view-list", IconName::Menu, tr!("common.list"))
                    }
                    DeviceViewMode::Carousel => (
                        "device-view-carousel",
                        IconName::GalleryVerticalEnd,
                        tr!("common.carousel"),
                    ),
                };
                let selected = current == mode;
                Button::new(id)
                    .icon(icon)
                    .accessibility_label(tooltip.clone())
                    .tooltip(tooltip)
                    .selected(selected)
                    .selected_segment(selected, cx)
            };

            ButtonGroup::new("device-view")
                .outline()
                .small()
                .children(MODES.map(segment))
                .on_click(move |clicks, _, cx| {
                    let Some(&mode) = clicks.first().and_then(|&index| MODES.get(index)) else {
                        return;
                    };
                    if mode == current {
                        return;
                    }
                    AppState::apply(cx, |state| state.commit_device_view_mode(mode));
                    view.update(cx, |_, cx| cx.notify());
                })
        }
    }

    Switcher { current, view }
}

/// Gap between gallery cards.
const GALLERY_GAP: Rems = rems(1.);
/// Inset of the grid from the window edges.
const GALLERY_PAD: Rems = rems(1.5);
/// Most cards a grid row holds; a wider window centres the grid instead.
const GALLERY_MAX_COLUMNS: u16 = 3;
/// Fixed carousel width: three cards plus navigation fit the default window.
const CAROUSEL_CARD_W: Rems = rems(21.25);

/// Render the persisted Home layout. Grid and list show the unified grouped
/// catalog; carousel keeps its compact record browser.
pub(in crate::app) fn device_gallery(window: &Window, cx: &mut Context<AppView>) -> AnyElement {
    let mode = AppState::try_read(cx).map_or(DeviceViewMode::Grid, |state| {
        state.app_settings().device_view_mode
    });
    match mode {
        DeviceViewMode::Grid => device_grid(window, cx).into_any_element(),
        DeviceViewMode::List => device_list(cx).into_any_element(),
        DeviceViewMode::Carousel => device_carousel(cx).into_any_element(),
    }
}

/// Connected devices first, preserving AppState's deterministic route order
/// within the connected and offline groups.
pub(in crate::app) fn ordered_device_indices(records: &[DeviceRecord]) -> Vec<usize> {
    let mut indices: Vec<_> = (0..records.len()).collect();
    indices.sort_by_key(|index| !records[*index].is_online());
    indices
}

/// Columns of the Home grid across `width`: as many minimum-width cards as
/// fit, capped at [`GALLERY_MAX_COLUMNS`], and never none.
fn grid_columns(width: Pixels, rem: Pixels) -> u16 {
    let card = theme::GALLERY_CARD_MIN_W.to_pixels(rem);
    let gap = GALLERY_GAP.to_pixels(rem);
    (2..=GALLERY_MAX_COLUMNS)
        .rev()
        .find(|&n| card * f32::from(n) + gap * f32::from(n - 1) <= width)
        .unwrap_or(1)
}

/// Group heading with a stable debug selector for tests.
fn section_heading(group: DeviceGroup, pal: Palette) -> impl IntoElement {
    div()
        .debug_selector(move || format!("device-group-{}", group.key()))
        .text_caption()
        .text_color(pal.text_muted)
        .child(tr!(group.title_key()))
}

fn device_grid(window: &Window, cx: &mut Context<AppView>) -> impl IntoElement {
    let view = cx.entity();
    let pal = theme::palette(cx);
    let rem = window.rem_size();
    let columns = grid_columns(
        window.viewport_size().width - GALLERY_PAD.to_pixels(rem) * 2.,
        rem,
    );
    let max_w = rems(
        f32::from(columns) * theme::GALLERY_CARD_MAX_W.0 + f32::from(columns - 1) * GALLERY_GAP.0,
    );
    let mut position = 0usize;
    let sections = AppState::try_read(cx).map_or_else(Vec::new, |state| {
        let active_idx = state.selected_device_index().unwrap_or(0);
        unified::unified_sections(state)
            .into_iter()
            .map(|section| {
                let mut cards: Vec<AnyElement> = Vec::new();
                let mut extra: Vec<AnyElement> = Vec::new();
                for item in &section.items {
                    let item_position = position;
                    position += 1;
                    match item {
                        UnifiedItem::Device { index } => {
                            let idx = *index;
                            let card = device_card_element(
                                state,
                                idx,
                                active_idx,
                                view.clone(),
                                pal,
                            )
                            .debug_selector(move || format!("home-grid-card-{item_position}"))
                            .context_menu(device_menu(&state.devices()[idx]));
                            cards.push(card.into_any_element());
                        }
                        UnifiedItem::Receiver { index } => {
                            extra.push(
                                receiver_row(state, *index, view.clone(), pal).into_any_element(),
                            );
                        }
                        UnifiedItem::Microphone { index } => {
                            let name = state.camera_audio().microphones()[*index].name.clone();
                            extra.push(
                                audio_row(
                                    name,
                                    tr!("device_list.microphone").to_string(),
                                    item_position,
                                    pal,
                                )
                                .into_any_element(),
                            );
                        }
                        UnifiedItem::Headset { index } => {
                            let headset = &state.camera_audio().headsets()[*index];
                            extra.push(
                                audio_row(
                                    headset.name.clone(),
                                    tr!("device.headset").to_string(),
                                    item_position,
                                    pal,
                                )
                                .into_any_element(),
                            );
                        }
                    }
                }
                v_flex()
                    .w_full()
                    .max_w(max_w)
                    .gap_2()
                    .child(section_heading(section.group, pal))
                    .when(!cards.is_empty(), |this| {
                        this.child(
                            div()
                                .grid()
                                .grid_cols(columns)
                                .w_full()
                                .gap(GALLERY_GAP)
                                .children(cards),
                        )
                    })
                    .when(!extra.is_empty(), |this| {
                        this.child(v_flex().w_full().gap_2().children(extra))
                    })
                    .into_any_element()
            })
            .collect()
    });

    v_flex()
        .flex_1()
        .w_full()
        .min_h_0()
        .items_center()
        .overflow_y_scrollbar()
        .p(GALLERY_PAD)
        .gap_4()
        .children(sections)
}

fn device_list(cx: &mut Context<AppView>) -> impl IntoElement {
    let view = cx.entity();
    let pal = theme::palette(cx);
    let mut position = 0usize;
    let sections = AppState::try_read(cx).map_or_else(Vec::new, |state| {
        let active_idx = state.selected_device_index().unwrap_or(0);
        unified::unified_sections(state)
            .into_iter()
            .map(|section| {
                let mut rows: Vec<AnyElement> = Vec::new();
                for item in &section.items {
                    let item_position = position;
                    position += 1;
                    let row = match item {
                        UnifiedItem::Device { index } => {
                            let idx = *index;
                            device_list_row(
                                state,
                                idx,
                                active_idx,
                                view.clone(),
                                pal,
                                item_position,
                            )
                            .context_menu(device_menu(&state.devices()[idx]))
                            .into_any_element()
                        }
                        UnifiedItem::Receiver { index } => {
                            receiver_row(state, *index, view.clone(), pal).into_any_element()
                        }
                        UnifiedItem::Microphone { index } => {
                            let name = state.camera_audio().microphones()[*index].name.clone();
                            audio_row(
                                name,
                                tr!("device_list.microphone").to_string(),
                                item_position,
                                pal,
                            )
                            .into_any_element()
                        }
                        UnifiedItem::Headset { index } => {
                            let headset = &state.camera_audio().headsets()[*index];
                            audio_row(
                                headset.name.clone(),
                                tr!("device.headset").to_string(),
                                item_position,
                                pal,
                            )
                            .into_any_element()
                        }
                    };
                    rows.push(row);
                }
                v_flex()
                    .w_full()
                    .gap_2()
                    .child(section_heading(section.group, pal))
                    .children(rows)
                    .into_any_element()
            })
            .collect()
    });

    v_flex()
        .flex_1()
        .w_full()
        .min_h_0()
        .items_center()
        .overflow_y_scrollbar()
        .p_4()
        .child(
            v_flex()
                .w_full()
                .max_w(ContentWidth::ExtraLarge.rems())
                .gap_4()
                .children(sections),
        )
}

fn device_carousel(cx: &mut Context<AppView>) -> impl IntoElement {
    let view = cx.entity();
    let (order, selected) = AppState::try_read(cx).map_or_else(
        || (Vec::new(), 0),
        |state| {
            let active_idx = state.selected_device_index().unwrap_or(0);
            let order = ordered_device_indices(state.devices());
            let selected = order.iter().position(|idx| *idx == active_idx).unwrap_or(0);
            (order, selected)
        },
    );
    let render_order = order.clone();
    let select_order = order.clone();

    // Top-aligned like the grid: the row's own vertical padding brings the
    // cards level with the grid's inset.
    v_flex().flex_1().w_full().min_h_0().pt_2().child(
        Carousel::new("device-carousel", CAROUSEL_CARD_W)
            .len(order.len())
            .selected(selected)
            .gap(GALLERY_GAP)
            .render_item(move |position, _, _, cx| {
                let pal = theme::palette(cx);
                let Some(state) = AppState::try_read(cx) else {
                    return div().into_any_element();
                };
                let Some(&idx) = render_order.get(position) else {
                    return div().into_any_element();
                };
                let active_idx = state.selected_device_index().unwrap_or(0);
                device_card_element(state, idx, active_idx, view.clone(), pal)
                    .context_menu(device_menu(&state.devices()[idx]))
                    .into_any_element()
            })
            .on_select(cx.listener(move |_, position: &usize, _, cx| {
                let Some(&idx) = select_order.get(*position) else {
                    return;
                };
                AppState::apply(cx, |state| state.select_device(idx));
                AppState::load_current_device_reads(cx);
            })),
    )
}

fn device_card_element(
    state: &AppState,
    idx: usize,
    active_idx: usize,
    view: gpui::Entity<AppView>,
    pal: Palette,
) -> BaseButton {
    let record = &state.devices()[idx];
    let active = idx == active_idx;
    let connectivity = Connectivity::new(record.is_online(), agent_live(state));
    let enabled = state.device_enabled(&record.config_key);
    let light_enabled =
        record.kind == DeviceKind::Light && state.light_enabled_for(&record.device_key());
    let light_settings = state.light_for(&record.device_key());
    let glow = keyboard_glow(state, record);

    let card = device_card(
        record,
        connectivity,
        state.offline_connection(record),
        enabled,
        glow,
        light_enabled,
        light_settings,
        pal,
    );
    device_entry_interaction(card, record, connectivity, active, enabled, view, pal)
}

/// The selection mark, states, accessibility, and click shared by a gallery
/// card and a list row, so the two layouts open and announce a device the same
/// way.
fn device_entry_interaction(
    entry: BaseButton,
    record: &DeviceRecord,
    connectivity: Connectivity,
    active: bool,
    enabled: bool,
    view: gpui::Entity<AppView>,
    pal: Palette,
) -> BaseButton {
    let record_key = record.record_key();
    entry
        // The disabled ring outranks the selection mark: a disabled active
        // device keeps reading as disabled.
        .when(active && enabled, |entry| {
            entry.selected_border(true, pal).selected_fill(true)
        })
        .active(gpui::Styled::shadow_2xs)
        .accessibility_label(record.display_name.clone())
        .aria_description(device_accessibility_description(record, connectivity))
        .aria_selected(active)
        .cursor_pointer()
        .hover(move |entry| entry.border_color(rgb(theme::ACCENT_BLUE)).shadow_sm())
        .focus_visible(move |entry| entry.focus_ring(pal))
        .on_click(move |_, _, cx| {
            view.update(cx, |this, cx| {
                this.open_device(record_key.clone(), cx);
            });
        })
}

/// A list row selects the device for the inspector instead of navigating away;
/// its Details button opens the full device page.
fn device_list_interaction(
    entry: BaseButton,
    record: &DeviceRecord,
    connectivity: Connectivity,
    active: bool,
    enabled: bool,
    pal: Palette,
) -> BaseButton {
    let record_key = record.record_key();
    entry
        .when(active && enabled, |entry| {
            entry.selected_border(true, pal).selected_fill(true)
        })
        .active(gpui::Styled::shadow_2xs)
        .accessibility_label(record.display_name.clone())
        .aria_description(device_accessibility_description(record, connectivity))
        .aria_selected(active)
        .cursor_pointer()
        .hover(move |entry| entry.border_color(rgb(theme::ACCENT_BLUE)).shadow_sm())
        .focus_visible(move |entry| entry.focus_ring(pal))
        .on_click(move |_, _, cx| {
            select_record_by_key(cx, &record_key);
        })
}

/// Select the device a unified-list row or receiver slot names, so the
/// inspector follows the click. Emits `DeviceSelected` through `AppState`.
fn select_record_by_key(cx: &mut App, record_key: &str) {
    AppState::apply(cx, |state| {
        let Some(index) = state
            .devices()
            .iter()
            .position(|record| record.record_key() == record_key)
        else {
            return StateEvents::none();
        };
        state.select_device(index)
    });
    AppState::load_current_device_reads(cx);
}

fn device_list_row(
    state: &AppState,
    idx: usize,
    active_idx: usize,
    view: gpui::Entity<AppView>,
    pal: Palette,
    position: usize,
) -> BaseButton {
    const PHOTO_H: f32 = 68.;
    let record = &state.devices()[idx];
    let active = idx == active_idx;
    let connectivity = Connectivity::new(record.is_online(), agent_live(state));
    let enabled = state.device_enabled(&record.config_key);
    let light_enabled =
        record.kind == DeviceKind::Light && state.light_enabled_for(&record.device_key());
    let light_settings = state.light_for(&record.device_key());
    let glow = keyboard_glow(state, record);
    let record_key = record.record_key();
    let details_view = view.clone();

    let row = BaseButton::new((ElementId::from("device-list-row"), record.record_key()))
        .debug_selector(move || format!("home-list-row-{position}"))
        .w_full()
        .min_h(px(96.))
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .py_2()
        .rounded(pal.card_radius)
        .border_1()
        .border_color(device_ring(enabled))
        .bg(pal.panel)
        .shadow_xs()
        .child(
            div()
                .relative()
                .w(px(120.))
                .h(px(PHOTO_H))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .opacity(if record.is_online() { 1. } else { 0.38 })
                .when_some(glow, |this, (geom, color)| {
                    this.child(super::glow_canvas(geom, color))
                })
                .child(device_image(record, light_enabled, light_settings, pal)),
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_1p5()
                .child(
                    h_flex()
                        .min_w_0()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .truncate()
                                .text_subheading()
                                .child(record.display_name.clone()),
                        )
                        .child(kind_badge(record.kind, pal)),
                )
                .when_some(custom_model_subtitle(record), |column, model| {
                    column.child(
                        div()
                            .truncate()
                            .text_caption()
                            .text_color(pal.text_muted)
                            .child(model),
                    )
                })
                .child(connection_view(
                    record,
                    connectivity,
                    pal,
                    state.offline_connection(record),
                )),
        )
        .child(
            v_flex()
                .min_w(rems(8.25))
                .flex_none()
                .items_end()
                .gap_2()
                .when_some(record.battery.as_ref(), |this, battery| {
                    this.child(battery_reading(
                        BatteryIndicator::status(battery, record.is_online()),
                        connectivity,
                    ))
                })
                .when(record.persistent, |this| {
                    this.child(device_menu_button(record, pal))
                })
                .child(
                    Button::new((ElementId::from("device-list-details"), record_key.clone()))
                        .ghost()
                        .small()
                        .label(tr!("device_list.details"))
                        .debug_selector(move || format!("home-list-details-{position}"))
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            let record_key = record_key.clone();
                            details_view.update(cx, |this, cx| {
                                this.open_device(record_key, cx);
                            });
                        }),
                ),
        );
    device_list_interaction(row, record, connectivity, active, enabled, pal)
}

/// A receiver card: identity, capacity and every pairing slot. Occupied slots
/// that belong to a listed device select that device for the inspector.
fn receiver_row(
    state: &AppState,
    index: usize,
    view: gpui::Entity<AppView>,
    pal: Palette,
) -> impl IntoElement {
    let receiver = &state.receivers()[index];
    let title = unified::receiver_title(receiver);
    let vid_pid = unified::receiver_vid_pid(receiver);
    let used = receiver.used().to_string();
    let usage = match receiver.capacity {
        Some(total) => tr!(
            "receivers.slots_used",
            used => used,
            total => total.to_string()
        ),
        None => tr!("receivers.slots_occupied", used => used),
    };
    let slots: Vec<AnyElement> = receiver
        .slots
        .iter()
        .map(|slot| receiver_slot(state, index, slot, view.clone(), pal).into_any_element())
        .collect();
    v_flex()
        .debug_selector(move || format!("device-receiver-{index}"))
        .w_full()
        .p_4()
        .rounded(pal.card_radius)
        .border_1()
        .border_color(pal.border)
        .bg(pal.panel)
        .shadow_xs()
        .gap_2()
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .items_center()
                .gap_2()
                .child(div().truncate().text_subheading().child(title))
                .child(
                    div()
                        .flex_none()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(vid_pid),
                )
                .child(
                    div()
                        .ml_auto()
                        .flex_none()
                        .text_caption()
                        .text_color(pal.text_muted)
                        .child(usage),
                ),
        )
        .child(
            h_flex()
                .w_full()
                .flex_wrap()
                .gap_2()
                .children(slots),
        )
}

fn receiver_slot(
    state: &AppState,
    receiver_index: usize,
    slot: &ReceiverSlot,
    _view: gpui::Entity<AppView>,
    pal: Palette,
) -> impl IntoElement {
    let number = slot.slot;
    let label = tr!("device.receiver_slot_number", number => number.to_string());
    let occupant_name = match &slot.occupant {
        SlotOccupant::Empty => tr!("receivers.empty_slot").to_string(),
        _ => slot.occupant.display_name(state.devices()).to_string(),
    };
    let record_key = match &slot.occupant {
        SlotOccupant::Device {
            record_key: Some(key),
            ..
        } => Some(key.clone()),
        SlotOccupant::OldPairing { record_key, .. } => Some(record_key.clone()),
        _ => None,
    };
    let chip = BaseButton::new((
        ElementId::from("receiver-slot"),
        format!("{receiver_index}-{number}"),
    ))
    .debug_selector(move || format!("receiver-slot-{receiver_index}-{number}"))
    .px_2()
    .py_1()
    .rounded(pal.control_radius)
    .border_1()
    .border_color(pal.border)
    .bg(pal.muted)
    .text_caption()
    .child(format!("{label}: {occupant_name}"));
    match record_key {
        Some(record_key) if !matches!(slot.occupant, SlotOccupant::Empty) => chip
            .cursor_pointer()
            .hover(move |style| style.border_color(rgb(theme::ACCENT_BLUE)))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                select_record_by_key(cx, &record_key);
            })
            .into_any_element(),
        _ => chip.into_any_element(),
    }
}

fn audio_row(name: String, subtitle: String, position: usize, pal: Palette) -> impl IntoElement {
    v_flex()
        .debug_selector(move || format!("home-list-row-{position}"))
        .w_full()
        .px_4()
        .py_3()
        .rounded(pal.card_radius)
        .border_1()
        .border_color(pal.border)
        .bg(pal.panel)
        .shadow_xs()
        .gap_1()
        .child(div().truncate().text_subheading().child(name))
        .child(
            div()
                .truncate()
                .text_caption()
                .text_color(pal.text_muted)
                .child(subtitle),
        )
}

fn device_accessibility_description(
    record: &DeviceRecord,
    connectivity: Connectivity,
) -> SharedString {
    let status = connectivity.label();
    let identity = if record.display_name == record.model_name {
        super::kind_label(record.kind)
    } else {
        format!("{}. {}", record.model_name, super::kind_label(record.kind))
    };
    let metadata = format!("{status}. {identity}. {}.", connection_summary(record));
    if let Some(battery) = record.battery.as_ref() {
        let battery = if battery_charging_no_reading(battery) {
            tr!("device.charging").to_string()
        } else if connectivity == Connectivity::Connected {
            format!("{} {}", tr!("device.battery"), value_label(battery))
        } else {
            format!(
                "{} {}",
                tr!("device.last_known_battery"),
                value_label(battery)
            )
        };
        format!("{metadata} {battery}.").into()
    } else {
        metadata.into()
    }
}
