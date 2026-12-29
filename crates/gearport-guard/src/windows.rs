//! Реальный Windows-бэкенд реестра для [`crate::backend::RegistryBackend`]:
//! только пути и имена значений из [`default_policy`] (allowlist),
//! только `REG_DWORD`. Всё остальное отказывается до первого
//! системного вызова, поэтому реестр никогда не получает путь,
//! которого политика не решала.

#![cfg(windows)]

use std::{collections::HashSet, io};

use winreg::{
    RegKey,
    enums::{HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE},
};

use crate::{
    backend::{RegValue, RegistryBackend, SetValueError},
    policy::{BlockedHwId, default_policy, legacy_retroactive_pair},
};

/// Префикс `HKLM\`: пути allowlist-а живут только под `HKLM\`
/// (спека — машинный контекст, §3-§5); `HKCU` и иные корни — вне
/// решения политики.
const HKLM_PREFIX: &str = r"HKLM\";

/// Windows-бэкенд реестра. Allowlist строится один раз из
/// [`default_policy`]: каждый `get`/`set`/`remove` сверяет
/// `(key, name)` с ним до первого системного вызова.
pub struct WindowsRegistryBackend {
    /// Парами `(путь, имя)` из решённой политики.
    allow: HashSet<(String, String)>,
}

impl WindowsRegistryBackend {
    /// Строит бэкенд из политики: allowlist — ровно те `(key, name)`,
    /// что [`default_policy`] решила для данного `deny_device_ids`.
    /// w6/LOW-2: для пустого `--deny` добавлена легаси-пара
    /// `DenyDeviceIDsRetroactive` - старая политика писала её без
    /// условия, и откат легаси-журнала обязан её уметь убирать.
    pub fn new(deny_device_ids: &[String]) -> Result<Self, BlockedHwId> {
        let mut allow: HashSet<(String, String)> = default_policy(deny_device_ids)?
            .into_iter()
            .map(|v| (v.key, v.name))
            .collect();
        if deny_device_ids.is_empty() {
            allow.insert(legacy_retroactive_pair());
        }
        Ok(Self { allow })
    }

    /// Сверяет `(key, name)` с allowlist. Отказ — до обращения к
    /// реестру, поэтому тесты не требуют живой реестр.
    fn check(&self, key: &str, name: &str) -> Result<(), SetValueError> {
        if self.allow.contains(&(key.to_owned(), name.to_owned())) {
            Ok(())
        } else {
            Err(SetValueError {
                key: key.to_owned(),
                name: name.to_owned(),
                reason: "не в allowlist default_policy".to_owned(),
            })
        }
    }
}

/// Ошибки «значения/ключа не было». Только `NotFound` - «не было»;
/// прочие ошибки (в частности `PermissionDenied`) - отказ, а не
/// подстановка «отсутствует».
fn is_missing(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::NotFound
}

/// Ошибка бэкенда с путём и именем, без секретов: путь и имя - из
/// данных политики, `reason` — текст системной ошибки.
fn os_error(key: &str, name: &str, err: &io::Error) -> SetValueError {
    SetValueError {
        key: key.to_owned(),
        name: name.to_owned(),
        reason: err.to_string(),
    }
}

/// Отращивает префикс `HKLM\` у пути политики; всё остальное —
/// отказ, потому что политика решает только `HKLM\…` пути.
/// w6/LOW-6: `name` входит в ошибку - `Display` не печатает
/// «ключ\» с пустым именем.
fn policy_subpath<'a>(key: &'a str, name: &'a str) -> Result<&'a str, SetValueError> {
    key.strip_prefix(HKLM_PREFIX).ok_or_else(|| SetValueError {
        key: key.to_owned(),
        name: name.to_owned(),
        reason: "политика решает только HKLM\\-пути".to_owned(),
    })
}

/// Маршрут `remove` для отката §9: «не было» — уже «нет»
/// (`Ok(())`); прочие ошибки (`PermissionDenied` и тому подобные) —
/// сбой, а не тихое «отсутствует» (иначе откат партии обрывается).
fn remove_result(result: io::Result<()>) -> io::Result<()> {
    match result {
        Ok(()) => Ok(()),
        Err(err) if is_missing(&err) => Ok(()),
        Err(err) => Err(err),
    }
}

impl RegistryBackend for WindowsRegistryBackend {
    fn get(&mut self, key: &str, name: &str) -> Result<Option<RegValue>, SetValueError> {
        self.check(key, name)?;
        let subpath = policy_subpath(key, name)?;
        let sub = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(subpath, KEY_READ | KEY_WOW64_64KEY);
        let sub = match sub {
            Ok(sub) => sub,
            // Ключа нет - значения тем более: `None`, не сбой.
            Err(err) if is_missing(&err) => return Ok(None),
            Err(err) => return Err(os_error(key, name, &err)),
        };
        match sub.get_value::<u32, _>(name) {
            Ok(value) => Ok(Some(value)),
            Err(err) if is_missing(&err) => Ok(None),
            Err(err) => Err(os_error(key, name, &err)),
        }
    }

    fn set(&mut self, key: &str, name: &str, value: RegValue) -> Result<(), SetValueError> {
        self.check(key, name)?;
        let subpath = policy_subpath(key, name)?;
        // `create_subkey` создаёт и промежуточные подразделы
        // (семантика `RegCreateKeyEx`), открывая на запись.
        let (sub, _) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .create_subkey_with_flags(subpath, KEY_WRITE | KEY_WOW64_64KEY)
            .map_err(|err| os_error(key, name, &err))?;
        sub.set_value(name, &value)
            .map_err(|err| os_error(key, name, &err))
    }

    fn remove(&mut self, key: &str, name: &str) -> Result<(), SetValueError> {
        self.check(key, name)?;
        let subpath = policy_subpath(key, name)?;
        // Не было - уже «нет»: идемпотентный откат §9; классовый
        // маршрут - в `remove_result` (тестируется без реестра).
        let opened = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(subpath, KEY_WRITE | KEY_WOW64_64KEY);
        remove_result(opened.and_then(|sub| sub.delete_value(name)))
            .map_err(|err| os_error(key, name, &err))
    }
}

/// Бэкенд хоста по умолчанию: `WindowsRegistryBackend` на Windows,
/// `MemoryBackend` на остальных хостах (и в тестах).
pub fn default_backend(
    deny_device_ids: &[String],
) -> Result<Box<dyn RegistryBackend>, BlockedHwId> {
    Ok(Box::new(WindowsRegistryBackend::new(deny_device_ids)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::policy::default_policy;

    /// Маппинг `PolicyValue` -> путь/имя: каждый шаг решённой
    /// политики проходит `check`, и все пути - `HKLM\…`.
    #[test]
    fn allowlist_accepts_decided_policy_pairs() {
        let deny = vec![r"USB\VID_1037&PID_5000".to_string()];
        let backend = WindowsRegistryBackend::new(&deny).expect("foreign HWIDs allowed");
        for value in default_policy(&deny).expect("policy") {
            // Путь - под HKLM, имя - из политики.
            assert!(value.key.starts_with(HKLM_PREFIX));
            assert!(!value.name.is_empty());
            // Пара (key, name) - в allowlist.
            backend
                .check(&value.key, &value.name)
                .expect("пара из политики в allowlist");
        }
    }

    /// Путь вне политики (`…\Run` - автозапуск, не канал спеки)
    /// отказывается до обращения к реестру: живой реестр не
    /// требуется и не трогается.
    #[test]
    fn non_policy_path_is_refused_before_registry() {
        let mut backend = WindowsRegistryBackend::new(&[]).expect("empty policy");
        let err = backend
            .set(
                r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
                "gearport",
                1,
            )
            .expect_err("путь не в allowlist");
        assert!(err.key.contains("Run"));
        assert!(err.reason.contains("allowlist"));
    }

    /// Имя вне политики на решённом пути тоже отказ; `HKCU`-путь
    /// (машинный контекст спеки — только HKLM) — отказ по префиксу.
    #[test]
    fn non_policy_name_and_foreign_root_are_refused() {
        let mut backend = WindowsRegistryBackend::new(&[]).expect("empty policy");
        assert!(
            backend
                .set(
                    r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions",
                    "DenyAdditionalIds",
                    1,
                )
                .is_err(),
            "имя не в allowlist"
        );
        assert!(
            backend.check(r"HKCU\Software\Gearport", "x").is_err(),
            "HKCU вне решения политики"
        );
    }

    /// Обработка отсутствующего значения: только «нет такого»
    /// считается отсутствием; реальные сбои (например
    /// `PermissionDenied`) - отказ, а не молчаливое «отсутствует».
    #[test]
    fn only_not_found_maps_to_missing() {
        assert!(is_missing(&io::Error::from(io::ErrorKind::NotFound)));
        assert!(!is_missing(&io::Error::from(
            io::ErrorKind::PermissionDenied
        )));
        // Отсутствие ключа/значения в реестре - те же два класса:
        // `None` для NotFound, ошибка для остальных.
    }

    /// Идемпотентный откат §9: `NotFound` на пути `remove` - уже
    /// «нет» (`Ok(())`); прочие ошибки - сбой, а не тихое
    /// «отсутствует» (иначе откат партии обрывается на середине).
    #[test]
    fn remove_result_maps_missing_to_ok_and_other_errors_to_failures() {
        remove_result(Ok(())).expect("успех проходит");
        remove_result(Err(io::Error::from(io::ErrorKind::NotFound)))
            .expect("«не было» - идемпотентный успех");
        remove_result(Err(io::Error::from(io::ErrorKind::PermissionDenied)))
            .expect_err("отказ остаётся отказом");
    }

    /// Отказ по allowlist на `remove`: ключ вне политики
    /// отклоняется до первого системного вызова.
    #[test]
    fn remove_refuses_non_policy_path_before_registry() {
        let mut backend = WindowsRegistryBackend::new(&[]).expect("пустая политика");
        let err = backend
            .remove(
                r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Run",
                "gearport",
            )
            .expect_err("путь не в allowlist");
        assert!(err.key.contains("Run"));
        assert!(err.reason.contains("allowlist"));
    }

    /// w6/LOW-6: ошибка `policy_subpath` несёт имя значения -
    /// `Display` не печатает «ключ\» с пустым именем.
    #[test]
    fn policy_subpath_error_carries_name() {
        let err = policy_subpath(r"HKCU\Software\Gearport", "x").expect_err("чужой корень");
        assert_eq!(err.name, "x");
        assert!(err.key.contains("HKCU"));
    }
}
