//! Политика блокировки как данные (`docs/specs/vendor-autoinstall-block.md`
//! §3-§5). [`PolicyValue`] — решение одной строки реестра: путь, имя
//! значения, DWORD. Реестровые пути живут только здесь; потребители
//! получают готовый набор и не пересобирают его из ингредиентов.

use openlogi_device_registry::LOGITECH_VENDOR_ID;
use serde::{Deserialize, Serialize};

/// Одна запись политики: путь реестра (виртуальный, без хоста), имя
/// значения и DWORD-значение.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PolicyValue {
    /// Путь реестра, например `HKLM\SOFTWARE\Policies\Microsoft\Windows\
    /// WindowsUpdate`. Строка-идентификатор канала: хост-бэкенд сам
    /// знает, как открыть путь.
    pub key: String,
    /// Имя значения (`REG_DWORD`).
    pub name: String,
    /// DWORD-значение (`REG_DWORD`).
    pub dword: u32,
}

/// w6/LOW-2 (миграция): путь+имя легаси-ретроактивности. Старый
/// `apply` писал `DenyDeviceIDsRetroactive=1` даже при пустом
/// `--deny`; такие журналы должны оставаться загружаемыми и
/// откатываемыми, поэтому пара живёт отдельным решением.
#[must_use]
pub fn legacy_retroactive_pair() -> (String, String) {
    (
        r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions".into(),
        "DenyDeviceIDsRetroactive".into(),
    )
}

/// Целевая политика (§3-§5 спеки): закрытие трёх каналов автоустановки
/// софта производителя в машинном контексте (`HKLM`, под админ-
/// учёткой MSI). Значения - данные, не решение потребителя.
pub fn default_policy(deny_device_ids: &[String]) -> Result<Vec<PolicyValue>, BlockedHwId> {
    // §5 п.1-2: HWID Logitech (железо, не софт) в `DenyDeviceIDs`
    // запрещены - иначе ломается инбоксовый драйвер.
    blocked_ids(deny_device_ids)?;

    let (restrictions, retroactive) = legacy_retroactive_pair();
    let mut values = vec![
        // §3: WU не тянет драйверы; поиск драйверов без WU.
        PolicyValue {
            key: r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate".into(),
            name: "ExcludeWUDriversInQualityUpdate".into(),
            dword: 1,
        },
        // §4: метаданные устройства из сети не грузятся.
        PolicyValue {
            key: r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Device Metadata".into(),
            name: "PreventDeviceMetadataFromNetwork".into(),
            dword: 1,
        },
    ];
    // §5: ретроактивность и точечный стоп-кран по HWID - только
    // вместе с `DenyDeviceIDs` (w6/LOW-2): пустой `--deny` не
    // пишет ретроактивность.
    if !deny_device_ids.is_empty() {
        values.push(PolicyValue {
            key: restrictions.clone(),
            name: retroactive,
            dword: 1,
        });
        // §5: `DenyDeviceIDs = 1` включает механизм, а каждый
        // запрещённый HWID кладётся отдельным значением в
        // подраздел `DenyDeviceIDs`.
        values.push(PolicyValue {
            key: restrictions.clone(),
            name: "DenyDeviceIDs".into(),
            dword: 1,
        });
        for id in deny_device_ids {
            values.push(PolicyValue {
                key: format!("{restrictions}\\DenyDeviceIDs"),
                name: id.clone(),
                dword: 1,
            });
        }
    }
    Ok(values)
}

/// HWID типа `USB\VID_046D&PID_....`, занесённый в `DenyDeviceIDs`,
/// отклоняется: он ломает инбоксовый драйвер (спека §5 п.1).
#[derive(Debug, PartialEq, Eq)]
pub struct BlockedHwId {
    /// Отклонённый HWID.
    pub hwid: String,
}

/// Проверяет список `DenyDeviceIDs`: ни один ID не принадлежит
/// `LOGITECH_VENDOR_ID` (единый источник `device-registry`, §8; дубль
/// `0x046d` в крейте не создаётся) и ни один не пуст (w6-1).
pub fn blocked_ids(ids: &[String]) -> Result<(), BlockedHwId> {
    for id in ids {
        // w6-1: пустой HWID (в том числе из одних пробелов) - отказ:
        // в `DenyDeviceIDs` не может быть значения с пустым именем.
        if id.trim().is_empty() {
            return Err(BlockedHwId { hwid: id.clone() });
        }
        let upper = id.to_ascii_uppercase();
        // Ищем токен вендора Logitech в любом контексте: и USB-форму
        // `VID_046D`, и HDAUDIO-форму `VEN_046D` (w6/LOW-3).
        if upper.contains(&format!("VID_{LOGITECH_VENDOR_ID:04X}"))
            || upper.contains(&format!("VEN_{LOGITECH_VENDOR_ID:04X}"))
        {
            return Err(BlockedHwId { hwid: id.clone() });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// §5 п.1: HWID `USB\VID_046D&PID_...` отклоняется.
    #[test]
    fn logitech_hwids_are_rejected() {
        let ids = vec!["USB\\VID_046D&PID_C53B".to_string()];
        let err = blocked_ids(&ids).expect_err("Logitech HWID must be rejected");
        assert_eq!(err.hwid, ids[0]);
    }

    /// Регистр не спасает: проверка идёт в верхнем регистре.
    #[test]
    fn rejection_is_case_insensitive() {
        let ids = vec!["usb\\vid_046d&pid_c52e".to_string()];
        assert!(blocked_ids(&ids).is_err());
    }

    /// Чужой HWID проходит (точечный стоп-кран для софта производителя).
    #[test]
    fn foreign_hwids_are_allowed() {
        let ids = vec![
            "USB\\VID_1037&PID_5000".to_string(),
            "USB\\VID_0483&PID_1234".to_string(),
        ];
        assert_eq!(blocked_ids(&ids), Ok(()));
    }

    /// Пустой список допустим: политика без `DenyDeviceIDs`.
    #[test]
    fn empty_list_is_ok() {
        assert_eq!(blocked_ids(&[]), Ok(()));
    }

    /// `default_policy` закрывает три канала (§3-§5) и не дублирует
    /// `0x046d` в данных: значения — из решения спеки.
    #[test]
    fn default_policy_covers_three_channels() {
        let deny = vec!["USB\\VID_1037&PID_5000".to_string()];
        let policy = default_policy(&deny).expect("foreign HWIDs allowed");
        let keys: Vec<&str> = policy.iter().map(|v| v.key.as_str()).collect();
        assert!(keys.contains(&r"HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate"));
        assert!(keys.contains(&r"HKLM\SOFTWARE\Policies\Microsoft\Windows\Device Metadata"));
        assert!(
            keys.contains(&r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeviceInstall\Restrictions")
        );
        // Все целевые значения — 1.
        assert!(policy.iter().all(|v| v.dword == 1));
        // Без deny-списка подраздел `DenyDeviceIDs` не появляется.
        let no_deny = default_policy(&[]).expect("empty deny list");
        assert!(!no_deny.iter().any(|v| v.name == "DenyDeviceIDs"));
    }

    /// §5: содержимое `deny_device_ids` кодируется в политику - механизм
    /// включается значением `DenyDeviceIDs = 1` в `Restrictions`, а каждый
    /// HWID ложится отдельным значением в подраздел `DenyDeviceIDs`.
    #[test]
    fn default_policy_encodes_each_denied_hwid() {
        let deny = vec![
            "USB\\VID_1037&PID_5000".to_string(),
            "USB\\VID_0483&PID_1234".to_string(),
        ];
        let policy = default_policy(&deny).expect("foreign HWIDs allowed");
        let switch = policy
            .iter()
            .find(|v| v.name == "DenyDeviceIDs" && v.key.ends_with(r"\DeviceInstall\Restrictions"))
            .expect("DenyDeviceIDs switch under Restrictions");
        assert_eq!(switch.dword, 1);
        let subkey = policy
            .iter()
            .filter(|v| {
                v.key
                    .ends_with(r"\DeviceInstall\Restrictions\DenyDeviceIDs")
            })
            .map(|v| (v.name.as_str(), v.dword))
            .collect::<Vec<_>>();
        assert_eq!(subkey, vec![(deny[0].as_str(), 1), (deny[1].as_str(), 1)]);
    }

    /// `DenyDeviceIDs` с Logitech HWID — ошибка на уровне политики.
    #[test]
    fn default_policy_rejects_logitech_hwid() {
        let deny = vec!["USB\\VID_046D&PID_C53B".to_string()];
        let _ = default_policy(&deny).expect_err("Logitech HWID rejected");
    }

    /// w6-1: пустой и состоящий из пробелов HWID — отказ: иначе
    /// в `DenyDeviceIDs` попадает значение с пустым именем.
    #[test]
    fn empty_and_blank_hwids_are_rejected() {
        assert!(blocked_ids(&[String::new()]).is_err(), "пустой HWID");
        assert!(blocked_ids(&[" ".to_string()]).is_err(), "пробелы");
        let _ = default_policy(&[String::new()]).expect_err("пустой HWID");
    }

    /// LOW-3: `VEN_046D` (HDAUDIO) - тот же вендор, что `VID_046D`:
    /// обе формы отклоняются.
    #[test]
    fn hdaudio_ven_046d_is_rejected() {
        let ids = vec!["HDAUDIO\\FUNC_01&VEN_046D&DEV_10ED".to_string()];
        assert!(blocked_ids(&ids).is_err(), "HDAUDIO/VEN-форма");
    }

    /// LOW-2: с пустым `--deny` `DenyDeviceIDsRetroactive` не
    /// пишется - гейт как у `DenyDeviceIDs`.
    #[test]
    fn retroactive_written_only_with_deny() {
        let policy = default_policy(&[]).expect("пустой `--deny`");
        assert!(
            !policy.iter().any(|v| v.name == "DenyDeviceIDsRetroactive"),
            "пустой `--deny` - без ретроактивности"
        );
    }
}
