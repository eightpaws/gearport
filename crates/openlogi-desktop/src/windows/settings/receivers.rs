//! Receivers settings page: every pairing slot of each connected receiver —
//! which device sits in it, whether it is connected, and which slots are
//! empty (a spare slot can start pairing) or hold a leftover pairing that a
//! confirmation drops on its own.

use gpui::{App, Window};
use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use openlogi_core::hid::{DeviceRoute, ReceiverBrand};

use super::assets::action_button;
use super::{
    AppState, Icon, InteractiveElement, ParentElement, SettingField, SettingGroup, SettingItem,
    SettingPage, SharedString, Styled, div, h_flex,
};
use crate::state::{ReceiverSlot, ReceiverSlots, RemovalOrigin, SlotOccupant};
use crate::ui::theme::{FocusRingStyle as _, Palette, PressableStyle as _, Typography as _};
use crate::windows::add_device;

/// The Receivers page for the receivers `AppState` currently lists.
pub(super) fn receivers_page(receivers: &[ReceiverSlots]) -> SettingPage {
    let page = SettingPage::new(tr!("receivers.receivers"))
        .icon(Icon::empty().path("action-icons/bolt.svg"))
        .description(tr!("receivers.receivers_description"))
        .resettable(false);
    if receivers.is_empty() {
        return page.group(
            SettingGroup::new().item(
                SettingItem::new(
                    tr!("receivers.no_receiver"),
                    SettingField::render(|_, _, _| div()),
                )
                .description(tr!("receivers.no_receiver_description")),
            ),
        );
    }
    page.groups(
        receivers
            .iter()
            .enumerate()
            .map(|(index, receiver)| receiver_group(index, receiver)),
    )
}

fn receiver_group(index: usize, receiver: &ReceiverSlots) -> SettingGroup {
    let used = receiver.used().to_string();
    let usage = match receiver.capacity {
        Some(total) => {
            tr!("receivers.slots_used", used => used, total => total.to_string())
        }
        None => tr!("receivers.slots_occupied", used => used),
    };
    SettingGroup::new()
        .title(receiver_title(receiver))
        .description(usage)
        .items(
            receiver
                .slots
                .iter()
                .map(|slot| slot_item(index, slot.clone())),
        )
}

/// The receiver's family name, or what the agent called it when the family
/// has no name of its own here.
fn receiver_title(receiver: &ReceiverSlots) -> SharedString {
    match receiver.brand {
        Some(ReceiverBrand::Bolt) => tr!("device.bolt_receiver"),
        Some(ReceiverBrand::Unifying) => tr!("device.unifying_receiver"),
        Some(ReceiverBrand::Nano | ReceiverBrand::Lightspeed) | None => {
            receiver.name.clone().into()
        }
    }
}

fn slot_item(receiver_index: usize, slot: ReceiverSlot) -> SettingItem {
    let title = tr!("device.receiver_slot_number", number => slot.slot.to_string());
    SettingItem::new(
        title,
        SettingField::render(move |_, _, cx| {
            let pal = crate::ui::theme::palette(cx);
            let name = slot_name(cx, &slot.occupant);
            occupant_field(receiver_index, slot.slot, &slot.occupant, &name, pal)
        }),
    )
}

/// The state label a slot row shows: `Free` for a slot nothing is paired in,
/// `Connected` for a device online in it, `Occupied` for an offline device or
/// a leftover pairing the slot still holds.
fn slot_state_label(occupant: &SlotOccupant) -> SharedString {
    match occupant {
        SlotOccupant::Empty => tr!("receivers.type_free"),
        SlotOccupant::Device { online, .. } if *online => tr!("receivers.type_connected"),
        SlotOccupant::Device { .. } | SlotOccupant::OldPairing { .. } => {
            tr!("receivers.type_occupied")
        }
    }
}

/// The name the device's card currently shows, so a rename reaches this page
/// without waiting for another inventory snapshot.
fn slot_name(cx: &App, occupant: &SlotOccupant) -> SharedString {
    AppState::try_read(cx).map_or_else(
        || occupant.reported_name().into(),
        |state| occupant.display_name(state.devices()).into(),
    )
}

fn occupant_field(
    receiver_index: usize,
    slot: u8,
    occupant: &SlotOccupant,
    name: &str,
    pal: Palette,
) -> gpui::Div {
    let row = h_flex().items_center().gap_2().text_body();
    let state = div()
        .text_caption()
        .text_color(pal.text_muted)
        .child(slot_state_label(occupant));
    match occupant {
        SlotOccupant::Empty => row
            .text_color(pal.text_muted)
            .child(state)
            .child(action_button(
                SharedString::from(format!("receiver-{receiver_index}-connect-{slot}")),
                tr!("receivers.connect"),
                pal,
                add_device::open,
            )),
        SlotOccupant::Device { .. } => row
            .child(div().text_color(pal.text_primary).child(name.to_string()))
            .child(state),
        SlotOccupant::OldPairing { route, .. } => {
            let occupant = occupant.clone();
            let route = route.clone();
            row.child(
                div()
                    .text_color(pal.text_muted)
                    .child(tr!("receivers.old_pairing_of", name => name.to_string())),
            )
            .child(state)
            .child(unpair_button(
                SharedString::from(format!("receiver-{receiver_index}-unpair-{slot}")),
                tr!("receivers.unpair"),
                pal,
                occupant,
                route,
            ))
        }
    }
}

/// The slot's Unpair control. Unlike a bare send, the click only opens the
/// confirmation; the pairing goes away when the dialog is confirmed.
fn unpair_button(
    id: impl Into<SharedString>,
    label: SharedString,
    pal: Palette,
    occupant: SlotOccupant,
    route: DeviceRoute,
) -> impl gpui::IntoElement {
    let id = id.into();
    let selector = id.clone();
    BaseButton::new(id.clone())
        .debug_selector(move || selector.to_string())
        .accessibility_label(label.clone())
        .flex_shrink_0()
        .px_2()
        .py_1()
        .rounded(pal.control_radius)
        .border_1()
        .border_color(pal.border)
        .text_caption()
        .cursor_pointer()
        .bg(pal.control)
        .pressable_fill(false, pal)
        .focus_visible(move |s| s.focus_ring(pal))
        .child(label)
        .on_click(move |_, window, cx| {
            open_unpair_confirmation(window, cx, occupant.clone(), route.clone());
        })
}

/// Ask before a leftover pairing goes: the receiver can refuse, and the
/// failure dialog names the device, so a click never drops a pairing on its
/// own.
fn open_unpair_confirmation(
    window: &mut Window,
    cx: &mut App,
    occupant: SlotOccupant,
    route: DeviceRoute,
) {
    let name = slot_name(cx, &occupant);
    let title = tr!("receivers.unpair_confirm_title", name => name.to_string());
    let description = tr!("receivers.unpair_confirm_body");
    window.open_alert_dialog(cx, move |alert, _, _| {
        let route = route.clone();
        let occupant = occupant.clone();
        alert
            .title(title.clone())
            .description(description.clone())
            .button_props(
                DialogButtonProps::default()
                    .ok_text(tr!("receivers.unpair"))
                    .ok_variant(ButtonVariant::Danger)
                    .cancel_text(tr!("common.cancel"))
                    .show_cancel(true),
            )
            .on_ok(move |_event, _window, cx| {
                apply_stale_pairing_unpair(cx, route.clone(), &slot_name(cx, &occupant));
                true
            })
    });
}

/// One slot's leftover pairing goes to the agent; the agent answers, and a
/// refusal opens [`crate::windows::unpair_failed`] through the app's event
/// handler, so the failure reaches the user with the device's name.
fn apply_stale_pairing_unpair(cx: &mut App, route: DeviceRoute, name: &str) {
    AppState::apply(cx, |state| {
        state.remove_stale_pairing(route, name, RemovalOrigin::Settings)
    });
}

#[cfg(test)]
mod tests {
    use gpui::{AppContext as _, Modifiers, TestAppContext, VisualTestContext, px, size};
    use openlogi_core::config::{Config, UiScale};
    use openlogi_core::device::{
        Capabilities, DeviceInventory, DeviceKind, DeviceModelInfo, DeviceTransports, PairedDevice,
        ReceiverInfo,
    };
    use openlogi_core::hid::DeviceRoute;

    use super::*;
    use crate::services::assets::AssetResolver;
    use crate::services::i18n::LOCALE_LOCK;
    use crate::services::ipc::{Command, UnpairDevice, UnpairIntent};
    use crate::state::{DeviceRecord, Sources};
    use crate::ui::theme;

    struct Harness {
        occupant: SlotOccupant,
        slot: u8,
    }

    impl gpui::Render for Harness {
        fn render(
            &mut self,
            _: &mut gpui::Window,
            cx: &mut gpui::Context<Self>,
        ) -> impl gpui::IntoElement {
            let pal = theme::palette(cx);
            let name = slot_name(cx, &self.occupant);
            occupant_field(0, self.slot, &self.occupant, &name, pal)
        }
    }

    fn bolt_keyboard_leftovers_inventory() -> DeviceInventory {
        DeviceInventory {
            receiver: ReceiverInfo {
                name: "Bolt Receiver".to_string(),
                vendor_id: 0x046d,
                product_id: 0xc548,
                unique_id: Some("OL-BOLT-UID-0002".to_string()),
            },
            paired: [2u8, 3, 4]
                .into_iter()
                .map(|slot| PairedDevice {
                    slot,
                    codename: Some("MX MCHNCL".to_string()),
                    wpid: Some(0xb366),
                    kind: DeviceKind::Keyboard,
                    online: slot == 4,
                    battery: None,
                    model_info: Some(DeviceModelInfo {
                        entity_count: 1,
                        serial_number: Some("OLKB00000001".to_string()),
                        unit_id: [0x4f, 0x4c, 0x4b, 0x01],
                        transports: DeviceTransports::default(),
                        model_ids: [0xb366, 0, 0],
                        extended_model_id: 0,
                    }),
                    capabilities: Some(Capabilities::presumed_from_kind(DeviceKind::Keyboard)),
                    settings_revision: 0,
                    hidpp10: false,
                })
                .collect(),
        }
    }

    /// The state label a slot row shows follows the occupant it holds, and its
    /// text comes from the locale catalog, not a hardcoded string.
    #[test]
    fn receiver_slot_state_label_follows_the_occupant() {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        assert_eq!(slot_state_label(&SlotOccupant::Empty).to_string(), "Free");
        assert_eq!(
            slot_state_label(&SlotOccupant::Device {
                record_key: None,
                reported_name: "MX MCHNCL".to_string(),
                online: true,
            }),
            "Connected"
        );
        assert_eq!(
            slot_state_label(&SlotOccupant::Device {
                record_key: None,
                reported_name: "MX MCHNCL".to_string(),
                online: false,
            }),
            "Occupied"
        );
        assert_eq!(
            slot_state_label(&SlotOccupant::OldPairing {
                record_key: "MX MCHNCL".to_string(),
                reported_name: "MX MCHNCL".to_string(),
                route: DeviceRoute::Bolt {
                    receiver_uid: "OL-BOLT-UID-0002".to_string(),
                    slot: 3,
                },
            }),
            "Occupied"
        );
    }

    /// The Unpair control on the Receivers page opens a confirmation dialog;
    /// the pairing is not sent while the dialog is unconfirmed.
    #[gpui::test]
    fn receiver_slot_unpair_from_settings(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        let inventory = bolt_keyboard_leftovers_inventory();
        let (commands, mut ipc) = tokio::sync::mpsc::unbounded_channel();
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::register_builtin_themes(cx);
            let mut config = Config::ephemeral();
            config.app_settings.ui_scale = UiScale::ExtraLarge;
            let state = cx.new(|_| {
                AppState::new(Sources {
                    inventories: std::slice::from_ref(&inventory),
                    ..Sources::in_memory(config, &AssetResolver::new(), commands)
                })
            });
            AppState::set_global(state, cx);
        });
        let route = DeviceRoute::Bolt {
            receiver_uid: "OL-BOLT-UID-0002".to_string(),
            slot: 3,
        };
        let occupant = cx.update(|cx| {
            let record_key = AppState::try_read(cx)
                .and_then(|state| state.devices().first().map(DeviceRecord::record_key))
                .expect("leftover inventory builds one card");
            SlotOccupant::OldPairing {
                record_key,
                reported_name: "MX MCHNCL".to_string(),
                route: route.clone(),
            }
        });
        let handle = cx.open_window(size(px(480.), px(120.)), |window, cx| {
            let harness = cx.new(|_| Harness { occupant, slot: 3 });
            gpui_kit::component::Root::new(harness, window, cx)
        });
        let mut visual = VisualTestContext::from_window(handle.into(), cx);
        visual.update(|window, cx| {
            theme::apply_scale(window, UiScale::ExtraLarge);
            window.draw(cx).clear(cx);
        });
        let button = visual
            .debug_bounds("receiver-0-unpair-3")
            .expect("slot 3's Unpair button renders");
        visual.simulate_click(button.center(), Modifiers::default());
        visual.update(|window, cx| window.draw(cx).clear(cx));

        assert!(
            visual.update(gpui_kit::component::WindowExt::has_active_dialog),
            "Unpair asks for confirmation before sending"
        );
        assert!(
            ipc.try_recv().is_err(),
            "no command reaches the agent until the dialog is confirmed"
        );
    }

    /// Confirming the dialog sends exactly the clicked slot's route, with the
    /// name the card shows, to the agent.
    #[gpui::test]
    fn receiver_slot_confirmed_unpair_sends_the_route(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        let inventory = bolt_keyboard_leftovers_inventory();
        let (commands, mut ipc) = tokio::sync::mpsc::unbounded_channel();
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::register_builtin_themes(cx);
            let mut config = Config::ephemeral();
            config.app_settings.ui_scale = UiScale::ExtraLarge;
            let state = cx.new(|_| {
                AppState::new(Sources {
                    inventories: std::slice::from_ref(&inventory),
                    ..Sources::in_memory(config, &AssetResolver::new(), commands)
                })
            });
            AppState::set_global(state, cx);
        });
        let route = DeviceRoute::Bolt {
            receiver_uid: "OL-BOLT-UID-0002".to_string(),
            slot: 3,
        };
        let handle = cx.open_window(size(px(480.), px(120.)), |window, cx| {
            let harness = cx.new(|_| Harness {
                occupant: SlotOccupant::OldPairing {
                    record_key: "MX MCHNCL".to_string(),
                    reported_name: "MX MCHNCL".to_string(),
                    route: route.clone(),
                },
                slot: 3,
            });
            gpui_kit::component::Root::new(harness, window, cx)
        });
        let mut visual = VisualTestContext::from_window(handle.into(), cx);
        visual.update(|window, cx| {
            theme::apply_scale(window, UiScale::ExtraLarge);
            window.draw(cx).clear(cx);
        });
        let name = visual.update(|_, cx| {
            AppState::try_read(cx)
                .unwrap()
                .devices()
                .first()
                .map_or_else(|| "MX MCHNCL".to_string(), |card| card.display_name.clone())
        });
        visual.update(|_, cx| apply_stale_pairing_unpair(cx, route.clone(), &name));

        let command = ipc.try_recv().expect("Unpair was sent to the agent");
        let Command::UnpairDevice(UnpairDevice {
            route: sent_route,
            intent: sent_intent,
        }) = command
        else {
            panic!("expected UnpairDevice, got another command");
        };
        assert_eq!(sent_route, route);
        assert_eq!(
            sent_intent,
            UnpairIntent::StalePairing {
                name,
                origin: RemovalOrigin::Settings,
            }
        );
        assert!(ipc.try_recv().is_err(), "only the clicked slot is unpaired");
    }

    /// The Connect control on an empty slot opens the Add Device window,
    /// which is the pairing flow.
    #[gpui::test]
    fn receiver_slot_connect_from_settings(cx: &mut TestAppContext) {
        let _locale = LOCALE_LOCK.lock().unwrap();
        rust_i18n::set_locale("en");
        let inventory = bolt_keyboard_leftovers_inventory();
        let (commands, mut ipc) = tokio::sync::mpsc::unbounded_channel();
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::register_builtin_themes(cx);
            let mut config = Config::ephemeral();
            config.app_settings.ui_scale = UiScale::ExtraLarge;
            let state = cx.new(|_| {
                AppState::new(Sources {
                    inventories: std::slice::from_ref(&inventory),
                    ..Sources::in_memory(config, &AssetResolver::new(), commands)
                })
            });
            AppState::set_global(state, cx);
        });
        let handle = cx.open_window(size(px(480.), px(120.)), |window, cx| {
            let harness = cx.new(|_| Harness {
                occupant: SlotOccupant::Empty,
                slot: 4,
            });
            gpui_kit::component::Root::new(harness, window, cx)
        });
        let mut visual = VisualTestContext::from_window(handle.into(), cx);
        visual.update(|window, cx| {
            theme::apply_scale(window, UiScale::ExtraLarge);
            window.draw(cx).clear(cx);
        });
        let button = visual
            .debug_bounds("receiver-0-connect-4")
            .expect("slot 4's Connect button renders");
        visual.simulate_click(button.center(), Modifiers::default());
        visual.update(|window, cx| window.draw(cx).clear(cx));

        assert!(
            !visual.update(gpui_kit::component::WindowExt::has_active_dialog),
            "Connect opens the pairing window itself, not a dialog"
        );
        assert!(
            ipc.try_recv().is_err(),
            "Connect starts no pairing command by itself"
        );
    }
}
