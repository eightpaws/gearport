//! Песочница применения `MigrationPlan` (WP7): `apply` / `verify` /
//! `rollback` в тестовой папке. Rust-двойник `tools/sandbox_apply.py`
//! (контракт `docs/specs/migrate-contract.md` §3, §5-§7).
//!
//! Гарантии - ничего не уходит в реальные конфиги:
//!
//! - все записи - строго внутри каталога песочницы;
//! - пути целей разрешаются только внутри песочницы: абсолютный путь,
//!   `..`-выход или `~` - ошибка до записи;
//! - песочница не должна пересекаться с реальными местами конфигов
//!   (`%LOCALAPPDATA%\LGHUB`, `%LOCALAPPDATA%\Logitech`,
//!   `%USERPROFILE%\.config\gearport|gearport`, `~/.logitechGAME`);
//!   пересечение - ошибка до создания каталогов, в обе стороны
//!   (песочница может быть и дочерней, и родительской) и по
//!   канонизированным путям (`..`, регистр, джамкшены - не обходят
//!   проверку);
//! - источники (G HUB `settings.db`, LGS `profiles\*.xml`) НЕ читаются:
//!   это работа `plan`; эта песочница работает только с планом и папкой.
//!
//! Идемпотентность (§0.4): повторный `apply` с тем же планом не меняет
//! файлы (`skipped[]`, сравнение sha256). Откат - из бэкапов песочницы,
//! без обращения к источнику; после `rollback` файлы сверяются по
//! `sha256` бэкапа (§5).
//!
//! Коды выхода (§7) см. [`ApplyReport::exit_code`],
//! [`VerifyReport::exit_code`], [`RollbackReport::exit_code`] и
//! [`SandboxError::exit_code`].

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// `kind` плана из контракта §3.
pub const PLAN_KIND: &str = "gearport-migration-plan";

/// Версия схемы плана (§3: `schema_version` const 1).
pub const PLAN_SCHEMA_VERSION: u8 = 1;

/// Подкаталог песочницы: состояние применения, отчёты, бэкапы.
pub const SANDBOX_SUBDIR: &str = ".gearport";

/// Подкаталог бэкапов внутри [`SANDBOX_SUBDIR`].
pub const BACKUPS_SUBDIR: &str = "backups";

/// Файл состояния применения внутри [`SANDBOX_SUBDIR`].
pub const STATE_FILE: &str = "apply-state.json";

/// Файл последнего отчёта применения внутри [`SANDBOX_SUBDIR`].
pub const REPORT_FILE: &str = "apply-report.json";

/// Имя каталога песочницы по умолчанию (`%TEMP%\<name>`).
pub const DEFAULT_SANDBOX_NAME: &str = "gearport-sandbox-wp7";

/// Допустимые `source_ref.kind` плана (§3).
const SOURCE_REF_KINDS: [&str; 3] = ["ghub-json-path", "lgs-xml-path", "lgs-json-path"];

/// Допустимые `target.kind` плана (§3).
const TARGET_KINDS: [&str; 6] = [
    "gearport-profile",
    "gearport-dpi",
    "gearport-macro",
    "gearport-backlight",
    "gearport-autostart",
    "gearport-binding",
];

/// Допустимые имена `crosschecks[].name` (§3).
const CROSSCHECK_NAMES: [&str; 4] = [
    "no-assignment-duplicates",
    "autostart-matches",
    "dpi-levels-within-limit",
    "no-unknown-targets",
];

/// Ошибка песочницы применения плана.
///
/// Variants map to the contract §7 exit codes through [`Self::exit_code`].
#[derive(Debug, thiserror::Error)]
pub enum SandboxError {
    /// План не найден или не читается (код 2).
    #[error("план не найден: {}", .path)]
    PlanMissing {
        /// Путь к файлу плана.
        path: String,
        /// Первая ошибка чтения.
        source: std::io::Error,
    },
    /// План - не JSON (код 2).
    #[error("план не JSON: {0}")]
    NotJson(String),
    /// План нарушает схему контракта §3 (код 2): список нарушений.
    #[error("план невалиден:\n{}", .0.join("\n"))]
    InvalidPlan(Vec<String>),
    /// Песочница пересекается с реальным конфиг-каталогом (код 2).
    #[error(
        "песочница {sandbox} пересекается с реальным конфиг-каталогом {config} - запись запрещена"
    )]
    Overlap {
        /// Путь песочницы.
        sandbox: String,
        /// Путь реального конфиг-каталога.
        config: String,
    },
    /// Путь цели пустой, абсолютный или с `~` (код 2).
    #[error("недопустимый путь цели: {0:?}")]
    BadTarget(String),
    /// Цель разрешается вне песочницы (код 2).
    #[error("цель вне песочницы: {0:?}")]
    OutsideSandbox(String),
    /// Две цели плана указывают на один файл (код 2).
    #[error("дублирующаяся цель {path:?} (уже у {owner})")]
    DuplicateTarget {
        /// Путь цели.
        path: String,
        /// `id` пункта, который уже занял этот путь.
        owner: String,
    },
    /// Идентификатор пункта плана непригоден для построения путей
    /// (код 2): HIGH-1 (wave48) - `id` входит в `.tmp`-имя атомарной
    /// записи, поэтому опасный `id` отклоняется до записи.
    #[error("недопустимый id пункта плана: {0:?}")]
    BadItemId(String),
    /// План истёк: `built_at` + `max_age` (код 4); лечится `force`.
    #[error("план истёк (built_at {built_at}, лимит {max_age_hours} ч)")]
    Expired {
        /// Значение `built_at` из плана.
        built_at: String,
        /// Лимит возраста в часах.
        max_age_hours: f64,
    },
    /// Нет состояния применения - сначала `apply` (код 2).
    #[error("нет состояния применения: {0}")]
    MissingState(PathBuf),
    /// Состояние применения повреждено (код 2).
    #[error("состояние применения повреждено: {0}")]
    BadState(String),
    /// Журнал отката (`.gearport/manifest.json`) не найден (код 2).
    #[error("журнал отката не найден: {0}")]
    MissingManifest(PathBuf),
    /// Журнал отката повреждён (код 2).
    #[error("журнал отката повреждён: {0}")]
    BadManifest(String),
    /// Ошибка сериализации отчёта или состояния.
    #[error("ошибка сериализации JSON: {0}")]
    Serialize(String),
    /// Ошибка файловой системы.
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl SandboxError {
    /// Код выхода контракта §7 для ошибок песочницы: просроченный план -
    /// 4, остальное - 2 (нет источника/невалидный план/путь вне песочницы).
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Expired { .. } => 4,
            _ => 2,
        }
    }
}

/// Параметры [`apply_sandbox`].
#[derive(Debug, Clone)]
pub struct ApplyOptions {
    /// Игнорировать истёкший план; факт логируется в [`ApplyReport::forced`].
    pub force: bool,
    /// Лимит возраста плана (`built_at`) в часах; по умолчанию 24 (§1.3).
    pub max_age_hours: f64,
}

impl Default for ApplyOptions {
    fn default() -> Self {
        Self {
            force: false,
            max_age_hours: 24.0,
        }
    }
}

/// Одна запись `written[]` / `skipped[]` / `failed[]` отчёта применения.
#[derive(Debug, Clone, Serialize)]
pub struct ItemEntry {
    /// `id` пункта плана.
    pub id: String,
    /// Целевой путь (относительный, внутри песочницы).
    pub path: String,
}

/// Запись `written[]`: целевой файл записан.
#[derive(Debug, Clone, Serialize)]
pub struct WroteEntry {
    /// `id` пункта плана.
    pub id: String,
    /// Целевой путь (относительный, внутри песочницы).
    pub path: String,
    /// SHA-256 записанного содержимого.
    pub sha256: String,
}

/// Запись `failed[]`: пункт не записан.
#[derive(Debug, Clone, Serialize)]
pub struct FailedEntry {
    /// `id` пункта плана.
    pub id: String,
    /// Причина.
    pub reason: String,
}

/// Отчёт применения плана ([`apply_sandbox`]); форма - контракт
/// `docs/specs/migrate-contract.md` приложение B (sandbox-вариант).
#[derive(Debug, Clone, Serialize)]
pub struct ApplyReport {
    /// Дискриминатор отчёта.
    pub kind: &'static str,
    /// Версия схемы.
    pub schema_version: u8,
    /// SHA-256 файла плана.
    pub plan_sha256: String,
    /// Каталог песочницы.
    pub sandbox: String,
    /// Применён просроченный план (`force`).
    pub forced: bool,
    /// Все пункты записаны/пропущены без ошибок.
    pub ok: bool,
    /// Записанные файлы.
    pub written: Vec<WroteEntry>,
    /// Пропущенные файлы (sha256 уже совпал).
    pub skipped: Vec<ItemEntry>,
    /// Пункты с ошибками записи.
    pub failed: Vec<FailedEntry>,
    /// Примечание (например, идемпотентный повтор).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl ApplyReport {
    /// Код выхода §7: 0 - успех, 5 - частичная запись.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        if self.failed.is_empty() { 0 } else { 5 }
    }
}

/// Расхождение, найденные [`verify_sandbox`].
#[derive(Debug, Clone, Serialize)]
pub struct Mismatch {
    /// `id` пункта плана.
    pub item_id: String,
    /// Что не совпало.
    pub problem: String,
    /// Целевой путь.
    pub path: String,
    /// Ожидаемый sha256 (если расхождение по хэшу).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    /// Фактический sha256 (если расхождение по хэшу).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub actual: Option<String>,
}

/// Отчёт проверки ([`verify_sandbox`]); форма - контракт приложение B.
#[derive(Debug, Clone, Serialize)]
pub struct VerifyReport {
    /// Дискриминатор отчёта.
    pub kind: &'static str,
    /// Версия схемы.
    pub schema_version: u8,
    /// Все файлы на месте и по хэшу.
    pub ok: bool,
    /// Сколько пунктов проверено.
    pub checked: usize,
    /// Расхождения.
    pub mismatches: Vec<Mismatch>,
}

impl VerifyReport {
    /// Код выхода §7: 0 - успех, 6 - sha256 не совпал.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        if self.ok { 0 } else { 6 }
    }
}

/// Восстановленный файл ([`rollback_sandbox`]).
#[derive(Debug, Clone, Serialize)]
pub struct RestoredEntry {
    /// `id` пункта плана.
    pub id: String,
    /// Целевой путь.
    pub path: String,
    /// Фактический sha256 после восстановления.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    /// восстановленный хэш совпал с бэкапом.
    pub matches_backup: bool,
    /// Ошибка восстановления (если бэкап не найден).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Удалённый файл ([`rollback_sandbox`]; бэкапом был `.absent`-маркер).
#[derive(Debug, Clone, Serialize)]
pub struct RemovedEntry {
    /// `id` пункта плана.
    pub id: String,
    /// Целевой путь.
    pub path: String,
}

/// Отчёт отката ([`rollback_sandbox`]).
#[derive(Debug, Clone, Serialize)]
pub struct RollbackReport {
    /// Дискриминатор отчёта.
    pub kind: &'static str,
    /// Версия схемы.
    pub schema_version: u8,
    /// Все бэкапы восстановлены по хэшу.
    pub ok: bool,
    /// Восстановленные файлы.
    pub restored: Vec<RestoredEntry>,
    /// Удалённые файлы (цель уже отсутствовала).
    pub removed: Vec<RemovedEntry>,
}

impl RollbackReport {
    /// Код выхода §7: 0 - успех, 6 - бэкап не совпал.
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        if self.ok { 0 } else { 6 }
    }
}

/// Состояние применения в `.gearport/apply-state.json`.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct StateFile {
    pub(crate) kind: String,
    pub(crate) plan_sha256: String,
    pub(crate) status: String,
    pub(crate) sandbox: String,
    pub(crate) items: BTreeMap<String, StateItem>,
}

/// Одна запись состояния применения.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub(crate) struct StateItem {
    pub(crate) status: String,
    pub(crate) target: String,
    pub(crate) sha256: String,
    pub(crate) was_absent: Option<bool>,
    pub(crate) backup: Option<PathBuf>,
    pub(crate) backup_sha256: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PlanItem<'a> {
    pub value: &'a Value,
    pub id: String,
    pub target_path: String,
    pub sha256: String,
}

/// Пункт плана, извлечённый из валидированного JSON (ошибка - только
/// если [`validate_plan`] пропустил структурный брак). SPI
/// [`crate::live`]: живой путь применения переиспользует ту же
/// выборку, чтобы форма пунктов не рассинхронизировалась.
pub(crate) fn extracted_items(plan: &Value) -> Result<Vec<PlanItem<'_>>, SandboxError> {
    let arr = plan.get("items").and_then(Value::as_array).ok_or_else(|| {
        SandboxError::InvalidPlan(vec!["нет items[] (внутренняя ошибка)".to_owned()])
    })?;
    let mut out = Vec::with_capacity(arr.len());
    for (n, value) in arr.iter().enumerate() {
        let id = value
            .get("id")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                SandboxError::InvalidPlan(vec![format!(
                    "items[{n}]: нет поля id (внутренняя ошибка)"
                )])
            })?;
        // HIGH-1 (wave48): `id` входит в `.tmp`-имя атомарной записи
        // в живом режиме, поэтому опасный `id` отклоняется до
        // записи - общий контроль для обоих режимов применения.
        if !is_valid_item_id(&id) {
            return Err(SandboxError::BadItemId(id));
        }
        let target_path = value
            .get("target")
            .and_then(|t| t.get("path"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                SandboxError::InvalidPlan(vec![format!("items[{n}]: нет target.path")])
            })?;
        let sha256 = value
            .get("sha256")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                SandboxError::InvalidPlan(vec![format!("items[{n}]: нет поля sha256")])
            })?;
        out.push(PlanItem {
            value,
            id,
            target_path,
            sha256,
        });
    }
    Ok(out)
}

/// Валидирует план по схеме контракта §3; пустой список - план валиден.
/// Rust-двойник `sandbox_apply.validate_plan`.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "связный валидатор схемы §3: разбиение на функции \
              только усложнит сопоставление ошибок с пунктами схемы"
)]
pub fn validate_plan(plan: &Value) -> Vec<String> {
    const TOP_KEYS: [&str; 8] = [
        "schema_version",
        "kind",
        "built_at",
        "source",
        "detection",
        "items",
        "backup",
        "crosschecks",
    ];
    const REQUIRED_TOP: [&str; 6] = [
        "schema_version",
        "kind",
        "built_at",
        "source",
        "items",
        "backup",
    ];
    let mut errs = vec![];
    let Some(obj) = plan.as_object() else {
        return vec!["план не JSON-объект".to_owned()];
    };
    let extra: Vec<&String> = obj
        .keys()
        .filter(|k| !TOP_KEYS.contains(&k.as_str()))
        .collect();
    if !extra.is_empty() {
        let mut sorted = extra;
        sorted.sort_unstable();
        errs.push(format!(
            "Лишние поля плана (additionalProperties: false): {sorted:?}"
        ));
    }
    let missing: Vec<String> = REQUIRED_TOP
        .iter()
        .filter(|&&k| !obj.contains_key(k))
        .map(|&k| (*k).to_owned())
        .collect();
    if !missing.is_empty() {
        let mut sorted = missing;
        sorted.sort();
        errs.push(format!("Нет обязательных полей: {sorted:?}"));
        return errs;
    }
    if obj.get("schema_version").and_then(Value::as_u64) != Some(u64::from(PLAN_SCHEMA_VERSION)) {
        errs.push(format!("schema_version != {PLAN_SCHEMA_VERSION}"));
    }
    if obj["kind"].as_str() != Some(PLAN_KIND) {
        errs.push(format!("kind != '{PLAN_KIND}'"));
    }
    let built_at = obj["built_at"].as_str().unwrap_or_default();
    if parse_iso8601_epoch(built_at).is_none() {
        errs.push(format!("built_at не ISO-8601: {built_at:?}"));
    }
    if !matches!(
        obj["source"].get("id").and_then(Value::as_str),
        Some("ghub" | "lgs")
    ) {
        errs.push("source.id должен быть 'ghub' или 'lgs'".to_owned());
    }
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    if let Some(items) = obj["items"].as_array() {
        for (n, item) in items.iter().enumerate() {
            let prefix = format!("items[{n}]");
            if !item.is_object() {
                errs.push(format!("{prefix}: не объект"));
                continue;
            }
            for key in ["id", "source_ref", "target", "sha256"] {
                if item.get(key).is_none() {
                    errs.push(format!("{prefix}: нет поля {key}"));
                }
            }
            match item.get("id").and_then(Value::as_str) {
                Some(id) if !id.is_empty() => {
                    if !seen_ids.insert(id.to_owned()) {
                        errs.push(format!("{prefix}: дублирующийся id {id:?}"));
                    }
                }
                _ => errs.push(format!("{prefix}: id - непустая строка")),
            }
            match item
                .get("source_ref")
                .and_then(|s| s.get("kind"))
                .and_then(Value::as_str)
            {
                Some(k) if SOURCE_REF_KINDS.contains(&k) => {}
                _ => errs.push(format!(
                    "{prefix}: source_ref.kind - одно из {SOURCE_REF_KINDS:?}"
                )),
            }
            if item
                .get("source_ref")
                .and_then(|s| s.get("path"))
                .and_then(Value::as_str)
                .is_none()
            {
                errs.push(format!("{prefix}: source_ref.path - строка"));
            }
            match item
                .get("target")
                .and_then(|t| t.get("kind"))
                .and_then(Value::as_str)
            {
                Some(k) if TARGET_KINDS.contains(&k) => {}
                _ => errs.push(format!("{prefix}: target.kind - одно из {TARGET_KINDS:?}")),
            }
            if item
                .get("target")
                .and_then(|t| t.get("path"))
                .and_then(Value::as_str)
                .is_none()
            {
                errs.push(format!("{prefix}: target.path - строка"));
            }
            if !item
                .get("sha256")
                .and_then(Value::as_str)
                .is_some_and(is_sha256)
            {
                errs.push(format!("{prefix}: sha256 - 64 символа [0-9a-f]"));
            }
        }
    }
    if let Some(backups) = obj["backup"].as_array() {
        for (n, entry) in backups.iter().enumerate() {
            let prefix = format!("backup[{n}]");
            if !entry.is_object() {
                errs.push(format!("{prefix}: не объект"));
                continue;
            }
            for key in ["item_id", "path", "sha256"] {
                if entry.get(key).is_none() {
                    errs.push(format!("{prefix}: нет поля {key}"));
                }
            }
            if !entry
                .get("sha256")
                .and_then(Value::as_str)
                .is_some_and(is_sha256)
            {
                errs.push(format!("{prefix}: sha256 - 64 символа [0-9a-f]"));
            }
            if entry.get("was_absent").is_some() && !entry["was_absent"].is_boolean() {
                errs.push(format!("{prefix}: was_absent - bool"));
            }
        }
    }
    if let Some(checks) = obj.get("crosschecks").and_then(Value::as_array) {
        for (n, check) in checks.iter().enumerate() {
            match check.get("name").and_then(Value::as_str) {
                Some(k) if CROSSCHECK_NAMES.contains(&k) => {}
                _ => errs.push(format!(
                    "crosschecks[{n}]: name - одно из {CROSSCHECK_NAMES:?}"
                )),
            }
        }
    }
    errs
}

/// Каталог песочницы по умолчанию: `%TEMP%\gearport-sandbox-wp7`.
#[must_use]
pub fn default_sandbox_dir() -> PathBuf {
    let base = std::env::var_os("TEMP")
        .or_else(|| std::env::var_os("TMP"))
        .map_or_else(std::env::temp_dir, PathBuf::from);
    base.join(DEFAULT_SANDBOX_NAME)
}

/// Реальные каталоги конфигов, которых песочница не должна касаться
/// (существовавшие на диске; канонические пути).
#[must_use]
pub fn real_config_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    {
        let mut add = |path: PathBuf| {
            if let Ok(canonical) = path.canonicalize() {
                dirs.push(canonical);
            }
        };
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            add(Path::new(&local).join("LGHUB"));
            add(Path::new(&local).join("Logitech"));
        }
        for env in ["USERPROFILE", "HOME"] {
            if let Ok(home) = std::env::var(env) {
                let home = Path::new(&home);
                add(home.join(".config").join("gearport"));
                add(home.join(".config").join("gearport"));
                add(home.join(".logitechGamingSoftware"));
                add(home.join(".logitechgame"));
            }
        }
    }
    dirs
}

/// Отклоняет ли `path` запись внутрь реального конфиг-каталога.
///
/// Сравнение - по [`normalized_path`] (каноникация + нижний регистр +
/// `\\?\`-префикс снят), а не по побайтовому `Path::starts_with`:
/// регистронезависимая ФС Windows, 8.3-форма, `..`-ходы и симлинк/
/// джамкшен-обходы не обходят проверку. Возвращает канонический
/// путь пересёкшегося конфиг-каталога (`None` - путь свободен).
///
/// `forbidden` подменяет список реальных конфиг-каталогов (юнит-тесты);
/// `None` - [`real_config_dirs`].
#[must_use]
pub fn path_escapes_real_config_dirs(
    path: &Path,
    forbidden: Option<&[PathBuf]>,
) -> Option<PathBuf> {
    let path_norm = normalized_path(path);
    let dirs: Vec<PathBuf> = match forbidden {
        Some(list) => list.to_vec(),
        None => real_config_dirs(),
    };
    dirs.into_iter().find(|cfg| {
        let cfg_norm = normalized_path(cfg);
        paths_overlap(&path_norm, &cfg_norm)
    })
}

/// Канонический путь для проверки пересечения. Канонизирует путь, а
/// для ещё не существующего пути - канонизирует самого глубокого
/// существующего предка и дописывает хвост: так 8.3-форма Windows
/// (`C:\Users\GREENS~1`) и полная форма (`C:\Users\Greensneak`)
/// схлопываются в один вид. Снят префикс `\\?\`; путь приводится к
/// нижнему регистру (пути Windows не регистрозависимы; случайное
/// совпадение после lower привело бы лишь к консервативному отказу).
fn normalized_path(path: &Path) -> String {
    let mut removed: Vec<String> = Vec::new();
    let mut cur = path.to_path_buf();
    loop {
        if let Ok(canon) = cur.canonicalize() {
            let mut canon = canon;
            for name in removed.iter().rev() {
                canon.push(name);
            }
            return norm_text(&canon);
        }
        if let Some(name) = cur.file_name() {
            removed.push(name.to_string_lossy().into_owned());
        }
        if !cur.pop() {
            return norm_text(path);
        }
    }
}

/// Нормализованное текстовое представление канонического пути:
/// `\`-разделители, без `\\?\`-префикса, нижний регистр.
fn norm_text(path: &Path) -> String {
    let text = path.to_string_lossy().replace('/', "\\");
    match text.strip_prefix("\\\\?\\") {
        Some(stripped) => stripped.to_lowercase(),
        None => text.to_lowercase(),
    }
}

/// Два пути пересекаются, когда один лежит внутри другого, равен ему
/// или является его родителем. Аргументы - [`normalized_path`].
fn paths_overlap(a: &str, b: &str) -> bool {
    a == b || a.starts_with(&format!("{b}\\")) || b.starts_with(&format!("{a}\\"))
}

/// Разрешает каталог песочницы: создаёт его и проверяет, что он не
/// пересекается с реальными конфиг-каталогами. Пересечение - ошибка
/// до записи (`SandboxError::Overlap`, код 2), в обе стороны:
/// песочница внутри конфиг-каталога и наоборот (`--sandbox` -
/// родитель `.config`) - оба отказа; сравнение по канонизированным
/// путям.
///
/// `forbidden` подменяет список реальных конфиг-каталогов (юнит-тесты);
/// `None` - [`real_config_dirs`].
pub fn ensure_sandbox(dir: &Path, forbidden: Option<&[PathBuf]>) -> Result<PathBuf, SandboxError> {
    let forbidden_dirs: Vec<PathBuf> = match forbidden {
        Some(list) => list.to_vec(),
        None => real_config_dirs(),
    };
    let dir_norm = normalized_path(dir);
    for cfg in &forbidden_dirs {
        let cfg_norm = normalized_path(cfg);
        if paths_overlap(&dir_norm, &cfg_norm) {
            return Err(SandboxError::Overlap {
                sandbox: dir.display().to_string(),
                config: cfg.display().to_string(),
            });
        }
    }
    if !dir.is_dir() {
        fs::create_dir_all(dir)?;
    }
    Ok(dir.to_path_buf())
}

/// Максимальная длина `id` пункта плана: `.tmp`-имя с `id` остаётся
/// внутри имени файла целевой директории (HIGH-1, wave46-3/wave49).
pub const MAX_ITEM_ID_LEN: usize = 64;

/// Зарезервированные имена устройств Windows: файл с таким именем
/// (основа до первой точки, любое расширение) не создаётся.
const WINDOWS_RESERVED_STEMS: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Строгая валидация `id` пункта плана: только `[A-Za-z0-9._-]`,
/// не пустой, не длиннее [`MAX_ITEM_ID_LEN`], без `..`-подстроки,
/// без разделителей (`/`, `\`) - значит и без абсолютных путей,
/// без NUL и пробельных/управляющих символов; основа до точки не
/// совпадает с зарезервированным именем Windows (`nul`, `com1`,
/// `lpt9`, - в любом регистре).
///
/// HIGH-1 (wave46-3): `id` входит в `.tmp`-имя атомарной записи в
/// живом режиме применения, поэтому путь обязан строиться из
/// безопасной компоненты, а не из произвольной строки.
#[must_use]
pub fn is_valid_item_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ITEM_ID_LEN
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        && !is_windows_reserved_stem(id)
}

/// Зарезервировано ли имя Windows: сверяется основа до первой точки -
/// так же, как это делает сама ОС ([`WINDOWS_RESERVED_STEMS`]).
fn is_windows_reserved_stem(id: &str) -> bool {
    let stem = id.split('.').next().unwrap_or(id).to_ascii_lowercase();
    WINDOWS_RESERVED_STEMS.contains(&stem.as_str())
}

/// Разрешает целевой путь внутри песочницы. Абсолютный путь, `~` и
/// выход через `..` наружу - ошибка ([`SandboxError::BadTarget`],
/// [`SandboxError::OutsideSandbox`]).
///
/// Дополнительно проверяется симлинк-устойчивость: если путь к цели
/// проходит через заранее подложенный симлинк, канонизированный
/// родитель уходит из песочницы - тоже [`SandboxError::OutsideSandbox`]
/// (до записи, а не после).
pub(crate) fn resolve_target(sandbox: &Path, rel: &str) -> Result<PathBuf, SandboxError> {
    if rel.is_empty() {
        return Err(SandboxError::BadTarget(rel.to_owned()));
    }
    let path = Path::new(rel);
    if path.is_absolute() || rel.starts_with('~') {
        return Err(SandboxError::BadTarget(rel.to_owned()));
    }
    let base_depth = sandbox.components().count();
    let mut current = sandbox.to_path_buf();
    for component in path.components() {
        match component {
            Component::ParentDir => {
                if current.components().count() <= base_depth {
                    return Err(SandboxError::OutsideSandbox(rel.to_owned()));
                }
                current.pop();
            }
            Component::CurDir => {}
            Component::Normal(part) => current.push(part),
            Component::Prefix(_) | Component::RootDir => {
                return Err(SandboxError::BadTarget(rel.to_owned()));
            }
        }
    }
    // Симлинк-защита: канонизируем самого глубокого существующего
    // предка цели (или саму цель) и требуем, чтобы он остался внутри
    // канонизированной песочницы. Песочница не канонизируется ( юнит-
    // тесты зовут с вымышленным путем) - тогда проверка пропускается,
    // а лексические проверки выше продолжают действовать.
    if let Ok(sandbox_canon) = sandbox.canonicalize() {
        let mut ancestor = current.clone();
        let mut found = false;
        while !found {
            found = ancestor.exists();
            if !found && !ancestor.pop() {
                break;
            }
        }
        if found {
            let canon = ancestor.canonicalize()?;
            if !canon.starts_with(&sandbox_canon) {
                return Err(SandboxError::OutsideSandbox(rel.to_owned()));
            }
        }
    }
    Ok(current)
}

const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

pub(crate) fn sha256_bytes(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for b in digest {
        out.push(char::from(HEX_DIGITS[usize::from(b >> 4)]));
        out.push(char::from(HEX_DIGITS[usize::from(b & 15)]));
    }
    out
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, SandboxError> {
    Ok(sha256_bytes(&fs::read(path)?))
}

fn is_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// Детерминированное содержимое целевого файла из данных плана
/// (JSON-документ с `item_id`, `source_ref`, `target_kind`, хэшами).
/// SPI [`crate::live`]: живой путь пишет тот же формат.
pub(crate) fn item_content(item: &PlanItem<'_>, plan_sha: &str) -> Vec<u8> {
    let mut target = serde_json::Map::new();
    target.insert("item_id".to_owned(), Value::String(item.id.clone()));
    target.insert(
        "source_ref".to_owned(),
        item.value.get("source_ref").cloned().unwrap_or(Value::Null),
    );
    target.insert(
        "target_kind".to_owned(),
        item.value
            .get("target")
            .and_then(|t| t.get("kind"))
            .cloned()
            .unwrap_or(Value::Null),
    );
    target.insert(
        "source_sha256".to_owned(),
        Value::String(item.sha256.clone()),
    );
    target.insert("plan_sha256".to_owned(), Value::String(plan_sha.to_owned()));
    let mut doc = serde_json::Map::new();
    doc.insert("gearport-sandbox-target".to_owned(), Value::Object(target));
    let text = serde_json::to_string_pretty(&Value::Object(doc)).unwrap_or_default();
    format!("{text}\n").into_bytes()
}

fn state_path(sandbox: &Path) -> PathBuf {
    sandbox.join(SANDBOX_SUBDIR).join(STATE_FILE)
}

fn report_path(sandbox: &Path) -> PathBuf {
    sandbox.join(SANDBOX_SUBDIR).join(REPORT_FILE)
}

fn backups_dir(sandbox: &Path, plan_sha: &str) -> PathBuf {
    sandbox
        .join(SANDBOX_SUBDIR)
        .join(BACKUPS_SUBDIR)
        .join(plan_sha)
}

/// `.tmp`-сосед файла для атомарной записи:
/// `<каталог>/.<имя файла>.tmp`.
fn tmp_sibling(path: &Path) -> PathBuf {
    let name = path.file_name().map_or_else(
        || ".tmp".to_owned(),
        |s| format!(".{}.tmp", s.to_string_lossy()),
    );
    path.with_file_name(name)
}

/// Атомарная запись текста в `path`: `.tmp`-сосед, затем `rename`
/// на место.
///
/// LOW-7 (wave46-3): `fs::write` - это truncate + запись; краш
/// в середине оставлял битый `apply-state.json`/`manifest.json`
/// (`read_state`/`read_manifest` - `BadState`/`BadManifest`),
/// хотя целевые файлы могли быть уже записаны. Temp + rename
/// оставляет на диске всегда либо старый, либо новый файл, и
/// чистит `.tmp` при сбое.
pub(crate) fn write_text_atomically(path: &Path, text: &str) -> Result<(), SandboxError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = tmp_sibling(path);
    let write = (|| -> std::io::Result<()> {
        fs::write(&tmp, text)?;
        fs::rename(&tmp, path)?;
        Ok(())
    })();
    if let Err(e) = write {
        let _ = fs::remove_file(&tmp);
        return Err(SandboxError::Io(e));
    }
    Ok(())
}

pub(crate) fn write_state(sandbox: &Path, state: &StateFile) -> Result<(), SandboxError> {
    let path = state_path(sandbox);
    let text =
        serde_json::to_string_pretty(state).map_err(|e| SandboxError::Serialize(e.to_string()))?;
    write_text_atomically(&path, &format!("{text}\n"))
}

pub(crate) fn read_state(sandbox: &Path) -> Result<StateFile, SandboxError> {
    let path = state_path(sandbox);
    if !path.is_file() {
        return Err(SandboxError::MissingState(path));
    }
    let bytes = fs::read(&path)?;
    serde_json::from_slice(&bytes)
        .map_err(|e| SandboxError::BadState(format!("{}: {e}", path.display())))
}

/// Свободный путь `<base>.<ext>` в каталоге бэкапов: имя резервируется
/// атомарно (`create_new`), при коллизии - `<base>-2.<ext>`,
/// `<base>-3.<ext>` и так далее. Единый владелец имён бэкапов и для
/// песочницы, и для живого применения (MEDIUM-3, wave46-3): повторное
/// применение не затирает прежний бэкап счётчиком-суффиксом.
///
/// w5-3 (wave51): резервирование через `exists()` + `fs::copy` -
/// гонка: два процесса в один каталог затирали первый бэкап.
/// `create_new` атомарен, поэтому копия уходит в уже занятый путь.
pub(crate) fn unique_backup_path(
    bdir: &Path,
    base: &str,
    ext: &str,
) -> Result<PathBuf, SandboxError> {
    fs::create_dir_all(bdir)?;
    let mut counter = 1usize;
    loop {
        let candidate = if counter == 1 {
            bdir.join(format!("{base}.{ext}"))
        } else {
            bdir.join(format!("{base}-{counter}.{ext}"))
        };
        match fs::OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(file) => {
                // Дескриптор не нужен: путь зарезервирован существованием файла.
                drop(file);
                return Ok(candidate);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                counter += 1;
            }
            Err(e) => return Err(SandboxError::Io(e)),
        }
    }
}

/// Бэкап существующего файла (байт-в-байт) или `.absent`-маркер.
/// Возвращает (путь бэкапа или `None`, `was_absent`).
///
/// MEDIUM-3 (wave46-3): имена - через [`unique_backup_path`],
/// поэтому повторное применение после `partial` не затирает
/// бэкап оригинала промежуточным содержимым.
fn backup_existing(
    target: &Path,
    bdir: &Path,
    n: usize,
) -> Result<(Option<PathBuf>, bool), SandboxError> {
    let name = target
        .file_name()
        .map_or_else(|| format!("item-{n}"), |s| s.to_string_lossy().into_owned());
    fs::create_dir_all(bdir)?;
    let base = format!("{n}-{name}");
    if target.is_file() {
        let dst = unique_backup_path(bdir, &base, "bak")?;
        fs::copy(target, &dst)?;
        Ok((Some(dst), false))
    } else {
        let dst = unique_backup_path(bdir, &base, "absent")?;
        fs::write(dst, [])?;
        Ok((None, true))
    }
}

/// Применяет план в песочнице: бэкапит существующие цели (байт-в-байт
/// или `.absent`-маркер), пишет целевые файлы, ведёт
/// `.gearport/apply-state.json` и `.gearport/apply-report.json`.
///
/// Идемпотентен: повторный вызов с тем же планом (тот же `plan_sha256`,
/// `status == "applied"`) не трогает файлы и состояние.
///
/// Источники не читает; запись - строго внутри `dir`.
#[expect(
    clippy::too_many_lines,
    reason = "линейный пайплайн применения плана: проверка, бэкап, \
              запись, состояние; разбиение разорвёт последовательность шагов"
)]
pub fn apply_sandbox(
    plan_file: &Path,
    dir: &Path,
    options: &ApplyOptions,
) -> Result<ApplyReport, SandboxError> {
    let plan_bytes = fs::read(plan_file).map_err(|e| SandboxError::PlanMissing {
        path: plan_file.display().to_string(),
        source: e,
    })?;
    let plan: Value =
        serde_json::from_slice(&plan_bytes).map_err(|e| SandboxError::NotJson(e.to_string()))?;
    let errs = validate_plan(&plan);
    if !errs.is_empty() {
        return Err(SandboxError::InvalidPlan(errs));
    }
    let plan_sha = sha256_bytes(&plan_bytes);
    // HIGH-1 (wave48): проверка `id` выполняется до `ensure_sandbox` -
    // отказ обязан быть без побочных эффектов (каталог не создаётся).
    let items = extracted_items(&plan)?;

    if !options.force {
        let built_at = plan["built_at"].as_str().unwrap_or_default();
        check_plan_age(built_at, options.max_age_hours)?;
    }

    let sandbox = ensure_sandbox(dir, None)?;

    // Идемпотентность (§0.4): повторное применение того же плана не
    // меняет файлы и состояние; переписывание состояния затирало бы
    // базовый `was_absent` и ломало `rollback`.
    if let Ok(prev) = read_state(&sandbox)
        && prev.plan_sha256 == plan_sha
        && prev.status == "applied"
    {
        return Ok(ApplyReport {
            kind: "gearport-sandbox-apply-report",
            schema_version: PLAN_SCHEMA_VERSION,
            plan_sha256: plan_sha,
            sandbox: sandbox.display().to_string(),
            forced: options.force,
            ok: true,
            written: vec![],
            skipped: prev
                .items
                .iter()
                .map(|(id, item)| ItemEntry {
                    id: id.clone(),
                    path: item.target.clone(),
                })
                .collect(),
            failed: vec![],
            note: Some("план уже применён; файлы и состояние без изменений".to_owned()),
        });
    }

    // До записи - проверка всех путей: без частичных записей при
    // битом плане (дубли целей и выходы наружу).
    let mut seen_targets: BTreeMap<PathBuf, String> = BTreeMap::new();
    for item in &items {
        let target = resolve_target(&sandbox, &item.target_path)?;
        if let Some(owner) = seen_targets.insert(target, item.id.clone()) {
            return Err(SandboxError::DuplicateTarget {
                path: item.target_path.clone(),
                owner,
            });
        }
    }

    let bdir = backups_dir(&sandbox, &plan_sha);
    fs::create_dir_all(&bdir)?;

    let mut written: Vec<WroteEntry> = vec![];
    let mut skipped: Vec<ItemEntry> = vec![];
    let mut failed: Vec<FailedEntry> = vec![];
    let mut state_items: BTreeMap<String, StateItem> = BTreeMap::new();

    for (n, item) in items.iter().enumerate() {
        let index = n + 1;
        // MEDIUM-5 (wave46-3): `backup`/`was_absent` живут вне
        // замыкания записи: если запись прошла, а верификация
        // бэкапа упала после неё, состояние и журнал обязаны
        // нести путь бэкапа (как в `live.rs`), иначе откат не
        // восстановит прежний файл.
        let mut backup: Option<PathBuf> = None;
        let mut was_absent: Option<bool> = None;
        let result = (|| -> Result<(), SandboxError> {
            let target = resolve_target(&sandbox, &item.target_path)?;
            let (b, wa) = backup_existing(&target, &bdir, index)?;
            backup = b;
            was_absent = Some(wa);
            let content = item_content(item, &plan_sha);
            let content_sha = sha256_bytes(&content);
            if target.is_file() && sha256_file(&target)? == content_sha {
                skipped.push(ItemEntry {
                    id: item.id.clone(),
                    path: item.target_path.clone(),
                });
                state_items.insert(
                    item.id.clone(),
                    StateItem {
                        status: "skipped".to_owned(),
                        target: item.target_path.clone(),
                        sha256: content_sha,
                        was_absent,
                        backup: None,
                        backup_sha256: None,
                    },
                );
            } else {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::write(&target, &content)?;
                written.push(WroteEntry {
                    id: item.id.clone(),
                    path: item.target_path.clone(),
                    sha256: content_sha.clone(),
                });
                let backup_sha = backup.as_ref().map(|b| sha256_file(b)).transpose()?;
                state_items.insert(
                    item.id.clone(),
                    StateItem {
                        status: "written".to_owned(),
                        target: item.target_path.clone(),
                        sha256: content_sha,
                        was_absent,
                        backup: backup.clone(),
                        backup_sha256: backup_sha,
                    },
                );
            }
            Ok(())
        })();
        if let Err(e) = result {
            failed.push(FailedEntry {
                id: item.id.clone(),
                reason: e.to_string(),
            });
            // MEDIUM-5: цель могла быть записана, а состояние
            // обязано нести путь бэкапа - иначе откат потеряет
            // прежний файл; `was_absent` - как было до применения.
            let backup_sha256 = backup.as_ref().and_then(|b| sha256_file(b).ok());
            state_items.insert(
                item.id.clone(),
                StateItem {
                    status: "failed".to_owned(),
                    target: item.target_path.clone(),
                    sha256: item.sha256.clone(),
                    was_absent,
                    backup,
                    backup_sha256,
                },
            );
        }
    }

    let status = if failed.is_empty() {
        "applied"
    } else {
        "partial"
    };
    let state = StateFile {
        kind: "gearport-sandbox-apply-state".to_owned(),
        plan_sha256: plan_sha.clone(),
        status: status.to_owned(),
        sandbox: sandbox.display().to_string(),
        items: state_items,
    };
    let report = ApplyReport {
        kind: "gearport-sandbox-apply-report",
        schema_version: PLAN_SCHEMA_VERSION,
        plan_sha256: plan_sha,
        sandbox: sandbox.display().to_string(),
        forced: options.force,
        ok: failed.is_empty(),
        written,
        skipped,
        failed,
        note: None,
    };
    write_report(&sandbox, &report)?;
    write_state(&sandbox, &state)?;
    // Журнал отката: пути и хэши фактически записанных/совпавших
    // файлов; откат по нему - `rollback_manifest::rollback`.
    let entries: Vec<crate::rollback_manifest::ManifestEntry> = state
        .items
        .iter()
        .map(|(id, item)| crate::rollback_manifest::ManifestEntry {
            id: id.clone(),
            status: item.status.clone(),
            target: item.target.clone(),
            sha256: item.sha256.clone(),
            was_absent: item.was_absent,
            backup: item.backup.clone(),
            backup_sha256: item.backup_sha256.clone(),
        })
        .collect();
    crate::rollback_manifest::write_manifest(
        &sandbox,
        &crate::rollback_manifest::RollbackManifest {
            kind: crate::rollback_manifest::ROLLBACK_MANIFEST_KIND.to_owned(),
            schema_version: PLAN_SCHEMA_VERSION,
            plan_sha256: report.plan_sha256.clone(),
            sandbox: sandbox.display().to_string(),
            created_at: epoch_to_iso8601(now_epoch()),
            status: state.status.clone(),
            entries,
        },
    )?;
    Ok(report)
}

fn write_report(sandbox: &Path, report: &ApplyReport) -> Result<(), SandboxError> {
    let path = report_path(sandbox);
    let text =
        serde_json::to_string_pretty(report).map_err(|e| SandboxError::Serialize(e.to_string()))?;
    write_text_atomically(&path, &format!("{text}\n"))
}

/// Проверяет результат применения в песочнице: файлы на месте,
/// sha256 совпадает с состоянием, содержимое - валидный JSON.
/// Расхождение - [`Mismatch`], код 6 (§7).
pub fn verify_sandbox(dir: &Path) -> Result<VerifyReport, SandboxError> {
    let state = read_state(dir)?;
    let sandbox = PathBuf::from(&state.sandbox);
    let mut mismatches: Vec<Mismatch> = vec![];
    let mut checked = 0usize;
    for (id, item) in &state.items {
        if item.status == "failed" {
            continue;
        }
        checked += 1;
        let target = sandbox.join(&item.target);
        if !target.is_file() {
            mismatches.push(Mismatch {
                item_id: id.clone(),
                problem: "нет файла".to_owned(),
                path: item.target.clone(),
                expected: None,
                actual: None,
            });
            continue;
        }
        let actual = sha256_file(&target)?;
        if actual != item.sha256 {
            mismatches.push(Mismatch {
                item_id: id.clone(),
                problem: "sha256 не совпал".to_owned(),
                path: item.target.clone(),
                expected: Some(item.sha256.clone()),
                actual: Some(actual),
            });
            continue;
        }
        let bytes = fs::read(&target)?;
        if std::str::from_utf8(&bytes)
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(s).ok())
            .is_none()
        {
            mismatches.push(Mismatch {
                item_id: id.clone(),
                problem: "JSON невалиден".to_owned(),
                path: item.target.clone(),
                expected: None,
                actual: None,
            });
        }
    }
    Ok(VerifyReport {
        kind: "gearport-migration-verify-report",
        schema_version: PLAN_SCHEMA_VERSION,
        ok: mismatches.is_empty(),
        checked,
        mismatches,
    })
}

/// Откатывает применение из бэкапов песочницы: байт-в-байт из бэкапа
/// либо удаление цели, которая отсутствовала ( `.absent`-маркер).
/// Sources не трогает; состояние переходит в `rolled_back`.
pub fn rollback_sandbox(dir: &Path) -> Result<RollbackReport, SandboxError> {
    let mut state = read_state(dir)?;
    let sandbox = PathBuf::from(&state.sandbox);
    let mut ok = true;
    let mut restored: Vec<RestoredEntry> = vec![];
    let mut removed: Vec<RemovedEntry> = vec![];
    let keys: Vec<String> = state.items.keys().cloned().collect();
    for id in keys.into_iter().rev() {
        let item = &state.items[&id];
        // MEDIUM-4 (wave46-3): `skipped` - цель уже имела
        // верное содержимое и не менялась; откат по такой
        // записи no-op, а не «нет бэкапа» (код 6).
        if item.status == "failed" || item.status == "skipped" {
            continue;
        }
        let target = sandbox.join(&item.target);
        if item.was_absent == Some(true) {
            if target.is_file() {
                fs::remove_file(&target)?;
            }
            removed.push(RemovedEntry {
                id,
                path: item.target.clone(),
            });
        } else if let Some(backup) = &item.backup {
            if backup.is_file() {
                if let Some(parent) = target.parent() {
                    fs::create_dir_all(parent)?;
                }
                fs::copy(backup, &target)?;
            } else {
                ok = false;
                restored.push(RestoredEntry {
                    id,
                    path: item.target.clone(),
                    sha256: None,
                    matches_backup: false,
                    error: Some("бэкап не найден".to_owned()),
                });
                continue;
            }
            let actual = sha256_file(&target)?;
            let matches = backup_sha(item) == Some(actual.as_str());
            if !matches {
                ok = false;
            }
            restored.push(RestoredEntry {
                id,
                path: item.target.clone(),
                sha256: Some(actual),
                matches_backup: matches,
                error: None,
            });
        } else {
            ok = false;
            restored.push(RestoredEntry {
                id,
                path: item.target.clone(),
                sha256: None,
                matches_backup: false,
                error: Some("нет бэкапа".to_owned()),
            });
        }
    }
    // Сбойный откат не помечается `rolled_back`: откат не завершён, и
    // повторный вызов обязан пробовать снова, а не молчать успехом.
    let status = if ok { "rolled_back" } else { "partial" };
    status.clone_into(&mut state.status);
    write_state(&sandbox, &state)?;
    // Журнал отката синхронизируется, если он есть (песочницы до WP7
    // могут не иметь `manifest.json`).
    crate::rollback_manifest::sync_status(&sandbox, status)?;
    Ok(RollbackReport {
        kind: "gearport-sandbox-rollback-report",
        schema_version: PLAN_SCHEMA_VERSION,
        ok,
        restored,
        removed,
    })
}

fn backup_sha(item: &StateItem) -> Option<&str> {
    item.backup_sha256.as_deref()
}

/// Владелец политики возраста плана (§1.3): `Err(Expired)`, если
/// `built_at` старше `max_age_hours` часов, или если `built_at` в
/// будущем. Переиспользуется живым путём (`crate::live`), чтобы
/// правило «план истёк» имело одну реализацию на оба пути применения.
///
/// w5-2 (wave51): раньше `built_at` в будущем (`age < 0`) молча
/// проходил проверку, и `--max-age` обходился подделанной датой.
/// План из будущего - невалидный по контракту: отказ `Expired`
/// (код 4) или явный `--force`/`--refresh`.
pub(crate) fn check_plan_age(built_at: &str, max_age_hours: f64) -> Result<(), SandboxError> {
    let built = parse_iso8601_epoch(built_at)
        .ok_or_else(|| SandboxError::NotJson("built_at не ISO-8601".to_owned()))?;
    let now = now_epoch();
    let max_age = max_age_hours * 3600.0;
    let age = now - built;
    if age < 0 || f64::from(u32::try_from(age).unwrap_or(u32::MAX)) > max_age {
        return Err(SandboxError::Expired {
            built_at: built_at.to_owned(),
            max_age_hours,
        });
    }
    Ok(())
}

/// Секунды epoch для сравнения возраста плана.
pub(crate) fn now_epoch() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}

/// Разбирает ISO-8601 (`YYYY-MM-DDTHH:MM:SS` + опциональный офсет)
/// в секунды epoch. Двойник `datetime.fromisoformat` из
/// `sandbox_apply.py` в том объёме, что нужен для `built_at`.
fn parse_iso8601_epoch(text: &str) -> Option<i64> {
    let (date, time) = text.split_once(['T', 't'])?;
    let (year, month, day) = parse_ymd(date)?;
    let (time_part, offset) = match time.find(['Z', 'z', '+', '-']) {
        Some(idx) => {
            let (clock_part, suffix) = time.split_at(idx);
            let off = match suffix {
                "" | "Z" | "z" => 0,
                other => parse_offset(other)?,
            };
            (clock_part, off)
        }
        None => (time, 0),
    };
    let (clock, frac) = match time_part.split_once('.') {
        Some((hms, fr)) => (hms, fr),
        None => (time_part, ""),
    };
    if !frac.is_empty() && !frac.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let parts: Vec<&str> = clock.split(':').collect();
    if parts.is_empty() || parts.len() > 3 {
        return None;
    }
    let hour: i64 = parts[0].parse().ok()?;
    let minute: i64 = parts.get(1).and_then(|v| v.parse().ok()).unwrap_or(0);
    let second: i64 = parts.get(2).and_then(|v| v.parse().ok()).unwrap_or(0);
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(year, month, day)?;
    let epoch = days * 86_400 + hour * 3_600 + minute * 60 + second - offset;
    Some(epoch)
}

/// Календарные день/месяц/год из `YYYY-MM-DD`.
///
/// LOW-6 (wave46-3): год ограничен [`YEAR_BOUNDS`] - `days_from_civil`
/// умножает `era * 146_097`, и год вблизи границ `i64` переполнялся
/// (в release - молчаливый обертывание в отрицательный epoch и обход
/// `--max-age`, в debug - паника).
fn parse_ymd(s: &str) -> Option<(i64, u32, u32)> {
    let mut parts = s.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    if !YEAR_BOUNDS.contains(&year) {
        return None;
    }
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || month == 0 || month > 12 || day == 0 || day > 31 {
        return None;
    }
    Some((year, month, day))
}

/// Допустимый диапазон года для `built_at`. С запасом покрывает
/// любые разумные даты и гарантирует, что `days_from_civil` и
/// `epoch = days * 86_400 + ...` не переполняются.
const YEAR_BOUNDS: std::ops::RangeInclusive<i64> = -1_000_000..=1_000_000;

/// Смещение `+HH:MM` / `-HHMM` / `+HH` в секундах.
fn parse_offset(s: &str) -> Option<i64> {
    let (sign, rest) = match s.as_bytes().first() {
        Some(b'+') => (1i64, &s[1..]),
        Some(b'-') => (-1i64, &s[1..]),
        _ => return None,
    };
    let mut parts = rest.split(':');
    let hours: i64 = parts.next()?.parse().ok()?;
    let minutes: i64 = match parts.next() {
        Some(m) if !m.is_empty() => m.parse().ok()?,
        _ => 0,
    };
    if parts.next().is_some() || hours.abs() > 23 || minutes.unsigned_abs() > 59 {
        return None;
    }
    Some(sign * (hours * 3_600 + minutes * 60))
}

/// Дней с 1970-01-01 для гражданской даты (алгоритм Howard Hinnant
/// `days_from_civil`).
fn days_from_civil(y: i64, m: u32, d: u32) -> Option<i64> {
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let yy = i64::from(m <= 2);
    let era = (if y - yy >= 0 { y - yy } else { y - yy - 399 }) / 400;
    let yoe = y - yy - era * 400;
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// Шаблон плана для песочницы (демо-план `sandbox_apply.demo_plan`).
#[must_use]
pub fn demo_plan() -> Value {
    let mk = |id: &str, kind: &str, path: &str| {
        json!({
            "id": id,
            "source_ref": { "kind": "ghub-json-path", "path": "profiles.profiles[0]" },
            "target": { "kind": kind, "path": path },
            "sha256": sha256_bytes(id.as_bytes()),
        })
    };
    json!({
        "schema_version": PLAN_SCHEMA_VERSION,
        "kind": PLAN_KIND,
        "built_at": epoch_to_iso8601(now_epoch()),
        "source": { "id": "ghub", "version": "demo" },
        "items": [
            mk("profile-main", "gearport-profile", "profiles/main/profile.json"),
            mk("dpi-main", "gearport-dpi", "profiles/main/dpi.json"),
            mk("autostart", "gearport-autostart", "settings/autostart.json"),
        ],
        "backup": [],
        "crosschecks": [
            { "name": "no-assignment-duplicates" },
            { "name": "no-unknown-targets" },
        ],
    })
}

/// Форматирует секунды epoch как `YYYY-MM-DDTHH:MM:SSZ`. Владелец
/// формата - [`crate::sandbox`]; живой путь печатает те же метки.
pub(crate) fn epoch_to_iso8601(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let secs = epoch.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        secs / 3_600,
        (secs / 60) % 60,
        secs % 60
    )
}

/// Гражданская дата из дней с 1970-01-01 (обратный `days_from_civil`).
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + i64::from(m <= 2), m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "gearport-wp7-rs-{}-{}-{}",
            tag,
            std::process::id(),
            now_epoch()
        ));
        fs::create_dir_all(&base).expect("создать временный каталог");
        base
    }

    fn demo_paths(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = temp_root(tag);
        (root.join("plan.json"), root.join("sandbox"), root)
    }

    fn write_demo_plan(path: &Path) {
        fs::write(
            path,
            serde_json::to_vec_pretty(&demo_plan()).expect("сериализовать демо-план"),
        )
        .expect("записать демо-план");
    }

    fn fresh_options() -> ApplyOptions {
        ApplyOptions {
            force: false,
            max_age_hours: 24.0,
        }
    }

    fn plan_sha_of(path: &Path) -> String {
        sha256_bytes(&fs::read(path).expect("прочитать план"))
    }

    #[test]
    fn validate_accepts_demo_plan() {
        assert!(validate_plan(&demo_plan()).is_empty());
    }

    #[test]
    fn validate_rejects_unknown_field() {
        let mut plan = demo_plan();
        plan["status"] = json!("applied");
        assert!(!validate_plan(&plan).is_empty());
    }

    #[test]
    fn validate_rejects_wrong_kind() {
        let mut plan = demo_plan();
        plan["kind"] = json!("not-a-plan");
        assert!(!validate_plan(&plan).is_empty());
    }

    #[test]
    fn validate_rejects_bad_source() {
        let mut plan = demo_plan();
        plan["source"] = json!({ "id": "whatever" });
        assert!(!validate_plan(&plan).is_empty());
    }

    #[test]
    fn validate_rejects_bad_sha() {
        let mut plan = demo_plan();
        plan["items"][0]["sha256"] = json!("XYZ");
        assert!(!validate_plan(&plan).is_empty());
    }

    #[test]
    fn validate_rejects_duplicate_item_id() {
        let mut plan = demo_plan();
        let first = plan["items"][0].clone();
        plan["items"].as_array_mut().unwrap().push(first);
        assert!(!validate_plan(&plan).is_empty());
    }

    #[test]
    fn resolve_rejects_absolute_and_tilde() {
        let sandbox = Path::new("C:/sand");
        assert!(matches!(
            resolve_target(sandbox, "C:/evil/x.json"),
            Err(SandboxError::BadTarget(_))
        ));
        assert!(matches!(
            resolve_target(sandbox, "~/evil.json"),
            Err(SandboxError::BadTarget(_))
        ));
        assert!(matches!(
            resolve_target(sandbox, ""),
            Err(SandboxError::BadTarget(_))
        ));
    }

    #[test]
    fn resolve_rejects_dotdot_escape() {
        let sandbox = temp_root("resolve");
        assert!(matches!(
            resolve_target(&sandbox, "../outside.json"),
            Err(SandboxError::OutsideSandbox(_))
        ));
    }

    #[test]
    fn resolve_allows_inner_dotdot() {
        let sandbox = temp_root("resolve2");
        let target = resolve_target(&sandbox, "a/../b.json").expect("внутренний .. допустим");
        assert_eq!(target, sandbox.join("b.json"));
    }

    /// Находка 1: песочница, являющаяся родителем конфиг-каталога
    /// (`--sandbox %USERPROFILE%\.config`), тоже отклоняется.
    #[test]
    fn ensure_sandbox_rejects_parent_of_config() {
        let root = temp_root("parent-overlap");
        let cfg = root.join("real-config");
        fs::create_dir_all(&cfg).expect("каталог");
        assert!(matches!(
            ensure_sandbox(&root, Some(std::slice::from_ref(&cfg))),
            Err(SandboxError::Overlap { .. })
        ));
    }

    /// Находка 1: `..`-форма пути песочницы не обходит сравнение -
    /// канонизация схлопывает её в пересечение.
    #[test]
    fn ensure_sandbox_canonicalizes_dotdot_paths() {
        let root = temp_root("canon-overlap");
        let cfg = root.join("real-config");
        fs::create_dir_all(&cfg).expect("каталог");
        let sneaky = cfg.join("..").join("real-config");
        assert!(matches!(
            ensure_sandbox(&sneaky, Some(std::slice::from_ref(&cfg))),
            Err(SandboxError::Overlap { .. })
        ));
    }

    /// Находка 2: заранее подложенный симлинк внутри песочницы,
    /// уводящий наружу, отклоняется до записи.
    #[cfg(windows)]
    #[test]
    fn resolve_target_rejects_symlink_escape() {
        use std::os::windows::fs;
        let sandbox = temp_root("symlink");
        let outside = temp_root("symlink-outside");
        let link = sandbox.join("link");
        match fs::symlink_dir(&outside, &link) {
            Ok(()) => {}
            Err(e) => {
                // Без прав на симлинки тест не показателен.
                eprintln!("пропуск: симлинк недоступен: {e}");
                return;
            }
        }
        assert!(matches!(
            resolve_target(&sandbox, "link/file.json"),
            Err(SandboxError::OutsideSandbox(_))
        ));
    }

    #[test]
    fn ensure_sandbox_rejects_overlap_with_real_config() {
        let root = temp_root("overlap");
        let fake_cfg = root.join("real-config");
        fs::create_dir_all(&fake_cfg).expect("каталог");
        let sub = fake_cfg.join("sub");
        assert!(matches!(
            ensure_sandbox(&sub, Some(std::slice::from_ref(&fake_cfg))),
            Err(SandboxError::Overlap { .. })
        ));
        assert!(matches!(
            ensure_sandbox(&fake_cfg, Some(std::slice::from_ref(&fake_cfg))),
            Err(SandboxError::Overlap { .. })
        ));
    }

    /// F-1: `--out`-путь с `..`-ходом и через несуществующий
    /// каталог не обходит проверку - канонизация схлопывает его в
    /// пересечение с реальным конфиг-каталогом.
    #[test]
    fn path_check_catches_dotdot_and_missing_ancestor() {
        let root = temp_root("path-check");
        let fake_cfg = root.join("real-config");
        fs::create_dir_all(&fake_cfg).expect("каталог");
        // `..`-ход: схлопывается в тот же каталог.
        let sneaky = fake_cfg.join("..").join("real-config").join("evil.toml");
        assert_eq!(
            path_escapes_real_config_dirs(&sneaky, Some(std::slice::from_ref(&fake_cfg))),
            Some(fake_cfg.clone()),
            "..-ход не обходит проверку"
        );
        // Ход через НЕсуществующий каталог: канонизация самого
        // глубокого существующего предка + дописанный хвост - тоже
        // пересечение.
        let ghost = root.join("ghost").join("sub").join("evil.toml");
        assert_eq!(
            path_escapes_real_config_dirs(&ghost, Some(std::slice::from_ref(&fake_cfg))),
            None,
            "путь вне конфиг-каталога - не отклоняется"
        );
        // Явно внутри (вложенный каталог) - отклоняется.
        let inside = fake_cfg.join("sub").join("evil.toml");
        assert_eq!(
            path_escapes_real_config_dirs(&inside, Some(std::slice::from_ref(&fake_cfg))),
            Some(fake_cfg.clone()),
            "вложенный путь отклоняется"
        );
    }

    /// F-1: регистронезависимая ФС Windows - путь в другом регистре
    /// не обходит проверку. На Windows сравнение нормализует
    /// регистр, поэтому заведомо иной регистр пути к существующему
    /// каталогу тоже отклоняется.
    #[test]
    fn path_check_is_case_insensitive_on_windows() {
        if !cfg!(windows) {
            // На POSIX-ФС регистр значим - проверка честная, тест
            // неприменим.
            return;
        }
        let root = temp_root("path-case");
        let fake_cfg = root.join("Real-Config");
        fs::create_dir_all(&fake_cfg).expect("каталог");
        // Тот же путь в ином регистре: Windows канонизирует его в
        // тот же каталог -> пересечение.
        let other_case = PathBuf::from(fake_cfg.to_string_lossy().to_uppercase());
        assert_eq!(
            path_escapes_real_config_dirs(&other_case, Some(std::slice::from_ref(&fake_cfg))),
            Some(fake_cfg.clone()),
            "регистр не обходит проверку"
        );
    }

    /// F-1: симлинк-обход - путь через симлинк (или джамкшен) в
    /// реальный конфиг-каталог отклоняется до записи.
    #[cfg(windows)]
    #[test]
    fn path_check_catches_symlink_escape() {
        use std::os::windows::fs;
        let root = temp_root("path-symlink");
        let outside = temp_root("path-symlink-outside");
        let fake_cfg = outside.join("real-config");
        std::fs::create_dir_all(&fake_cfg).expect("каталог");
        let link = root.join("link");
        match fs::symlink_dir(&fake_cfg, &link) {
            Ok(()) => {}
            Err(e) => {
                // Без прав на симлинки тест не показателен.
                eprintln!("пропуск: симлинк недоступен: {e}");
                return;
            }
        }
        // Путь через симлинк в реальный конфиг-каталог.
        let through_link = link.join("evil.toml");
        assert_eq!(
            path_escapes_real_config_dirs(&through_link, Some(std::slice::from_ref(&fake_cfg))),
            Some(fake_cfg.clone()),
            "симлинк не обходит проверку"
        );
    }

    #[test]
    fn apply_writes_targets_and_state() {
        let (plan_file, sandbox, _root) = demo_paths("apply");
        write_demo_plan(&plan_file);
        let report = apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("apply");
        assert!(report.ok);
        assert_eq!(report.written.len(), 3);
        assert_eq!(report.exit_code(), 0);
        assert_eq!(plan_sha_of(&plan_file), report.plan_sha256);
        for entry in &report.written {
            assert!(sandbox.join(&entry.path).is_file(), "файл {}", entry.path);
        }
        let state: StateFile =
            serde_json::from_slice(&fs::read(state_path(&sandbox)).expect("прочитать состояние"))
                .expect("десериализовать состояние");
        assert_eq!(state.status, "applied");
        assert!(report_path(&sandbox).is_file());
    }

    #[test]
    fn second_apply_is_idempotent() {
        let (plan_file, sandbox, _root) = demo_paths("idempotent");
        write_demo_plan(&plan_file);
        apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("первый apply");
        let read_targets = |sandbox: &Path| -> Vec<Vec<u8>> {
            [
                "profiles/main/profile.json",
                "profiles/main/dpi.json",
                "settings/autostart.json",
            ]
            .iter()
            .map(|p| fs::read(sandbox.join(p)).expect("целевой файл"))
            .collect()
        };
        let before = read_targets(&sandbox);
        let report =
            apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("повторный apply");
        assert!(report.ok);
        assert!(report.written.is_empty());
        assert_eq!(report.skipped.len(), 3);
        assert_eq!(report.exit_code(), 0);
        let after = read_targets(&sandbox);
        assert_eq!(before, after, "файлы не должны меняться");
    }

    #[test]
    fn verify_ok_then_tamper_detected() {
        let (plan_file, sandbox, _root) = demo_paths("verify");
        write_demo_plan(&plan_file);
        apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("apply");
        let report = verify_sandbox(&sandbox).expect("verify");
        assert!(report.ok);
        assert_eq!(report.checked, 3);
        assert_eq!(report.exit_code(), 0);
        fs::write(sandbox.join("profiles/main/profile.json"), "garbage").expect("испортить файл");
        let report = verify_sandbox(&sandbox).expect("verify после порчи");
        assert!(!report.ok);
        assert_eq!(report.exit_code(), 6);
        assert_eq!(report.mismatches.len(), 1);
        assert_eq!(report.mismatches[0].item_id, "profile-main");
    }

    #[test]
    fn expired_plan_rejected_without_force() {
        let (plan_file, sandbox, _root) = demo_paths("expired");
        let mut plan = demo_plan();
        plan["built_at"] = json!("2020-01-01T00:00:00Z");
        fs::write(
            &plan_file,
            serde_json::to_vec_pretty(&plan).expect("сериализовать"),
        )
        .expect("записать план");
        let err = apply_sandbox(&plan_file, &sandbox, &fresh_options())
            .expect_err("просроченный план должен падать");
        assert!(matches!(err, SandboxError::Expired { .. }));
        assert_eq!(err.exit_code(), 4);
        let forced = ApplyOptions {
            force: true,
            ..Default::default()
        };
        let report = apply_sandbox(&plan_file, &sandbox, &forced).expect("force");
        assert!(report.ok);
        assert!(report.forced);
    }

    /// w5-2 (wave51): `built_at` в будущем обХОдит проверку возраста:
    /// `age <= 0` молча пропускается, и `--max-age` обходится датой 2030.
    #[test]
    fn future_plan_rejected_without_force() {
        // Прямой вызов владельца правила: план из будущего - отказ.
        let err = check_plan_age("2030-01-01T00:00:00Z", 24.0)
            .expect_err("план с будущим `built_at` обязан отвергаться");
        assert!(matches!(err, SandboxError::Expired { .. }));
        // И через полный `apply` без `--force`: код 4 (§7).
        let (plan_file, sandbox, _root) = demo_paths("future");
        let mut plan = demo_plan();
        plan["built_at"] = json!("2030-01-01T00:00:00Z");
        fs::write(
            &plan_file,
            serde_json::to_vec_pretty(&plan).expect("сериализовать"),
        )
        .expect("записать план");
        let err = apply_sandbox(&plan_file, &sandbox, &fresh_options())
            .expect_err("план с будущим `built_at` обязан падать без `--force`");
        assert!(matches!(err, SandboxError::Expired { .. }));
        assert_eq!(err.exit_code(), 4);
    }

    /// w5-3 (wave51): `unique_backup_path` - `exists()` + `fs::copy`:
    /// два процесса в один каталог затирают первый бэкап. Имя обязано
    /// резервироваться атомарно (`create_new`), а не проверяться по
    /// факту существования.
    #[test]
    fn unique_backup_path_reserves_name_atomically() {
        let bdir = temp_root("backup-race");
        // Занятое имя: дескриптор открыт "другим процессом" и не закрыт.
        let holder = fs::File::create(bdir.join("demo.bak")).expect("занять имя");
        let p = unique_backup_path(&bdir, "demo", "bak").expect("резервация");
        assert_ne!(p, bdir.join("demo.bak"), "занятое имя обязано уступать");
        assert!(
            p.is_file(),
            "новый путь обязан быть создан (резервация), а не просто свободен по имени"
        );
        // Повторный резерв - следующий суффикс, прежние файлы целы.
        let p2 = unique_backup_path(&bdir, "demo", "bak").expect("повторная резервация");
        assert_ne!(p2, p);
        assert!(p.is_file() && p2.is_file());
        drop(holder);
    }

    #[test]
    fn duplicate_target_paths_rejected() {
        let (plan_file, sandbox, _root) = demo_paths("dup");
        let mut plan = demo_plan();
        plan["items"].as_array_mut().unwrap().push(json!({
            "id": "dup",
            "source_ref": { "kind": "ghub-json-path", "path": "profiles.profiles[0]" },
            "target": { "kind": "gearport-profile", "path": "profiles/main/profile.json" },
            "sha256": sha256_bytes(b"dup"),
        }));
        fs::write(
            &plan_file,
            serde_json::to_vec_pretty(&plan).expect("сериализовать"),
        )
        .expect("записать план");
        let err = apply_sandbox(&plan_file, &sandbox, &fresh_options())
            .expect_err("дубли цели должны падать");
        assert!(matches!(err, SandboxError::DuplicateTarget { .. }));
        assert_eq!(err.exit_code(), 2);
    }

    #[test]
    fn rollback_restores_bytes_and_removes_created() {
        let (plan_file, sandbox, _root) = demo_paths("rollback");
        fs::create_dir_all(sandbox.join("profiles/main")).expect("каталог");
        let original = b"{\"old\": true}\n".to_vec();
        fs::write(sandbox.join("profiles/main/profile.json"), &original).expect("старый файл");
        write_demo_plan(&plan_file);
        apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("apply");
        assert_ne!(
            fs::read(sandbox.join("profiles/main/profile.json")).unwrap(),
            original
        );
        let report = rollback_sandbox(&sandbox).expect("rollback");
        assert!(report.ok);
        assert_eq!(report.exit_code(), 0);
        assert_eq!(
            fs::read(sandbox.join("profiles/main/profile.json")).unwrap(),
            original,
            "восстановление байт-в-байт"
        );
        assert!(!sandbox.join("profiles/main/dpi.json").exists());
        assert!(!sandbox.join("settings/autostart.json").exists());
        let state: StateFile =
            serde_json::from_slice(&fs::read(state_path(&sandbox)).expect("прочитать"))
                .expect("десериализовать");
        assert_eq!(state.status, "rolled_back");
    }

    #[test]
    fn failed_rollback_keeps_partial_status() {
        let (plan_file, sandbox, _root) = demo_paths("rollback-failed");
        fs::create_dir_all(sandbox.join("profiles/main")).expect("каталог");
        fs::write(
            sandbox.join("profiles/main/profile.json"),
            "{\"old\": true}\n",
        )
        .expect("старый файл");
        write_demo_plan(&plan_file);
        apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("apply");
        // Ломаем бэкапы: откат не сможет восстановить существовавшую цель.
        fs::remove_dir_all(sandbox.join(SANDBOX_SUBDIR).join(BACKUPS_SUBDIR))
            .expect("удалить бэкапы");
        let report = rollback_sandbox(&sandbox).expect("rollback");
        assert!(!report.ok, "откат без бэкапа обязан быть сбойным");
        assert_eq!(report.exit_code(), 6);
        let state: StateFile =
            serde_json::from_slice(&fs::read(state_path(&sandbox)).expect("прочитать"))
                .expect("десериализовать");
        assert_eq!(
            state.status, "partial",
            "сбойный откат не имеет права стать rolled_back"
        );
        let manifest = crate::rollback_manifest::read_manifest(&sandbox).expect("журнал");
        assert_eq!(manifest.status, crate::rollback_manifest::STATUS_PARTIAL);
    }

    #[test]
    fn rollback_without_apply_fails() {
        let (_plan_file, sandbox, _root) = demo_paths("rollback-noapply");
        fs::create_dir_all(&sandbox).expect("каталог");
        let err = rollback_sandbox(&sandbox).expect_err("без apply откат невозможен");
        assert!(matches!(err, SandboxError::MissingState(_)));
    }

    #[test]
    fn backup_markers_created_for_absent_targets() {
        let (plan_file, sandbox, _root) = demo_paths("markers");
        write_demo_plan(&plan_file);
        apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("apply");
        let plan_sha = plan_sha_of(&plan_file);
        let bdir = sandbox
            .join(SANDBOX_SUBDIR)
            .join(BACKUPS_SUBDIR)
            .join(plan_sha);
        let markers = fs::read_dir(&bdir)
            .expect("каталог бэкапов")
            .filter_map(Result::ok)
            .filter(|e| e.path().extension().is_some_and(|x| x == "absent"))
            .count();
        assert_eq!(markers, 3);
    }

    #[test]
    fn iso8601_roundtrip_and_offsets() {
        assert_eq!(
            parse_iso8601_epoch("2026-12-28T00:00:00Z").unwrap(),
            1_798_416_000
        );
        assert_eq!(
            parse_iso8601_epoch("2026-12-28T03:00:00+03:00").unwrap(),
            1_798_416_000
        );
        assert_eq!(
            parse_iso8601_epoch("2026-12-28T00:00:00.500Z").unwrap(),
            1_798_416_000
        );
        assert!(parse_iso8601_epoch("2026-13-28T00:00:00Z").is_none());
        assert!(parse_iso8601_epoch("2026-12-28T25:00:00Z").is_none());
        assert_eq!(epoch_to_iso8601(1_798_416_000), "2026-12-28T00:00:00Z");
    }

    #[test]
    fn default_sandbox_dir_matches_contract_name() {
        assert_eq!(
            default_sandbox_dir().file_name().and_then(|s| s.to_str()),
            Some(DEFAULT_SANDBOX_NAME)
        );
    }

    /// HIGH-1 (wave46-3): опасный `id` отклоняется до записи -
    /// ни песочница, ни файлы не создаются (§7, код 2).
    #[test]
    fn apply_rejects_unsafe_item_ids() {
        // Первый элемент - исходная атака из отчёта: `..\..\..\evil`
        // записал бы файл на два уровня выше целевой директории.
        let unsafe_ids = ["..\\..\\..\\evil", "..", "a/b", "a\\b", "/abs/path", "nul\0id", "a b"];
        for (n, bad) in unsafe_ids.iter().enumerate() {
            let (plan_file, sandbox, _root) = demo_paths(&format!("unsafe-id-{n}"));
            let mut plan = demo_plan();
            plan["items"][0]["id"] = json!(bad);
            fs::write(
                &plan_file,
                serde_json::to_vec_pretty(&plan).expect("сериализовать план"),
            )
            .expect("записать план");
            let err = apply_sandbox(&plan_file, &sandbox, &fresh_options())
                .expect_err("опасный id обязан отклоняться");
            assert!(
                matches!(err, SandboxError::BadItemId(_)),
                "{bad:?}: {err:?}"
            );
            assert_eq!(err.exit_code(), 2);
            // Отказ без побочных эффектов: каталог песочницы не создан.
            assert!(!sandbox.exists(), "{bad:?}: каталог не создаётся");
        }
    }

    /// HIGH-1 (wave46-3, wave49): зарезервированные имена Windows
    /// (`NUL`, `com1`, `LPT9`, - в любом регистре, с основной точкой)
    /// отклоняются: файл с таким именем ОС не создаст.
    #[test]
    fn apply_rejects_windows_reserved_item_ids() {
        for (n, bad) in ["NUL", "nul.txt", "con", "COM1", "LPT9"].iter().enumerate() {
            let (plan_file, sandbox, _root) = demo_paths(&format!("reserved-id-{n}"));
            let mut plan = demo_plan();
            plan["items"][0]["id"] = json!(bad);
            fs::write(
                &plan_file,
                serde_json::to_vec_pretty(&plan).expect("сериализовать план"),
            )
            .expect("записать план");
            let err = apply_sandbox(&plan_file, &sandbox, &fresh_options())
                .expect_err("зарезервированный id обязан отклоняться");
            assert!(matches!(err, SandboxError::BadItemId(_)), "{bad:?}");
            assert_eq!(err.exit_code(), 2);
            assert!(!sandbox.exists(), "{bad:?}: каталог не создаётся");
        }
    }

    /// Слишком длинный `id` отклоняется: `.tmp`-имя обязана оставаться
    /// в пределах имени файла целевой директории.
    #[test]
    fn apply_rejects_overlong_item_id() {
        let (plan_file, sandbox, _root) = demo_paths("overlong-id");
        let mut plan = demo_plan();
        plan["items"][0]["id"] = json!("a".repeat(MAX_ITEM_ID_LEN + 1));
        fs::write(
            &plan_file,
            serde_json::to_vec_pretty(&plan).expect("сериализовать план"),
        )
        .expect("записать план");
        let err = apply_sandbox(&plan_file, &sandbox, &fresh_options())
            .expect_err("длинный id обязан отклоняться");
        assert!(matches!(err, SandboxError::BadItemId(_)), "{err:?}");
        assert_eq!(err.exit_code(), 2);
        assert!(!sandbox.exists(), "каталог не создаётся");
    }

    /// Пустой `id` отклоняется валидатором формы (§3) - тоже код 2.
    #[test]
    fn apply_rejects_empty_item_id() {
        let (plan_file, sandbox, _root) = demo_paths("empty-id");
        let mut plan = demo_plan();
        plan["items"][0]["id"] = json!("");
        fs::write(
            &plan_file,
            serde_json::to_vec_pretty(&plan).expect("сериализовать план"),
        )
        .expect("записать план");
        let err = apply_sandbox(&plan_file, &sandbox, &fresh_options())
            .expect_err("пустой id обязан отклоняться");
        assert_eq!(err.exit_code(), 2);
        assert!(!sandbox.exists(), "каталог не создаётся");
    }

    /// Стрингенция `id`: только `[A-Za-z0-9._-]`, без `..`,
    /// разделителей, NUL и пробелов; зарезервированные имена
    /// Windows (основа до точки) и длина > [`MAX_ITEM_ID_LEN`]
    /// отклоняются.
    #[test]
    fn item_id_charset_is_strict() {
        assert!(is_valid_item_id("profile-main"));
        assert!(is_valid_item_id("a.b_c-1"));
        assert!(is_valid_item_id("a_b"));
        assert!(is_valid_item_id(&"a".repeat(MAX_ITEM_ID_LEN)));
        assert!(!is_valid_item_id(""));
        assert!(!is_valid_item_id(".."));
        assert!(!is_valid_item_id("a..b"));
        assert!(!is_valid_item_id("a/b"));
        assert!(!is_valid_item_id("a\\b"));
        assert!(!is_valid_item_id("nul\0id"));
        assert!(!is_valid_item_id("a b"));
        assert!(!is_valid_item_id("{guid}"));
        assert!(!is_valid_item_id(&"a".repeat(MAX_ITEM_ID_LEN + 1)));
        assert!(!is_valid_item_id("nul"));
        assert!(!is_valid_item_id("NUL.txt"));
        assert!(!is_valid_item_id("con"));
        assert!(!is_valid_item_id("COM1"));
        assert!(!is_valid_item_id("lpt9"));
        // Не зарезервировано: основа отличается от имени устройства.
        assert!(is_valid_item_id("nulled"));
        assert!(is_valid_item_id("com10"));
        assert!(is_valid_item_id("auxiliary"));
    }

    /// MEDIUM-3 (wave46-3): повторный бэкап того же индекса не
    /// затирает прежний - имена свободные (счётчик-суффикс), и
    /// каждый бэкап хранит своё содержимое.
    #[test]
    fn backup_existing_reapplies_get_distinct_paths() {
        let root = temp_root("med3-backup");
        let bdir = root.join("backups");
        let target = root.join("target.json");
        fs::write(&target, b"v1").expect("цель 1");
        let (first, absent_first) = backup_existing(&target, &bdir, 1).expect("бэкап 1");
        assert!(!absent_first);
        fs::write(&target, b"v2").expect("цель 2");
        let (second, _) = backup_existing(&target, &bdir, 1).expect("бэкап 2");
        assert_ne!(first, second, "имена бэкапов обязаны различаться");
        assert_eq!(fs::read(first.expect("путь 1")).unwrap(), b"v1");
        assert_eq!(fs::read(second.expect("путь 2")).unwrap(), b"v2");
    }

    /// MEDIUM-4 (wave46-3): `skipped`-запись не ломает откат
    /// песочницы - откат по ней no-op, а не «нет бэкапа»
    /// (код 6), остальные пункты восстанавливаются штатно.
    #[test]
    fn rollback_skips_items_without_touching_them() {
        let (plan_file, sandbox, _root) = demo_paths("med4-sandbox");
        fs::create_dir_all(sandbox.join("profiles/main")).expect("каталог");
        fs::write(sandbox.join("profiles/main/profile.json"), "{\"old\": true}\n")
            .expect("старый файл");
        write_demo_plan(&plan_file);
        apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("apply");
        // Инсценируем `skipped` в состоянии без бэкапа: так
        // выглядит цель, чьё содержимое уже совпало.
        let mut state = read_state(&sandbox).expect("состояние");
        let item = state
            .items
            .get_mut("profile-main")
            .expect("запись состояния");
        item.status = "skipped".to_owned();
        item.backup = None;
        item.backup_sha256 = None;
        write_state(&sandbox, &state).expect("переписать состояние");
        // Бэкапы удалены: если откат полезет по `skipped`,
        // он обязан ПРОПУСТИТЬ запись, а не упасть в
        // «нет бэкапа» (код 6).
        fs::remove_dir_all(sandbox.join(".gearport/backups")).expect("бэкапы");
        let report = rollback_sandbox(&sandbox).expect("rollback");
        assert!(report.ok, "откат не ломается на skipped: {report:?}");
        assert_eq!(report.exit_code(), 0);
        assert!(
            !report
                .restored
                .iter()
                .any(|r| r.id == "profile-main"),
            "skipped не восстановлен: {:?}",
            report.restored
        );
        // Остальные пункты удалены (цели отсутствовали).
        assert!(!sandbox.join("profiles/main/dpi.json").exists());
        assert!(!sandbox.join("settings/autostart.json").exists());
    }

    /// MEDIUM-5 (wave46-3): если запись цели упала после
    /// бэкапа, состояние и журнал обязаны нести путь бэкапа -
    /// иначе откат потеряет прежний файл.
    #[cfg(windows)]
    #[test]
    fn failed_write_keeps_backup_path_in_state() {
        let (plan_file, sandbox, _root) = demo_paths("med5-failed");
        fs::create_dir_all(sandbox.join("profiles/main")).expect("каталог");
        let target = sandbox.join("profiles/main/profile.json");
        fs::write(&target, b"old").expect("старый файл");
        // Read-only: `backup_existing` проходит (копия на
        // чтение), а `fs::write` цели падает - после бэкапа.
        let mut perms = fs::metadata(&target).expect("метаданные").permissions();
        perms.set_readonly(true);
        fs::set_permissions(&target, perms).expect("readonly");
        write_demo_plan(&plan_file);
        let report = apply_sandbox(&plan_file, &sandbox, &fresh_options()).expect("apply");
        assert!(!report.ok, "запись в readonly-файл обязана упасть");
        let state = read_state(&sandbox).expect("состояние");
        let item = &state.items["profile-main"];
        assert_eq!(item.status, "failed");
        let backup = item
            .backup
            .as_ref()
            .expect("путь бэкапа не потерялся");
        assert_eq!(fs::read(backup).expect("бэкап"), b"old");
        assert!(item.backup_sha256.is_some());
        let manifest = crate::rollback_manifest::read_manifest(&sandbox).expect("журнал");
        let entry = manifest
            .entries
            .iter()
            .find(|e| e.id == "profile-main")
            .expect("запись журнала");
        assert_eq!(entry.backup.as_ref(), Some(backup));
    }

    /// MEDIUM-6 (wave46-3): абсурдный год отклоняется, а не
    /// переполняет `days_from_civil` (паника в debug, обход
    /// `--max-age` в release).
    #[test]
    fn absurd_year_is_rejected_not_overflowing() {
        assert!(
            parse_iso8601_epoch("9223372036854775807-01-01T00:00:00Z").is_none(),
            "год i64::MAX обязан отклоняться, а не паниковать"
        );
        assert!(parse_iso8601_epoch("1000001-01-01T00:00:00Z").is_none());
        assert!(parse_iso8601_epoch("999999-01-01T00:00:00Z").is_some());
        let err = check_plan_age("9223372036854775807-01-01T00:00:00Z", 24.0)
            .expect_err("абсурдный год - отказ");
        assert!(matches!(err, SandboxError::NotJson(_)));
    }

    /// LOW-7 (wave46-3): `write_state`/`write_report`
    /// атомарны - `.tmp`-сосед, затем `rename`; при сбое
    /// `.tmp` убирается, прежний файл не трогается.
    #[test]
    fn state_and_report_writes_are_atomic() {
        let sandbox = temp_root("low7-atomic");
        fs::create_dir_all(sandbox.join(SANDBOX_SUBDIR)).expect("каталог");
        // Каталог вместо файла: `rename` обязан упасть.
        let state_file = sandbox.join(SANDBOX_SUBDIR).join(STATE_FILE);
        fs::create_dir(&state_file).expect("каталог на месте файла");
        let state = StateFile {
            kind: "gearport-sandbox-apply-state".to_owned(),
            plan_sha256: "0".repeat(64),
            status: "applied".to_owned(),
            sandbox: sandbox.display().to_string(),
            items: BTreeMap::new(),
        };
        let err = write_state(&sandbox, &state).expect_err("rename в каталог падает");
        assert!(matches!(err, SandboxError::Io(_)));
        // `.tmp` не остался, каталог-препятствие не тронут.
        assert!(!sandbox
            .join(SANDBOX_SUBDIR)
            .join(format!(".{STATE_FILE}.tmp"))
            .exists());
        assert!(state_file.is_dir());
        // Убираем препятствие: штатная запись проходит и не
        // оставляет `.tmp`.
        fs::remove_dir(&state_file).expect("убрать каталог");
        write_state(&sandbox, &state).expect("штатная запись");
        assert!(state_file.is_file());
        assert!(!sandbox
            .join(SANDBOX_SUBDIR)
            .join(format!(".{STATE_FILE}.tmp"))
            .exists());
        // Отчёт - тем же путём.
        let report = ApplyReport {
            kind: "gearport-sandbox-apply-report",
            schema_version: PLAN_SCHEMA_VERSION,
            plan_sha256: "0".repeat(64),
            sandbox: sandbox.display().to_string(),
            forced: false,
            ok: true,
            written: vec![],
            skipped: vec![],
            failed: vec![],
            note: None,
        };
        write_report(&sandbox, &report).expect("отчёт");
        assert!(sandbox.join(SANDBOX_SUBDIR).join(REPORT_FILE).is_file());
        assert!(!sandbox
            .join(SANDBOX_SUBDIR)
            .join(format!(".{REPORT_FILE}.tmp"))
            .exists());
    }
}
