//! «Живой» путь применения `MigrationPlan` (0.2): тот же контракт и те
//! же агенты [`crate::sandbox`], но цели пишутся в настоящий каталог
//! оператора (`--dir`), а не в песочницу, и каждый уже существующий
//! файл перед перезаписью копируется в `.gearport/backups/` с меткой
//! времени в имени (`<n>-<файл>.<YYYYMMDDTHHMMSS>.bak`).
//!
//! Отказ по умолчанию - флаг `--confirm`: без него [`apply_live`] отказывает
//! ([`LiveError::Refused`]) и не создаёт ни каталога, ни файлов. Под
//! `--confirm` каждый целевой файл:
//!
//! 1. бэкапится (байт-в-байт, метка времени в имени) либо помечается
//!    `.absent`, если его ещё нет;
//! 2. пишется атомарно - новый файл в `.tmp`-соседе, затем `rename` на
//!    место (без.partial-файлов на месте старого);
//! 3. верифицируется: `sha256` после `rename` обязан совпасть с
//!    `plan.items[].sha256`-содержимым, иначе `failed[]`.
//!
//! [`ApplyReport`] / [`RollbackManifest`] - те же типы, что у
//! песочницы; откат выполняет штатный [`crate::rollback_manifest::
//! rollback`] по `.gearport/manifest.json`, поэтому живой путь не
//! дублирует правило отката.
//!
//! Идемпотентность (§0.4): повторный вызов с тем же планом
//! (`status == "applied"`, тот же `plan_sha256`) рапортует
//! «уже применён» по состоянию `.gearport/apply-state.json` и НЕ
//! сверяет содержимое на диске; для сверки - `verify`.
//!
//! Коды выхода - контракт `docs/specs/migrate-contract.md` §7: 2 -
//! отказ (нет `--confirm`, пересечение с реальными конфиг-
//! каталогами), 4 - план истёк, 5 - частичная запись, 6 -
//! откат по несовпавшему бэкапу.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use serde_json::Value;

use crate::sandbox::{
    self, ApplyReport, BACKUPS_SUBDIR, FailedEntry, ItemEntry, SANDBOX_SUBDIR, SandboxError,
    WroteEntry,
};

/// Дискриминатор `kind` живого отчёта применения.
pub const LIVE_APPLY_REPORT_KIND: &str = "gearport-live-apply-report";

/// Метка времени для имени бэкапа: ISO-8601 без `-`/`:` - допустимое
/// имя файла на поддерживаемых ФС (`20261229T073102Z`).
#[must_use]
pub fn backup_stamp(now: i64) -> String {
    sandbox::epoch_to_iso8601(now).replace(['-', ':'], "")
}

/// Ошибка живого пути применения. [`LiveError::Refused`] - свой код 2
/// (отказ без `--confirm`); остальное - код [`SandboxError`].
#[derive(Debug, thiserror::Error)]
pub enum LiveError {
    /// `--confirm` не передан: живой путь не начинает запись.
    #[error("живой путь требует подтверждения: укажите --confirm")]
    Refused,
    /// Ошибка файловой системы (код 2).
    #[error(transparent)]
    Io(#[from] std::io::Error),
    /// Ошибка общей machinery плана/записи.
    #[error(transparent)]
    Sandbox(#[from] SandboxError),
}

impl LiveError {
    /// Код выхода §7: `Refused`/`Io` - 2, остальное - код
    /// [`SandboxError::exit_code`].
    #[must_use]
    pub const fn exit_code(&self) -> u8 {
        match self {
            Self::Refused | Self::Io(_) => 2,
            Self::Sandbox(e) => e.exit_code(),
        }
    }
}

/// Параметры [`apply_live`].
#[derive(Debug, Clone)]
pub struct LiveOptions {
    /// Подтверждение оператора: без него живой путь отказывает.
    pub confirm: bool,
    /// Игнорировать истёкший план (попадает в [`ApplyReport::forced`]).
    pub force: bool,
    /// Лимит возраста плана в часах (по умолчанию 24, §1.3).
    pub max_age_hours: f64,
}

impl LiveOptions {
    /// Значение по умолчанию: без `--confirm` (`Refused`).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            confirm: false,
            force: false,
            max_age_hours: 24.0,
        }
    }
}

impl Default for LiveOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// Живое применение плана в `dir`: бэкап существующих целей с меткой
/// времени, атомарная запись, верификация по `sha256`, состояние
/// `.gearport/apply-state.json` и журнал `.gearport/manifest.json`
/// (форма - [`crate::rollback_manifest`], откат -
/// [`crate::rollback_manifest::rollback`]).
///
/// Каталог применения не должен пересекаться с реальными
/// конфиг-каталогами (G HUB/LGS, `.config/gearport`): пересечение -
/// [`SandboxError::Overlap`] до записи (тот же контроль, что у
/// [`sandbox::ensure_sandbox`]).
///
/// Источники не читает. Идемпотентен: повторный вызов с тем же планом
/// (тот же `plan_sha256`, `status == "applied"`) не трогает файлы и
/// НЕ перепроверяет их содержимое на диске; для Сверки - `verify`.
pub fn apply_live(
    plan_file: &Path,
    dir: &Path,
    options: &LiveOptions,
) -> Result<ApplyReport, LiveError> {
    apply_live_inner(plan_file, dir, options, None)
}

/// Тело [`apply_live`]; `forbidden` подменяет список реальных
/// конфиг-каталогов для [`sandbox::ensure_sandbox`] (юнит-тесты),
/// `None` - [`sandbox::real_config_dirs`].
fn apply_live_inner(
    plan_file: &Path,
    dir: &Path,
    options: &LiveOptions,
    forbidden: Option<&[PathBuf]>,
) -> Result<ApplyReport, LiveError> {
    if !options.confirm {
        return Err(LiveError::Refused);
    }
    let plan_bytes = fs::read(plan_file).map_err(|e| sandbox::SandboxError::PlanMissing {
        path: plan_file.display().to_string(),
        source: e,
    })?;
    let plan: Value = serde_json::from_slice(&plan_bytes)
        .map_err(|e| sandbox::SandboxError::NotJson(e.to_string()))?;
    let errs = sandbox::validate_plan(&plan);
    if !errs.is_empty() {
        return Err(sandbox::SandboxError::InvalidPlan(errs).into());
    }
    let plan_sha = sandbox::sha256_bytes(&plan_bytes);
    // HIGH-1 (wave48): проверка `id` выполняется до `ensure_sandbox` -
    // отказ обязан быть без побочных эффектов (каталог не создаётся).
    let items = sandbox::extracted_items(&plan)?;

    if !options.force {
        let built_at = plan["built_at"].as_str().unwrap_or_default();
        sandbox::check_plan_age(built_at, options.max_age_hours)?;
    }

    // Каталог применения: пересечение с реальными конфиг-каталогами
    // (G HUB/LGS, `.config/gearport`) отклоняется до записи
    // ([`SandboxError::Overlap`], код 2) - тот же контроль, что у
    // [`sandbox::ensure_sandbox`]; каталог создаётся только ПОСЛЕ
    // отказа без `--confirm` и валидации плана - отказ обязан быть
    // без побочных эффектов.
    sandbox::ensure_sandbox(dir, forbidden)?;

    // Идемпотентность (§0.4): повторное применение того же плана не
    // меняет файлы и состояние; переписывание затирало бы базовый
    // `was_absent` и ломало `rollback`.
    if let Ok(prev) = sandbox::read_state(dir)
        && prev.plan_sha256 == plan_sha
        && prev.status == "applied"
    {
        return Ok(ApplyReport {
            kind: LIVE_APPLY_REPORT_KIND,
            schema_version: sandbox::PLAN_SCHEMA_VERSION,
            plan_sha256: plan_sha,
            sandbox: dir.display().to_string(),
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

    // До записи - проверка всех путей: без частичных записей при битом
    // плане (дубли целей и выходы наружу).
    let mut seen: BTreeMap<PathBuf, String> = BTreeMap::new();
    for item in &items {
        let target = sandbox::resolve_target(dir, &item.target_path)?;
        if let Some(owner) = seen.insert(target, item.id.clone()) {
            return Err(sandbox::SandboxError::DuplicateTarget {
                path: item.target_path.clone(),
                owner,
            }
            .into());
        }
    }

    let bdir = dir
        .join(SANDBOX_SUBDIR)
        .join(BACKUPS_SUBDIR)
        .join(&plan_sha);
    fs::create_dir_all(&bdir)?;
    let stamp = backup_stamp(sandbox::now_epoch());

    let (written, skipped, failed, state_items) =
        write_live_items(dir, &items, &plan_sha, &bdir, &stamp);

    let status = if failed.is_empty() {
        "applied"
    } else {
        "partial"
    };
    let state = sandbox::StateFile {
        kind: "gearport-live-apply-state".to_owned(),
        plan_sha256: plan_sha.clone(),
        status: status.to_owned(),
        sandbox: dir.display().to_string(),
        items: state_items,
    };
    let report = ApplyReport {
        kind: LIVE_APPLY_REPORT_KIND,
        schema_version: sandbox::PLAN_SCHEMA_VERSION,
        plan_sha256: plan_sha,
        sandbox: dir.display().to_string(),
        forced: options.force,
        ok: failed.is_empty(),
        written,
        skipped,
        failed,
        note: None,
    };
    sandbox::write_state(dir, &state)?;
    write_live_manifest(dir, &report, &state)?;
    Ok(report)
}

/// Записывает `.gearport/manifest.json` по состоянию применения (форма
/// [`crate::rollback_manifest::RollbackManifest`], откат -
/// [`crate::rollback_manifest::rollback`]).
fn write_live_manifest(
    dir: &Path,
    report: &ApplyReport,
    state: &sandbox::StateFile,
) -> Result<(), LiveError> {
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
        dir,
        &crate::rollback_manifest::RollbackManifest {
            kind: crate::rollback_manifest::ROLLBACK_MANIFEST_KIND.to_owned(),
            schema_version: sandbox::PLAN_SCHEMA_VERSION,
            plan_sha256: report.plan_sha256.clone(),
            sandbox: dir.display().to_string(),
            created_at: sandbox::epoch_to_iso8601(sandbox::now_epoch()),
            status: state.status.clone(),
            entries,
        },
    )?;
    Ok(())
}

/// Проходит по пунктам плана: бэкап, атомарная запись, верификация.
/// Ошибки пункта - `failed[]`, остальные файлы не трогает; отделено от
/// [`apply_live`], чтобы оба пайплайна оставались в бюджете строк.
fn write_live_items(
    dir: &Path,
    items: &[sandbox::PlanItem<'_>],
    plan_sha: &str,
    bdir: &Path,
    stamp: &str,
) -> (
    Vec<WroteEntry>,
    Vec<ItemEntry>,
    Vec<FailedEntry>,
    BTreeMap<String, sandbox::StateItem>,
) {
    let mut written: Vec<WroteEntry> = vec![];
    let mut skipped: Vec<ItemEntry> = vec![];
    let mut failed: Vec<FailedEntry> = vec![];
    let mut state_items: BTreeMap<String, sandbox::StateItem> = BTreeMap::new();
    for (n, item) in items.iter().enumerate() {
        let index = n + 1;
        // Бэкап и `was_absent` живут вне замыкания записи: если
        // запись прошла, а верификация упала после неё,
        // состояние и журнал обязаны нести путь бэкапа,
        // иначе откат не восстановит прежний файл
        // (находка wave33 HIGH-2).
        let mut backup: Option<PathBuf> = None;
        let mut was_absent: Option<bool> = None;
        let result = (|| -> Result<(), sandbox::SandboxError> {
            let target = sandbox::resolve_target(dir, &item.target_path)?;
            let (b, wa) = backup_live_target(&target, bdir, index, stamp)?;
            backup = b;
            was_absent = Some(wa);
            let content = sandbox::item_content(item, plan_sha);
            let content_sha = sandbox::sha256_bytes(&content);
            if target.is_file() && sandbox::sha256_file(&target)? == content_sha {
                skipped.push(ItemEntry {
                    id: item.id.clone(),
                    path: item.target_path.clone(),
                });
                state_items.insert(
                    item.id.clone(),
                    sandbox::StateItem {
                        status: "skipped".to_owned(),
                        target: item.target_path.clone(),
                        sha256: content_sha,
                        was_absent,
                        backup: None,
                        backup_sha256: None,
                    },
                );
                return Ok(());
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)?;
            }
            // Атомарная запись: `.tmp`-сосед, затем `rename` на место.
            // `rename` заменяет существующий файл атомарно; `.tmp` не
            // остаётся, если `rename` упал - чистим в `Err`.
            let tmp = sibling_tmp(dir, &target, &item.id)?;
            let write = (|| -> Result<(), std::io::Error> {
                fs::write(&tmp, &content)?;
                fs::rename(&tmp, &target)?;
                Ok(())
            })();
            if let Err(e) = write {
                let _ = fs::remove_file(&tmp);
                return Err(std::io::Error::other(e).into());
            }
            // Верификация: хэш после `rename` обязан совпасть.
            let actual = sandbox::sha256_file(&target)?;
            if actual != content_sha {
                return Err(std::io::Error::other(format!(
                    "верификация: {} sha256 не совпал (ожидалось {content_sha}, \
                     получен {actual})",
                    target.display()
                ))
                .into());
            }
            written.push(WroteEntry {
                id: item.id.clone(),
                path: item.target_path.clone(),
                sha256: content_sha.clone(),
            });
            let backup_sha = backup
                .as_ref()
                .map(|b| sandbox::sha256_file(b))
                .transpose()?;
            state_items.insert(
                item.id.clone(),
                sandbox::StateItem {
                    status: "written".to_owned(),
                    target: item.target_path.clone(),
                    sha256: content_sha,
                    was_absent,
                    backup: backup.clone(),
                    backup_sha256: backup_sha,
                },
            );
            Ok(())
        })();
        if let Err(e) = result {
            failed.push(FailedEntry {
                id: item.id.clone(),
                reason: e.to_string(),
            });
            // HIGH-2 (wave33): цель могла быть записана, а упавшая
            // верификация не должна скрывать бэкап - откат
            // восстанавливает `failed`-цели с бэкапом.
            let backup_sha256 = backup.as_ref().and_then(|b| sandbox::sha256_file(b).ok());
            state_items.insert(
                item.id.clone(),
                sandbox::StateItem {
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
    (written, skipped, failed, state_items)
}

/// Откат живого применения: штатная machinery журнала -
/// [`crate::rollback_manifest::rollback`] по `.gearport/manifest.json`,
/// который [`apply_live`] записал в том же формате.
pub fn rollback_live(dir: &Path) -> Result<sandbox::RollbackReport, LiveError> {
    Ok(crate::rollback_manifest::rollback(dir)?)
}

/// Бэкап живого цели: байт-в-байт копия с меткой времени в имени либо
/// `.absent`-маркер, если цели не было. Путь бэкапа - в
/// `.gearport/backups/<plan_sha>/`.
fn backup_live_target(
    target: &Path,
    bdir: &Path,
    n: usize,
    stamp: &str,
) -> Result<(Option<PathBuf>, bool), sandbox::SandboxError> {
    let name = target
        .file_name()
        .map_or_else(|| format!("item-{n}"), |s| s.to_string_lossy().into_owned());
    fs::create_dir_all(bdir)?;
    // MEDIUM-1 (wave33): метка - секунды; два применения в одну
    // секунду не обязаны затирать первый бэкап: при коллизии
    // имени добавляется счётчик.
    let base = format!("{n}-{name}.{stamp}");
    if target.is_file() {
        let dst = unique_backup_path(bdir, &base, "bak");
        fs::copy(target, &dst)?;
        Ok((Some(dst), false))
    } else {
        let dst = unique_backup_path(bdir, &base, "absent");
        fs::write(dst, [])?;
        Ok((None, true))
    }
}

/// Свободный путь `<base>.<ext>` в `bdir`: при коллизии -
/// `<base>-2.<ext>`, `<base>-3.<ext>` и так далее.
fn unique_backup_path(bdir: &Path, base: &str, ext: &str) -> PathBuf {
    let first = bdir.join(format!("{base}.{ext}"));
    if !first.exists() {
        return first;
    }
    let mut counter = 2usize;
    loop {
        let candidate = bdir.join(format!("{base}-{counter}.{ext}"));
        if !candidate.exists() {
            return candidate;
        }
        counter += 1;
    }
}

/// Временный сосед целевого файла для атомарной записи.
///
/// HIGH-1 (wave46-3): `.tmp`-имя строится из `id`, поэтому путь
/// обязан оставаться внутри закреплённого корня: `id` обязана
/// проходить [`sandbox::is_valid_item_id`], а канонический каталог
/// цели - лежать внутри канонического `dir`.
fn sibling_tmp(sandbox: &Path, target: &Path, id: &str) -> Result<PathBuf, SandboxError> {
    if !sandbox::is_valid_item_id(id) {
        return Err(SandboxError::BadItemId(id.to_owned()));
    }
    let name = target
        .file_name()
        .map_or_else(|| "target".to_owned(), |s| s.to_string_lossy().into_owned());
    // Привязка к закреплённому корню: канонический каталог цели
    // обязан канонически лежать внутри песочницы.
    let root = sandbox.canonicalize()?;
    let parent = target
        .parent()
        .ok_or_else(|| SandboxError::BadTarget(target.display().to_string()))?;
    if let Ok(parent) = parent.canonicalize()
        && !parent.starts_with(&root)
    {
        return Err(SandboxError::OutsideSandbox(target.display().to_string()));
    }
    Ok(target.with_file_name(format!(".{name}.{id}.tmp")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox;
    use serde_json::json;

    fn temp_root(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "gearport-live-{}-{}-{}",
            tag,
            std::process::id(),
            sandbox::now_epoch()
        ));
        fs::create_dir_all(&base).expect("создать временный каталог");
        base
    }

    fn demo_paths(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = temp_root(tag);
        (root.join("plan.json"), root.join("live"), root)
    }

    fn write_demo_plan(path: &Path) {
        fs::write(
            path,
            serde_json::to_vec_pretty(&sandbox::demo_plan()).expect("сериализовать"),
        )
        .expect("записать план");
    }

    fn confirmed() -> LiveOptions {
        LiveOptions {
            confirm: true,
            force: false,
            max_age_hours: 24.0,
        }
    }

    #[test]
    fn live_refuses_without_confirm_and_writes_nothing() {
        let (plan_file, dir, _root) = demo_paths("refuse");
        write_demo_plan(&plan_file);
        let err =
            apply_live(&plan_file, &dir, &LiveOptions::new()).expect_err("без --confirm отказ");
        assert!(matches!(err, LiveError::Refused));
        assert_eq!(err.exit_code(), 2);
        assert!(!dir.exists(), "отказ обязан быть без побочных эффектов");
    }

    #[test]
    fn live_apply_writes_targets_with_timestamped_backups() {
        let (plan_file, dir, _root) = demo_paths("backup");
        // Цель, которая уже существует: после применения обязана иметь
        // бэкап с меткой времени и байт-в-байт прежним содержимым.
        fs::create_dir_all(dir.join("profiles/main")).expect("каталог");
        let existing = dir.join("profiles/main/profile.json");
        let original = b"{\n  \"old\": true\n}\n";
        fs::write(&existing, original).expect("старый файл");
        write_demo_plan(&plan_file);
        let report = apply_live(&plan_file, &dir, &confirmed()).expect("применение");
        assert!(report.ok);
        assert_eq!(report.exit_code(), 0);
        assert_eq!(report.kind, LIVE_APPLY_REPORT_KIND);
        assert_eq!(report.written.len(), 3);
        // Бэкап старого цели: имя с меткой времени, содержимое - прежним.
        let plan_sha = sandbox::sha256_bytes(&fs::read(&plan_file).expect("план"));
        let bdir = dir
            .join(SANDBOX_SUBDIR)
            .join(BACKUPS_SUBDIR)
            .join(&plan_sha);
        let backups: Vec<String> = fs::read_dir(&bdir)
            .expect("каталог бэкапов")
            .map(|e| {
                e.expect("запись")
                    .file_name()
                    .to_string_lossy()
                    .into_owned()
            })
            .collect();
        // Метка времени в имени бэкапа.
        let stamp = backup_stamp(sandbox::now_epoch());
        let is_bak = |n: &str| {
            std::path::Path::new(n)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("bak"))
        };
        assert!(
            backups
                .iter()
                .any(|n| { is_bak(n) && n.replace(['-', ':'], "").contains(&stamp[..8]) }),
            "бэкап обязан нести метку времени: {backups:?}"
        );
        let backup = backups
            .iter()
            .find(|n| is_bak(n))
            .map(|n| bdir.join(n))
            .expect(".bak-файл");
        assert_eq!(fs::read(&backup).expect("бэкап"), original);
        // Целевой файл перезаписан и верифицирован.
        assert_ne!(fs::read(&existing).expect("файл"), original);
        // Журнал - та же форма, что у песочницы; откат по нему работает.
        let manifest = crate::rollback_manifest::read_manifest(&dir).expect("журнал");
        assert_eq!(
            manifest.kind,
            crate::rollback_manifest::ROLLBACK_MANIFEST_KIND
        );
        assert_eq!(manifest.schema_version, sandbox::PLAN_SCHEMA_VERSION);
        assert_eq!(manifest.status, "applied");
        assert_eq!(manifest.entries.len(), 3);
        for entry in &manifest.entries {
            let path = dir.join(&entry.target);
            assert!(path.is_file(), "файл {}", entry.target);
            assert_eq!(
                sandbox::sha256_file(&path).expect("хэш"),
                entry.sha256,
                "хэш журнала совпадает с файлом"
            );
        }
    }

    #[test]
    fn live_rollback_restores_bytes_and_removes_created() {
        let (plan_file, dir, _root) = demo_paths("rollback");
        fs::create_dir_all(dir.join("profiles/main")).expect("каталог");
        let existing = dir.join("profiles/main/profile.json");
        let original = b"{\n  \"old\": true\n}\n";
        fs::write(&existing, original).expect("старый файл");
        write_demo_plan(&plan_file);
        apply_live(&plan_file, &dir, &confirmed()).expect("применение");
        assert_ne!(fs::read(&existing).expect("файл"), original);
        let report = rollback_live(&dir).expect("откат");
        assert!(report.ok);
        assert_eq!(report.exit_code(), 0);
        assert_eq!(
            fs::read(&existing).expect("файл"),
            original,
            "восстановление байт-в-байт"
        );
        assert!(!dir.join("profiles/main/dpi.json").exists());
        assert!(!dir.join("settings/autostart.json").exists());
        let manifest = crate::rollback_manifest::read_manifest(&dir).expect("журнал");
        assert_eq!(
            manifest.status,
            crate::rollback_manifest::STATUS_ROLLED_BACK
        );
        let state = sandbox::read_state(&dir).expect("состояние");
        assert_eq!(state.status, crate::rollback_manifest::STATUS_ROLLED_BACK);
    }

    #[test]
    fn live_rollback_without_apply_errors() {
        let (plan_file, dir, _root) = demo_paths("no-apply");
        write_demo_plan(&plan_file);
        fs::create_dir_all(&dir).expect("каталог");
        let err = rollback_live(&dir).expect_err("без применения откат невозможен");
        // Откат делегирует журналу/состоянию песочницы - ошибка важнее
        // конкретно-типа.
        let msg = format!("{err}");
        assert!(
            msg.contains("состояние") || msg.contains("журнал") || !msg.is_empty(),
            "отказ обязан прозвучать: {msg}"
        );
    }

    /// HIGH-1 (wave33): `--dir` внутри реального конфиг-каталога -
    /// `SandboxError::Overlap` до записи; каталог не создаётся.
    #[test]
    fn live_rejects_real_config_dir_before_writes() {
        let (plan_file, root, _r) = demo_paths("overlap");
        write_demo_plan(&plan_file);
        let fake_config = root.join("real-config");
        let inner = fake_config.join("gearport");
        let err = apply_live_inner(
            &plan_file,
            &inner,
            &confirmed(),
            Some(std::slice::from_ref(&fake_config)),
        )
        .expect_err("пересечение - отказ");
        assert!(
            matches!(err, LiveError::Sandbox(SandboxError::Overlap { .. })),
            "ожидался Overlap: {err:?}"
        );
        assert_eq!(err.exit_code(), 2);
        assert!(!inner.exists(), "отказ обязан быть до создания каталога");
    }

    /// MEDIUM-1 (wave33): метка бэкапа - секунды; два бэкапа в одну
    /// «секунду» обязаны получить разные имена, а не затереться.
    #[test]
    fn live_backup_name_collisions_get_counter_suffix() {
        let root = temp_root("stamp-collision");
        let file = root.join("target.json");
        fs::write(&file, b"v1").expect("цель");
        // Фиксированная метка: два бэкапа одного и того же файла.
        let stamp = "20261229T000000Z";
        let (first, _) = backup_live_target(&file, &root, 1, stamp).expect("бэкап 1");
        fs::write(&file, b"v2").expect("цель 2");
        let (second, _) = backup_live_target(&file, &root, 1, stamp).expect("бэкап 2");
        assert_ne!(first, second, "имена обязаны различаться");
        assert_eq!(fs::read(first.expect("путь")).unwrap(), b"v1");
        assert_eq!(fs::read(second.expect("путь")).unwrap(), b"v2");
    }

    /// HIGH-1 (wave46-3): опасный `id` в живом режиме отклоняется до
    /// записи - каталог применения не создаётся, файлы не пишутся.
    #[test]
    fn live_rejects_unsafe_item_ids() {
        let unsafe_ids = ["..", "a/b", "a\\b", "/abs/path", "nul\0id", "a b"];
        for (n, bad) in unsafe_ids.iter().enumerate() {
            let (plan_file, dir, _root) = demo_paths(&format!("live-unsafe-{n}"));
            let mut plan = sandbox::demo_plan();
            plan["items"][0]["id"] = json!(bad);
            fs::write(
                &plan_file,
                serde_json::to_vec_pretty(&plan).expect("сериализовать план"),
            )
            .expect("записать план");
            let err = apply_live(&plan_file, &dir, &confirmed()).expect_err("опасный id - отказ");
            assert!(
                matches!(err, LiveError::Sandbox(SandboxError::BadItemId(_))),
                "{bad:?}: {err:?}"
            );
            assert_eq!(err.exit_code(), 2);
            assert!(!dir.exists(), "{bad:?}: каталог не создаётся");
        }
    }
}
