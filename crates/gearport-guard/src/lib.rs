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
pub mod windows;

pub use apply::{apply_policy, commit_policy, plan_policy, rollback_journal};
pub use backend::{MemoryBackend, RegValue, RegistryBackend, SetValueError};
pub use policy::{PolicyValue, blocked_ids};
#[cfg(windows)]
pub use windows::{WindowsRegistryBackend, default_backend};
