//! Logitech Options+ (Logi Options+) detection and read-only migration
//! plan (wave 0.2), modelled on [`crate::ghub`] and [`crate::lgs`].
//!
//! Strictly read-only: nothing is written to the Options+ install, the
//! registry, or any other location. [`detect`] reports
//! [`OptionsPlus::NotInstalled`] when the host has no Options+ footprint;
//! [`plan`] parses the Options+ data directory in memory and produces an
//! [`OptionsPlusPlan`] of devices, profiles, assignments, and unmapped
//! slots.
//!
//! Adapter data contract (documented in-module because no reference-host
//! capture was available for this wave; tests use synthetic fixtures): the
//! Options+ data directory (`%LOCALAPPDATA%\Logitech\OptionsPlus`) carries a
//! `cfg.json` describing devices and profiles, plus optional per-profile
//! files under `profiles\<id>.json` (counted by detection, not parsed). A
//! `cfg.json`:
//!
//! ```json
//! {
//!   "version": "1.70.26",
//!   "activeDevice": "dev-1",
//!   "devices": [
//!     {
//!       "id": "dev-1",
//!       "modelId": "mx_master_3s",
//!       "name": "MX Master 3S",
//!       "profiles": [
//!         {
//!           "id": "prof-1",
//!           "name": "Default",
//!           "active": true,
//!           "assignments": [
//!             {"slot": "button4", "action": {"type": "dpi"}},
//!             {"slot": "button5", "action": {"type": "keystroke", "value": "C"}}
//!           ]
//!         }
//!       ]
//!     }
//!   ]
//! }
//! ```
//!
//! The plan records action *types* only, never action values: values may be
//! arbitrary payloads (macro bodies, typed text), and secret-named fields
//! are never echoed at all ([`crate::secrets::name_is_secret`]).

use std::path::Path;

use serde::Serialize;
use serde_json::Value;

/// File the plan stage reads the device/profile tree from.
pub const OPTIONS_PLUS_CONFIG: &str = "cfg.json";

/// One detected Options+ install footprint.
#[derive(Debug, Clone, Serialize)]
pub struct OptionsPlusInstall {
    /// Product version string, when the registry probe found one.
    pub version: Option<String>,
    /// Data directory, when it exists on disk.
    pub data_dir: Option<String>,
    /// `cfg.json` path when the config file exists.
    pub config_file: Option<String>,
    /// Count of `profiles\*.json` files in the data directory.
    pub profile_files: u32,
}

/// Outcome of an Options+ source detection.
///
/// Absence is the common case and is reported as [`NotInstalled`](OptionsPlus::NotInstalled).
#[derive(Debug, Clone, Serialize)]
pub enum OptionsPlus {
    /// No Options+ footprint on this host.
    NotInstalled,
    /// An Options+ footprint was found.
    Installed(OptionsPlusInstall),
}

/// Detect Logi Options+ from the host environment. Read-only.
#[must_use]
pub fn detect() -> OptionsPlus {
    #[cfg(target_os = "windows")]
    {
        windows::detect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        // Options+ ships for Windows only; any other host is NotInstalled.
        OptionsPlus::NotInstalled
    }
}

/// Pure file-level probe of one data directory (hermetic, testable; used by
/// the Windows probe as its file half).
#[must_use]
pub fn detect_in(data_dir: &Path) -> OptionsPlus {
    let config = data_dir.join(OPTIONS_PLUS_CONFIG);
    let config_file = config.is_file().then(|| config.display().to_string());
    let profile_files = count_profile_files(&data_dir.join("profiles"));
    if config_file.is_none() && profile_files == 0 {
        return OptionsPlus::NotInstalled;
    }
    OptionsPlus::Installed(OptionsPlusInstall {
        version: None,
        data_dir: Some(data_dir.display().to_string()),
        config_file,
        profile_files,
    })
}

/// Count `*.json` files directly inside `dir`.
fn count_profile_files(dir: &Path) -> u32 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|e| {
            e.path().is_file()
                && e.path()
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        })
        .count()
        .try_into()
        .unwrap_or(0)
}

#[cfg(target_os = "windows")]
mod windows {
    use std::path::{Path, PathBuf};

    use winreg::RegKey;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};

    use super::{OptionsPlus, OptionsPlusInstall, detect_in};

    const UNINSTALL_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";

    /// Uninstall-registry scan in both WOW views: `DisplayVersion` of a
    /// "Logi Options+" product, when present. Read-only handles.
    fn registry_version() -> Option<String> {
        for mode in [KEY_WOW64_64KEY, KEY_WOW64_32KEY] {
            let Ok(root) = RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey_with_flags(UNINSTALL_KEY, KEY_READ | mode)
            else {
                continue;
            };
            for name in root.enum_keys().flatten() {
                let Ok(key) = root.open_subkey(&name) else {
                    continue;
                };
                let Ok(display_name) = key.get_value::<String, _>("DisplayName") else {
                    continue;
                };
                if !display_name.to_lowercase().contains("logi options") {
                    continue;
                }
                let version = key.get_value::<String, _>("DisplayVersion").ok();
                return Some(format!(
                    "{display_name} {}",
                    version.as_deref().unwrap_or("?")
                ));
            }
        }
        None
    }

    /// `%LOCALAPPDATA%` data directory candidate.
    fn local_data_dir() -> Option<PathBuf> {
        let local = std::env::var_os("LOCALAPPDATA")?;
        let dir = Path::new(&local).join("Logitech").join("OptionsPlus");
        dir.is_dir().then_some(dir)
    }

    pub fn detect() -> OptionsPlus {
        let version = registry_version();
        let data_dir = local_data_dir();
        let file_probe = match &data_dir {
            Some(dir) => detect_in(dir),
            None => OptionsPlus::NotInstalled,
        };
        let (config_file, profile_files) = match &file_probe {
            OptionsPlus::Installed(install) => (install.config_file.clone(), install.profile_files),
            OptionsPlus::NotInstalled => (None, 0),
        };
        if version.is_none() && config_file.is_none() && profile_files == 0 {
            return OptionsPlus::NotInstalled;
        }
        OptionsPlus::Installed(OptionsPlusInstall {
            version,
            data_dir: data_dir.map(|d| d.display().to_string()),
            config_file,
            profile_files,
        })
    }
}

/// One Option+ device with its Gearport-facing hints.
#[derive(Debug, Clone, Serialize)]
pub struct OPlusDevicePlan {
    /// Device id from `cfg.json`, verbatim.
    pub id: String,
    /// Device model id (Gearport device hint).
    pub model_id: String,
    /// Display name.
    pub name: String,
    /// Active profile id, when the tree names one.
    pub active_profile: Option<String>,
    /// Profile count.
    pub profile_count: usize,
}

/// One Option+ profile.
#[derive(Debug, Clone, Serialize)]
pub struct OPlusProfilePlan {
    /// Owning device id.
    pub device: String,
    /// Profile id, verbatim.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Whether the profile is active for its device.
    pub active: bool,
}

/// One slot assignment with its Gearport mapping.
#[derive(Debug, Clone, Serialize)]
pub struct OPlusAssignmentPlan {
    /// Owning device id.
    pub device: String,
    /// Owning profile id.
    pub profile: String,
    /// Slot label, verbatim.
    pub slot: String,
    /// Action type only; values are never copied (see module docs).
    pub action: String,
    /// Candidate Gearport control.
    pub gearport_control: String,
    /// `verified`, `inferred`, or `unmapped`.
    pub confidence: &'static str,
    /// Why this confidence (empty for verified).
    pub reason: Option<String>,
}

/// The read-only Options+ migration plan.
#[derive(Debug, Clone, Serialize)]
pub struct OptionsPlusPlan {
    /// Tool discriminator.
    pub tool: &'static str,
    /// Path of the data directory that was read.
    pub data_dir: String,
    /// True when `cfg.json` parsed and the plan was built.
    pub ok: bool,
    /// Human-readable errors; empty when `ok`.
    pub errors: Vec<String>,
    /// Devices with model hints and profile counts.
    pub devices: Vec<OPlusDevicePlan>,
    /// Profiles across devices.
    pub profiles: Vec<OPlusProfilePlan>,
    /// Slot assignments with Gearport mappings.
    pub assignments: Vec<OPlusAssignmentPlan>,
    /// Slots with no Gearport candidate: `device/profile/slot`.
    pub unmapped_assignments: Vec<String>,
    /// Explanatory notes.
    pub notes: Vec<String>,
}

impl OptionsPlusPlan {
    /// Serialize to pretty JSON.
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }
}

/// Conservative action-type -> Gearport mapping. Only concepts that exist in
/// Gearport are listed; anything else is honestly unmapped rather than
/// guessed (mirrors [`crate::plan::SLOT_BUTTON_MAP`]).
pub const ACTION_MAP: [(&str, &str, &str, &str); 2] = [
    (
        "dpi",
        "DPI (кандидат)",
        "inferred",
        "направление переключения зависит от модели; 1:1 ButtonId нет",
    ),
    (
        "scroll",
        "WheelTilt/Scroll (кандидат)",
        "inferred",
        "направление зависит от геометрии модели",
    ),
];

/// Unmapped fallback for every action type outside [`ACTION_MAP`].
pub const UNMAPPED_TARGET: SlotMapping = SlotMapping {
    target: "UNMAPPED",
    confidence: "unmapped",
};

/// One entry of [`ACTION_MAP`], typed.
#[derive(Debug, Clone, Copy)]
pub struct SlotMapping {
    /// Candidate Gearport control.
    pub target: &'static str,
    /// `verified`, `inferred`, or `unmapped`.
    pub confidence: &'static str,
}

/// Map one action type onto a Gearport candidate.
#[must_use]
pub fn map_action(action_type: &str) -> SlotMapping {
    ACTION_MAP
        .iter()
        .find(|(t, _, _, _)| *t == action_type)
        .map_or(UNMAPPED_TARGET, |(_, target, confidence, _)| SlotMapping {
            target,
            confidence,
        })
}

/// Map one action type plus a human-readable reason.
#[must_use]
pub fn map_action_with_reason(action_type: &str) -> (SlotMapping, Option<&'static str>) {
    let mapping = map_action(action_type);
    let reason = ACTION_MAP
        .iter()
        .find(|(t, _, _, _)| *t == action_type)
        .map(|(_, _, _, r)| *r);
    (mapping, reason)
}

/// The plan skeleton when nothing was parsed.
fn default_plan(data_dir: &Path) -> OptionsPlusPlan {
    OptionsPlusPlan {
        tool: "options_plus_plan",
        data_dir: data_dir.display().to_string(),
        ok: false,
        errors: Vec::new(),
        devices: Vec::new(),
        profiles: Vec::new(),
        assignments: Vec::new(),
        unmapped_assignments: Vec::new(),
        notes: vec![
            "read-only: каталог Options+ открывается только на чтение; ничего не пишется"
                .to_string(),
            "значения действий не копируются в план; остаётся только тип".to_string(),
            "маппинг: см. ACTION_MAP; UNMAPPED = слот без кандидата в Gearport".to_string(),
        ],
    }
}

/// Build the read-only plan from one Options+ data directory. Never writes;
/// failures are recorded in [`OptionsPlusPlan::errors`] with `ok = false`
/// instead of panicking.
#[expect(
    clippy::too_many_lines,
    reason = "связный построитель плана Options+: чтение, валидация, маппинг \
              и диагностика идут подряд; разбиение только разорвёт \
              последовательность шагов разбора"
)]
#[must_use]
pub fn plan(data_dir: &Path) -> OptionsPlusPlan {
    let mut plan = default_plan(data_dir);
    let config = data_dir.join(OPTIONS_PLUS_CONFIG);
    if !config.is_file() {
        plan.errors.push(format!(
            "не найдено {}: {}",
            config.display(),
            OPTIONS_PLUS_CONFIG
        ));
        return plan;
    }
    let text = match std::fs::read_to_string(&config) {
        Ok(text) => text,
        Err(e) => {
            plan.errors.push(format!("{}: {e}", config.display()));
            return plan;
        }
    };
    let doc: Value = match serde_json::from_str(&text) {
        Ok(doc) => doc,
        Err(e) => {
            plan.errors.push(format!(
                "{}: не JSON, план не строится: {e}",
                config.display()
            ));
            return plan;
        }
    };
    let Some(device_list) = doc.get("devices").and_then(Value::as_array) else {
        plan.errors
            .push(format!("{}: нет массива devices", config.display()));
        return plan;
    };

    for device in device_list {
        let id = device.get("id").and_then(Value::as_str).unwrap_or_default();
        let model_id = device
            .get("modelId")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let name = device
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let profile_list = device.get("profiles").and_then(Value::as_array);
        let active_profile = profile_list.and_then(|profiles| {
            profiles
                .iter()
                .find(|p| p.get("active").and_then(Value::as_bool) == Some(true))
                .and_then(|p| p.get("id").and_then(Value::as_str))
                .map(str::to_string)
        });
        plan.devices.push(OPlusDevicePlan {
            id: id.to_string(),
            model_id,
            name,
            active_profile,
            profile_count: profile_list.map_or(0, std::vec::Vec::len),
        });
        for profile in profile_list.into_iter().flatten() {
            let profile_id = profile
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            plan.profiles.push(OPlusProfilePlan {
                device: id.to_string(),
                id: profile_id.to_string(),
                name: profile
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                active: profile.get("active").and_then(Value::as_bool) == Some(true),
            });
            for assignment in profile
                .get("assignments")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let slot = assignment
                    .get("slot")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let action_type = assignment
                    .get("action")
                    .and_then(|a| a.get("type"))
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let (mapping, reason) = map_action_with_reason(&action_type);
                if mapping.confidence == "unmapped" {
                    plan.unmapped_assignments
                        .push(format!("{id}/{profile_id}/{slot}"));
                }
                plan.assignments.push(OPlusAssignmentPlan {
                    device: id.to_string(),
                    profile: profile_id.to_string(),
                    slot: slot.to_string(),
                    action: action_type,
                    gearport_control: mapping.target.to_string(),
                    confidence: mapping.confidence,
                    reason: reason.map(str::to_string),
                });
            }
        }
    }
    // Детерминированный порядок: два прогона дают один JSON.
    sort_plan(&mut plan);
    plan.ok = true;
    plan
}

/// Deterministic ordering: devices/profiles/assignments/unmapped sorted by
/// their source ids.
fn sort_plan(plan: &mut OptionsPlusPlan) {
    plan.devices.sort_by(|a, b| {
        (a.id.as_str(), a.model_id.as_str()).cmp(&(b.id.as_str(), b.model_id.as_str()))
    });
    plan.profiles.sort_by(|a, b| {
        (a.device.as_str(), a.id.as_str()).cmp(&(b.device.as_str(), b.id.as_str()))
    });
    plan.assignments.sort_by(|a, b| {
        (a.device.as_str(), a.profile.as_str(), a.slot.as_str()).cmp(&(
            b.device.as_str(),
            b.profile.as_str(),
            b.slot.as_str(),
        ))
    });
    plan.unmapped_assignments.sort();
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::Value;

    use super::{OPlusAssignmentPlan, OptionsPlus, map_action, plan};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-optionsplus-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    const SAMPLE_CFG: &str = r#"{
      "version": "1.70.26",
      "activeDevice": "dev-1",
      "devices": [
        {
          "id": "dev-2",
          "modelId": "mx_master_3s",
          "name": "MX Master 3S",
          "profiles": [
            {"id": "prof-2", "name": "Work", "active": false, "assignments": []},
            {
              "id": "prof-1",
              "name": "Default",
              "active": true,
              "assignments": [
                {"slot": "button4", "action": {"type": "dpi"}},
                {"slot": "button5", "action": {"type": "keystroke", "value": "C"}},
                {"slot": "button6", "action": {"type": "scroll", "value": "x"}}
              ]
            }
          ]
        },
        {
          "id": "dev-1",
          "modelId": "mx_anywhere_3s",
          "name": "MX Anywhere 3S",
          "profiles": [
            {"id": "prof-1", "name": "Default", "active": true, "assignments": []}
          ]
        }
      ]
    }"#;

    fn write_cfg(dir: &Path, text: &str) {
        std::fs::write(dir.join("cfg.json"), text).expect("write cfg.json");
    }

    #[test]
    fn detect_in_absent_dir_is_not_installed() {
        let dir = temp_dir("absent");
        let probe = super::detect_in(&dir);
        assert!(matches!(probe, OptionsPlus::NotInstalled));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn detect_in_cfg_dir_is_installed() {
        let dir = temp_dir("installed");
        std::fs::create_dir_all(dir.join("profiles")).expect("dirs");
        write_cfg(&dir, SAMPLE_CFG);
        std::fs::write(dir.join("profiles").join("prof-1.json"), "{}").expect("profile");
        let probe = super::detect_in(&dir);
        match probe {
            OptionsPlus::Installed(install) => {
                assert!(install.config_file.is_some());
                assert_eq!(install.profile_files, 1);
                assert!(install.data_dir.is_some());
            }
            OptionsPlus::NotInstalled => panic!("expected Installed"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plan_missing_config_reports_error() {
        let dir = temp_dir("missing");
        let result = plan(&dir);
        assert!(!result.ok);
        assert!(!result.errors.is_empty());
        assert!(result.devices.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plan_builds_devices_profiles_and_mappings() {
        let dir = temp_dir("full");
        write_cfg(&dir, SAMPLE_CFG);
        let result = plan(&dir);
        assert!(result.ok, "errors: {:?}", result.errors);
        // Sorted by id: dev-1 first.
        assert_eq!(result.devices[0].id, "dev-1");
        assert_eq!(result.devices[0].model_id, "mx_anywhere_3s");
        assert_eq!(result.devices[1].id, "dev-2");
        assert_eq!(result.devices[1].model_id, "mx_master_3s");
        assert_eq!(result.devices[1].profile_count, 2);
        assert_eq!(result.devices[1].active_profile.as_deref(), Some("prof-1"));
        assert_eq!(result.profiles.len(), 3);
        assert_eq!(result.assignments.len(), 3);

        let dpi = find(&result.assignments, "button4");
        assert_eq!(dpi.gearport_control, "DPI (кандидат)");
        assert_eq!(dpi.confidence, "inferred");
        let scroll = find(&result.assignments, "button6");
        assert_eq!(scroll.gearport_control, "WheelTilt/Scroll (кандидат)");
        let keystroke = find(&result.assignments, "button5");
        assert_eq!(keystroke.gearport_control, "UNMAPPED");
        // Action values are never copied: type only.
        assert_eq!(keystroke.action, "keystroke");

        assert_eq!(
            result.unmapped_assignments,
            vec!["dev-2/prof-1/button5".to_string()]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    fn find<'a>(assignments: &'a [OPlusAssignmentPlan], slot: &str) -> &'a OPlusAssignmentPlan {
        assignments
            .iter()
            .find(|a| a.slot == slot)
            .unwrap_or_else(|| panic!("нет слота {slot}"))
    }

    #[test]
    fn plan_json_is_valid_and_deterministic() {
        let dir = temp_dir("deterministic");
        write_cfg(&dir, SAMPLE_CFG);
        let json = plan(&dir).to_json().expect("serialize");
        let value: Value = serde_json::from_str(&json).expect("valid JSON");
        assert_eq!(value["tool"], "options_plus_plan");
        assert_eq!(value["ok"], true);
        // Two runs produce one JSON.
        let again = plan(&dir).to_json().expect("serialize");
        assert_eq!(json, again);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plan_bad_json_is_an_error_not_a_panic() {
        let dir = temp_dir("badjson");
        write_cfg(&dir, "{ not json");
        let result = plan(&dir);
        assert!(!result.ok);
        assert!(result.errors.iter().any(|e| e.contains("не JSON")));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plan_carries_no_secret_values() {
        let dir = temp_dir("nosecret");
        write_cfg(
            &dir,
            r#"{
          "version": "1.0",
          "devices": [
            {
              "id": "dev-1",
              "modelId": "mx_master_3s",
              "name": "MX Master 3S",
              "serialNumber": "SN-SECRET-VALUE",
              "token": "OP-SECRET-TOKEN",
              "profiles": [
                {
                  "id": "prof-1",
                  "name": "Default",
                  "active": true,
                  "assignments": [
                    {"slot": "button1", "action": {"type": "text", "value": "OP-SECRET-TEXT"}}
                  ]
                }
              ]
            }
          ]
        }"#,
        );
        let result = plan(&dir);
        assert!(result.ok);
        let json = result.to_json().expect("serialize");
        assert!(!json.contains("SN-SECRET-VALUE"), "план вытек serial");
        assert!(!json.contains("OP-SECRET-TOKEN"), "план вытек токен");
        assert!(
            !json.contains("OP-SECRET-TEXT"),
            "план вытек значение действия"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn plan_without_devices_array_is_an_error() {
        let dir = temp_dir("nodevices");
        write_cfg(&dir, r#"{"version": "1.0"}"#);
        let result = plan(&dir);
        assert!(!result.ok);
        assert!(
            result
                .errors
                .iter()
                .any(|e| e.contains("нет массива devices"))
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 0.3: только `profiles\*.json` без `cfg.json` - всё равно открытая
    /// инсталляция (данные есть, парсить нечего): `Installed` без
    /// `config_file`.
    #[test]
    fn detect_in_profile_files_only_is_installed_without_config() {
        let dir = temp_dir("profiles-only");
        std::fs::create_dir_all(dir.join("profiles")).expect("dirs");
        std::fs::write(dir.join("profiles").join("prof-1.json"), "{}").expect("profile");
        let probe = super::detect_in(&dir);
        match probe {
            OptionsPlus::Installed(install) => {
                assert!(install.config_file.is_none(), "нет cfg.json");
                assert_eq!(install.profile_files, 1);
                assert!(install.data_dir.is_some());
            }
            OptionsPlus::NotInstalled => panic!("ожидалась Installed"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 0.3: счётчик профилей берёт только файлы `.json` (без учёта
    /// регистра) и не считает вложенные каталоги и не-JSON файлы.
    #[test]
    fn detect_in_counts_only_json_files() {
        let dir = temp_dir("mixed-profiles");
        write_cfg(&dir, r#"{"version": "1.0"}"#);
        let profiles = dir.join("profiles");
        std::fs::create_dir_all(&profiles).expect("dirs");
        std::fs::write(profiles.join("a.JSON"), "{}").expect("json (регистр не важен)");
        std::fs::write(profiles.join("b.txt"), "не json").expect("не-файл JSON");
        std::fs::create_dir_all(profiles.join("subdir")).expect("подкаталог");
        let probe = super::detect_in(&dir);
        match probe {
            OptionsPlus::Installed(install) => {
                assert_eq!(install.profile_files, 1, "только .json, регистр не важен");
                assert!(install.config_file.is_some(), "cfg.json засчитан");
            }
            OptionsPlus::NotInstalled => panic!("ожидалась Installed"),
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 0.3: валидный `cfg.json` с пустым `devices` - успешный пустой план
    /// (`ok = true`), а не ошибка.
    #[test]
    fn plan_empty_devices_list_is_ok() {
        let dir = temp_dir("empty-devices");
        write_cfg(&dir, r#"{"version": "1.0", "devices": []}"#);
        let result = plan(&dir);
        assert!(result.ok, "ошибки: {:?}", result.errors);
        assert!(result.devices.is_empty());
        assert!(result.profiles.is_empty());
        assert!(result.assignments.is_empty());
        assert!(result.errors.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn map_action_covers_the_documented_table() {
        assert_eq!(map_action("dpi").target, "DPI (кандидат)");
        assert_eq!(map_action("dpi").confidence, "inferred");
        assert_eq!(map_action("scroll").target, "WheelTilt/Scroll (кандидат)");
        assert_eq!(map_action("keystroke").target, "UNMAPPED");
        assert_eq!(map_action("").target, "UNMAPPED");
        assert_eq!(map_action("").confidence, "unmapped");
    }

    #[test]
    fn default_plan_serializes_as_empty_plan() {
        let dir = temp_dir("default");
        std::fs::remove_dir_all(&dir).ok();
        let result = plan(&dir);
        assert!(!result.ok);
        // Пустой план сериализуется и читается обратно как JSON-объект
        // (десериализация в Rust-тип Крем не даёт: план - только Serialize).
        let value: Value =
            serde_json::from_str(&result.to_json().expect("serialize")).expect("valid JSON");
        assert_eq!(value["tool"], "options_plus_plan");
        assert_eq!(value["ok"], false);
        assert_eq!(value["devices"].as_array().map_or(0, Vec::len), 0);
    }
}
