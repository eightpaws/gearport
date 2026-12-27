//! LGS 9.04 detection: install directory, the
//! `HKCU\Software\Logitech\Logitech Gaming Software` registry key, and the
//! `%LOCALAPPDATA%\Logitech\Logitech Gaming Software` data directory.
//!
//! Strictly read-only: every registry handle opens with read-class access and
//! no file is written. The registry half exists only on Windows; on other
//! platforms LGS does not exist and detection reports absence. Version
//! lookup follows `tools/lgs_probe.py`: `HKLM\SOFTWARE\Logitech\Logitech
//! Gaming Software` first, the HKLM `Uninstall` keys as fallback (the version
//! was found there on the reference host).

use serde::Serialize;

/// One whitelisted registry value from the LGS HKCU key.
#[derive(Debug, Serialize)]
pub struct RegistryValue {
    /// Value name — whitelisted and not on the secret blacklist.
    pub name: String,
    /// Registry type name, e.g. `REG_DWORD`.
    pub kind: String,
    /// Numeric value when the type is DWORD (`u32`) or QWORD (`u64`).
    pub numeric: Option<u64>,
}

/// Whether this host could probe LGS at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Probe {
    /// Windows: registry and files were read.
    Windows,
    /// A host where LGS 9.04 does not exist.
    Unsupported,
}

/// Detection result for one LGS install.
#[derive(Debug, Serialize)]
pub struct LgsDetection {
    /// An LGS footprint was found.
    pub present: bool,
    /// Which platform probed this host.
    pub probe: Probe,
    /// Version string from the registry, when found.
    pub version: Option<String>,
    /// Install directory, when found.
    pub install_dir: Option<String>,
    /// `%LOCALAPPDATA%` data directory, when it exists.
    pub data_dir: Option<String>,
    /// The HKCU `...\Logitech Gaming Software` key exists.
    pub registry_key_present: bool,
    /// `settings.json` exists in the data directory.
    pub settings_json: bool,
    /// Count of `profiles\*.xml` files.
    pub profile_files: u32,
    /// Entry count of `ghubDevices.json` when parseable (conflict marker).
    pub ghub_devices_json_count: Option<u32>,
    /// `Analytics` DWORD flag (silent-mode marker), when present.
    pub analytics: Option<u32>,
    /// `AnalyticsFirstTime` DWORD flag (silent-mode marker), when present.
    pub analytics_first_time: Option<u32>,
    /// Names of non-whitelisted values in the HKCU key that are not on the
    /// secret blacklist (reported as names only).
    pub other_value_names: Vec<String>,
    /// Count of blacklisted secret-named values, never echoed.
    pub secret_values_ignored: usize,
    /// Subkey names under the HKCU key (names only, never read).
    pub subkeys: Vec<String>,
}

impl LgsDetection {
    /// Result for a host without LGS, or when the caller asked not to probe.
    #[must_use]
    pub fn not_probed() -> Self {
        Self {
            present: false,
            probe: Probe::Unsupported,
            version: None,
            install_dir: None,
            data_dir: None,
            registry_key_present: false,
            settings_json: false,
            profile_files: 0,
            ghub_devices_json_count: None,
            analytics: None,
            analytics_first_time: None,
            other_value_names: Vec::new(),
            secret_values_ignored: 0,
            subkeys: Vec::new(),
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod other;
#[cfg(target_os = "windows")]
mod windows;

/// Detect LGS from the host environment. Read-only.
#[must_use]
pub fn detect() -> LgsDetection {
    #[cfg(target_os = "windows")]
    {
        windows::detect()
    }
    #[cfg(not(target_os = "windows"))]
    {
        other::detect()
    }
}
