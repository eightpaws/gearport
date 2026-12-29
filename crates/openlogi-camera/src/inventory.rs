//! Read-only inventory of webcams, microphones and gaming headsets, shaped
//! after `docs/specs/camera-audio-info.md`.
//!
//! Nothing here writes to a device or starts a stream: cameras reuse the
//! existing UVC enumeration and `GET`-only control reads, microphones come from
//! MMDevice (`EnumAudioEndpoints` plus `IAudioEndpointVolume` getters), and
//! headsets are matched from the static registry against present USB PnP
//! interfaces. A missing or failing source yields an empty list, never an
//! error, so a machine with no audio endpoint or no camera still reports a
//! well-formed inventory. Private fields (`unique_id`, `serial`, `device_path`)
//! are returned raw here; suppressing them for JSON is the caller's
//! `SerialPolicy` job.

use serde::Serialize;

use crate::usb_link::{UsbLink, UsbSpeed, usb_link};
use crate::{Camera, CameraControl, enumerate_cameras, read_camera_state};

/// A connected UVC camera with its link, controls and USB ids.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CameraInfo {
    pub name: String,
    /// OS capture id (DirectShow path on Windows); changes with the USB port.
    pub unique_id: String,
    /// USB serial, when the camera reports one. Private under `SerialPolicy`.
    pub serial: Option<String>,
    pub vendor_id: u16,
    pub product_id: u16,
    pub max_resolution: Option<[u32; 2]>,
    pub max_fps: Option<u32>,
    pub usb_link: Option<UsbLinkInfo>,
    pub controls: Vec<ControlInfo>,
}

/// The USB signalling speed a camera currently runs at, plus whether it
/// declares a faster class than the link gives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UsbLinkInfo {
    pub speed: String,
    pub super_speed_capable: bool,
}

impl From<UsbLink> for UsbLinkInfo {
    fn from(link: UsbLink) -> Self {
        Self {
            speed: link.speed.to_string(),
            super_speed_capable: link
                .capable
                .is_some_and(|capable| capable >= UsbSpeed::Super),
        }
    }
}

/// One read-only camera control, as the controls panel would show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ControlInfo {
    /// Stable snake_case control id (`CameraControl::name`).
    pub control: String,
    pub min: i32,
    pub max: i32,
    #[serde(rename = "default")]
    pub default_value: i32,
    pub current: i32,
}

/// Which side of the audio graph an endpoint sits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioDirection {
    Capture,
    Render,
}

/// Logical role of an audio endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioKind {
    Microphone,
    Headset,
    Speaker,
}

/// Windows `DEVICE_STATE` reduced to the contract's names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioState {
    Active,
    Disabled,
    NotPresent,
    Unplugged,
    Unknown,
}

/// A Core Audio endpoint (microphone, headset or speaker), read-only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioEndpointInfo {
    pub name: String,
    /// IMMDevice id (`{0.0.1.00000000}.{…}`).
    pub id: String,
    pub kind: AudioKind,
    pub direction: AudioDirection,
    pub state: AudioState,
    pub is_default: bool,
    pub volume_pct: Option<u8>,
    pub muted: Option<bool>,
    /// PnP instance id of the endpoint: the device store's `InstanceId`
    /// when it reports one, else the audio engine's instance-path property
    /// with its `{<node>}.` index prefix stripped.
    pub device_path: Option<String>,
    pub class: String,
}

/// A recognized Logitech gaming headset (registry identity, read-only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HeadsetInfo {
    pub name: String,
    pub driver_id: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub managed: bool,
    /// Present USB device interface path, when the headset is attached.
    pub device_path: Option<String>,
}

/// Failure of an audio-endpoint control write.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AudioControlError {
    /// No live MMDevice answers the given endpoint `id`.
    #[error("audio endpoint {0:?} not found")]
    EndpointNotFound(String),
    /// The endpoint exists but refused the control write, or the COM call
    /// failed outright.
    #[error("audio endpoint control failed: {0}")]
    Failed(String),
    /// This host has no Core Audio endpoint control.
    #[error("audio endpoint control is not supported on this platform")]
    Unsupported,
}

/// Set the master volume (percent, 0..=100) of the audio endpoint whose
/// MMDevice `id` (an [`AudioEndpointInfo`] `id`) names it. The write goes
/// through `IAudioEndpointVolume::SetMasterVolumeLevelScalar`, so it is
/// live and system-wide: every app sees the new level.
#[cfg(target_os = "windows")]
pub fn set_audio_endpoint_volume(id: &str, percent: u8) -> Result<(), AudioControlError> {
    win::set_endpoint_volume(id, percent)
}

/// Set the master volume (percent, 0..=100) of the audio endpoint whose
/// MMDevice `id` (an [`AudioEndpointInfo`] `id`) names it. The write goes
/// through `IAudioEndpointVolume::SetMasterVolumeLevelScalar`, so it is
/// live and system-wide: every app sees the new level.
#[cfg(not(target_os = "windows"))]
pub fn set_audio_endpoint_volume(id: &str, percent: u8) -> Result<(), AudioControlError> {
    let _ = (id, percent);
    Err(AudioControlError::Unsupported)
}

/// Mute or unmute the audio endpoint whose MMDevice `id` (an
/// [`AudioEndpointInfo`] `id`) names it, through
/// `IAudioEndpointVolume::SetMute`. Live and system-wide.
#[cfg(target_os = "windows")]
pub fn set_audio_endpoint_mute(id: &str, mute: bool) -> Result<(), AudioControlError> {
    win::set_endpoint_mute(id, mute)
}

/// Mute or unmute the audio endpoint whose MMDevice `id` (an
/// [`AudioEndpointInfo`] `id`) names it, through
/// `IAudioEndpointVolume::SetMute`. Live and system-wide.
#[cfg(not(target_os = "windows"))]
pub fn set_audio_endpoint_mute(id: &str, mute: bool) -> Result<(), AudioControlError> {
    let _ = (id, mute);
    Err(AudioControlError::Unsupported)
}

/// Every connected Logitech UVC camera, with its link and read-only controls.
///
/// Returns an empty list when no camera is attached or the backend cannot
/// enumerate; a camera whose controls cannot be read still appears, with
/// `controls: []`.
#[must_use]
pub fn list_cameras() -> Vec<CameraInfo> {
    enumerate_cameras().into_iter().map(camera_info).collect()
}

fn camera_info(camera: Camera) -> CameraInfo {
    let controls = read_camera_state(&camera.unique_id).map_or_else(
        |_| Vec::new(),
        |state| {
            state
                .controls
                .into_iter()
                .map(|(control, range)| control_info(control, range))
                .collect()
        },
    );
    CameraInfo {
        name: camera.name,
        unique_id: camera.unique_id.clone(),
        serial: camera.serial_number,
        vendor_id: camera.vendor_id,
        product_id: camera.product_id,
        max_resolution: camera.max_resolution.map(|(width, height)| [width, height]),
        max_fps: camera.max_fps,
        usb_link: usb_link(&camera.unique_id).map(UsbLinkInfo::from),
        controls,
    }
}

fn control_info(control: CameraControl, range: crate::ControlRange) -> ControlInfo {
    ControlInfo {
        control: control.name().to_string(),
        min: range.min,
        max: range.max,
        default_value: range.default,
        current: range.current,
    }
}

/// Every present capture endpoint (microphone or headset microphone).
///
/// Read-only: enumerates `eCapture` endpoints and reads each one's volume and
/// mute through getters. Empty on failure or on non-Windows hosts.
#[must_use]
pub fn list_microphones() -> Vec<AudioEndpointInfo> {
    #[cfg(target_os = "windows")]
    {
        win::audio_endpoints(AudioDirection::Capture)
            .into_iter()
            .filter(|endpoint| endpoint.direction == AudioDirection::Capture)
            .collect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

/// Connected Logitech gaming headsets recognized by the static registry.
///
/// Identity only (`managed: false`); empty when none is attached or on
/// non-Windows hosts.
#[must_use]
pub fn list_headsets() -> Vec<HeadsetInfo> {
    #[cfg(target_os = "windows")]
    {
        win::present_usb_paths()
            .iter()
            .filter_map(|path| headset_from_path(path))
            .collect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Vec::new()
    }
}

/// Parse `vid_xxxx` / `pid_xxxx` out of a device path or PnP instance id.
///
/// Both markers are case-insensitive and may appear anywhere in the string,
/// separated by `&` or `#`. Returns `None` when either is missing or not four
/// hex digits.
// The Windows audio path is the only consumer of these pure parsing rules;
// the unit tests exercise them on every host.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the Windows audio path is the only consumer; tests cover the rule"
    )
)]
fn parse_usb_ids(text: &str) -> Option<(u16, u16)> {
    let lower = text.to_ascii_lowercase();
    let vendor = parse_hex_marker(&lower, "vid_")?;
    let product = parse_hex_marker(&lower, "pid_")?;
    Some((vendor, product))
}

/// Strip the `{<node>}.` index prefix the audio engine's device-instance
/// property carries (`{1}.USB\VID_046D&...` → `USB\VID_046D&...`).
///
/// Only a leading `{digits}.` is removed; any other shape — no prefix, a
/// brace block somewhere inside, non-digit text — passes through untouched.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the Windows audio path is the only consumer; tests cover the rule"
    )
)]
fn strip_audio_index_prefix(path: &str) -> &str {
    // The prefix must open with `{`; anything else passes through untouched.
    let Some(head) = path.strip_prefix('{') else {
        return path;
    };
    match head.split_once('}') {
        Some((digits, tail)) => {
            if !digits.is_empty()
                && digits.bytes().all(|b| b.is_ascii_digit())
                && tail.starts_with('.')
            {
                &tail[1..]
            } else {
                path
            }
        }
        None => path,
    }
}

#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the Windows audio path is the only consumer; tests cover the rule"
    )
)]
fn parse_hex_marker(haystack: &str, marker: &str) -> Option<u16> {
    let start = haystack.find(marker)? + marker.len();
    let digits = haystack.get(start..start + 4)?;
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

/// Reduce a Windows `DEVICE_STATE` bit to its contract name.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the Windows audio path is the only consumer; tests cover the rule"
    )
)]
fn state_from_bits(state: u32) -> AudioState {
    match state {
        0x1 => AudioState::Active,
        0x2 => AudioState::Disabled,
        0x4 => AudioState::NotPresent,
        0x8 => AudioState::Unplugged,
        _ => AudioState::Unknown,
    }
}

/// Convert `IAudioEndpointVolume::GetMasterVolumeLevelScalar` (0.0..=1.0) to a
/// clamped integer percentage.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped 0..=1 times 100 rounds to an integer in 0..=100"
)]
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the Windows audio path is the only consumer; tests cover the rule"
    )
)]
fn volume_pct(scalar: f32) -> u8 {
    let clamped = if scalar.is_nan() {
        0.0
    } else {
        scalar.clamp(0.0, 1.0)
    };
    (clamped * 100.0).round() as u8
}

/// Classify an endpoint from its direction and friendly name. Endpoints whose
/// name carries "headset"/"гарнитур"/"headphones"/"наушник" are headsets;
/// otherwise capture is a microphone and render is a speaker.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the Windows audio path is the only consumer; tests cover the rule"
    )
)]
fn kind_for(direction: AudioDirection, name: &str) -> AudioKind {
    let lower = name.to_lowercase();
    if lower.contains("headset")
        || lower.contains("headphones")
        || lower.contains("гарнитур")
        || lower.contains("наушник")
    {
        AudioKind::Headset
    } else {
        match direction {
            AudioDirection::Capture => AudioKind::Microphone,
            AudioDirection::Render => AudioKind::Speaker,
        }
    }
}

/// Build a [`HeadsetInfo`] when `path` names a USB device whose vendor/product
/// id matches a registry headset.
#[cfg_attr(
    all(not(target_os = "windows"), not(test)),
    expect(
        dead_code,
        reason = "the Windows audio path is the only consumer; tests cover the rule"
    )
)]
fn headset_from_path(path: &str) -> Option<HeadsetInfo> {
    let (vendor_id, product_id) = parse_usb_ids(path)?;
    let descriptor = openlogi_device_registry::headset::GAMING_HEADSETS
        .iter()
        .find(|headset| headset.vendor_id == vendor_id && headset.product_id == product_id)?;
    Some(HeadsetInfo {
        name: descriptor.name.to_string(),
        driver_id: openlogi_device_registry::headset::GAMING_HEADSET_DRIVER_ID.to_string(),
        vendor_id: descriptor.vendor_id,
        product_id: descriptor.product_id,
        managed: false,
        device_path: Some(path.to_string()),
    })
}

#[cfg(target_os = "windows")]
#[expect(
    unsafe_code,
    reason = "read-only MMDevice enumeration/volume getters and Configuration Manager USB interface listing"
)]
mod win {
    use windows::Win32::Devices::DeviceAndDriverInstallation::{
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
        CM_Get_Device_Interface_ListW, CR_SUCCESS,
    };
    use windows::Win32::Devices::FunctionDiscovery::{
        PKEY_Device_FriendlyName, PKEY_Device_InstanceId,
    };
    use windows::Win32::Devices::Usb::GUID_DEVINTERFACE_USB_DEVICE;
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{
        DEVICE_STATEMASK_ALL, IMMDevice, IMMDeviceEnumerator, eCapture, eConsole, eRender,
    };
    use windows::Win32::System::Com::StructuredStorage::{
        PROPVARIANT, PropVariantClear, PropVariantToStringAlloc,
    };
    use windows::Win32::System::Com::{
        CLSCTX_ALL, CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, STGM_READ,
    };
    use windows::core::{GUID, PWSTR};

    use super::{
        AudioControlError, AudioDirection, AudioEndpointInfo, kind_for, parse_usb_ids,
        state_from_bits, volume_pct,
    };
    use crate::com_windows::ComApartment;

    /// `CLSID_MMDeviceEnumerator`.
    const CLSID_MM_DEVICE_ENUMERATOR: GUID =
        GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);

    /// The audio engine's device-instance property — `{B3F8FA53-0004-438E-
    /// 9003-51A46E139BFC}`, pid 2 (the public `PKEY_Device_InstancePath`
    /// namespace). It carries the endpoint's PnP instance path with a
    /// `{<node>}.` index prefix; MMDevice's own property store does not
    /// expose `PKEY_Device_InstanceId` (it reads back `VT_EMPTY`), so this is
    /// the fallback that fills `device_path`. Not a named constant in the
    /// `windows` crate.
    const AUDIO_ENGINE_INSTANCE_PATH: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0xb3f8fa53_0004_438e_9003_51a46e139bfc),
        pid: 2,
    };

    /// Enumerate every present endpoint on `direction` (capture or render),
    /// reading friendly name, state, default flag, volume and mute.
    pub(super) fn audio_endpoints(direction: AudioDirection) -> Vec<AudioEndpointInfo> {
        // MMDevice COM needs an apartment on this thread; the CLI calls this
        // straight from a bare thread, so enter one here rather than trust the
        // caller. The guard is held past every interface created below, so
        // `CoUninitialize` (if this thread opened it) runs last. A thread that
        // already sits in an apartment is borrowed, not re-entered.
        let _com = ComApartment::enter();
        let Some(enumerator) = enumerator() else {
            return Vec::new();
        };
        let flow = match direction {
            AudioDirection::Capture => eCapture,
            AudioDirection::Render => eRender,
        };
        let default_id = default_endpoint_id(&enumerator, flow);
        // SAFETY: the enumerator is a live COM interface in the current apartment.
        let Ok(collection) = (unsafe {
            enumerator.EnumAudioEndpoints(
                flow,
                windows::Win32::Media::Audio::DEVICE_STATE(DEVICE_STATEMASK_ALL),
            )
        }) else {
            return Vec::new();
        };
        // SAFETY: `collection` is a live COM collection.
        let count = unsafe { collection.GetCount() }.unwrap_or(0);
        let mut endpoints = Vec::new();
        for index in 0..count {
            // SAFETY: `index` is below the collection's count.
            let Ok(device) = (unsafe { collection.Item(index) }) else {
                continue;
            };
            if let Some(endpoint) = endpoint_info(&device, direction, default_id.as_deref()) {
                endpoints.push(endpoint);
            }
        }
        endpoints
    }

    fn enumerator() -> Option<IMMDeviceEnumerator> {
        // SAFETY: the caller (`audio_endpoints`) holds the apartment guard live
        // across this call; in-proc COM server, no outer unknown.
        unsafe { CoCreateInstance(&CLSID_MM_DEVICE_ENUMERATOR, None, CLSCTX_INPROC_SERVER) }.ok()
    }

    fn default_endpoint_id(
        enumerator: &IMMDeviceEnumerator,
        flow: windows::Win32::Media::Audio::EDataFlow,
    ) -> Option<String> {
        // SAFETY: getter on a live enumerator; may fail when no default exists.
        let device = unsafe { enumerator.GetDefaultAudioEndpoint(flow, eConsole) }.ok()?;
        device_id(&device)
    }

    fn device_id(device: &IMMDevice) -> Option<String> {
        // SAFETY: `GetId` returns a CoTaskMem-allocated string owned by us.
        let id = unsafe { device.GetId() }.ok()?;
        // SAFETY: `GetId` returns a CoTaskMem-allocated NUL-terminated string.
        let text = unsafe { pwstr_to_string(id) };
        // SAFETY: the string came from `GetId` and is freed exactly once.
        unsafe { CoTaskMemFree(Some(id.0.cast())) };
        Some(text)
    }

    fn endpoint_info(
        device: &IMMDevice,
        direction: AudioDirection,
        default_id: Option<&str>,
    ) -> Option<AudioEndpointInfo> {
        let id = device_id(device)?;
        let name = property(device, &PKEY_Device_FriendlyName).unwrap_or_default();
        // MMDevice's own store does not expose `PKEY_Device_InstanceId`
        // (it reads back `VT_EMPTY` on current Windows); the audio engine's
        // instance-path property is the fallback, stripped of its `{<node>}.`
        // index prefix so the value stays a plain device instance id.
        let device_path = property(device, &PKEY_Device_InstanceId)
            .or_else(|| {
                property(device, &AUDIO_ENGINE_INSTANCE_PATH)
                    .map(|path| super::strip_audio_index_prefix(&path).to_string())
            })
            .filter(|path| !path.is_empty());
        // SAFETY: getter on a live endpoint device.
        let state = unsafe { device.GetState() }
            .map_or(super::AudioState::Unknown, |state| state_from_bits(state.0));
        let (volume_pct_value, muted) = endpoint_volume(device);
        Some(AudioEndpointInfo {
            kind: kind_for(direction, &name),
            name,
            is_default: default_id == Some(id.as_str()),
            id,
            direction,
            state,
            volume_pct: volume_pct_value,
            muted,
            device_path,
            class: "AudioEndpoint".to_string(),
        })
    }

    /// Read volume/mute via getters only. Disabled endpoints can refuse
    /// activation, which leaves both `None`.
    fn endpoint_volume(device: &IMMDevice) -> (Option<u8>, Option<bool>) {
        // SAFETY: activates the read-only endpoint-volume interface; no
        // `IAudioClient::Initialize` and no setter is ever called.
        let Ok(volume) = (unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) })
        else {
            return (None, None);
        };
        // SAFETY: getters on a live interface.
        let scalar = unsafe { volume.GetMasterVolumeLevelScalar() }
            .ok()
            .map(volume_pct);
        // SAFETY: getter on a live interface.
        let muted = unsafe { volume.GetMute() }
            .ok()
            .map(windows::core::BOOL::as_bool);
        (scalar, muted)
    }

    /// Convert a percent (0..=100) to the scalar `IAudioEndpointVolume`
    /// speaks (0.0..=1.0): the pure write-path inverse of [`volume_pct`].
    pub(super) fn scalar_for(percent: u8) -> f32 {
        f32::from(percent) / 100.0
    }

    /// Set the master volume of the endpoint `id` names, through
    /// `IAudioEndpointVolume::SetMasterVolumeLevelScalar`. The write is
    /// live and system-wide.
    pub(super) fn set_endpoint_volume(id: &str, percent: u8) -> Result<(), AudioControlError> {
        let volume = activate_endpoint_volume(id)?;
        // SAFETY: setter on the live endpoint-volume interface; the scalar
        // is derived from a `u8` percent, so it never exceeds 1.0.
        unsafe { volume.SetMasterVolumeLevelScalar(scalar_for(percent), std::ptr::null()) }
            .map_err(|error| AudioControlError::Failed(error.to_string()))
    }

    /// Mute or unmute the endpoint `id` names, through
    /// `IAudioEndpointVolume::SetMute`. The write is live and system-wide.
    pub(super) fn set_endpoint_mute(id: &str, mute: bool) -> Result<(), AudioControlError> {
        let volume = activate_endpoint_volume(id)?;
        // SAFETY: setter on the live endpoint-volume interface.
        unsafe { volume.SetMute(mute, std::ptr::null()) }
            .map_err(|error| AudioControlError::Failed(error.to_string()))
    }

    /// Resolve `id` to a live endpoint and activate its writable
    /// `IAudioEndpointVolume`. A bad id surfaces as [`AudioControlError::EndpointNotFound`];
    /// refused activation as `Failed`.
    fn activate_endpoint_volume(id: &str) -> Result<IAudioEndpointVolume, AudioControlError> {
        // MMDevice COM needs an apartment on this thread; the CLI calls the
        // setters from a bare thread, so enter one here (same contract as
        // `audio_endpoints`).
        let _com = ComApartment::enter();
        let enumerator = enumerator().ok_or_else(|| {
            AudioControlError::Failed("no MMDevice enumerator on this host".to_string())
        })?;
        // SAFETY: `GetDevice` resolves the id against the live enumerator;
        // any other failure is the id not naming a live endpoint.
        let device = unsafe { enumerator.GetDevice(&windows::core::HSTRING::from(id)) }
            .map_err(|_| AudioControlError::EndpointNotFound(id.to_string()))?;
        // SAFETY: activates the writable endpoint-volume interface; a
        // disabled endpoint refuses activation.
        let volume = unsafe { device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) }
            .map_err(|error| AudioControlError::Failed(error.to_string()))?;
        Ok(volume)
    }

    fn property(device: &IMMDevice, key: &PROPERTYKEY) -> Option<String> {
        // SAFETY: read-only property store on a live endpoint device.
        let store = unsafe { device.OpenPropertyStore(STGM_READ) }.ok()?;
        // SAFETY: `key` is a valid static property key.
        let value: PROPVARIANT = unsafe { store.GetValue(key) }.ok()?;
        let mut value = value;
        // SAFETY: `value` is a live PROPVARIANT owned by us.
        let text = unsafe { PropVariantToStringAlloc(&raw const value) }
            .ok()
            .map(|ptr| {
                // SAFETY: `PropVariantToStringAlloc` returned a NUL-terminated string.
                let text = unsafe { pwstr_to_string(ptr) };
                // SAFETY: `PropVariantToStringAlloc` allocated `ptr` with CoTaskMem.
                unsafe { CoTaskMemFree(Some(ptr.0.cast())) };
                text
            });
        // SAFETY: clearing a PROPVARIANT we own exactly once.
        let _ = unsafe { PropVariantClear(&raw mut value) };
        text.filter(|s| !s.is_empty())
    }

    /// Copy a NUL-terminated UTF-16 string into an owned `String`.
    ///
    /// # Safety
    /// `ptr` must point at a valid NUL-terminated UTF-16 buffer.
    unsafe fn pwstr_to_string(ptr: PWSTR) -> String {
        let mut len = 0usize;
        // SAFETY: caller guarantees a terminated buffer.
        while unsafe { *ptr.0.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: `len` was measured within the same buffer.
        let slice = unsafe { std::slice::from_raw_parts(ptr.0, len) };
        String::from_utf16_lossy(slice)
    }

    /// Interface paths of all present USB devices.
    pub(super) fn present_usb_paths() -> Vec<String> {
        let guid = GUID_DEVINTERFACE_USB_DEVICE;
        let mut len = 0u32;
        // SAFETY: a null enumerator asks for all present interfaces of the class.
        let status = unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &raw mut len,
                &raw const guid,
                PWSTR::null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if status != CR_SUCCESS || len == 0 {
            return Vec::new();
        }
        let mut buffer = vec![0u16; len as usize];
        // SAFETY: buffer has the size the previous call reported.
        let status = unsafe {
            CM_Get_Device_Interface_ListW(
                &raw const guid,
                PWSTR::null(),
                &mut buffer,
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            )
        };
        if status != CR_SUCCESS {
            return Vec::new();
        }
        buffer
            .split(|&unit| unit == 0)
            .filter(|part| !part.is_empty())
            .map(String::from_utf16_lossy)
            .filter(|path| parse_usb_ids(path).is_some())
            .collect()
    }

    /// Diagnostic probe (read-only): for every capture endpoint, print its
    /// id, state, and what the property store actually returns for
    /// `PKEY_Device_FriendlyName`, `PKEY_Device_InstanceId` and the audio
    /// engine's instance path. Used to ground-truth the `device_path` shape
    /// of the inventory on a live host. Only the ignored probe test calls
    /// it.
    #[cfg(test)]
    pub(super) fn probe_capture_endpoints() {
        use windows::Win32::Devices::FunctionDiscovery::{
            PKEY_Device_FriendlyName, PKEY_Device_InstanceId,
        };
        use windows::Win32::Media::Audio::{DEVICE_STATE, DEVICE_STATEMASK_ALL, eCapture};
        let _com = ComApartment::enter();
        let Some(enumerator) = enumerator() else {
            println!("probe: no enumerator");
            return;
        };
        // SAFETY: capture-flow enumeration on a live enumerator in this apartment.
        let Ok(collection) = (unsafe {
            enumerator.EnumAudioEndpoints(eCapture, DEVICE_STATE(DEVICE_STATEMASK_ALL))
        }) else {
            println!("probe: EnumAudioEndpoints failed");
            return;
        };
        // SAFETY: live collection.
        let count = unsafe { collection.GetCount() }.unwrap_or(0);
        println!("probe: {count} capture endpoints");
        for index in 0..count {
            // SAFETY: index below count.
            let Ok(device) = (unsafe { collection.Item(index) }) else {
                continue;
            };
            // SAFETY: getter on a live device.
            let id = device_id(&device).unwrap_or_else(|| "<no id>".into());
            // SAFETY: getter on a live device.
            let state = unsafe { device.GetState() }.map_or(0xffff_ffff, |s| s.0);
            // SAFETY: read-only store on a live device.
            let store = match unsafe { device.OpenPropertyStore(STGM_READ) } {
                Ok(store) => store,
                Err(error) => {
                    println!("probe: {id} state={state:#x} OpenPropertyStore failed: {error}");
                    continue;
                }
            };
            // SAFETY: read-only store.
            let friendly = unsafe { store.GetValue(&PKEY_Device_FriendlyName) };
            // SAFETY: read-only store.
            let instance = unsafe { store.GetValue(&PKEY_Device_InstanceId) };
            // SAFETY: read-only store.
            let instance_path = unsafe { store.GetValue(&AUDIO_ENGINE_INSTANCE_PATH) };
            println!(
                "probe: {id} state={state:#x} friendly={friendly:?} instance={instance:?} \
                 instance_path={instance_path:?}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_vid_pid_from_directshow_and_pnp_paths() {
        assert_eq!(
            parse_usb_ids(r"\\?\usb#vid_046d&pid_0893&mi_00#9&56d9c30&0&0000#{guid}\global"),
            Some((0x046d, 0x0893))
        );
        assert_eq!(
            parse_usb_ids(r"USB\VID_046D&PID_0AD8\6B123456"),
            Some((0x046d, 0x0ad8))
        );
        assert_eq!(parse_usb_ids("HDAUDIO\\FUNC_01&VEN_10EC"), None);
        assert_eq!(parse_usb_ids("vid_046d&pid_xx"), None);
        assert_eq!(parse_usb_ids("vid_046d"), None);
    }

    #[test]
    fn headset_path_matches_registry_and_ignores_other_usb_devices() {
        let g735 = headset_from_path(
            r"\\?\USB#VID_046D&PID_0AD8#ABC#{a5dcbf10-6530-11d2-901f-00c04fb951ed}",
        )
        .expect("G735 interface matches the registry");
        assert_eq!(g735.name, "G735 Gaming Headset");
        assert_eq!(g735.driver_id, "logitech-gaming-headset");
        assert_eq!(g735.vendor_id, 0x046d);
        assert_eq!(g735.product_id, 0x0ad8);
        assert!(!g735.managed);
        assert!(headset_from_path(r"\\?\usb#vid_046d&pid_0893#123").is_none());
        assert!(headset_from_path("not a device").is_none());
    }

    #[test]
    fn empty_enumerations_stay_empty_lists() {
        // A machine without headsets or on a non-Windows host degrades to empty
        // lists, not errors, and they serialize as arrays rather than null.
        assert_eq!(list_headsets_from_paths(&[]), Vec::<HeadsetInfo>::new());
        let empty: Vec<AudioEndpointInfo> = Vec::new();
        assert_eq!(
            serde_json::to_string(&empty).expect("serialize empty endpoints"),
            "[]"
        );
    }

    fn list_headsets_from_paths(paths: &[String]) -> Vec<HeadsetInfo> {
        paths.iter().filter_map(|p| headset_from_path(p)).collect()
    }

    #[test]
    fn audio_states_map_from_device_state_bits() {
        assert_eq!(state_from_bits(0x1), AudioState::Active);
        assert_eq!(state_from_bits(0x2), AudioState::Disabled);
        assert_eq!(state_from_bits(0x4), AudioState::NotPresent);
        assert_eq!(state_from_bits(0x8), AudioState::Unplugged);
        assert_eq!(state_from_bits(0), AudioState::Unknown);
        assert_eq!(state_from_bits(0xff), AudioState::Unknown);
    }

    #[test]
    fn volume_scalar_becomes_clamped_percent() {
        assert_eq!(volume_pct(0.0), 0);
        assert_eq!(volume_pct(0.6), 60);
        assert_eq!(volume_pct(0.605), 61);
        assert_eq!(volume_pct(1.0), 100);
        assert_eq!(volume_pct(1.5), 100);
        assert_eq!(volume_pct(-0.2), 0);
        assert_eq!(volume_pct(f32::NAN), 0);
    }

    /// The write path is the read path inverted: every percent reads back
    /// from the very scalar the setter wrote, including both bounds.
    #[test]
    #[cfg(target_os = "windows")]
    fn percent_round_trips_through_the_scalar_write_path() {
        for percent in 0u8..=100 {
            assert_eq!(volume_pct(win::scalar_for(percent)), percent);
        }
    }

    #[test]
    fn endpoint_kind_follows_name_then_direction() {
        assert_eq!(
            kind_for(AudioDirection::Capture, "Microphone (Realtek)"),
            AudioKind::Microphone
        );
        assert_eq!(
            kind_for(AudioDirection::Render, "Speakers (Realtek)"),
            AudioKind::Speaker
        );
        assert_eq!(
            kind_for(AudioDirection::Render, "G735 Gaming Headset"),
            AudioKind::Headset
        );
        assert_eq!(
            kind_for(AudioDirection::Capture, "Гарнитура (USB Audio)"),
            AudioKind::Headset
        );
    }

    #[test]
    fn strips_only_the_audio_engine_index_prefix() {
        assert_eq!(
            strip_audio_index_prefix(r"{1}.USB\VID_046D&PID_081B&MI_02\7&17733897&0&0002"),
            r"USB\VID_046D&PID_081B&MI_02\7&17733897&0&0002"
        );
        assert_eq!(
            strip_audio_index_prefix(r"{12}.HDAUDIO\FUNC_01&VEN_10EC&DEV_0269"),
            r"HDAUDIO\FUNC_01&VEN_10EC&DEV_0269"
        );
        // The stripped C310 value still parses as the device's USB ids.
        assert_eq!(
            parse_usb_ids(strip_audio_index_prefix(
                r"{1}.USB\VID_046D&PID_081B&MI_02\7&17733897&0&0002"
            )),
            Some((0x046d, 0x081b))
        );
        // Bare paths pass through; no prefix, no dot, and non-digit prefixes
        // are all left alone.
        assert_eq!(
            strip_audio_index_prefix(r"USB\VID_046D&PID_081B\6&298A40CB&0&0000"),
            r"USB\VID_046D&PID_081B\6&298A40CB&0&0000"
        );
        assert_eq!(strip_audio_index_prefix(r"{1}USB\X"), r"{1}USB\X");
        assert_eq!(strip_audio_index_prefix(r"{1x}.USB\X"), r"{1x}.USB\X");
        assert_eq!(strip_audio_index_prefix(r"USB\VID_{2}"), r"USB\VID_{2}");
        assert_eq!(strip_audio_index_prefix("NOBRACE"), "NOBRACE");
    }

    /// Live-host invariant of the fallback: a reported instance path is a
    /// bare device id, never the raw `{<node>}.…` audio-engine value and
    /// never empty. Endpoints without any path (no store property on this
    /// host) stay `None` and are skipped.
    #[test]
    #[cfg(target_os = "windows")]
    fn reported_device_paths_are_bare_instance_ids() {
        for endpoint in list_microphones() {
            let Some(path) = &endpoint.device_path else {
                continue;
            };
            assert!(!path.starts_with('{'), "index prefix leaked into {path}");
            assert!(
                path.contains('\\') || path.contains('/'),
                "{path} is not a device instance path"
            );
        }
    }

    #[test]
    fn endpoint_and_camera_serialize_with_spec_fields() {
        let endpoint = AudioEndpointInfo {
            name: "Микрофон (Realtek High Definition Audio)".into(),
            id: "{0.0.1.00000000}.{test}".into(),
            kind: AudioKind::Microphone,
            direction: AudioDirection::Capture,
            state: AudioState::Active,
            is_default: true,
            volume_pct: Some(60),
            muted: Some(false),
            device_path: None,
            class: "AudioEndpoint".into(),
        };
        let json = serde_json::to_value(&endpoint).expect("serialize endpoint");
        assert_eq!(json["kind"], "microphone");
        assert_eq!(json["direction"], "capture");
        assert_eq!(json["state"], "active");
        assert_eq!(json["volume_pct"], 60);
        assert_eq!(json["muted"], false);
        assert_eq!(json["class"], "AudioEndpoint");

        let link = UsbLinkInfo::from(UsbLink {
            speed: UsbSpeed::High,
            capable: Some(UsbSpeed::Super),
        });
        assert_eq!(link.speed, "USB 2.0 (480 Mbps)");
        assert!(link.super_speed_capable);

        let control = ControlInfo {
            control: "brightness".into(),
            min: 0,
            max: 100,
            default_value: 50,
            current: 50,
        };
        let json = serde_json::to_value(&control).expect("serialize control");
        assert_eq!(json["control"], "brightness");
        assert_eq!(json["default"], 50);
    }

    #[test]
    fn lists_do_not_panic_on_this_host() {
        // Both calls are read-only and must return (possibly empty) vectors.
        let _ = list_cameras();
        let _ = list_microphones();
        let _ = list_headsets();
    }

    /// Regression guard: MMDevice COM lives in a thread's apartment, and the
    /// CLI calls `list_microphones`/`list_headsets` from a bare thread. The
    /// entry points enter their own apartment, so the enumeration must run —
    /// without a panic and with consistent fields — on a thread that started
    /// with no COM at all.
    #[test]
    #[cfg(target_os = "windows")]
    fn audio_enumeration_survives_a_bare_thread() {
        std::thread::spawn(|| {
            let mics = list_microphones();
            assert!(
                mics.iter()
                    .all(|endpoint| endpoint.direction == AudioDirection::Capture)
            );
            let headsets = list_headsets();
            assert!(headsets.iter().all(|headset| !headset.managed));
        })
        .join()
        .expect("enumeration completed on a bare thread");
    }

    /// Repeated enumeration on one thread must keep the apartment balanced:
    /// the first entry owns it, the later entries borrow it, and neither may
    /// uninitialize what the earlier one still holds. Field consistency across
    /// repeats is the observable guard.
    #[test]
    #[cfg(target_os = "windows")]
    fn repeated_audio_enumeration_keeps_the_apartment_balanced() {
        std::thread::spawn(|| {
            let first = list_microphones();
            assert!(first.iter().all(|e| e.direction == AudioDirection::Capture));
            for pass in 0..3 {
                let again = list_microphones();
                let ids: Vec<&str> = first.iter().map(|e| e.id.as_str()).collect();
                let again_ids: Vec<&str> = again.iter().map(|e| e.id.as_str()).collect();
                assert_eq!(ids, again_ids, "pass {pass} saw a different endpoint set");
                let kinds: Vec<&AudioKind> = first.iter().map(|e| &e.kind).collect();
                let again_kinds: Vec<&AudioKind> = again.iter().map(|e| &e.kind).collect();
                assert_eq!(kinds, again_kinds);
                let headsets = list_headsets();
                assert!(headsets.iter().all(|h| !h.managed));
            }
        })
        .join()
        .expect("repeated enumeration completed on a bare thread");
    }

    /// Diagnostic probe: print what the property store of every capture
    /// endpoint actually returns, to ground-truth `device_path` on a live
    /// host. Run with `cargo test -p openlogi-camera -- --ignored
    /// --nocapture`; no assertion, output only.
    #[test]
    #[cfg(target_os = "windows")]
    #[ignore = "diagnostic probe; run with --ignored --nocapture on a live host"]
    fn probe_capture_endpoint_property_stores() {
        win::probe_capture_endpoints();
    }
}
