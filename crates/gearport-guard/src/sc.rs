//! Реальный хост-бэкенд для [`crate::vendor_process`](../vendor_process/)
//! (спека §7): службы - `HKLM\SYSTEM\CurrentControlSet\Services\<имя>`
//! (`Start`), автозапуск - `HKCU\...\Run`, останов - `taskkill`.
//!
//! Хост-слой, а не источник истины: белый список служб, процессов и
//! `Run`-токенов живёт в [`crate::vendor_process`], бэкенд только
//! доставляет туда решения. На хостах без Windows модуль не
//! компилируется - живой путь недоступен by design.

#![cfg(windows)]

use std::{collections::BTreeMap, process::Command};

use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, KEY_WRITE},
};

use crate::{
    backend::SetValueError,
    vendor_process::{
        HKCU_RUN, VENDOR_PROCESSES, VENDOR_SERVICES, VendorBackend, is_vendor_process,
        is_vendor_service, service_registry_path,
    },
};

/// Корень реестра для ключа службы (как в [`service_registry_path`]).
const HKLM_PREFIX: &str = "HKLM\\";
/// Префикс ключа автозапуска пользователя - `HKCU\...`.
const HKCU_PREFIX: &str = "HKCU\\";

/// Ошибка бэкенда с путём и именем: путь и имя - из данных плана,
/// `reason` - текст системной ошибки.
fn backend_error(key: &str, name: &str, error: &std::io::Error) -> SetValueError {
    SetValueError {
        key: key.to_owned(),
        name: name.to_owned(),
        reason: error.to_string(),
    }
}

/// Только `NotFound` - «значения не было»; прочее (в частности
/// `PermissionDenied`) - отказ, а не молчаливое «нет».
fn is_missing(error: &std::io::Error) -> bool {
    error.kind() == std::io::ErrorKind::NotFound
}

/// Хост-бэкенд `VendorBackend`: реестр служб/`Run` и `taskkill`.
#[derive(Debug, Default)]
pub struct ScVendorBackend;

impl ScVendorBackend {
    /// Путь `HKCU\...` без префикса корня; чужой префикс - отказ
    /// до первого системного вызова.
    fn hkcu_subpath(key: &str) -> Result<&str, SetValueError> {
        key.strip_prefix(HKCU_PREFIX).ok_or_else(|| SetValueError {
            key: key.to_owned(),
            name: String::new(),
            reason: "бэкенд хоста решает только HKCU\\-пути".to_owned(),
        })
    }

    /// Путь службы без префикса `HKLM\` (для `RegKey`).
    fn service_subpath(name: &str) -> String {
        match service_registry_path(name).strip_prefix(HKLM_PREFIX) {
            Some(path) => path.to_owned(),
            // Не достижимо: путь всегда строится под HKLM.
            None => String::new(),
        }
    }

    /// Открыть ключ службы на чтение; `NotFound` - ключа нет.
    fn open_service_read(name: &str) -> Result<Option<RegKey>, SetValueError> {
        let path = service_registry_path(name);
        match RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(Self::service_subpath(name), KEY_READ | KEY_WOW64_64KEY)
        {
            Ok(sub) => Ok(Some(sub)),
            Err(error) if is_missing(&error) => Ok(None),
            Err(error) => Err(backend_error(&path, "Start", &error)),
        }
    }
}

impl VendorBackend for ScVendorBackend {
    fn get_service_start(&mut self, name: &str) -> Result<Option<u32>, SetValueError> {
        if !is_vendor_service(name) {
            return Err(SetValueError {
                key: name.to_owned(),
                name: "service".to_owned(),
                reason: "служба вне белого списка".to_owned(),
            });
        }
        match Self::open_service_read(name)? {
            Some(sub) => sub
                .get_value::<u32, _>("Start")
                .map(Some)
                .map_err(|error| backend_error(&service_registry_path(name), "Start", &error)),
            None => Ok(None),
        }
    }

    fn set_service_start(&mut self, name: &str, start: u32) -> Result<(), SetValueError> {
        if !is_vendor_service(name) {
            return Err(SetValueError {
                key: name.to_owned(),
                name: "service".to_owned(),
                reason: "служба вне белого списка".to_owned(),
            });
        }
        let path = service_registry_path(name);
        // `create_subkey` создаёт и промежуточные ключи
        // (семантика `RegCreateKeyEx`), открывая на запись.
        let (sub, _) = RegKey::predef(HKEY_LOCAL_MACHINE)
            .create_subkey_with_flags(Self::service_subpath(name), KEY_WRITE | KEY_WOW64_64KEY)
            .map_err(|error| backend_error(&path, "Start", &error))?;
        sub.set_value("Start", &start)
            .map_err(|error| backend_error(&path, "Start", &error))
    }

    fn remove_service_start(&mut self, name: &str) -> Result<(), SetValueError> {
        if !is_vendor_service(name) {
            return Err(SetValueError {
                key: name.to_owned(),
                name: "service".to_owned(),
                reason: "служба вне белого списка".to_owned(),
            });
        }
        let path = service_registry_path(name);
        // Не было - уже «нет»: идемпотентный откат §9; `delete_value`
        // требует ключа на запись.
        match RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags(Self::service_subpath(name), KEY_WRITE | KEY_WOW64_64KEY)
        {
            Ok(sub) => {
                let _ = sub.delete_value("Start");
                Ok(())
            }
            Err(error) if is_missing(&error) => Ok(()),
            Err(error) => Err(backend_error(&path, "Start", &error)),
        }
    }

    fn kill_process(&mut self, image: &str) -> Result<(), SetValueError> {
        if !is_vendor_process(image) {
            return Err(SetValueError {
                key: image.to_owned(),
                name: "process".to_owned(),
                reason: "процесс вне белого списка".to_owned(),
            });
        }
        // `taskkill` возвращает 128, когда процесс не найден:
        // «не было» - идемпотентный успех, не сбой.
        let output = Command::new("taskkill")
            .args(["/F", "/IM", image])
            .output()
            .map_err(|error| backend_error(image, "taskkill", &error))?;
        if output.status.success() || output.status.code() == Some(128) {
            return Ok(());
        }
        Err(SetValueError {
            key: image.to_owned(),
            name: "taskkill".to_owned(),
            reason: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        })
    }

    fn get_run_value(&mut self, key: &str, name: &str) -> Result<Option<String>, SetValueError> {
        let subpath = Self::hkcu_subpath(key)?;
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(subpath, KEY_READ) {
            Ok(sub) => sub
                .get_value::<String, _>(name)
                .map(Some)
                .map_err(|error| backend_error(key, name, &error)),
            Err(error) if is_missing(&error) => Ok(None),
            Err(error) => Err(backend_error(key, name, &error)),
        }
    }

    fn remove_run_value(&mut self, key: &str, name: &str) -> Result<(), SetValueError> {
        let subpath = Self::hkcu_subpath(key)?;
        match RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(subpath, KEY_WRITE) {
            Ok(sub) => {
                // Не было - уже «нет»: идемпотентный откат §9.
                // Прочие ошибки не глотаем: журнал обязан
                // быть честным.
                match sub.delete_value(name) {
                    Ok(()) => Ok(()),
                    Err(error) if is_missing(&error) => Ok(()),
                    Err(error) => Err(backend_error(key, name, &error)),
                }
            }
            // Ключа нет - значений там тем более.
            Err(error) if is_missing(&error) => Ok(()),
            Err(error) => Err(backend_error(key, name, &error)),
        }
    }

    fn set_run_value(&mut self, key: &str, name: &str, value: &str) -> Result<(), SetValueError> {
        let subpath = Self::hkcu_subpath(key)?;
        let (sub, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(subpath, KEY_WRITE)
            .map_err(|error| backend_error(key, name, &error))?;
        sub.set_value(name, &value)
            .map_err(|error| backend_error(key, name, &error))
    }
}

/// Наблюдения хоста для плана: `Start` белых списка служб,
/// запущенные процессы белого списка и `Run`-значения.
#[derive(Debug, Default)]
pub struct VendorObserved {
    /// Службы: имя -> `Start` (только белые списка, только имеющиеся).
    pub services: BTreeMap<String, u32>,
    /// Процессы: базовые имена запущенных (только белые списка).
    pub processes: Vec<String>,
    /// `Run`-значения: имя -> строка (только из [`HKCU_RUN`]).
    pub run_values: BTreeMap<String, String>,
}

/// Прочитать наблюдения живого хоста (чтение, ни чего не пишет).
pub fn observe() -> Result<VendorObserved, SetValueError> {
    let mut backend = ScVendorBackend;
    let mut services = BTreeMap::new();
    for name in VENDOR_SERVICES {
        if let Some(start) = backend.get_service_start(name)? {
            services.insert((*name).to_owned(), start);
        }
    }
    let processes = running_processes();
    let mut run_values = BTreeMap::new();
    // Чтение `Run`: только известные `HKCU`-ключи, строковые
    // значения; бинарные `StartupApproved`-решения - вне плана §7.
    let subpath = ScVendorBackend::hkcu_subpath(HKCU_RUN)?;
    if let Ok(sub) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(subpath, KEY_READ) {
        for key_iter in sub.enum_keys() {
            let name = key_iter.map_err(|error| backend_error(HKCU_RUN, "run", &error))?;
            if let Ok(text) = sub.get_value::<String, _>(&name) {
                run_values.insert(name, text);
            }
        }
    }
    Ok(VendorObserved {
        services,
        processes,
        run_values,
    })
}

/// Запущенные процессы белого списка: `tasklist` по фильтрам
/// имён. Несуществующие процессы - не ошибка, а «не запущен».
fn running_processes() -> Vec<String> {
    VENDOR_PROCESSES
        .iter()
        .filter(|name| {
            let filter = format!("IMAGENAME eq {name}.exe");
            Command::new("tasklist")
                .args(["/NH", "/FO", "CSV", "/FI", &filter])
                .output()
                .is_ok_and(|output| {
                    output.status.success()
                        && String::from_utf8_lossy(&output.stdout)
                            .to_lowercase()
                            .contains(&format!("{}.exe", name.to_lowercase()))
                })
        })
        .map(|name| (*name).to_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vendor_process::is_vendor_service;

    /// Путь службы в журнале - `HKLM\SYSTEM\CurrentControlSet\
    /// Services\<имя>` (тот же источник истины, что у бэкенда).
    #[test]
    fn service_registry_path_matches_backend_root() {
        assert_eq!(
            service_registry_path("LGHUBUpdaterService"),
            r"HKLM\SYSTEM\CurrentControlSet\Services\LGHUBUpdaterService"
        );
    }

    /// Чужой префикс ключа (`HKLM`) - отказ до реестра: бэкенд
    /// хоста решает только `HKCU\`.
    #[test]
    fn run_key_requires_hkcu_prefix() {
        let error = ScVendorBackend::hkcu_subpath(r"HKLM\Software\X").expect_err("чужой корень");
        assert!(error.key.contains("HKLM"));
        assert!(
            ScVendorBackend::hkcu_subpath(HKCU_RUN).is_ok(),
            "свой ключ проходит"
        );
    }

    /// Белые списка служб - только из [`VENDOR_SERVICES`]: чужое
    /// имя отклоняется до касания реестра.
    #[test]
    fn foreign_service_is_refused_before_registry() {
        let mut backend = ScVendorBackend;
        assert!(is_vendor_service("LGHUBUpdaterService"));
        assert!(
            backend.get_service_start("SuspiciousService").is_err(),
            "чужая служба не читается"
        );
        assert!(
            backend.kill_process("calc.exe").is_err(),
            "чужой процесс не останавливается"
        );
    }

    /// Живое наблюдение: на живой машине.getMало что есть, но
    /// форма - только белые списка, без паники.
    #[test]
    fn observe_returns_whitelist_shapes_only() {
        let observed = observe().expect("наблюдение");
        for name in observed.services.keys() {
            assert!(is_vendor_service(name), "чужая служба: {name}");
        }
        for image in &observed.processes {
            assert!(
                crate::vendor_process::is_vendor_process(image),
                "чужой процесс: {image}"
            );
        }
    }

    /// Удаление `Run`-значения: существующее удаляется, повторное
    /// удаление («не было») - идемпотентный успех.
    #[test]
    fn remove_run_value_is_idempotent() {
        let mut backend = ScVendorBackend;
        let key = r"HKCU\Software\GearportGuardTest";
        // Тест создаёт и удаляет собственный ключ, не трогая рабочий `Run`.
        let (sub, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey_with_flags(r"Software\GearportGuardTest", KEY_WRITE)
            .expect("создать тестовый ключ");
        sub.set_value("GearportTest", &"value").expect("записать значение");
        // Существующее значение удаляется без ошибки.
        backend
            .remove_run_value(key, "GearportTest")
            .expect("значение удаляется");
        // Повторное удаление: значения уже нет - идемпотентный успех.
        backend
            .remove_run_value(key, "GearportTest")
            .expect("повторное удаление - успех");
        // Чистка: тестовый ключ удаляем.
        let _ = sub.delete_value("GearportTest");
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey(r"Software\GearportGuardTest");
    }

    /// Ключа нет - значений нет, удаление - идемпотентный успех.
    #[test]
    fn remove_run_value_missing_key_is_success() {
        let mut backend = ScVendorBackend;
        backend
            .remove_run_value(r"HKCU\Software\GearportGuardTestMissingKey", "GearportTest")
            .expect("ключа нет - успех");
    }
}
