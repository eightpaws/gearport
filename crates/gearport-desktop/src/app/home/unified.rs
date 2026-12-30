//! The unified Home device list: one snapshot-projected catalog grouped by
//! device class, covering HID++ devices, receivers, cameras, the host
//! `camera_audio` microphone/headset inventory, and the standalone light
//! (Litra) and keypad families.
//!
//! Everything here is pure projection from [`AppState`] - no HID, no OS
//! enumeration, no configuration writes. The render layer only draws rows from
//! these sections and turns a click on a device row into
//! [`AppState::select_device`].

use gearport_core::device::DeviceKind;

use crate::state::{AppState, DeviceRecord, ReceiverSlots};

/// Group order in the Home list, mirroring the filter tabs in
/// `docs/specs/ui-inspector-plan.md` §2.2.
pub(crate) const GROUP_ORDER: [DeviceGroup; 9] = [
    DeviceGroup::Mouse,
    DeviceGroup::Keyboard,
    DeviceGroup::Keypad,
    DeviceGroup::Light,
    DeviceGroup::Receiver,
    DeviceGroup::Camera,
    DeviceGroup::Microphone,
    DeviceGroup::Headset,
    DeviceGroup::Other,
];

/// One section of the unified Home list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeviceGroup {
    Mouse,
    Keyboard,
    /// Standalone number pads, kept next to the keyboards they belong to.
    Keypad,
    /// Standalone lights (the Litra family), listed on their own because
    /// they are neither HID++ keyboards nor receivers.
    Light,
    Receiver,
    Camera,
    Microphone,
    Headset,
    Other,
}

impl DeviceGroup {
    /// Stable debug-selector key and test identity.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Mouse => "mouse",
            Self::Keyboard => "keyboard",
            Self::Keypad => "keypad",
            Self::Light => "light",
            Self::Receiver => "receiver",
            Self::Camera => "camera",
            Self::Microphone => "microphone",
            Self::Headset => "headset",
            Self::Other => "other",
        }
    }

    /// Localized section heading key. The light and keypad families reuse the
    /// existing kind labels (`DeviceKind::translation_key`) so the list and the
    /// inspector name a device by the same word.
    pub(crate) const fn title_key(self) -> &'static str {
        match self {
            Self::Mouse => "device_list.mice",
            Self::Keyboard => "device_list.keyboards",
            Self::Keypad => "device.numpad",
            Self::Light => "device.lighting",
            Self::Receiver => "device_list.receivers",
            Self::Camera => "device_list.cameras",
            Self::Microphone => "device_list.microphones",
            Self::Headset => "device_list.headsets",
            Self::Other => "device_list.other",
        }
    }
}

/// One row in a section. Device rows reference the merged device list by
/// index; receivers and host audio entries reference their own snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UnifiedItem {
    /// An entry in `AppState::devices()` (mouse, keyboard, camera, ...).
    Device { index: usize },
    /// An entry in `AppState::receivers()`.
    Receiver { index: usize },
    /// An entry in `AppState::camera_audio().microphones()`.
    Microphone { index: usize },
    /// An entry in `AppState::camera_audio().headsets()`.
    Headset { index: usize },
}

/// A group heading plus its non-empty rows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnifiedSection {
    pub group: DeviceGroup,
    pub items: Vec<UnifiedItem>,
}

/// Which section a `DeviceRecord` belongs to. Types win; a hid-only G710+
/// keyboard that arrives as an unclassified record still lands in Keyboards by
/// its snapshot identity (`state::g710::is_g710_record`,
/// `docs/reports/hw-g710-devices.md`). Lights and standalone number pads keep
/// the dedicated sections the registry's category vocabulary names
/// (`gearport-device-registry` `Category`).
pub(crate) fn group_for_record(record: &DeviceRecord) -> DeviceGroup {
    match record.kind {
        DeviceKind::Mouse | DeviceKind::Trackball => DeviceGroup::Mouse,
        DeviceKind::Keyboard => DeviceGroup::Keyboard,
        DeviceKind::Numpad => DeviceGroup::Keypad,
        DeviceKind::Light => DeviceGroup::Light,
        DeviceKind::Camera => DeviceGroup::Camera,
        DeviceKind::Headset => DeviceGroup::Headset,
        _ if crate::state::g710::is_g710_record(record) => DeviceGroup::Keyboard,
        _ => DeviceGroup::Other,
    }
}

/// Project the whole unified list from the current snapshot.
///
/// In each device group connected devices come first while preserving the
/// gallery's deterministic route order. Empty groups are omitted; on
/// non-Windows hosts `list_microphones` / `list_headsets` are empty and simply
/// produce no section (not an error).
#[must_use]
pub(crate) fn unified_sections(state: &AppState) -> Vec<UnifiedSection> {
    let records = state.devices();
    let mut device_groups: Vec<(DeviceGroup, Vec<usize>)> = GROUP_ORDER
        .iter()
        .copied()
        .map(|group| (group, Vec::new()))
        .collect();
    for (index, record) in records.iter().enumerate() {
        if let Some((_, indices)) = device_groups
            .iter_mut()
            .find(|(group, _)| *group == group_for_record(record))
        {
            indices.push(index);
        }
    }
    for (_, indices) in &mut device_groups {
        indices.sort_by_key(|index| !records[*index].is_online());
    }

    let mut sections = Vec::new();
    for (group, device_indices) in device_groups {
        let mut items = Vec::new();
        match group {
            DeviceGroup::Receiver => {
                items.extend(
                    (0..state.receivers().len()).map(|index| UnifiedItem::Receiver { index }),
                );
            }
            DeviceGroup::Microphone => {
                let microphones = state.camera_audio().microphones();
                items.extend((0..microphones.len()).map(|index| UnifiedItem::Microphone { index }));
            }
            DeviceGroup::Headset => {
                let record_names: Vec<String> = device_indices
                    .iter()
                    .map(|&index| records[index].display_name.to_ascii_lowercase())
                    .collect();
                items.extend(
                    device_indices
                        .into_iter()
                        .map(|index| UnifiedItem::Device { index }),
                );
                let headsets = state.camera_audio().headsets();
                for (index, headset) in headsets.iter().enumerate() {
                    if !record_names.contains(&headset.name.to_ascii_lowercase()) {
                        items.push(UnifiedItem::Headset { index });
                    }
                }
            }
            _ => {
                items.extend(
                    device_indices
                        .into_iter()
                        .map(|index| UnifiedItem::Device { index }),
                );
            }
        }
        if !items.is_empty() {
            sections.push(UnifiedSection { group, items });
        }
    }
    sections
}

/// Human label for a receiver card: its registry family where known, else the
/// name the agent reported.
#[must_use]
pub(crate) fn receiver_title(receiver: &ReceiverSlots) -> String {
    match receiver.brand {
        Some(gearport_core::hid::ReceiverBrand::Bolt) => tr!("device.bolt_receiver").to_string(),
        Some(gearport_core::hid::ReceiverBrand::Unifying) => {
            tr!("device.unifying_receiver").to_string()
        }
        Some(gearport_core::hid::ReceiverBrand::Nano) => tr!("device.nano_receiver").to_string(),
        Some(gearport_core::hid::ReceiverBrand::Lightspeed) => {
            tr!("device.lightspeed_receiver").to_string()
        }
        None => receiver.name.clone(),
    }
}

/// `046d:c547` receiver identity line.
#[must_use]
pub(crate) fn receiver_vid_pid(receiver: &ReceiverSlots) -> String {
    format!("{:04x}:{:04x}", receiver.vendor_id, receiver.product_id)
}

#[cfg(test)]
mod tests {
    use gearport_camera::{
        AudioDirection, AudioEndpointInfo, AudioKind, AudioState, Camera, HeadsetInfo,
    };
    use gearport_core::config::Config;
    use gearport_core::device::{
        Capabilities, DeviceInventory, DeviceKind, PairedDevice, RawDeviceAddress, ReceiverInfo,
        StandaloneDevice,
    };

    use super::{DeviceGroup, UnifiedItem, group_for_record, unified_sections};
    use crate::services::assets::AssetResolver;
    use crate::state::{AppState, CameraAudio, ConfigPersistence, Sources};

    fn microphone(name: &str) -> AudioEndpointInfo {
        AudioEndpointInfo {
            name: name.to_string(),
            id: "mic-id".to_string(),
            kind: AudioKind::Microphone,
            direction: AudioDirection::Capture,
            state: AudioState::Active,
            is_default: true,
            volume_pct: Some(80),
            muted: Some(false),
            device_path: None,
            class: "AudioEndpoint".to_string(),
        }
    }

    fn headset(name: &str) -> HeadsetInfo {
        HeadsetInfo {
            name: name.to_string(),
            driver_id: "logitech-gaming".to_string(),
            vendor_id: 0x046d,
            product_id: 0x0a8e,
            managed: false,
            device_path: None,
        }
    }

    fn lighting_receiver() -> DeviceInventory {
        DeviceInventory {
            receiver: ReceiverInfo {
                name: "Lightspeed Receiver".to_string(),
                vendor_id: 0x046d,
                product_id: 0xc547,
                unique_id: Some("c547-uid".to_string()),
            },
            paired: vec![PairedDevice {
                slot: 2,
                codename: Some("G502 X LS".to_string()),
                wpid: Some(0x409f),
                kind: DeviceKind::Mouse,
                online: true,
                battery: None,
                model_info: None,
                capabilities: Some(Capabilities::presumed_from_kind(DeviceKind::Mouse)),
                settings_revision: 0,
                hidpp10: false,
            }],
        }
    }

    fn g710_keyboard() -> StandaloneDevice {
        StandaloneDevice {
            address: RawDeviceAddress {
                vendor_id: 0x046d,
                product_id: 0xc24d,
                usage_page: 0xff00,
                usage_id: 0x0001,
                identity: "raw:c24d".to_string(),
            },
            display_name: "Logitech G710 Keyboard".to_string(),
            manufacturer: Some("Logitech".to_string()),
            serial_number: None,
            unit_id: [0; 4],
            kind: DeviceKind::Keyboard,
            online: true,
            capabilities: None,
            light_capabilities: None,
            driver_id: gearport_device_registry::g710::G710_DRIVER_ID.to_string(),
            registry_model_id: None,
        }
    }

    /// The Litra Glow of the identity table: a standalone light over its own
    /// raw-HID node.
    fn litra_glow() -> StandaloneDevice {
        StandaloneDevice {
            address: RawDeviceAddress {
                vendor_id: 0x046d,
                product_id: 0xc900,
                usage_page: 0xff43,
                usage_id: 0x0202,
                identity: "serial:glow-1".to_string(),
            },
            display_name: "Litra Glow".to_string(),
            manufacturer: Some("Logitech".to_string()),
            serial_number: Some("glow-1".to_string()),
            unit_id: [0x4f, 0x4c, 0x44, 3],
            kind: DeviceKind::Light,
            online: true,
            capabilities: None,
            light_capabilities: None,
            driver_id: "litra".to_string(),
            registry_model_id: Some("8c900".to_string()),
        }
    }

    /// The MX Creative Keypad: a number pad on its own direct node. A direct
    /// device's inventory names the device itself and carries no receiver id.
    fn mx_creative_keypad() -> DeviceInventory {
        DeviceInventory {
            receiver: ReceiverInfo {
                name: "MX Creative Keypad".to_string(),
                vendor_id: 0x046d,
                product_id: 0xc354,
                unique_id: None,
            },
            paired: vec![PairedDevice {
                slot: gearport_core::hid::DIRECT_DEVICE_INDEX,
                codename: Some("MX Creative Keypad".to_string()),
                wpid: None,
                kind: DeviceKind::Numpad,
                online: true,
                battery: None,
                model_info: None,
                capabilities: Some(Capabilities::presumed_from_kind(DeviceKind::Numpad)),
                settings_revision: 0,
                hidpp10: false,
            }],
        }
    }

    fn camera() -> Camera {
        Camera {
            name: "Logi C310 HD".to_string(),
            unique_id: "cam-310".to_string(),
            serial_number: None,
            vendor_id: 0x046d,
            product_id: 0x081b,
            max_resolution: Some((1280, 720)),
            max_fps: Some(30),
        }
    }

    fn fixture() -> AppState {
        let resolver = AssetResolver::new();
        let (commands, _receiver) = tokio::sync::mpsc::unbounded_channel();
        let receiver = lighting_receiver();
        let keypad = mx_creative_keypad();
        let standalone = [g710_keyboard(), litra_glow()];
        let cameras = [camera()];
        let mut state = AppState::new(Sources {
            config: Config::ephemeral(),
            inventories: &[receiver, keypad],
            standalone: &standalone,
            resolver: &resolver,
            cameras: &cameras,
            persistence: ConfigPersistence::MemoryOnly,
            ipc_commands: commands,
        });
        let _ = state.set_camera_audio(CameraAudio::from_parts(
            vec![microphone("Microphone (USB Audio)")],
            vec![headset("G533 Wireless Gaming Headset")],
        ));
        state
    }

    #[test]
    fn the_unified_list_groups_mice_keyboards_keypads_lights_receivers_cameras_and_audio() {
        let state = fixture();
        let sections = unified_sections(&state);
        let groups: Vec<_> = sections.iter().map(|section| section.group).collect();
        assert_eq!(
            groups,
            [
                DeviceGroup::Mouse,
                DeviceGroup::Keyboard,
                DeviceGroup::Keypad,
                DeviceGroup::Light,
                DeviceGroup::Receiver,
                DeviceGroup::Camera,
                DeviceGroup::Microphone,
                DeviceGroup::Headset,
            ]
        );

        let UnifiedItem::Device { index } = &sections[0].items[0] else {
            panic!("mouse section holds a device row");
        };
        assert_eq!(state.devices()[*index].display_name, "G502 X LS");
        assert_eq!(state.devices()[*index].kind, DeviceKind::Mouse);

        let UnifiedItem::Device { index } = &sections[1].items[0] else {
            panic!("keyboard section holds a device row");
        };
        assert_eq!(
            state.devices()[*index].display_name,
            "Logitech G710 Keyboard"
        );
        assert_eq!(state.devices()[*index].kind, DeviceKind::Keyboard);

        let UnifiedItem::Device { index } = &sections[2].items[0] else {
            panic!("keypad section holds a device row");
        };
        assert_eq!(state.devices()[*index].display_name, "MX Creative Keypad");
        assert_eq!(state.devices()[*index].kind, DeviceKind::Numpad);

        let UnifiedItem::Device { index } = &sections[3].items[0] else {
            panic!("light section holds a device row");
        };
        assert_eq!(state.devices()[*index].display_name, "Litra Glow");
        assert_eq!(state.devices()[*index].kind, DeviceKind::Light);

        assert_eq!(sections[4].items, [UnifiedItem::Receiver { index: 0 }]);
        let UnifiedItem::Device { index } = &sections[5].items[0] else {
            panic!("camera section holds a device row");
        };
        assert_eq!(state.devices()[*index].display_name, "Logi C310 HD");

        assert_eq!(sections[6].items, [UnifiedItem::Microphone { index: 0 }]);
        assert_eq!(sections[7].items, [UnifiedItem::Headset { index: 0 }]);
    }

    /// A light and a number pad never hide in `Other`: the sections the
    /// registry's category vocabulary names are where they render, next to
    /// the keyboards and receivers.
    #[test]
    fn a_litra_and_a_numpad_group_by_their_kind_not_by_fallback() {
        let state = fixture();
        let groups: Vec<_> = vec![
            group_for_record(
                &state
                    .devices()
                    .iter()
                    .find(|record| record.display_name == "Litra Glow")
                    .cloned()
                    .expect("the Litra fixture is listed"),
            ),
            group_for_record(
                &state
                    .devices()
                    .iter()
                    .find(|record| record.display_name == "MX Creative Keypad")
                    .cloned()
                    .expect("the keypad fixture is listed"),
            ),
        ];
        assert_eq!(groups, [DeviceGroup::Light, DeviceGroup::Keypad]);
        assert!(!groups.contains(&DeviceGroup::Other));
    }

    #[test]
    fn the_c547_receiver_projects_its_vid_pid_and_slot() {
        let state = fixture();
        let receiver = &state.receivers()[0];
        assert_eq!(super::receiver_vid_pid(receiver), "046d:c547");
        assert_eq!(receiver.slots.len(), 1);
        assert_eq!(receiver.slots[0].slot, 2);
        assert_eq!(
            receiver.slots[0].occupant.display_name(state.devices()),
            "G502 X LS"
        );
    }

    /// An unclassified G710+ record still groups as a keyboard by its
    /// snapshot driver identity, and any other record falls to `Other`.
    #[test]
    fn an_unclassified_g710_record_still_groups_as_a_keyboard() {
        let state = fixture();
        let mut record = state
            .devices()
            .iter()
            .find(|record| record.display_name == "Logitech G710 Keyboard")
            .cloned()
            .expect("the G710+ fixture is listed");
        assert_eq!(group_for_record(&record), DeviceGroup::Keyboard);
        record.kind = DeviceKind::Unknown;
        assert_eq!(group_for_record(&record), DeviceGroup::Keyboard);
        record.driver_id = None;
        record.model_name = "Unknown Keyboard".to_string();
        record.model_key = "raw:ffff".to_string();
        assert_eq!(group_for_record(&record), DeviceGroup::Other);
    }
}
