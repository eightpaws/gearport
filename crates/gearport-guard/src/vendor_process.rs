//! Белый список и план остановки служб, процессов и `Run`-значений
//! Logitech: волна 54, задача 9 (`docs/specs/vendor-autoinstall-block.md`
//! §7, `docs/reports/team-72h/migration-guard.md` 2.2-2.4).
//!
//! Модуль не знает хост: белый список, валидация имён и путей,
//! построение плана и откат - чистые структуры. [`VendorBackend`] -
//! абстракция над `sc`/`HKCU`; [`MemoryBackend`] - тестовый бэкенд
//! без Windows.

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    error::Error,
    fmt::{self, Display},
};

use crate::backend::SetValueError;

/// Идентификатор Logitech в HWID (`046d:*`) - для потребителя.
pub const VENDOR_ID_LOGITECH: u16 = 0x046D;

/// Ключ `HKCU\...\CurrentVersion\Run` - автозапуск пользователя.
pub const HKCU_RUN: &str = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// Ключ `HKCU\...\Explorer\StartupApproved\Run` - решения о
/// автозапуске; удаление значения снимает разрешение.
pub const HKCU_STARTUP_RUN: &str =
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";

/// Службы Logitech (спека §7): только они получают `Start=4`;
/// любое другое имя в план не попадает.
pub const VENDOR_SERVICES: [&str; 3] = [
    "LGHUBUpdaterService",
    "LogiRegistryService",
    "OptionsPlusUpdaterService",
];

/// Базовые имена процессов (без пути, без `.exe`, спека §7):
/// `taskkill` только с них.
pub const VENDOR_PROCESSES: [&str; 9] = [
    "lghub",
    "lghub_agent",
    "lghub_updater",
    "lcore",
    "logioptions",
    "logioptionsplus",
    "logioptionsplus_agent",
    "logioptionsplus_appbroker",
    "logioptionsplus_updater",
];

/// Токены Logitech в `Run`: имя значения или данные пути.
const RUN_VALUE_TOKENS: [&str; 3] = ["logi", "lghub", "lcore"];

/// Ошибка входной валидации или бэкенда.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VendorError {
    /// Цель отказа (имя, ключ).
    pub target: String,
    /// Причина.
    pub reason: String,
}

impl Display for VendorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.target, self.reason)
    }
}

impl Error for VendorError {}

/// Имя без путей, `%`, `;`, пробелов и прочего - только
/// `[A-Za-z0-9._-]`, длина как у имени службы Windows.
#[must_use]
pub fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 260
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Служба - ровно из белого списка (§7), сравнение без учёта
/// регистра.
#[must_use]
pub fn is_vendor_service(name: &str) -> bool {
    VENDOR_SERVICES
        .iter()
        .any(|known| known.eq_ignore_ascii_case(name))
}

/// Процесс - ровно из белого списка (§7): полное имя (с `.exe` или
/// без), без пути, `%`, `;`. `C:\...`-формы не проходят никогда.
#[must_use]
pub fn is_vendor_process(image: &str) -> bool {
    if !is_valid_name(image) {
        return false;
    }
    let stem = image
        .strip_suffix(".exe")
        .or_else(|| {
            image
                .strip_suffix(".EXE")
                .or_else(|| strip_ci_ext(image, ".exe"))
        })
        .unwrap_or(image);
    if !is_valid_name(stem) {
        return false;
    }
    let lower = stem.to_ascii_lowercase();
    VENDOR_PROCESSES.iter().any(|known| *known == lower)
}

fn strip_ci_ext<'a>(image: &'a str, ext: &str) -> Option<&'a str> {
    if image.len() > ext.len() && image[image.len() - ext.len()..].eq_ignore_ascii_case(ext) {
        Some(&image[..image.len() - ext.len()])
    } else {
        None
    }
}

/// Ключ автозапуска - только известные `HKCU` пути.
#[must_use]
pub fn is_known_run_key(key: &str) -> bool {
    key == HKCU_RUN || key == HKCU_STARTUP_RUN
}

/// `Run`-значение принадлежит Logitech: токен в имени или в данных.
#[must_use]
pub fn is_vendor_run_value(name: &str, data: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let data = data.to_ascii_lowercase();
    RUN_VALUE_TOKENS
        .iter()
        .any(|token| name.contains(token) || data.contains(token))
}

/// Одно действие плана.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VendorAction {
    /// `sc config <имя> start= disabled` (`Start=4`).
    DisableService {
        /// Имя службы (белый список).
        name: String,
    },
    /// `taskkill /F /IM <имя>`, только белый список.
    KillProcess {
        /// Имя процесса (белый список).
        image: String,
    },
    /// Удаление `Run`-значения; `previous` - для отката.
    RemoveRunValue {
        /// Ключ `HKCU`.
        key: String,
        /// Имя значения.
        name: String,
        /// Прежнее значение строки (`None` - не было).
        previous: Option<String>,
    },
}

/// Готовый план; сам ничего не меняет.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VendorPlan {
    /// Действия в порядке выполнения.
    pub actions: Vec<VendorAction>,
}

impl VendorPlan {
    /// Собрать план по наблюдениям: службы (`HKLM...\Services\<имя>\
    /// Start`), процессы и `Run`-значения одного ключа. Всё, что не
    /// в белом списке, молча пропускается - чужие цели не трогаем.
    ///
    /// # Ошибки
    /// [`VendorError`] - неизвестный ключ автозапуска или невалидное
    /// имя в входе.
    pub fn build(
        services: &BTreeMap<String, u32>,
        processes: &[String],
        run_values: &BTreeMap<String, String>,
        run_key: &str,
    ) -> Result<Self, VendorError> {
        if !is_known_run_key(run_key) {
            return Err(VendorError {
                target: run_key.into(),
                reason: "неизвестный ключ автозапуска".into(),
            });
        }
        let mut plan = Self::default();
        for (name, start) in services {
            if !is_vendor_service(name) {
                continue;
            }
            if !is_valid_name(name) {
                return Err(VendorError {
                    target: name.clone(),
                    reason: "недопустимое имя службы".into(),
                });
            }
            if *start == 4 {
                continue; // уже отключена
            }
            plan.actions
                .push(VendorAction::DisableService { name: name.clone() });
        }
        for image in processes {
            if !is_vendor_process(image) {
                continue;
            }
            plan.actions.push(VendorAction::KillProcess {
                image: image.clone(),
            });
        }
        for (name, data) in run_values {
            if !is_vendor_run_value(name, data) {
                continue;
            }
            plan.actions.push(VendorAction::RemoveRunValue {
                key: run_key.into(),
                name: name.clone(),
                previous: Some(data.clone()),
            });
        }
        Ok(plan)
    }
}

/// Прежнее значение для отката (§9).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RollbackValue {
    /// Прежнее `Start` службы.
    Dword(u32),
    /// Прежнее `Run`-значение (строка).
    Text(String),
    /// Значения не было - откат удаляет.
    Absent,
}

/// Строка журнала: операция, ключ/имя, прежнее значение.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VendorJournalEntry {
    /// `service` или `run` (процессы не откатываются).
    pub kind: String,
    /// Путь реестра (ключ) - для `run`.
    pub key: String,
    /// Имя службы или `Run`-значения.
    pub name: String,
    /// Прежнее значение; `None` - нет (`Absent`), или не откатывается.
    pub previous: Option<RollbackValue>,
}

/// Журнал `vendor`: отдельный от [`crate::journal::RollbackJournal`],
/// потому что `Run`-значения строковые; формат и атомарность - те же
/// (JSON, `journal.rs`), запись на диск - вызывающая сторона.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VendorJournal {
    /// Записи в порядке применения (обратный порядок - откат).
    pub entries: Vec<VendorJournalEntry>,
}

/// Бэкенд `vendor`: ориентир, а не источник истины (источник -
/// белый список модуля). Реальная Windows-реализация - вне крейте;
/// тесты - [`MemoryBackend`].
pub trait VendorBackend {
    /// Текущий `Start` службы (`None` - нет ключа).
    fn get_service_start(&mut self, name: &str) -> Result<Option<u32>, SetValueError>;

    /// Установить `Start` (`4` - отключить).
    fn set_service_start(&mut self, name: &str, start: u32) -> Result<(), SetValueError>;

    /// Завершить процесс по базовому имени (белый список).
    fn kill_process(&mut self, image: &str) -> Result<(), SetValueError>;

    /// Прочесть `Run`-значение.
    fn get_run_value(&mut self, key: &str, name: &str) -> Result<Option<String>, SetValueError>;

    /// Удалить `Run`-значение.
    fn remove_run_value(&mut self, key: &str, name: &str) -> Result<(), SetValueError>;

    /// Записать `Run`-значение (откат).
    fn set_run_value(&mut self, key: &str, name: &str, value: &str) -> Result<(), SetValueError>;
}

/// Ошибка применения: остановка не выполнена.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApplyError {
    /// Действие, на котором отказ.
    pub action: String,
    /// Причина.
    pub reason: String,
}

impl Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.action, self.reason)
    }
}

impl Error for ApplyError {}

/// Тестовый бэкенд - `BTreeMap`-структуры без хоста.
#[derive(Debug, Default)]
pub struct MemoryBackend {
    services: BTreeMap<String, u32>,
    killed: BTreeMap<String, bool>,
    run_values: BTreeMap<(String, String), String>,
}

impl MemoryBackend {
    /// Пустой бэкенд.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Зарегистрировать наблюдение службы (тест/симуляция).
    pub fn observe_service(&mut self, name: &str, start: u32) {
        self.services.insert(name.into(), start);
    }

    /// Зарегистрировать запущенный процесс (тест/симуляция).
    pub fn running(&mut self, image: &str) {
        self.killed.insert(image.into(), true);
    }

    /// Зарегистрировать `Run`-значение (тест/симуляция).
    pub fn run_value(&mut self, key: &str, name: &str, value: &str) {
        self.run_values
            .insert((key.into(), name.into()), value.into());
    }

    /// Проверить `Start` (тест/отладка).
    #[must_use]
    pub fn peek_service(&self, name: &str) -> Option<u32> {
        self.services.get(name).copied()
    }

    /// Проверить `Run`-значение (тест/отладка).
    #[must_use]
    pub fn peek_run_value(&self, key: &str, name: &str) -> Option<String> {
        self.run_values.get(&(key.into(), name.into())).cloned()
    }

    /// Проверить, что процесс убит (тест/отладка).
    #[must_use]
    pub fn is_killed(&self, image: &str) -> bool {
        self.killed.get(image).copied() == Some(false)
    }
}

impl VendorBackend for MemoryBackend {
    fn get_service_start(&mut self, name: &str) -> Result<Option<u32>, SetValueError> {
        Ok(self.services.get(name).copied())
    }

    fn set_service_start(&mut self, name: &str, start: u32) -> Result<(), SetValueError> {
        self.services.insert(name.into(), start);
        Ok(())
    }

    fn kill_process(&mut self, image: &str) -> Result<(), SetValueError> {
        self.killed.insert(image.into(), false);
        Ok(())
    }

    fn get_run_value(&mut self, key: &str, name: &str) -> Result<Option<String>, SetValueError> {
        Ok(self.run_values.get(&(key.into(), name.into())).cloned())
    }

    fn remove_run_value(&mut self, key: &str, name: &str) -> Result<(), SetValueError> {
        self.run_values.remove(&(key.into(), name.into()));
        Ok(())
    }

    fn set_run_value(&mut self, key: &str, name: &str, value: &str) -> Result<(), SetValueError> {
        self.run_values
            .insert((key.into(), name.into()), value.into());
        Ok(())
    }
}

/// EXACT-откат по журналу: `Dword` -> восстановленный `Start`,
/// `Text` -> восстановленное `Run`-значение, `Absent` -> удалённое
/// значение; убитые процессы не возвращаются (в журнале нет
/// значения, которое можно вернуть). Записи обрабатываются в
/// обратном порядке.
pub fn rollback(
    journal: &VendorJournal,
    backend: &mut dyn VendorBackend,
) -> Result<(), ApplyError> {
    for entry in journal.entries.iter().rev() {
        let Some(previous) = &entry.previous else {
            continue;
        };
        match previous {
            RollbackValue::Dword(start) => {
                backend
                    .set_service_start(&entry.name, *start)
                    .map_err(|e| ApplyError {
                        action: format!("rollback {}", entry.name),
                        reason: e.reason,
                    })?;
            }
            RollbackValue::Text(text) => {
                backend
                    .set_run_value(&entry.key, &entry.name, text)
                    .map_err(|e| ApplyError {
                        action: format!("rollback {}\\{}", entry.key, entry.name),
                        reason: e.reason,
                    })?;
            }
            RollbackValue::Absent => {
                backend
                    .remove_run_value(&entry.key, &entry.name)
                    .map_err(|e| ApplyError {
                        action: format!("rollback {}\\{}", entry.key, entry.name),
                        reason: e.reason,
                    })?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitelists_are_exclusive() {
        assert!(is_vendor_service("LGHUBUpdaterService"));
        assert!(is_vendor_service("logiregistryservice"));
        assert!(!is_vendor_service("OtherService"));
        assert!(!is_vendor_service(""));
        assert!(is_vendor_process("lghub.exe"));
        assert!(is_vendor_process("LGHUB"));
        assert!(is_vendor_process("logioptionsplus_appbroker.EXE"));
        assert!(!is_vendor_process("cmd.exe"));
        assert!(!is_vendor_process("C:\\Windows\\lghub.exe"));
        assert!(!is_vendor_process("lghub;calc"));
    }

    #[test]
    fn rejects_injection_shapes() {
        assert!(!is_valid_name("a; b"));
        assert!(!is_valid_name("a%PATH%"));
        assert!(!is_valid_name("a\nb"));
        assert!(!is_valid_name(""));
        assert!(!is_known_run_key("HKCU\\Software\\.\\Run"));
        assert!(!is_known_run_key("../HKCU\\Run"));
    }

    #[test]
    fn run_values_need_vendor_token() {
        assert!(is_vendor_run_value(
            "LGHUB",
            "C:\\Program Files\\Logitech\\LGHUB\\lghub.exe"
        ));
        assert!(is_vendor_run_value("logioptionsplus", "x"));
        assert!(!is_vendor_run_value("OneDrive", "C:\\Users\\OneDrive"));
    }

    #[test]
    fn plan_skips_foreign_and_disabled() {
        let mut services = BTreeMap::new();
        services.insert("LGHUBUpdaterService".to_string(), 2u32);
        services.insert("OtherService".to_string(), 2u32);
        services.insert("LogiRegistryService".to_string(), 4u32);
        let plan = VendorPlan::build(
            &services,
            &["lghub.exe".to_string(), "winword.exe".to_string()],
            &BTreeMap::new(),
            HKCU_RUN,
        )
        .expect("план");
        assert_eq!(
            plan.actions,
            vec![
                VendorAction::DisableService {
                    name: "LGHUBUpdaterService".into(),
                },
                VendorAction::KillProcess {
                    image: "lghub.exe".into(),
                },
            ]
        );
    }

    #[test]
    fn plan_includes_run_values_and_rejects_unknown_run_key() {
        let mut run_values = BTreeMap::new();
        run_values.insert("LGHUB".to_string(), "C:\\Logi\\lghub.exe".to_string());
        run_values.insert("OneDrive".to_string(), "C:\\OneDrive".to_string());
        let plan = VendorPlan::build(&BTreeMap::new(), &[], &run_values, HKCU_RUN).expect("план");
        assert_eq!(
            plan.actions,
            vec![VendorAction::RemoveRunValue {
                key: HKCU_RUN.into(),
                name: "LGHUB".into(),
                previous: Some("C:\\Logi\\lghub.exe".into()),
            }]
        );
        let err = VendorPlan::build(&BTreeMap::new(), &[], &BTreeMap::new(), "HKLM\\Run")
            .expect_err("должен отклонить неизвестный ключ автозапуска");
        assert_eq!(err.target, "HKLM\\Run");
    }

    #[test]
    fn rollback_restores_exact_previous() {
        let journal = VendorJournal {
            entries: vec![
                VendorJournalEntry {
                    kind: "service".into(),
                    key: "HKLM".into(),
                    name: "LGHUBUpdaterService".into(),
                    previous: Some(RollbackValue::Dword(2)),
                },
                VendorJournalEntry {
                    kind: "run".into(),
                    key: HKCU_RUN.into(),
                    name: "LGHUB".into(),
                    previous: Some(RollbackValue::Text("C:\\Logi\\lghub.exe".into())),
                },
                VendorJournalEntry {
                    kind: "run".into(),
                    key: HKCU_STARTUP_RUN.into(),
                    name: "Staled".into(),
                    previous: Some(RollbackValue::Absent),
                },
            ],
        };
        let mut backend = MemoryBackend::empty();
        backend.observe_service("LGHUBUpdaterService", 4);
        backend.run_value(HKCU_RUN, "LGHUB", "x");
        backend.run_value(HKCU_STARTUP_RUN, "Staled", "y");
        rollback(&journal, &mut backend).expect("откат");
        assert_eq!(backend.peek_service("LGHUBUpdaterService"), Some(2));
        assert_eq!(
            backend.peek_run_value(HKCU_RUN, "LGHUB").as_deref(),
            Some("C:\\Logi\\lghub.exe")
        );
        assert_eq!(backend.peek_run_value(HKCU_STARTUP_RUN, "Staled"), None);
    }
}
