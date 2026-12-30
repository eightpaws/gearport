//! Gearport guard (WP20): блокировка автоустановки софта производителя
//! (Logitech G HUB / LGS / Options+) как данные, по контракту
//! `docs/specs/vendor-autoinstall-block.md` (WP14).
//!
//! Каналы: WU-драйверы (§3), Device Metadata (§4), DeviceInstall
//! (`DenyDeviceIDs`, §5). Политика — набор `PolicyValue`: путь реестра,
//! имя значения, DWORD. [`apply`] пишет политику через абстрактный
//! [`RegistryBackend`], фиксируя в `Journal` старые значения, и
//! [`rollback`] возвращает систему к снимку EXACT-значений (§9).
//! Реальный реестр в этом крейте не читается и не пишется — ни один
//! бэкенд не подключается; [`MemoryBackend`] — тестовый бэкенд.
//!
//! Жёсткая граница §5: под `DenyDeviceIDs` никогда не попадают HWID
//! `LOGITECH_VENDOR_ID`-устройств — [`policy::blocked_ids`] отклоняет
//! такие ID на входе.

pub mod apply;
pub mod backend;
pub mod journal;
pub mod policy;
#[cfg(windows)]
pub mod sc;
pub mod vendor_process;
#[cfg(windows)]
pub mod windows;

pub use apply::{apply_policy, commit_policy, plan_policy, rollback_journal};
pub use backend::{MemoryBackend, RegValue, RegistryBackend, SetValueError};
pub use policy::{PolicyValue, blocked_ids};
#[cfg(windows)]
pub use sc::{ScVendorBackend, VendorObserved};
pub use vendor_process::{
    ApplyError, HKCU_RUN, HKCU_STARTUP_RUN, MemoryBackend as VendorMemoryBackend, RollbackValue,
    SERVICE_START_DISABLED, VENDOR_ID_LOGITECH, VENDOR_PROCESSES, VENDOR_SERVICES, VendorAction,
    VendorBackend, VendorError, VendorJournal, VendorJournalEntry, VendorPlan, apply_plan,
    is_known_run_key, is_valid_name, is_vendor_process, is_vendor_run_value, is_vendor_service,
    journal_for, rollback as vendor_rollback, service_registry_path,
};
#[cfg(windows)]
pub use windows::{WindowsRegistryBackend, default_backend};
