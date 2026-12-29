//! Журнал отката песочницы (WP7): `manifest.json` — пути и хэши всего,
//! что записал `apply_sandbox`, и откат по этому журналу.
//!
//! Файл живёт в `.gearport/` песочницы (рядом с `apply-state.json`) и
//! содержит: `kind`, `plan_sha256`, `status` (`applied` / `partial` /
//! `rolled_back`) и `entries[]` — по записи на пункт плана:
//! `target` (относительный путь внутри песочницы), `sha256` записанного
//! содержимого, `was_absent`, путь и хэш бэкапа.
//!
//! [`rollback`] восстанавливает файлы по журналу (в обратном порядке):
//! байт-в-байт из бэкапа либо удаляет цель, которая отсутствовала,
//! сверяя хэш с `backup_sha256`; статус переходит в `rolled_back` и в
//! журнале, и в `apply-state.json`. Источники не читаются; форма
//! отчёта и коды выхода — как у [`crate::sandbox::rollback_sandbox`]
//! (контракт `docs/specs/migrate-contract.md` §5-§7: 0 — успех, 6 —
//! бэкап не совпал).
//!
//! [`write_manifest`] / [`read_manifest`] — запись и чтение журнала;
//! [`sync_status`] обновляет статус в журнале, если он есть (старые
//! песочницы без `manifest.json` не ломает).

use std::{
    fs,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::sandbox::{
    PLAN_SCHEMA_VERSION, RemovedEntry, RestoredEntry, RollbackReport, SandboxError,
};

/// Имя файла журнала отката внутри `.gearport/`.
pub const MANIFEST_FILE: &str = "manifest.json";

/// Дискриминатор `kind` журнала отката.
pub const ROLLBACK_MANIFEST_KIND: &str = "gearport-sandbox-rollback-manifest";

/// Статусы [`RollbackManifest::status`].
pub const STATUS_APPLIED: &str = "applied";
pub const STATUS_PARTIAL: &str = "partial";
pub const STATUS_ROLLED_BACK: &str = "rolled_back";

/// Одна запись журнала: пункт плана и его бэкап.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ManifestEntry {
    /// `id` пункта плана.
    pub id: String,
    /// Статус применения: `written` / `skipped` / `failed`.
    pub status: String,
    /// Целевой путь (относительный, внутри песочницы).
    pub target: String,
    /// SHA-256 записанного (или совпавшего) содержимого.
    pub sha256: String,
    /// Цель отсутствовала до применения.
    pub was_absent: Option<bool>,
    /// Путь бэкапа (абсолютный); `None` — бэкапа нет.
    pub backup: Option<PathBuf>,
    /// SHA-256 бэкапа.
    pub backup_sha256: Option<String>,
}

/// Журнал отката песочницы: `.gearport/manifest.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RollbackManifest {
    /// Дискриминатор журнала ([`ROLLBACK_MANIFEST_KIND`]).
    pub kind: String,
    /// Версия схемы (общая с планом и состоянием).
    pub schema_version: u8,
    /// SHA-256 файла плана.
    pub plan_sha256: String,
    /// Каталог песочницы.
    pub sandbox: String,
    /// Время применения, ISO-8601.
    pub created_at: String,
    /// Статус применения: `applied` / `partial` / `rolled_back`.
    pub status: String,
    /// Записи по пунктам плана.
    pub entries: Vec<ManifestEntry>,
}

/// Пункт, по которому [`restore_items`] выполняет откат.
pub(crate) struct RollbackItem {
    /// `id` пункта плана.
    pub id: String,
    /// Целевой путь (относительный).
    pub target: String,
    /// Цель отсутствовала до применения (откат удаляет файл).
    pub was_absent: bool,
    /// Путь бэкапа.
    pub backup: Option<PathBuf>,
    /// SHA-256 бэкапа.
    pub backup_sha256: Option<String>,
}

/// Путь журнала отката: `<sandbox>/.gearport/manifest.json`.
fn manifest_path(sandbox: &Path) -> PathBuf {
    sandbox
        .join(crate::sandbox::SANDBOX_SUBDIR)
        .join(MANIFEST_FILE)
}

/// Записывает журнал отката (`.gearport/manifest.json`).
///
/// LOW-7 (wave46-3): запись атомарная (`.tmp` + `rename`) - краш
/// в середине не оставляет битый журнал.
pub fn write_manifest(sandbox: &Path, manifest: &RollbackManifest) -> Result<(), SandboxError> {
    let path = manifest_path(sandbox);
    let text = serde_json::to_string_pretty(manifest)
        .map_err(|e| SandboxError::Serialize(e.to_string()))?;
    crate::sandbox::write_text_atomically(&path, &format!("{text}\n"))
}

/// Читает и валидирует журнал отката: `kind`, `schema_version` и
/// безопасность путей (только относительные пути внутри песочницы).
pub fn read_manifest(sandbox: &Path) -> Result<RollbackManifest, SandboxError> {
    let path = manifest_path(sandbox);
    if !path.is_file() {
        return Err(SandboxError::MissingManifest(path));
    }
    let bytes = fs::read(&path)?;
    let manifest: RollbackManifest = serde_json::from_slice(&bytes)
        .map_err(|e| SandboxError::BadManifest(format!("{}: {e}", path.display())))?;
    if manifest.kind != ROLLBACK_MANIFEST_KIND {
        return Err(SandboxError::BadManifest(format!(
            "{}: kind != '{ROLLBACK_MANIFEST_KIND}'",
            path.display()
        )));
    }
    if manifest.schema_version != PLAN_SCHEMA_VERSION {
        return Err(SandboxError::BadManifest(format!(
            "{}: schema_version != {PLAN_SCHEMA_VERSION}",
            path.display()
        )));
    }
    for entry in &manifest.entries {
        // Путь цели обязан оставаться внутри песочницы: без `..`-
        // выходов, абсолютных путей и `~` (те же правила, что у apply).
        crate::sandbox::resolve_target(sandbox, &entry.target).map_err(|e| {
            SandboxError::BadManifest(format!("{}: {}: {e}", path.display(), entry.target))
        })?;
        // P1 w5-1: `backup` - путь, который писал сам инструмент,
        // поэтому он обязан лежать внутри <sandbox>/.gearport/backups;
        // подделанный журнал не может заставить `rollback` копировать
        // из произвольного пути. Проверка до копирования - без
        // частичного восстановления.
        if let Some(backup) = &entry.backup {
            validate_backup_source(sandbox, backup).map_err(|e| {
                SandboxError::BadManifest(format!("{}: {}: {e}", path.display(), entry.target))
            })?;
        }
    }
    Ok(manifest)
}

/// Компонент пути в нижнем регистре (Windows: регистр не значим).
fn component_str(p: std::path::Component<'_>) -> String {
    p.as_os_str().to_string_lossy().to_lowercase()
}

/// P1 w5-1: источник бэкапа обязан лежать внутри
/// `<sandbox>/.gearport/backups/`. Проверка лексическая (компоненты
/// пути, без учёта регистра - Windows) плюс симлинк-устойчивость:
/// канонизируем самый глубокий существующий предок бэкапа и требуем,
/// чтобы он остался внутри канонизированного каталога бэкапов.
fn validate_backup_source(sandbox: &Path, backup: &Path) -> Result<(), SandboxError> {
    let root = sandbox
        .join(crate::sandbox::SANDBOX_SUBDIR)
        .join(crate::sandbox::BACKUPS_SUBDIR);
    let root_components: Vec<String> = root.components().map(component_str).collect();
    let backup_components: Vec<String> = backup.components().map(component_str).collect();
    let within = backup_components.len() >= root_components.len()
        && root_components
            .iter()
            .zip(&backup_components)
            .all(|(a, b)| a == b);
    if !within {
        return Err(SandboxError::BadTarget(backup.display().to_string()));
    }
    // Симлинк-защита: канонический предок обязан остаться
    // внутри канонического каталога бэкапов.
    if let Ok(root_canon) = root.canonicalize() {
        let mut ancestor = backup.to_path_buf();
        loop {
            if ancestor.exists() {
                let canon = ancestor.canonicalize()?;
                if !canon.starts_with(&root_canon) {
                    return Err(SandboxError::OutsideSandbox(backup.display().to_string()));
                }
                break;
            }
            if !ancestor.pop() {
                break;
            }
        }
    }
    Ok(())
}

/// Восстанавливает файлы по журналу в обратном порядке: байт-в-байт из
/// бэкапа либо удаление цели, которая отсутствовала. Возвращает
/// `(ok, restored, removed)`; хэши сверяются с `backup_sha256`.
pub(crate) fn restore_items(
    sandbox: &Path,
    items: &[RollbackItem],
) -> Result<(bool, Vec<RestoredEntry>, Vec<RemovedEntry>), SandboxError> {
    let mut ok = true;
    let mut restored: Vec<RestoredEntry> = vec![];
    let mut removed: Vec<RemovedEntry> = vec![];
    for item in items.iter().rev() {
        let target = sandbox.join(&item.target);
        if item.was_absent {
            if target.is_file() {
                fs::remove_file(&target)?;
            }
            removed.push(RemovedEntry {
                id: item.id.clone(),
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
                    id: item.id.clone(),
                    path: item.target.clone(),
                    sha256: None,
                    matches_backup: false,
                    error: Some("бэкап не найден".to_owned()),
                });
                continue;
            }
            let actual = crate::sandbox::sha256_file(&target)?;
            let matches = item.backup_sha256.as_deref() == Some(actual.as_str());
            if !matches {
                ok = false;
            }
            restored.push(RestoredEntry {
                id: item.id.clone(),
                path: item.target.clone(),
                sha256: Some(actual),
                matches_backup: matches,
                error: None,
            });
        } else {
            ok = false;
            restored.push(RestoredEntry {
                id: item.id.clone(),
                path: item.target.clone(),
                sha256: None,
                matches_backup: false,
                error: Some("нет бэкапа".to_owned()),
            });
        }
    }
    Ok((ok, restored, removed))
}

/// Откатывает применение по журналу `.gearport/manifest.json`.
///
/// Повторный вызов уже откатанного журнала идемпотентен: файлы не
/// меняются, возвращается пустой успешный отчёт. Статус журнала и
/// `apply-state.json` переходит в `rolled_back` только при успешном
/// откате (`ok == true`); сбойный откат остаётся `partial`, чтобы
/// повторный вызов пробовал снова и не терял файлы молча.
pub fn rollback(sandbox: &Path) -> Result<RollbackReport, SandboxError> {
    let mut manifest = read_manifest(sandbox)?;
    if manifest.status == STATUS_ROLLED_BACK {
        return Ok(RollbackReport {
            kind: "gearport-sandbox-rollback-report",
            schema_version: PLAN_SCHEMA_VERSION,
            ok: true,
            restored: vec![],
            removed: vec![],
        });
    }
    let items: Vec<RollbackItem> = manifest
        .entries
        .iter()
        // MEDIUM-4 (wave46-3): `skipped` - файл не менялся,
        // откат по нему no-op; раньше такая запись давала
        // «нет бэкапа» (код 6) и ломала весь откат.
        // HIGH-2 (wave33): `failed` без бэкапа - нечего
        // восстанавливать; `failed` с бэкапом (запись прошла,
        // а верификация упала после неё) - откат обязан
        // вернуть прежний файл.
        .filter(|entry| match entry.status.as_str() {
            "skipped" => false,
            "failed" => entry.backup.is_some(),
            _ => true,
        })
        .map(|entry| RollbackItem {
            id: entry.id.clone(),
            target: entry.target.clone(),
            was_absent: entry.was_absent == Some(true),
            backup: entry.backup.clone(),
            backup_sha256: entry.backup_sha256.clone(),
        })
        .collect();
    let (ok, restored, removed) = restore_items(sandbox, &items)?;
    // Сбойный откат (`ok == false`: бэкап не найден/не совпал) не имеет
    // права становиться `rolled_back`: иначе повторный `rollback` молча
    // выходит успехом, теряя файлы без следа. Пока откат не завершён,
    // статус - `partial`.
    let status = if ok {
        STATUS_ROLLED_BACK
    } else {
        STATUS_PARTIAL
    };
    let mut state = crate::sandbox::read_state(sandbox)?;
    status.clone_into(&mut state.status);
    crate::sandbox::write_state(sandbox, &state)?;
    status.clone_into(&mut manifest.status);
    write_manifest(sandbox, &manifest)?;
    Ok(RollbackReport {
        kind: "gearport-sandbox-rollback-report",
        schema_version: PLAN_SCHEMA_VERSION,
        ok,
        restored,
        removed,
    })
}

/// Обновляет статус журнала, если файл журнала существует (отсутствие —
/// не ошибка: песочницы, созданные до появления журнала, не ломает).
pub(crate) fn sync_status(sandbox: &Path, status: &str) -> Result<(), SandboxError> {
    let path = manifest_path(sandbox);
    if !path.is_file() {
        return Ok(());
    }
    let mut manifest = read_manifest(sandbox)?;
    status.clone_into(&mut manifest.status);
    write_manifest(sandbox, &manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::{self, ApplyOptions};

    fn temp_root(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "gearport-wp7-manifest-{}-{}-{}",
            tag,
            std::process::id(),
            sandbox::now_epoch()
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
            serde_json::to_vec_pretty(&sandbox::demo_plan()).expect("сериализовать демо-план"),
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
        sandbox::sha256_bytes(&fs::read(path).expect("прочитать план"))
    }

    #[test]
    fn apply_writes_manifest_with_paths_and_hashes() {
        let (plan_file, sandbox_dir, _root) = demo_paths("manifest-apply");
        write_demo_plan(&plan_file);
        let report =
            sandbox::apply_sandbox(&plan_file, &sandbox_dir, &fresh_options()).expect("apply");
        assert!(report.ok);
        let manifest = read_manifest(&sandbox_dir).expect("прочитать журнал");
        assert_eq!(manifest.kind, ROLLBACK_MANIFEST_KIND);
        assert_eq!(manifest.schema_version, PLAN_SCHEMA_VERSION);
        assert_eq!(manifest.plan_sha256, plan_sha_of(&plan_file));
        assert_eq!(manifest.status, STATUS_APPLIED);
        assert_eq!(manifest.entries.len(), 3);
        for entry in &manifest.entries {
            assert!(!entry.sha256.is_empty());
            let path = sandbox_dir.join(&entry.target);
            assert!(path.is_file(), "файл {}", entry.target);
            assert_eq!(
                sandbox::sha256_file(&path).expect("хэш файла"),
                entry.sha256,
                "хэш журнала совпадает с файлом"
            );
            assert_eq!(entry.was_absent, Some(true));
        }
    }

    #[test]
    fn rollback_by_manifest_restores_and_removes() {
        let (plan_file, sandbox_dir, _root) = demo_paths("manifest-rollback");
        // Цель, которая уже существовала: журнал должен её восстановить.
        let existing = sandbox_dir.join("profiles/main/profile.json");
        fs::create_dir_all(existing.parent().expect("родитель")).expect("каталог");
        let original = b"{\"old\": true}\n".to_vec();
        fs::write(&existing, &original).expect("старый файл");
        write_demo_plan(&plan_file);
        sandbox::apply_sandbox(&plan_file, &sandbox_dir, &fresh_options()).expect("apply");
        assert_ne!(fs::read(&existing).expect("прочитать"), original);
        // Подмена журнала: путь вне песочницы - ошибка до отката.
        let mut manifest = read_manifest(&sandbox_dir).expect("журнал");
        let good = manifest.clone();
        manifest.entries[0].target = "../escape.json".to_owned();
        write_manifest(&sandbox_dir, &manifest).expect("переписать журнал");
        let err = rollback(&sandbox_dir).expect_err("путь вне песочницы");
        assert!(matches!(err, SandboxError::BadManifest(_)));
        // Восстановление по исправленному журналу.
        write_manifest(&sandbox_dir, &good).expect("переписать журнал");
        let report = rollback(&sandbox_dir).expect("rollback");
        assert!(report.ok);
        assert_eq!(report.exit_code(), 0);
        assert_eq!(fs::read(&existing).expect("прочитать"), original);
        assert!(!sandbox_dir.join("profiles/main/dpi.json").exists());
        assert!(!sandbox_dir.join("settings/autostart.json").exists());
        let state = sandbox::read_state(&sandbox_dir).expect("состояние");
        assert_eq!(state.status, STATUS_ROLLED_BACK);
        let manifest = read_manifest(&sandbox_dir).expect("журнал");
        assert_eq!(manifest.status, STATUS_ROLLED_BACK);
    }

    #[test]
    fn rollback_is_idempotent() {
        let (plan_file, sandbox_dir, _root) = demo_paths("manifest-idempotent");
        write_demo_plan(&plan_file);
        sandbox::apply_sandbox(&plan_file, &sandbox_dir, &fresh_options()).expect("apply");
        let first = rollback(&sandbox_dir).expect("первый rollback");
        assert!(first.ok);
        let second = rollback(&sandbox_dir).expect("повторный rollback");
        assert!(second.ok);
        assert!(second.restored.is_empty());
        assert!(second.removed.is_empty());
    }

    #[test]
    fn failed_rollback_keeps_partial_status_and_does_not_become_rolled_back() {
        let (plan_file, sandbox_dir, _root) = demo_paths("manifest-rollback-failed");
        // Цель, которая уже существовала: её бэкап и есть то, что сломаем.
        let existing = sandbox_dir.join("profiles/main/profile.json");
        fs::create_dir_all(existing.parent().expect("родитель")).expect("каталог");
        fs::write(&existing, "{\"old\": true}\n").expect("старый файл");
        write_demo_plan(&plan_file);
        sandbox::apply_sandbox(&plan_file, &sandbox_dir, &fresh_options()).expect("apply");
        // Ломаем бэкапы: восстановить profile.json нечем.
        fs::remove_dir_all(sandbox_dir.join(".gearport/backups")).expect("удалить бэкапы");
        let report = rollback(&sandbox_dir).expect("rollback");
        assert!(!report.ok, "откат без бэкапа обязан быть сбойным");
        assert_eq!(report.exit_code(), 6);
        let state = sandbox::read_state(&sandbox_dir).expect("состояние");
        assert_eq!(
            state.status, STATUS_PARTIAL,
            "сбойный откат не имеет права стать rolled_back"
        );
        let manifest = read_manifest(&sandbox_dir).expect("журнал");
        assert_eq!(manifest.status, STATUS_PARTIAL);
        // Повторный откат пробует снова (не выходит успехом из-за rolled_back).
        let again = rollback(&sandbox_dir).expect("повторный rollback");
        assert!(!again.ok, "повторный сбойный откат не молчит успехом");
    }

    #[test]
    fn rollback_without_manifest_errors() {
        let (_plan_file, sandbox_dir, _root) = demo_paths("manifest-missing");
        fs::create_dir_all(&sandbox_dir).expect("каталог");
        let err = rollback(&sandbox_dir).expect_err("без журнала откат невозможен");
        assert!(matches!(err, SandboxError::MissingManifest(_)));
    }

    /// HIGH-2 (wave33): `failed`-запись с бэкапом обязана
    /// восстанавливаться откатом; `failed` без бэкапа - пропуск.
    #[test]
    fn rollback_restores_failed_entries_with_backup_only() {
        let (plan_file, sandbox_dir, _root) = demo_paths("manifest-failed-backup");
        // Цель, которая уже существовала: её бэкап - оригинал.
        let existing = sandbox_dir.join("profiles/main/profile.json");
        fs::create_dir_all(existing.parent().expect("родитель")).expect("каталог");
        let original = b"{\"old\": true}\n".to_vec();
        fs::write(&existing, &original).expect("старый файл");
        write_demo_plan(&plan_file);
        sandbox::apply_sandbox(&plan_file, &sandbox_dir, &fresh_options()).expect("apply");
        // Помечаем `profile-main` `failed`, НЕ трогая бэкап: так
        // выглядит цель, записанная, но не прошедшая верификацию.
        // `dpi-main` - `failed` без бэкапа: обязан быть пропущен.
        let mut manifest = read_manifest(&sandbox_dir).expect("журнал");
        {
            let e = manifest
                .entries
                .iter_mut()
                .find(|e| e.id == "profile-main")
                .expect("запись журнала");
            e.status = "failed".to_owned();
        }
        {
            let e = manifest
                .entries
                .iter_mut()
                .find(|e| e.id == "dpi-main")
                .expect("запись журнала");
            e.status = "failed".to_owned();
            e.backup = None;
            e.backup_sha256 = None;
        }
        write_manifest(&sandbox_dir, &manifest).expect("переписать журнал");
        // Цели на диске - новые (после применения).
        assert_ne!(fs::read(&existing).expect("прочитать"), original);
        let report = rollback(&sandbox_dir).expect("rollback");
        assert!(report.ok, "откат с бэкапом обязан пройти: {report:?}");
        assert_eq!(fs::read(&existing).expect("прочитать"), original);
        // `failed` без бэкапа не восстановлен - молча пропущен.
        assert!(
            !report.restored.iter().any(|r| r.id == "dpi-main"),
            "пропуск без бэкапа: {:?}",
            report.restored
        );
        // Журнал и состояние - `rolled_back`.
        let state = sandbox::read_state(&sandbox_dir).expect("состояние");
        assert_eq!(state.status, STATUS_ROLLED_BACK);
    }

    /// MEDIUM-4 (wave46-3): `skipped`-запись журнала без
    /// бэкапа не ломает `rollback` - она пропускается, а не
    /// приводит к «нет бэкапа» (код 6).
    #[test]
    fn rollback_skips_manifest_entries_without_backup() {
        let (plan_file, sandbox_dir, _root) = demo_paths("manifest-skipped");
        write_demo_plan(&plan_file);
        sandbox::apply_sandbox(&plan_file, &sandbox_dir, &fresh_options()).expect("apply");
        // Инсценируем `skipped` без бэкапа и удаляем бэкапы.
        let mut manifest = read_manifest(&sandbox_dir).expect("журнал");
        let e = manifest
            .entries
            .iter_mut()
            .find(|e| e.id == "profile-main")
            .expect("запись журнала");
        e.status = "skipped".to_owned();
        e.backup = None;
        e.backup_sha256 = None;
        write_manifest(&sandbox_dir, &manifest).expect("переписать журнал");
        fs::remove_dir_all(sandbox_dir.join(".gearport/backups")).expect("бэкапы");
        let report = rollback(&sandbox_dir).expect("rollback");
        assert!(report.ok, "skipped не ломает откат: {report:?}");
        assert_eq!(report.exit_code(), 0);
        assert!(!report.restored.iter().any(|r| r.id == "profile-main"));
        let state = sandbox::read_state(&sandbox_dir).expect("состояние");
        assert_eq!(state.status, STATUS_ROLLED_BACK);
    }

    #[test]
    fn read_manifest_rejects_wrong_kind_and_schema() {
        let (plan_file, sandbox_dir, _root) = demo_paths("manifest-bad");
        write_demo_plan(&plan_file);
        sandbox::apply_sandbox(&plan_file, &sandbox_dir, &fresh_options()).expect("apply");
        let manifest = read_manifest(&sandbox_dir).expect("журнал");
        let mut wrong = manifest.clone();
        wrong.kind = "not-a-manifest".to_owned();
        write_manifest(&sandbox_dir, &wrong).expect("переписать журнал");
        let err = read_manifest(&sandbox_dir).expect_err("чужой kind");
        assert!(matches!(err, SandboxError::BadManifest(_)));
        let mut wrong = manifest;
        wrong.schema_version = 99;
        write_manifest(&sandbox_dir, &wrong).expect("переписать журнал");
        let err = read_manifest(&sandbox_dir).expect_err("чужая схема");
        assert!(matches!(err, SandboxError::BadManifest(_)));
    }

    /// P1 w5-1: `backup` в журнале - путь, который создавал сам
    /// инструмент; подделанный журнал обязан получить отказ
    /// отката до копирования, а не `fs::copy` из произвольного пути.
    #[test]
    fn rollback_rejects_backup_outside_backups_dir() {
        let (plan_file, sandbox_dir, root) = demo_paths("manifest-backup-escape");
        // Цель уже существовала: бэкап реален, откат обязан
        // копировать именно из него.
        let existing = sandbox_dir.join("profiles/main/profile.json");
        fs::create_dir_all(existing.parent().expect("родитель")).expect("каталог");
        fs::write(&existing, "{\"old\": true}\n").expect("старый файл");
        write_demo_plan(&plan_file);
        sandbox::apply_sandbox(&plan_file, &sandbox_dir, &fresh_options()).expect("apply");
        let applied = fs::read(&existing).expect("прочитать");
        assert_ne!(applied, b"{\"old\": true}\n".to_vec());
        // Жертва: файл вне песочницы; подделываем журнал под него.
        let victim = root.join("victim-secret.txt");
        fs::write(&victim, b"secret\n").expect("файл жертвы");
        let victim_sha = sandbox::sha256_file(&victim).expect("хэш жертвы");
        let mut manifest = read_manifest(&sandbox_dir).expect("журнал");
        let good = manifest.clone();
        {
            let e = manifest
                .entries
                .iter_mut()
                .find(|e| e.id == "profile-main")
                .expect("запись журнала");
            e.backup = Some(victim.clone());
            e.backup_sha256 = Some(victim_sha);
        }
        write_manifest(&sandbox_dir, &manifest).expect("переписать журнал");
        let err = rollback(&sandbox_dir).expect_err("бэкап вне каталога бэкапов");
        assert!(
            matches!(err, SandboxError::BadManifest(_)),
            "ожидался BadManifest, получено: {err:?}"
        );
        assert_eq!(
            fs::read(&existing).expect("прочитать"),
            applied,
            "цель обязана остаться нетронутой"
        );
        // Вариант 2: `..`-выход из каталога бэкапов.
        write_manifest(&sandbox_dir, &good).expect("переписать журнал");
        let mut manifest = read_manifest(&sandbox_dir).expect("журнал");
        {
            let e = manifest
                .entries
                .iter_mut()
                .find(|e| e.id == "profile-main")
                .expect("запись журнала");
            e.backup = Some(sandbox_dir.join(".gearport/../../outside-escape.json"));
            e.backup_sha256 = None;
        }
        write_manifest(&sandbox_dir, &manifest).expect("переписать журнал");
        let err = rollback(&sandbox_dir).expect_err("выход через ..");
        assert!(matches!(err, SandboxError::BadManifest(_)));
        assert_eq!(fs::read(&existing).expect("прочитать"), applied);
    }

    #[test]
    fn sync_status_tolerates_missing_manifest() {
        let (_plan_file, sandbox_dir, _root) = demo_paths("manifest-sync");
        fs::create_dir_all(&sandbox_dir).expect("каталог");
        sync_status(&sandbox_dir, STATUS_ROLLED_BACK).expect("без журнала - no-op");
    }
}
