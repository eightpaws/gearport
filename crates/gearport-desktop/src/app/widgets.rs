//! Small leaf UI pieces shared between the Home and device-detail screens:
//! panel chrome, status pills, and the header buttons that appear on both
//! screens.

use gpui::{
    App, Context, InteractiveElement as _, IntoElement, ParentElement, RenderOnce, SharedString,
    Styled, Window, WindowControlArea, div, prelude::FluentBuilder as _, px, rgb,
};
use gpui_kit::component::{
    Disableable as _, Icon, IconName, Sizable as _,
    button::{Button, ButtonVariants as _},
    h_flex,
};
use gearport_core::brand::APP_NAME;
use gearport_core::device::DeviceKind;
use gearport_core::hid::{DeviceRoute, ReceiverBrand};

use super::AppView;
use crate::services::assets::sync::{AssetCommand, AssetControl};
use crate::state::{AppState, DeviceRecord};
use crate::ui::caption;
use crate::ui::components::control_button;
use crate::ui::theme::{self, HEADER_H, Palette, Typography as _};
use crate::windows::CAPTION_IN_HEADER;

/// The row every screen hangs its title and actions on. Where the window has
/// no native caption this row is the drag region, and it keeps clear of the
/// window controls pinned over its corner.
pub(super) fn top_bar(pal: Palette) -> gpui::Div {
    h_flex()
        .h(px(HEADER_H))
        .flex_shrink_0()
        .w_full()
        .px_5()
        .gap_3()
        .items_center()
        .border_b_1()
        .border_color(pal.border)
        .when(CAPTION_IN_HEADER, |this| {
            this.window_control_area(WindowControlArea::Drag)
                .pr(caption::CONTROLS_W + px(12.))
        })
}

/// Keeps a control clickable inside the drag region of a [`top_bar`].
pub(super) fn bar_action() -> gpui::Div {
    div().flex_shrink_0().occlude()
}

/// "← Devices" affordance on the detail screen; returns to the gallery without
/// changing the active-device selection.
pub(super) fn back_button(cx: &mut Context<AppView>) -> impl IntoElement {
    let view = cx.entity();
    Button::new("detail-back")
        .ghost()
        .small()
        .icon(IconName::ChevronLeft)
        .label(tr!("device.devices"))
        .on_click(move |_, _, cx| view.update(cx, AppView::go_home))
}

/// Settings button in the Home header: opens the Settings window. The visible
/// label keeps the action discoverable without requiring hover. `id` tells the
/// header's copy apart from the empty state's.
pub(super) fn settings_button(id: &'static str) -> impl IntoElement {
    control_button(id)
        .outline()
        .icon(IconName::Settings)
        .label(tr!("app.settings"))
        .tooltip(tr!("app.settings"))
        .debug_selector(move || id.into())
        .on_click(|_, _, cx| crate::windows::settings::open(cx))
}

/// Toggles the read-only device inspector sidebar. The visible label keeps it
/// discoverable; the tooltip says whether the click shows or hides it.
pub(super) fn inspector_button() -> impl IntoElement {
    ToggleInspectorButton
}

#[derive(IntoElement)]
struct ToggleInspectorButton;

impl RenderOnce for ToggleInspectorButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let shown = AppState::try_read(cx).is_some_and(AppState::show_inspector);
        let tooltip = if shown {
            tr!("inspector.hide")
        } else {
            tr!("inspector.show")
        };
        let label = tr!("inspector.title");
        control_button("inspector-toggle")
            .outline()
            .icon(IconName::Info)
            .label(label.clone())
            .tooltip(tooltip)
            .debug_selector(|| "inspector-toggle".into())
            .on_click(|_, _, cx| AppState::apply(cx, AppState::toggle_inspector))
    }
}

/// Opens the Macros screen from the Home header: the macro library, its steps,
/// and the simple create form.
pub(super) fn macros_button(cx: &mut Context<AppView>) -> impl IntoElement {
    let view = cx.entity();
    control_button("home-macros")
        .outline()
        .icon(IconName::RotateCw)
        .label(tr!("macros.title"))
        .tooltip(tr!("macros.title"))
        .debug_selector(|| "home-macros".into())
        .on_click(move |_, _, cx| view.update(cx, AppView::open_macros))
}

/// Opens the import wizard window: G HUB / LGS detect, plan preview, and
/// sandboxed apply/verify/rollback through the agent. `id` tells the header's
/// copy apart from the empty state's.
pub(super) fn import_button(id: &'static str) -> impl IntoElement {
    control_button(id)
        .outline()
        .icon(IconName::Folder)
        .label(tr!("import_wizard.open"))
        .tooltip(tr!("import_wizard.open"))
        .debug_selector(move || id.into())
        .on_click(|_, _, cx| crate::windows::import_wizard::open(cx))
}

/// Opens the Flow window. Its dot repeats Flow's status - green when the
/// pointer can cross to a peer, amber when something blocks it — and the
/// tooltip and accessible label say it in words.
pub(super) fn flow_button() -> impl IntoElement {
    FlowButton
}

#[derive(IntoElement)]
struct FlowButton;

impl RenderOnce for FlowButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let readiness = AppState::try_read(cx).map(AppState::flow_readiness);
        let status = readiness
            .as_ref()
            .map_or_else(Default::default, crate::windows::flow::status_label);
        let color = readiness
            .as_ref()
            .and_then(|readiness| crate::windows::flow::health_color(readiness.health));
        let label = tr!("flow.button_label", status => status.to_string());
        Button::new("home-flow")
            .outline()
            .icon(Icon::empty().path("action-icons/arrow-left-right.svg"))
            .label(tr!("flow.title"))
            .when_some(color, |button, color| {
                button.child(div().size(px(8.)).rounded_full().bg(color))
            })
            .tooltip(label)
            .debug_selector(|| "home-flow".into())
            .on_click(|_, _, cx| crate::windows::flow::open(cx))
    }
}

/// Whether the agent answers right now. Pairing runs in the agent, and only a
/// live link confirms what the window last heard about a device, so every Add
/// Device entry and connectivity readout asks here.
pub(super) fn agent_live(state: &AppState) -> bool {
    state.agent_status().is_some()
}

/// Primary action that opens the pairing window, in the Home header and as
/// the empty state's call to action; `id` tells the two apart.
pub(super) fn add_device_button(id: &'static str) -> impl IntoElement {
    AddDeviceButton { id }
}

/// Explicit camera discovery from the home header: one background
/// `enumerate_cameras()` on click, never at startup or on a timer. Built
/// through [`control_button`] like the header's other actions; the glyph
/// matches the Camera tab's. The label names the action ("Find cameras")
/// so the entry point is discoverable without a hover.
pub(super) fn find_cameras_button(id: &'static str) -> impl IntoElement {
    control_button(id)
        .outline()
        .icon(Icon::empty().path("action-icons/camera.svg"))
        .label(tr!("camera.find_cameras"))
        .tooltip(tr!("camera.find_cameras"))
        .debug_selector(move || id.into())
        .on_click(|_, _, cx| {
            if let Some(ctrl) = cx.try_global::<AssetControl>() {
                let _ = ctrl.0.send(AssetCommand::RefreshCameras);
            }
        })
}

/// [`add_device_button`]: pairing runs in the agent, so without a live
/// connection the button is disabled and its tooltip says why.
#[derive(IntoElement)]
struct AddDeviceButton {
    id: &'static str,
}

impl RenderOnce for AddDeviceButton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let live = AppState::try_read(cx).is_some_and(agent_live);
        let id = self.id;
        Button::new(id)
            .primary()
            .icon(IconName::Plus)
            .label(tr!("pairing.add_device"))
            .disabled(!live)
            .tooltip(if live {
                tr!("pairing.add_device")
            } else {
                tr!("pairing.pairing_agent_not_ready")
            })
            .debug_selector(move || id.into())
            .on_click(|_, _, cx| crate::windows::add_device::open(cx))
    }
}

pub(super) fn main_window_title(show_device: bool, cx: &Context<AppView>) -> SharedString {
    if !show_device {
        return SharedString::from(APP_NAME);
    }
    AppState::try_global(cx)
        .map(|state| state.read(cx))
        .and_then(AppState::current_record)
        .map_or_else(
            || SharedString::from(APP_NAME),
            |record| SharedString::from(format!("{} - {}", APP_NAME, record.display_name)),
        )
}

/// What the window may say about a device's connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Connectivity {
    Connected,
    /// Connected when the agent link dropped. The last state stays on
    /// screen, but nothing confirms it until the agent answers again.
    Reconnecting,
    Offline,
}

impl Connectivity {
    /// A device the agent last reported `online`, while the link is
    /// `agent_live` or not.
    pub(super) fn new(online: bool, agent_live: bool) -> Self {
        match (online, agent_live) {
            (false, _) => Self::Offline,
            (true, false) => Self::Reconnecting,
            (true, true) => Self::Connected,
        }
    }

    pub(super) fn label(self) -> SharedString {
        match self {
            Self::Connected => tr!("device.connected"),
            Self::Reconnecting => tr!("agent.reconnecting_to_the_background_service"),
            Self::Offline => tr!("device.offline"),
        }
    }
}

/// The detail screen's connectivity pill. It reads the agent link itself, so
/// a lost agent turns "Connected" into the reconnecting state wherever the
/// pill shows.
pub(super) fn status_badge(online: bool, pal: Palette) -> impl IntoElement {
    StatusBadge { online, pal }
}

#[derive(IntoElement)]
struct StatusBadge {
    online: bool,
    pal: Palette,
}

impl RenderOnce for StatusBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { online, pal } = self;
        let connectivity =
            Connectivity::new(online, AppState::try_read(cx).is_some_and(agent_live));
        h_flex()
            .gap_1p5()
            .items_center()
            .text_caption()
            .text_color(pal.text_muted)
            .child(connectivity_dot(connectivity, pal))
            .child(connectivity.label())
    }
}

/// Connectivity indicator: connected is solid and offline is hollow, so those
/// never depend on hue alone. Reconnecting takes the connecting amber and is
/// always named in words too, beside the dot or in its card's hover tip.
pub(super) fn connectivity_dot(connectivity: Connectivity, pal: Palette) -> impl IntoElement {
    let dot = div().size_1p5().rounded_full().border_1();
    match connectivity {
        Connectivity::Connected => dot.border_color(pal.text_muted).bg(pal.text_primary),
        Connectivity::Reconnecting => dot
            .border_color(rgb(theme::STATUS_CONNECTING))
            .bg(rgb(theme::STATUS_CONNECTING))
            .debug_selector(|| "device-reconnecting".into()),
        Connectivity::Offline => dot.border_color(pal.text_muted),
    }
}

pub(super) fn sidebar_action(
    id: &'static str,
    icon: IconName,
    label: SharedString,
    handler: impl Fn(&gpui::ClickEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    control_button(id)
        .icon(icon)
        .label(label)
        .on_click(handler)
        .flex_1()
}

pub(super) fn route_label(
    route: Option<&DeviceRoute>,
    receiver_brand: Option<ReceiverBrand>,
) -> String {
    match route {
        Some(DeviceRoute::Bolt { .. }) => tr!("device.bolt_receiver").to_string(),
        Some(DeviceRoute::Unifying { .. }) => match receiver_brand {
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

/// The receiver pairing slot a device sits in — "Slot 4" — or `None` for a
/// device with no receiver between it and the host.
///
/// Called a slot, not a channel: a receiver slot is unrelated to the
/// device's own Easy-Switch channel, and the two are easy to confuse.
pub(super) fn receiver_slot_label(record: &DeviceRecord) -> Option<SharedString> {
    matches!(
        record.route,
        Some(DeviceRoute::Bolt { .. } | DeviceRoute::Unifying { .. })
    )
    .then(|| tr!("device.receiver_slot_number", number => record.slot.to_string()))
}

/// How a device is reached, in words: the transport, plus the receiver slot
/// when there is one ("Bolt receiver · Slot 4").
pub(super) fn connection_summary(record: &DeviceRecord) -> String {
    let route = route_label(record.route.as_ref(), record.receiver_brand);
    match receiver_slot_label(record) {
        Some(slot) => format!("{route} · {slot}"),
        None => route,
    }
}

pub(super) fn kind_label(kind: DeviceKind) -> String {
    tr!(kind.translation_key()).to_string()
}

#[cfg(test)]
mod tests {
    use gpui::{
        AppContext as _, Context, Entity, Modifiers, Render, TestAppContext, VisualTestContext,
    };
    use gpui_kit::component::Root;

    use super::*;
    use crate::services::i18n::LOCALE_LOCK;

    /// Hosts the header button as an entity view: gpui-kit buttons read the
    /// current view while painting, so a bare element has nothing to report.
    struct CameraRefreshProbe(&'static str);

    impl Render for CameraRefreshProbe {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            find_cameras_button(self.0).into_any_element()
        }
    }

    fn probe_window(
        cx: &mut TestAppContext,
    ) -> (Entity<CameraRefreshProbe>, &mut VisualTestContext) {
        let view = cx.new(|_| CameraRefreshProbe("home-refresh-cameras"));
        let root_view = view.clone();
        let (_, visual) =
            cx.add_window_view(move |window, cx| Root::new(root_view.clone(), window, cx));
        redraw(visual);
        (view, visual)
    }

    fn redraw(visual: &mut VisualTestContext) {
        visual.update(|window, cx| window.draw(cx).clear(cx));
        visual.run_until_parked();
        visual.update(|window, cx| window.draw(cx).clear(cx));
    }

    /// The header button is the enumeration entry point: every click pushes
    /// exactly one `RefreshCameras` onto the asset channel, and nothing else.
    /// Coalescing repeat clicks into one scan belongs to the event loop, not
    /// to the button.
    #[gpui::test]
    fn each_click_queues_exactly_one_camera_enumeration(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);
        let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel();
        cx.update(|cx| cx.set_global(AssetControl(sender)));

        let (_view, visual) = probe_window(cx);
        let bounds = visual
            .debug_bounds("home-refresh-cameras")
            .expect("the header button draws with its debug selector");

        visual.simulate_click(bounds.center(), Modifiers::none());
        redraw(visual);
        assert_eq!(receiver.try_recv(), Ok(AssetCommand::RefreshCameras));
        assert!(
            receiver.try_recv().is_err(),
            "one click queues one enumeration, never two"
        );

        visual.simulate_click(bounds.center(), Modifiers::none());
        redraw(visual);
        assert_eq!(receiver.try_recv(), Ok(AssetCommand::RefreshCameras));
    }

    /// Without the event loop's handle installed (early boot, tests), the
    /// click is simply dropped instead of panicking.
    #[gpui::test]
    fn a_click_without_the_asset_control_is_harmless(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        cx.update(gpui_kit::init);

        let (_view, visual) = probe_window(cx);
        let bounds = visual
            .debug_bounds("home-refresh-cameras")
            .expect("the header button draws with its debug selector");
        visual.simulate_click(bounds.center(), Modifiers::none());
        redraw(visual);
    }
}
