//! Migration-wizard handlers executed inside the agent process.
//!
//! The desktop import wizard is a pure IPC client; every filesystem read and
//! write for G HUB / LGS import goes through [`execute`], which wraps the
//! existing `gearport-migrate` library (`docs/specs/migrate-contract.md`).
//! Nothing here touches HID, and `Apply` only ever writes into the caller's
//! sandbox folder (the sandbox module refuses real config directories before
//! any write).

use std::path::{Path, PathBuf};

use openlogi_ipc::{MigrateRequest, MigrateResponse, MigrateSource};

fn source_map(source: MigrateSource) -> gearport_migrate::Source {
    match source {
        MigrateSource::Ghub => gearport_migrate::Source::Ghub,
        MigrateSource::Lgs => gearport_migrate::Source::Lgs,
    }
}

fn response(ok: bool, exit_code: i32, json: String, error: Option<String>) -> MigrateResponse {
    MigrateResponse {
        ok,
        exit_code,
        json,
        error,
    }
}

fn fail(exit_code: i32, error: impl Into<String>) -> MigrateResponse {
    response(false, exit_code, String::new(), Some(error.into()))
}

/// Default G HUB `settings.db` path: `%LOCALAPPDATA%\LGHUB\settings.db`.
fn default_ghub_db() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "LOCALAPPDATA is not set; G HUB exists only on Windows".to_string())?;
    Ok(PathBuf::from(local).join("LGHUB").join("settings.db"))
}

/// Default LGS data directory:
/// `%LOCALAPPDATA%\Logitech\Logitech Gaming Software`.
fn default_lgs_dir() -> Result<PathBuf, String> {
    let local = std::env::var_os("LOCALAPPDATA")
        .ok_or_else(|| "LOCALAPPDATA is not set; LGS exists only on Windows".to_string())?;
    Ok(PathBuf::from(local)
        .join("Logitech")
        .join("Logitech Gaming Software"))
}

/// Build the plan JSON for `source` from the default source location.
/// Returns the plan text, or a message + exit code when no plan was built.
fn build_plan(source: MigrateSource) -> Result<String, (i32, String)> {
    match source {
        MigrateSource::Ghub => {
            let db = default_ghub_db().map_err(|e| (2, e))?;
            let plan = gearport_migrate::plan::plan(&db);
            if !plan.ok {
                let details = if plan.errors.is_empty() {
                    format!("no G HUB source at {}", db.display())
                } else {
                    plan.errors.join("; ")
                };
                return Err((2, details));
            }
            plan.to_json().map_err(|e| (2, e.to_string()))
        }
        MigrateSource::Lgs => {
            let dir = default_lgs_dir().map_err(|e| (2, e))?;
            let out = gearport_migrate::lgs_plan::plan_lgs(&dir);
            if !out.diagnostics.errors.is_empty() {
                return Err((2, out.diagnostics.errors.join("; ")));
            }
            out.plan.to_json().map_err(|e| (2, e.to_string()))
        }
    }
}

fn detect_source(source: MigrateSource) -> MigrateResponse {
    let report = gearport_migrate::DetectionReport::detect(source_map(source));
    match report.to_json() {
        Ok(json) => {
            let found = report.ghub.present || report.lgs.present;
            response(found, if found { 0 } else { 2 }, json, None)
        }
        Err(e) => fail(2, e.to_string()),
    }
}

fn detect_both() -> MigrateResponse {
    let report = gearport_migrate::DetectionReport::detect(gearport_migrate::Source::Both);
    match report.to_json() {
        Ok(json) => {
            let found = report.ghub.present || report.lgs.present;
            response(found, if found { 0 } else { 2 }, json, None)
        }
        Err(e) => fail(2, e.to_string()),
    }
}

fn plan_step(source: MigrateSource) -> MigrateResponse {
    match build_plan(source) {
        Ok(json) => response(true, 0, json, None),
        Err((code, message)) => fail(code, message),
    }
}

fn apply_step(source: MigrateSource, sandbox: &str, force: bool) -> MigrateResponse {
    let plan_json = match build_plan(source) {
        Ok(json) => json,
        Err((code, message)) => return fail(code, message),
    };
    // The sandbox apply reads a plan file. Keep the short-lived handoff file in
    // the OS temp directory, never in a real config folder.
    let temp_plan = std::env::temp_dir().join(format!(
        "gearport-ui-plan-{}-{}.migration-plan.json",
        std::process::id(),
        gearport_migrate::timestamp::utc_now().replace([':', '.'], "-")
    ));
    if let Err(e) = std::fs::write(&temp_plan, plan_json.as_bytes()) {
        return fail(2, format!("write plan: {e}"));
    }
    let options = gearport_migrate::sandbox::ApplyOptions {
        force,
        max_age_hours: 24.0,
    };
    let result =
        gearport_migrate::sandbox::apply_sandbox(&temp_plan, &PathBuf::from(sandbox), &options);
    let _ = std::fs::remove_file(&temp_plan);
    match result {
        Ok(report) => match serde_json::to_string_pretty(&report) {
            Ok(json) => response(
                report.exit_code() == 0,
                i32::from(report.exit_code()),
                json,
                None,
            ),
            Err(e) => fail(2, e.to_string()),
        },
        Err(e) => fail(i32::from(e.exit_code()), e.to_string()),
    }
}

fn verify_step(sandbox: &str) -> MigrateResponse {
    match gearport_migrate::sandbox::verify_sandbox(&PathBuf::from(sandbox)) {
        Ok(report) => match serde_json::to_string_pretty(&report) {
            Ok(json) => response(
                report.exit_code() == 0,
                i32::from(report.exit_code()),
                json,
                None,
            ),
            Err(e) => fail(2, e.to_string()),
        },
        Err(e) => fail(i32::from(e.exit_code()), e.to_string()),
    }
}

fn rollback_step(sandbox: &str) -> MigrateResponse {
    let dir = PathBuf::from(sandbox);
    match gearport_migrate::rollback_manifest::rollback(&dir) {
        Ok(report) => {
            // Mirror the CLI: a partial rollback must not sit at `rolled_back`.
            if !report.ok
                && let Ok(mut manifest) = gearport_migrate::rollback_manifest::read_manifest(&dir)
            {
                manifest.status = gearport_migrate::rollback_manifest::STATUS_PARTIAL.to_string();
                let _ = gearport_migrate::rollback_manifest::write_manifest(&dir, &manifest);
            }
            match serde_json::to_string_pretty(&report) {
                Ok(json) => response(
                    report.exit_code() == 0,
                    i32::from(report.exit_code()),
                    json,
                    None,
                ),
                Err(e) => fail(2, e.to_string()),
            }
        }
        Err(e) => fail(i32::from(e.exit_code()), e.to_string()),
    }
}

fn status_step(sandbox: &str) -> MigrateResponse {
    let dir = PathBuf::from(sandbox);
    match gearport_migrate::rollback_manifest::read_manifest(&dir) {
        Ok(manifest) => match serde_json::to_string_pretty(&manifest) {
            Ok(json) => response(true, 0, json, None),
            Err(e) => fail(2, e.to_string()),
        },
        Err(e) => fail(i32::from(e.exit_code()), e.to_string()),
    }
}

/// Откат уже записанных при этой попытке файлов: восстановить бэкап,
/// если он был, иначе удалить новый файл. Возвращает число успешно
/// откатанных файлов; каждый сбой добавляется в `failed`.
fn rollback_copied_files(
    written: &[(PathBuf, Option<PathBuf>)],
    failed: &mut Vec<(String, String)>,
) -> usize {
    let mut rolled_back = 0usize;
    for (dst, backup) in written {
        let outcome = match backup {
            Some(backup) => std::fs::copy(backup, dst).map(|_| ()),
            None => std::fs::remove_file(dst),
        };
        match outcome {
            Ok(()) => rolled_back += 1,
            Err(e) => failed.push((
                format!("rollback {}", dst.display()),
                format!("rollback failed: {e}"),
            )),
        }
    }
    rolled_back
}

/// Commit a verified sandbox into the working config directory: the
/// applied files replace their targets under [`openlogi_core::paths`],
/// old files are backed up first, and the write is atomic (`.tmp` +
/// rename). The agent reloads the config after a successful commit
/// (see `AgentServer::run_migrate`).
#[must_use]
pub fn commit(dir: &str) -> MigrateResponse {
    match openlogi_core::paths::config_dir() {
        Ok(target) => commit_into(&PathBuf::from(dir), &target),
        Err(e) => fail(2, format!("resolve the working config directory: {e}")),
    }
}

/// Body of [`commit`] with the target directory passed in - the seam the
/// unit tests need, since they never write to the real config directory.
fn commit_into(sandbox: &Path, target: &Path) -> MigrateResponse {
    // The sandbox must have been applied and verified before it is
    // committed; refuse anything else, before any write.
    match gearport_migrate::sandbox::verify_sandbox(sandbox) {
        Ok(report) if report.ok => {}
        Ok(report) => {
            return match serde_json::to_string_pretty(&report) {
                Ok(json) => MigrateResponse {
                    ok: false,
                    exit_code: 6,
                    json,
                    error: Some("sandbox verification failed".to_string()),
                },
                Err(e) => fail(2, e.to_string()),
            };
        }
        Err(e) => return fail(i32::from(e.exit_code()), e.to_string()),
    }

    // The rollback manifest is the entry list: target paths and the
    // per-item sha256 recorded by the verified apply.
    let manifest = match gearport_migrate::rollback_manifest::read_manifest(sandbox) {
        Ok(manifest) => manifest,
        Err(e) => return fail(i32::from(e.exit_code()), e.to_string()),
    };
    if manifest.status == gearport_migrate::rollback_manifest::STATUS_ROLLED_BACK {
        return fail(2, "the sandbox was rolled back; there is nothing to commit");
    }

    let stamp = gearport_migrate::timestamp::utc_now().replace([':', '.'], "-");
    let backups = target
        .join(gearport_migrate::sandbox::SANDBOX_SUBDIR)
        .join("backups")
        .join(&stamp);

    // Записанные файлы с путём бэкапа (если он был): нужны для
    // отката при частичном сбое.
    let mut written: Vec<(PathBuf, Option<PathBuf>)> = vec![];
    let mut copied: Vec<String> = vec![];
    let mut failed: Vec<(String, String)> = vec![];
    for entry in &manifest.entries {
        if entry.status == "failed" {
            continue;
        }
        let src = sandbox.join(&entry.target);
        if !src.is_file() {
            failed.push((entry.id.clone(), "file missing in the sandbox".to_string()));
            continue;
        }
        let dst = target.join(&entry.target);
        // Back up the old file before replacing it; a missing old file is
        // not a backup target.
        let mut backup: Option<PathBuf> = None;
        if dst.is_file() {
            let backup_path = backups.join(&entry.target);
            if let Err(e) = std::fs::create_dir_all(backup_path.parent().unwrap_or(target))
                .and_then(|()| std::fs::copy(&dst, &backup_path).map(|_| ()))
            {
                failed.push((entry.id.clone(), format!("backup failed: {e}")));
                continue;
            }
            backup = Some(backup_path);
        }
        // Atomic replacement: a sibling `.tmp`, then a rename, so a crash
        // mid-copy never leaves a half-written config file.
        let tmp = dst.with_extension(format!("{stamp}.tmp"));
        let result = std::fs::create_dir_all(dst.parent().unwrap_or(target))
            .and_then(|()| std::fs::copy(&src, &tmp).map(|_| ()))
            .and_then(|()| std::fs::rename(&tmp, &dst));
        match result {
            Ok(()) => {
                copied.push(entry.id.clone());
                written.push((dst, backup));
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                failed.push((entry.id.clone(), format!("write failed: {e}")));
            }
        }
    }

    if !failed.is_empty() {
        // Partial failure: the working config must not be left
        // half-updated, so roll every already-written file back:
        // restore the backup where one exists, remove the file where the
        // target had none before.
        let rollback = rollback_copied_files(&written, &mut failed);
        let detail = failed
            .iter()
            .map(|(id, reason)| format!("{id}: {reason}"))
            .collect::<Vec<_>>()
            .join("; ");
        let detail = if rollback == 0 {
            detail
        } else {
            format!("{detail}; rolled back {rollback} copied file(s)")
        };
        return fail(5, detail);
    }
    let report = serde_json::json!({
        "kind": "gearport-migrate-commit-report",
        "ok": true,
        "sandbox": sandbox.display().to_string(),
        "target": target.display().to_string(),
        "backups": if copied.is_empty() { None } else { Some(backups.display().to_string()) },
        "copied": copied,
    });
    match serde_json::to_string_pretty(&report) {
        Ok(json) => response(true, 0, json, None),
        Err(e) => fail(2, e.to_string()),
    }
}

/// Execute one import-wizard request. Blocking filesystem work; callers off
/// the async runtime should run it on a blocking thread.
#[must_use]
pub fn execute(request: MigrateRequest) -> MigrateResponse {
    match request {
        MigrateRequest::Detect { source } => detect_source(source),
        MigrateRequest::DetectBoth => detect_both(),
        MigrateRequest::Plan { source } => plan_step(source),
        MigrateRequest::Apply {
            source,
            sandbox,
            force,
        } => apply_step(source, &sandbox, force),
        MigrateRequest::Verify { sandbox } => verify_step(&sandbox),
        MigrateRequest::Commit { dir } => commit(&dir),
        MigrateRequest::Rollback { sandbox } => rollback_step(&sandbox),
        MigrateRequest::Status { sandbox } => status_step(&sandbox),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_sandbox_manifest_is_a_typed_failure() {
        let dir =
            std::env::temp_dir().join(format!("gearport-ui-no-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let reply = execute(MigrateRequest::Status {
            sandbox: dir.display().to_string(),
        });
        assert!(!reply.ok);
        assert_eq!(reply.exit_code, 2);
        assert!(reply.json.is_empty());
        assert!(reply.error.is_some());
    }

    #[test]
    fn status_reads_a_written_rollback_manifest() {
        let dir = std::env::temp_dir().join(format!("gearport-ui-manifest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let manifest = gearport_migrate::rollback_manifest::RollbackManifest {
            kind: gearport_migrate::rollback_manifest::ROLLBACK_MANIFEST_KIND.to_string(),
            schema_version: 1,
            plan_sha256: "a".repeat(64),
            sandbox: dir.display().to_string(),
            created_at: "2026-12-28T00:00:00Z".to_string(),
            status: gearport_migrate::rollback_manifest::STATUS_APPLIED.to_string(),
            entries: Vec::new(),
        };
        gearport_migrate::rollback_manifest::write_manifest(&dir, &manifest)
            .expect("write manifest");
        let reply = execute(MigrateRequest::Status {
            sandbox: dir.display().to_string(),
        });
        assert!(reply.ok, "{reply:?}");
        let value: serde_json::Value =
            serde_json::from_str(&reply.json).expect("manifest json parses");
        assert_eq!(value["status"], "applied");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn verify_without_apply_state_is_exit_two() {
        let dir = std::env::temp_dir().join(format!("gearport-ui-no-state-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let reply = execute(MigrateRequest::Verify {
            sandbox: dir.display().to_string(),
        });
        assert!(!reply.ok);
        assert_eq!(reply.exit_code, 2);
    }

    #[test]
    fn detect_both_reports_a_json_report_even_when_no_source_exists() {
        let reply = execute(MigrateRequest::DetectBoth);
        assert!(!reply.json.is_empty());
        let value: serde_json::Value =
            serde_json::from_str(&reply.json).expect("detect json parses");
        assert_eq!(value["kind"], "gearport-migration-detection");
    }

    /// A demo-plan sandbox is applied, then committed into the target
    /// directory: the applied files land in the target, the old files are
    /// backed up.
    #[test]
    fn commit_applies_a_verified_sandbox_into_the_target() {
        let sandbox = tempfile::tempdir().expect("sandbox");
        let target = tempfile::tempdir().expect("target");
        // An old file at one target path, to prove the backup works.
        let old = target.path().join("settings").join("autostart.json");
        std::fs::create_dir_all(old.parent().unwrap()).expect("old dir");
        std::fs::write(&old, b"old").expect("old file");

        let plan_file = std::env::temp_dir().join(format!(
            "gearport-ui-commit-plan-{}.json",
            std::process::id()
        ));
        std::fs::write(&plan_file, gearport_migrate::sandbox::demo_plan().to_string())
            .expect("plan file");
        let options = gearport_migrate::sandbox::ApplyOptions {
            force: true,
            max_age_hours: 24.0,
        };
        gearport_migrate::sandbox::apply_sandbox(&plan_file, sandbox.path(), &options)
            .expect("sandbox apply");
        let _ = std::fs::remove_file(&plan_file);

        let reply = commit_into(sandbox.path(), target.path());
        assert!(reply.ok, "{reply:?}");
        for entry in ["profiles/main/profile.json", "profiles/main/dpi.json"] {
            assert!(
                target.path().join(entry).is_file(),
                "{entry} not committed"
            );
        }
        // The old file was backed up before the commit replaced it.
        let backups = target.path().join(".gearport").join("backups");
        let mut found = false;
        if let Ok(entries) = std::fs::read_dir(backups) {
            for entry in entries.flatten() {
                found |= entry
                    .path()
                    .join("settings/autostart.json")
                    .is_file();
            }
        }
        assert!(found, "old file was not backed up");
    }

    /// Committing a sandbox without a verified apply is refused before
    /// anything is written.
    #[test]
    fn commit_refuses_a_sandbox_that_was_never_applied() {
        let sandbox = tempfile::tempdir().expect("sandbox");
        let target = tempfile::tempdir().expect("target");
        let reply = commit_into(sandbox.path(), target.path());
        assert!(!reply.ok);
        assert_eq!(reply.exit_code, 2);
        assert!(reply.error.is_some());
    }

    /// Частичный сбой Commit не оставляет смешанную рабочую
    /// конфигурацию: скопированные файлы откатываются - бэкап
    /// восстанавливается, файл без бэкапа удаляется.
    #[test]
    fn commit_rolls_back_copied_files_on_partial_failure() {
        let sandbox = tempfile::tempdir().expect("sandbox");
        let target = tempfile::tempdir().expect("target");
        // Старый файл в целевой директории: бэкап должен быть
        // восстановлен после отката.
        let old = target.path().join("profiles").join("main").join("profile.json");
        std::fs::create_dir_all(old.parent().unwrap()).expect("old dir");
        std::fs::write(&old, b"old").expect("old file");
        // Каталог на пути третьего пункта плана ломает его запись
        // и запускает откат.
        std::fs::create_dir_all(target.path().join("settings")).expect("settings dir");
        std::fs::create_dir(target.path().join("settings").join("autostart.json"))
            .expect("blocking dir");

        let plan_file = std::env::temp_dir().join(format!(
            "gearport-ui-rollback-plan-{}.json",
            std::process::id()
        ));
        std::fs::write(&plan_file, gearport_migrate::sandbox::demo_plan().to_string())
            .expect("plan file");
        let options = gearport_migrate::sandbox::ApplyOptions {
            force: true,
            max_age_hours: 24.0,
        };
        gearport_migrate::sandbox::apply_sandbox(&plan_file, sandbox.path(), &options)
            .expect("sandbox apply");
        let _ = std::fs::remove_file(&plan_file);

        let reply = commit_into(sandbox.path(), target.path());
        assert!(!reply.ok, "{reply:?}");
        assert_eq!(reply.exit_code, 5);
        // Откат вернул старый файл из бэкапа.
        assert_eq!(std::fs::read(&old).expect("read restored"), b"old");
        // Файл, скопированный без бэкапа, удалён из целей.
        assert!(!target.path().join("profiles/main/dpi.json").exists());
        // Каталог-блокатор не тронут: он вне области отката.
        assert!(target.path().join("settings/autostart.json").is_dir());
    }
}
