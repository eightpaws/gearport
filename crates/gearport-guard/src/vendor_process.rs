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

/// Значение `Start`, отключающее службу (`sc config <имя> start=
/// disabled`, спека §7 п.1): единый источник для плана и отката.
pub const SERVICE_START_DISABLED: u32 = 4;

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

    /// Удалить `Start` службы (откат, когда значения не было).
    fn remove_service_start(&mut self, name: &str) -> Result<(), SetValueError>;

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
    /// Записи журнала, снятые до сбоя (для честного частичного
    /// отката: то, что уже изменено, возвращается).
    pub journal: Vec<VendorJournalEntry>,
}

impl Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.action, self.reason)
    }
}

impl Error for ApplyError {}

/// Путь реестра службы в журнале: `HKLM\SYSTEM\CurrentControlSet\
/// Services\<имя>`.
#[must_use]
pub fn service_registry_path(name: &str) -> String {
    format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{name}")
}

/// Применяет план через бэкенд и возвращает журнал снятых старых
/// значений для EXACT-отката (§9): службы - `Start=4`, процессы -
/// `taskkill`, `Run`-значения - удаление с записью прежней строки.
///
/// Сбой на середине не молчит: ошибка несёт имя действия и журнал
/// уже сделанных шагов, так что вызывающий может откатить ровно
/// измененное, не угадывая.
pub fn apply_plan(
    backend: &mut dyn VendorBackend,
    plan: &VendorPlan,
) -> Result<VendorJournal, ApplyError> {
    let mut journal = VendorJournal {
        entries: Vec::new(),
    };
    for action in &plan.actions {
        match action {
            VendorAction::DisableService { name } => {
                let previous = backend
                    .get_service_start(name)
                    .map_err(|error| ApplyError {
                        action: format!("disable {name}"),
                        reason: error.reason,
                        journal: journal.entries.clone(),
                    })?;
                backend
                    .set_service_start(name, SERVICE_START_DISABLED)
                    .map_err(|error| ApplyError {
                        action: format!("disable {name}"),
                        reason: error.reason,
                        journal: journal.entries.clone(),
                    })?;
                journal.entries.push(VendorJournalEntry {
                    kind: "service".into(),
                    key: service_registry_path(name),
                    name: name.clone(),
                    previous: previous
                        .map(RollbackValue::Dword)
                        .or(Some(RollbackValue::Absent)),
                });
            }
            VendorAction::KillProcess { image } => {
                // Без журнала: запущенный процесс не возвращается.
                backend.kill_process(image).map_err(|error| ApplyError {
                    action: format!("kill {image}"),
                    reason: error.reason,
                    journal: journal.entries.clone(),
                })?;
            }
            VendorAction::RemoveRunValue { key, name, .. } => {
                // Снимок - из бэкенда, а не из плана: план мог
                // устареть, откат обязан вернуть EXACT-текущее.
                let previous = backend
                    .get_run_value(key, name)
                    .map_err(|error| ApplyError {
                        action: format!("remove {key}\\{name}"),
                        reason: error.reason,
                        journal: journal.entries.clone(),
                    })?;
                backend
                    .remove_run_value(key, name)
                    .map_err(|error| ApplyError {
                        action: format!("remove {key}\\{name}"),
                        reason: error.reason,
                        journal: journal.entries.clone(),
                    })?;
                journal.entries.push(VendorJournalEntry {
                    kind: "run".into(),
                    key: key.clone(),
                    name: name.clone(),
                    previous: previous
                        .map(RollbackValue::Text)
                        .or(Some(RollbackValue::Absent)),
                });
            }
        }
    }
    Ok(journal)
}

/// Фаза 1 (§9.4): снимок прежних значений плана в журнал ДО любой
/// записи: службы и `Run` читаются, процессы - без записи. Сбой
/// чтения - журнал не собран, применять нечего.
///
/// Запись журнала на диск хранит вызывающий (см. `cmd/guard.rs`):
/// журнал ДО применения - обязательное условие отката (спека §9.4).
pub fn journal_for(
    backend: &mut dyn VendorBackend,
    plan: &VendorPlan,
) -> Result<VendorJournal, ApplyError> {
    let mut journal = VendorJournal {
        entries: Vec::new(),
    };
    for action in &plan.actions {
        match action {
            VendorAction::DisableService { name } => {
                let previous = backend
                    .get_service_start(name)
                    .map_err(|error| ApplyError {
                        action: format!("snapshot {name}"),
                        reason: error.reason,
                        journal: journal.entries.clone(),
                    })?;
                journal.entries.push(VendorJournalEntry {
                    kind: "service".into(),
                    key: service_registry_path(name),
                    name: name.clone(),
                    previous: previous
                        .map(RollbackValue::Dword)
                        .or(Some(RollbackValue::Absent)),
                });
            }
            VendorAction::KillProcess { .. } => {}
            VendorAction::RemoveRunValue { key, name, .. } => {
                let previous = backend
                    .get_run_value(key, name)
                    .map_err(|error| ApplyError {
                        action: format!("snapshot {key}\\{name}"),
                        reason: error.reason,
                        journal: journal.entries.clone(),
                    })?;
                journal.entries.push(VendorJournalEntry {
                    kind: "run".into(),
                    key: key.clone(),
                    name: name.clone(),
                    previous: previous
                        .map(RollbackValue::Text)
                        .or(Some(RollbackValue::Absent)),
                });
            }
        }
    }
    Ok(journal)
}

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

    fn remove_service_start(&mut self, name: &str) -> Result<(), SetValueError> {
        self.services.remove(name);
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
                        journal: Vec::new(),
                    })?;
            }
            RollbackValue::Text(text) => {
                backend
                    .set_run_value(&entry.key, &entry.name, text)
                    .map_err(|e| ApplyError {
                        action: format!("rollback {}\\{}", entry.key, entry.name),
                        reason: e.reason,
                        journal: Vec::new(),
                    })?;
            }
            RollbackValue::Absent => {
                // `Absent` - значение было удалено: служба
                // возвращает `Start`, `Run` - удаляется.
                let result = if entry.kind == "service" {
                    backend.remove_service_start(&entry.name)
                } else {
                    backend.remove_run_value(&entry.key, &entry.name)
                };
                result.map_err(|e| {
                    ApplyError {
                        action: format!("rollback {}\\{}", entry.key, entry.name),
                        reason: e.reason,
                        // Откат не ведёт собственного журнала:
                        // источник - журнал применения.
                        journal: Vec::new(),
                    }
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
        assert!(backend.peek_run_value(HKCU_STARTUP_RUN, "Staled").is_none());
    }

    /// `apply_plan`: службы получают `Start=4`, `Run`-значения
    /// удаляются; журнал фиксирует EXACT-прежние значения.
    #[test]
    fn apply_plan_disables_services_and_records_previous() {
        let mut services = BTreeMap::new();
        services.insert("LGHUBUpdaterService".to_string(), 2u32);
        services.insert("LogiRegistryService".to_string(), 4u32); // уже отключена
        let mut run_values = BTreeMap::new();
        run_values.insert("LGHUB".to_string(), "C:\\Logi\\lghub.exe".to_string());
        let plan = VendorPlan::build(&services, &["lghub.exe".to_string()], &run_values, HKCU_RUN)
            .expect("план");

        let mut backend = MemoryBackend::empty();
        for (name, start) in &services {
            backend.observe_service(name, *start);
        }
        for (name, data) in &run_values {
            backend.run_value(HKCU_RUN, name, data);
        }

        let journal = apply_plan(&mut backend, &plan).expect("применение");
        assert_eq!(backend.peek_service("LGHUBUpdaterService"), Some(4));
        assert!(
            backend.peek_run_value(HKCU_RUN, "LGHUB").is_none(),
            "Run удалён"
        );

        // Журнал: только изменённые; прежние EXACT.
        let service_entry = journal
            .entries
            .iter()
            .find(|entry| entry.name == "LGHUBUpdaterService")
            .expect("запись службы");
        assert_eq!(service_entry.previous, Some(RollbackValue::Dword(2)));
        assert_eq!(service_entry.kind, "service");
        assert_eq!(
            service_entry.key,
            service_registry_path("LGHUBUpdaterService")
        );
        let run_entry = journal.entries.iter().find(|entry| entry.name == "LGHUB");
        assert!(run_entry.is_some(), "Run-запись на месте");
        // `LogiRegistryService` уже была `4` - в плане/журнале её нет.
        assert!(
            !journal
                .entries
                .iter()
                .any(|entry| entry.name == "LogiRegistryService"),
            "уже отключённая служба не попадает в журнал"
        );
    }

    /// `apply_plan` + `rollback`: EXACT-возврат к исходным
    /// значениям через журнал применения.
    #[test]
    fn apply_then_rollback_restores_exact_values() {
        let mut services = BTreeMap::new();
        services.insert("OptionsPlusUpdaterService".to_string(), 3u32);
        let mut run_values = BTreeMap::new();
        run_values.insert("logioptions".to_string(), "C:\\Logi\\lp.exe".to_string());
        let plan = VendorPlan::build(&services, &[], &run_values, HKCU_RUN).expect("план");

        let mut backend = MemoryBackend::empty();
        backend.observe_service("OptionsPlusUpdaterService", 3);
        backend.run_value(HKCU_RUN, "logioptions", "C:\\Logi\\lp.exe");

        let journal = apply_plan(&mut backend, &plan).expect("применение");
        assert_eq!(backend.peek_service("OptionsPlusUpdaterService"), Some(4));
        assert!(backend.peek_run_value(HKCU_RUN, "logioptions").is_none());

        rollback(&journal, &mut backend).expect("откат");
        assert_eq!(
            backend.peek_service("OptionsPlusUpdaterService"),
            Some(3),
            "EXACT-возврат `Start`"
        );
        assert_eq!(
            backend.peek_run_value(HKCU_RUN, "logioptions").as_deref(),
            Some("C:\\Logi\\lp.exe"),
            "EXACT-возврат `Run`"
        );
    }

    /// `journal_for`: снимок ДО применения - EXACT-прежние значения,
    /// ничего не записано; процессы в журнале не отражены.
    #[test]
    fn journal_for_snapshots_pre_state_without_writes() {
        let mut services = BTreeMap::new();
        services.insert("LGHUBUpdaterService".to_string(), 2u32);
        let mut run_values = BTreeMap::new();
        run_values.insert("LGHUB".to_string(), "C:\\Logi\\lghub.exe".to_string());
        let plan = VendorPlan::build(&services, &["lghub.exe".to_string()], &run_values, HKCU_RUN)
            .expect("план");

        let mut backend = MemoryBackend::empty();
        backend.observe_service("LGHUBUpdaterService", 2);
        backend.run_value(HKCU_RUN, "LGHUB", "C:\\Logi\\lghub.exe");

        let journal = journal_for(&mut backend, &plan).expect("снимок");
        assert_eq!(
            journal.entries,
            vec![
                VendorJournalEntry {
                    kind: "service".into(),
                    key: service_registry_path("LGHUBUpdaterService"),
                    name: "LGHUBUpdaterService".into(),
                    previous: Some(RollbackValue::Dword(2)),
                },
                VendorJournalEntry {
                    kind: "run".into(),
                    key: HKCU_RUN.into(),
                    name: "LGHUB".into(),
                    previous: Some(RollbackValue::Text("C:\\Logi\\lghub.exe".into())),
                },
            ],
            "журнал снимка EXACT-прежние"
        );
        // Снимок не записывает: значения прежние.
        assert_eq!(backend.peek_service("LGHUBUpdaterService"), Some(2));
        assert_eq!(
            backend.peek_run_value(HKCU_RUN, "LGHUB").as_deref(),
            Some("C:\\Logi\\lghub.exe")
        );
    }

    /// `Absent`: службы без `Start`-ключа план ставит `Start=4`,
    /// журнал помечает `Absent`, откат удаляет ключ совсем.
    #[test]
    fn absent_previous_rolls_back_to_key_removed() {
        let mut services = BTreeMap::new();
        services.insert("LogiRegistryService".to_string(), 2u32);
        let plan = VendorPlan::build(&services, &[], &BTreeMap::new(), HKCU_RUN).expect("план");

        // Бэкенд без службы: `Start` не наблюдался.
        let mut backend = MemoryBackend::empty();
        let journal = apply_plan(&mut backend, &plan).expect("применение");
        assert_eq!(backend.peek_service("LogiRegistryService"), Some(4));
        let entry = journal
            .entries
            .iter()
            .find(|entry| entry.name == "LogiRegistryService")
            .expect("запись службы");
        assert_eq!(entry.previous, Some(RollbackValue::Absent));

        rollback(&journal, &mut backend).expect("откат");
        assert_eq!(
            backend.peek_service("LogiRegistryService"),
            None,
            "Absent - ключ удалён"
        );
    }

    /// Повторный откат идемпотентен: без ошибки, состояние
    /// не меняется (включая `Absent`-записи).
    #[test]
    fn repeated_rollback_is_idempotent() {
        let mut services = BTreeMap::new();
        services.insert("LGHUBUpdaterService".to_string(), 2u32);
        let mut run_values = BTreeMap::new();
        run_values.insert("LGHUB".to_string(), "C:\\Logi\\lghub.exe".to_string());
        let plan = VendorPlan::build(&services, &["lghub.exe".to_string()], &run_values, HKCU_RUN)
            .expect("план");

        let mut backend = MemoryBackend::empty();
        backend.observe_service("LGHUBUpdaterService", 2);
        backend.run_value(HKCU_RUN, "LGHUB", "C:\\Logi\\lghub.exe");

        let journal = apply_plan(&mut backend, &plan).expect("применение");
        rollback(&journal, &mut backend).expect("откат #1");
        let after_first = (
            backend.peek_service("LGHUBUpdaterService"),
            backend.peek_run_value(HKCU_RUN, "LGHUB"),
        );
        assert_eq!(after_first.0, Some(2));
        assert_eq!(after_first.1.as_deref(), Some("C:\\Logi\\lghub.exe"));

        rollback(&journal, &mut backend).expect("откат #2");
        assert_eq!(
            (
                backend.peek_service("LGHUBUpdaterService"),
                backend.peek_run_value(HKCU_RUN, "LGHUB"),
            ),
            after_first,
            "повторный откат не меняет состояние"
        );
    }

    /// Сбой бэкенда в середине отката не глотается: ошибка несёт
    /// имя действия и причину, записи до сбоя (в обратном порядке)
    /// уже возвращены, сбойная - нет.
    #[test]
    fn rollback_failure_reports_action_and_stops() {
        /// `MemoryBackend`, чей `set_run_value` отказывает на `LGHUB`.
        struct FailOneRun(MemoryBackend);
        impl VendorBackend for FailOneRun {
            fn get_service_start(&mut self, name: &str) -> Result<Option<u32>, SetValueError> {
                self.0.get_service_start(name)
            }
            fn set_service_start(&mut self, name: &str, start: u32) -> Result<(), SetValueError> {
                self.0.set_service_start(name, start)
            }
            fn remove_service_start(&mut self, name: &str) -> Result<(), SetValueError> {
                self.0.remove_service_start(name)
            }
            fn kill_process(&mut self, image: &str) -> Result<(), SetValueError> {
                self.0.kill_process(image)
            }
            fn get_run_value(
                &mut self,
                key: &str,
                name: &str,
            ) -> Result<Option<String>, SetValueError> {
                self.0.get_run_value(key, name)
            }
            fn remove_run_value(&mut self, key: &str, name: &str) -> Result<(), SetValueError> {
                self.0.remove_run_value(key, name)
            }
            fn set_run_value(
                &mut self,
                key: &str,
                name: &str,
                value: &str,
            ) -> Result<(), SetValueError> {
                if name == "LGHUB" {
                    return Err(SetValueError {
                        key: key.into(),
                        name: name.into(),
                        reason: "отказ теста".into(),
                    });
                }
                self.0.set_run_value(key, name, value)
            }
        }

        let journal = VendorJournal {
            entries: vec![
                VendorJournalEntry {
                    kind: "run".into(),
                    key: HKCU_RUN.into(),
                    name: "LGHUB".into(),
                    previous: Some(RollbackValue::Text("C:\\Logi\\lghub.exe".into())),
                },
                VendorJournalEntry {
                    kind: "run".into(),
                    key: HKCU_RUN.into(),
                    name: "logioptions".into(),
                    previous: Some(RollbackValue::Text("C:\\Logi\\lp.exe".into())),
                },
            ],
        };
        let mut backend = FailOneRun(MemoryBackend::empty());
        let error = rollback(&journal, &mut backend).expect_err("сбой отката");
        assert!(
            error.action.contains("LGHUB"),
            "имя действия в ошибке: {}",
            error.action
        );
        assert_eq!(error.reason, "отказ теста");
        assert_eq!(
            backend.0.peek_run_value(HKCU_RUN, "logioptions").as_deref(),
            Some("C:\\Logi\\lp.exe"),
            "запись до сбоя возвращена"
        );
        assert_eq!(
            backend.0.peek_run_value(HKCU_RUN, "LGHUB"),
            None,
            "сбойная запись не возвращена"
        );
    }

    /// Сбой бэкенда на середине плана: ошибка несёт имя действия
    /// и журнал уже сделанных шагов (частичный откат возможен).
    #[test]
    fn apply_failure_reports_action_and_partial_journal() {
        struct FailingKill;
        impl VendorBackend for FailingKill {
            fn get_service_start(&mut self, _name: &str) -> Result<Option<u32>, SetValueError> {
                Ok(Some(2))
            }
            fn set_service_start(&mut self, _name: &str, _start: u32) -> Result<(), SetValueError> {
                Ok(())
            }
            fn remove_service_start(&mut self, _name: &str) -> Result<(), SetValueError> {
                Ok(())
            }
            fn kill_process(&mut self, image: &str) -> Result<(), SetValueError> {
                Err(SetValueError {
                    key: image.into(),
                    name: "taskkill".into(),
                    reason: "отказ теста".into(),
                })
            }
            fn get_run_value(
                &mut self,
                _key: &str,
                _name: &str,
            ) -> Result<Option<String>, SetValueError> {
                Ok(None)
            }
            fn remove_run_value(&mut self, _key: &str, _name: &str) -> Result<(), SetValueError> {
                Ok(())
            }
            fn set_run_value(
                &mut self,
                _key: &str,
                _name: &str,
                _value: &str,
            ) -> Result<(), SetValueError> {
                Ok(())
            }
        }
        let mut services = BTreeMap::new();
        services.insert("LGHUBUpdaterService".to_string(), 2u32);
        let plan = VendorPlan::build(
            &services,
            &["lghub.exe".to_string()],
            &BTreeMap::new(),
            HKCU_RUN,
        )
        .expect("план");
        let error = apply_plan(&mut FailingKill, &plan).expect_err("сбой");
        assert!(
            error.action.contains("lghub.exe"),
            "имя действия в ошибке: {}",
            error.action
        );
        assert_eq!(
            error.journal.len(),
            1,
            "журнал содержит шаг до сбоя: {}",
            error.journal.len()
        );
        assert_eq!(error.journal[0].name, "LGHUBUpdaterService");
    }
}
