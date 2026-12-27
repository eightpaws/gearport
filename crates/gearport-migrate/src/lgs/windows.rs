//! Windows: registry and file probes for LGS 9.04. Read-only — every registry
//! handle opens with read-class access and no file is written.

use std::path::{Path, PathBuf};

use winreg::RegKey;
use winreg::enums::RegType;
use winreg::enums::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
};

use crate::{
    lgs::{LgsDetection, Probe, RegistryValue},
    secrets,
};

const HKCU_LGS_KEY: &str = r"Software\Logitech\Logitech Gaming Software";
const HKLM_LGS_KEY: &str = r"SOFTWARE\Logitech\Logitech Gaming Software";
const UNINSTALL_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
const LGS_DIR_NAME: &str = "Logitech Gaming Software";

/// Registry value names the probe is allowed to echo (the whitelist of
/// `tools/lgs_probe.py`). Everything else is only counted.
const REG_VALUE_WHITELIST: [&str; 3] = ["Analytics", "AnalyticsFirstTime", "maxUpscaleResolution"];

/// How an enumerated registry value name is reported.
#[derive(Debug, PartialEq, Eq)]
enum Class {
    /// Whitelisted and not blacklisted: echo name, type, numeric value.
    Whitelisted,
    /// Not whitelisted and not blacklisted: echo the name only.
    Other,
    /// Secret-named (blacklist before whitelist): counted, never echoed.
    Secret,
}

/// Classify one enumerated value name. The blacklist wins over the whitelist,
/// so a name that looks secret can never be echoed.
fn classify(name: &str) -> Class {
    if secrets::name_is_secret(name) {
        Class::Secret
    } else if REG_VALUE_WHITELIST.contains(&name) {
        Class::Whitelisted
    } else {
        Class::Other
    }
}

/// Result of the HKCU probe.
struct RegistryProbe {
    key_present: bool,
    values: Vec<RegistryValue>,
    subkeys: Vec<String>,
    other_names: Vec<String>,
    secret_ignored: usize,
}

fn probe_registry() -> RegistryProbe {
    probe_registry_at(HKCU_LGS_KEY)
}

/// Read-only probe of one HKCU subkey path (the parameter exists so the
/// not-found path is testable without touching the real key).
fn probe_registry_at(path: &str) -> RegistryProbe {
    let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey(path) else {
        return RegistryProbe {
            key_present: false,
            values: Vec::new(),
            subkeys: Vec::new(),
            other_names: Vec::new(),
            secret_ignored: 0,
        };
    };
    let mut probe = RegistryProbe {
        key_present: true,
        values: Vec::new(),
        subkeys: Vec::new(),
        other_names: Vec::new(),
        secret_ignored: 0,
    };
    for item in key.enum_values() {
        let Ok((name, raw)) = item else { continue };
        match classify(&name) {
            Class::Secret => probe.secret_ignored += 1,
            Class::Other => probe.other_names.push(name),
            Class::Whitelisted => {
                let kind = format!("{:?}", raw.vtype);
                // DWORD/QWORD payloads are little-endian on Windows.
                let numeric = match raw.vtype {
                    RegType::REG_DWORD => raw
                        .bytes
                        .as_slice()
                        .try_into()
                        .ok()
                        .map(|b: [u8; 4]| u64::from(u32::from_ne_bytes(b))),
                    RegType::REG_QWORD => {
                        raw.bytes.as_slice().try_into().ok().map(u64::from_ne_bytes)
                    }
                    _ => None,
                };
                probe.values.push(RegistryValue {
                    name,
                    kind,
                    numeric,
                });
            }
        }
    }
    for name in key.enum_keys().flatten() {
        probe.subkeys.push(name);
    }
    probe
}

/// `version` and `InstallDir` from the HKLM product key, if present (both
/// WOW64 views).
fn hklm_product_key() -> (Option<String>, Option<String>) {
    let mut version = None;
    let mut install_dir = None;
    for flags in [KEY_READ | KEY_WOW64_64KEY, KEY_READ | KEY_WOW64_32KEY] {
        let Ok(key) =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(HKLM_LGS_KEY, flags)
        else {
            continue;
        };
        if version.is_none() {
            version = key.get_value::<String, _>("version").ok();
        }
        if install_dir.is_none() {
            install_dir = key.get_value::<String, _>("InstallDir").ok();
        }
    }
    (version, install_dir)
}

/// Scan both WOW64 views of the HKLM Uninstall keys for a "Logitech Gaming"
/// product, as `tools/lgs_probe.py` does.
fn uninstall_scan() -> Option<String> {
    for flags in [KEY_READ | KEY_WOW64_64KEY, KEY_READ | KEY_WOW64_32KEY] {
        let Ok(root) =
            RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(UNINSTALL_KEY, flags)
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
            if !display_name.to_lowercase().contains("logitech gaming") {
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

/// Install directory: the HKLM `InstallDir` when it points at a real
/// directory, otherwise the two Program Files bases.
fn find_install_dir(hklm_install: Option<&str>) -> Option<PathBuf> {
    if let Some(dir) = hklm_install {
        let path = PathBuf::from(dir);
        if path.is_dir() {
            return Some(path);
        }
    }
    for base in ["ProgramFiles", "ProgramFiles(x86)"] {
        let Some(root) = std::env::var_os(base) else {
            continue;
        };
        let candidate = Path::new(&root).join(LGS_DIR_NAME);
        if candidate.is_dir() {
            return Some(candidate);
        }
    }
    None
}

/// Count `*.xml` files directly inside `dir` (profile files, contract §1.1).
fn count_profile_xml(dir: &Path) -> u32 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut count = 0u32;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let is_xml = path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("xml"));
        if is_xml {
            count += 1;
        }
    }
    count
}

/// Entry count of `ghubDevices.json` — the conflict marker (contract §1.1):
/// length of the `ghubDevices` array (the shape `tools/lgs_probe.py` reads)
/// or of a top-level array, `None` otherwise.
fn ghub_devices_count(path: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(path).ok()?;
    let value: serde_json::Value = serde_json::from_str(&text).ok()?;
    let array = value
        .get("ghubDevices")
        .and_then(serde_json::Value::as_array)
        .or_else(|| value.as_array())?;
    u32::try_from(array.len()).ok()
}

/// A whitelisted numeric registry value as a flag.
fn flag(values: &[RegistryValue], name: &str) -> Option<u32> {
    values
        .iter()
        .find(|v| v.name == name)
        .and_then(|v| v.numeric)
        .and_then(|n| u32::try_from(n).ok())
}

pub fn detect() -> LgsDetection {
    let data_dir = std::env::var_os("LOCALAPPDATA")
        .map(|local| PathBuf::from(local).join("Logitech").join(LGS_DIR_NAME));
    let registry = probe_registry();
    let (product_version, hklm_install) = hklm_product_key();
    let version = product_version.or_else(uninstall_scan);
    let install_dir = find_install_dir(hklm_install.as_deref());
    let data_dir = data_dir.filter(|dir| dir.is_dir());
    let present = install_dir.is_some() || registry.key_present || data_dir.is_some();
    LgsDetection {
        present,
        probe: Probe::Windows,
        version,
        install_dir: install_dir.map(|p| p.display().to_string()),
        data_dir: data_dir.as_ref().map(|p| p.display().to_string()),
        registry_key_present: registry.key_present,
        settings_json: data_dir
            .as_deref()
            .is_some_and(|dir| dir.join("settings.json").is_file()),
        profile_files: data_dir
            .as_deref()
            .map_or(0, |dir| count_profile_xml(&dir.join("profiles"))),
        ghub_devices_json_count: data_dir
            .as_deref()
            .and_then(|dir| ghub_devices_count(&dir.join("ghubDevices.json"))),
        analytics: flag(&registry.values, "Analytics"),
        analytics_first_time: flag(&registry.values, "AnalyticsFirstTime"),
        other_value_names: registry.other_names,
        secret_values_ignored: registry.secret_ignored,
        subkeys: registry.subkeys,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{
        Class, RegistryProbe, classify, count_profile_xml, flag, ghub_devices_count,
        probe_registry_at,
    };
    use crate::lgs::RegistryValue;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-lgs-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn classify_whitelist_and_blacklist() {
        assert_eq!(classify("Analytics"), Class::Whitelisted);
        assert_eq!(classify("AnalyticsFirstTime"), Class::Whitelisted);
        assert_eq!(classify("maxUpscaleResolution"), Class::Whitelisted);
        assert_eq!(classify("AudioDevices"), Class::Other);
        assert_eq!(classify("SerialNumber"), Class::Secret);
        assert_eq!(classify("hostId"), Class::Secret);
        // The blacklist outranks the whitelist: a name that looks secret is
        // never echoed, even if someone extends the whitelist later.
        assert_eq!(classify("AuthToken"), Class::Secret);
    }

    #[test]
    fn missing_key_is_not_present() {
        let probe = probe_registry_at(r"Software\GearportTest\DoesNotExist");
        assert!(!probe.key_present);
        assert!(probe.values.is_empty());
    }

    #[test]
    fn flag_reads_numeric_values_only() {
        let values = vec![
            RegistryValue {
                name: "Analytics".to_owned(),
                kind: "REG_DWORD".to_owned(),
                numeric: Some(0),
            },
            RegistryValue {
                name: "AnalyticsFirstTime".to_owned(),
                kind: "REG_SZ".to_owned(),
                numeric: None,
            },
        ];
        assert_eq!(flag(&values, "Analytics"), Some(0));
        assert_eq!(flag(&values, "AnalyticsFirstTime"), None);
        assert_eq!(flag(&values, "MaxUpscale"), None);
    }

    #[test]
    fn ghub_devices_count_parses_array() {
        let dir = temp_dir("devices-count");
        let path = dir.join("ghubDevices.json");
        // Shape written by LGS itself (object with a ghubDevices array).
        std::fs::write(&path, r#"{"ghubDevices": ["C084", "C336"]}"#).expect("write");
        assert_eq!(ghub_devices_count(&path), Some(2));
        // A bare array is accepted too.
        std::fs::write(&path, r#"["C084"]"#).expect("write");
        assert_eq!(ghub_devices_count(&path), Some(1));
        std::fs::write(&path, "not json").expect("write");
        assert_eq!(ghub_devices_count(&path), None);
        std::fs::write(&path, r#"{"a": 1}"#).expect("write");
        assert_eq!(ghub_devices_count(&path), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn counts_only_xml_files() {
        let dir = temp_dir("profiles");
        let profiles = dir.join("profiles");
        std::fs::create_dir_all(&profiles).expect("create");
        std::fs::write(profiles.join("{A}.xml"), b"x").expect("xml");
        std::fs::write(profiles.join("{B}.xml"), b"x").expect("xml");
        std::fs::write(profiles.join("notes.txt"), b"x").expect("txt");
        std::fs::create_dir(profiles.join("sub")).expect("subdir");
        assert_eq!(count_profile_xml(&profiles), 2);
        assert_eq!(count_profile_xml(&dir.join("missing")), 0);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn registry_probe_struct_defaults() {
        // A default probe carries no presence and no names.
        let probe = RegistryProbe {
            key_present: false,
            values: Vec::new(),
            subkeys: Vec::new(),
            other_names: Vec::new(),
            secret_ignored: 0,
        };
        assert!(!probe.key_present);
        assert!(probe.values.is_empty());
    }
}
