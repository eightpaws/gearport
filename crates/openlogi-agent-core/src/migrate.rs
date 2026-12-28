//! Migration-wizard handlers executed inside the agent process.
//!
//! The desktop import wizard is a pure IPC client; every filesystem read and
//! write for G HUB / LGS import goes through [`execute`], which wraps the
//! existing `gearport-migrate` library (`docs/specs/migrate-contract.md`).
//! Nothing here touches HID, and `Apply` only ever writes into the caller's
//! sandbox folder (the sandbox module refuses real config directories before
//! any write).

use std::path::PathBuf;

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
        MigrateRequest::Rollback { sandbox } => rollback_step(&sandbox),
        MigrateRequest::Status { sandbox } => status_step(&sandbox),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_sandbox_manifest_is_a_typed_failure() {
        let dir = std::env::temp_dir().join(format!("gearport-ui-no-manifest-{}", std::process::id()));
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
        let dir = std::env::temp_dir().join(format!(
            "gearport-ui-manifest-{}",
            std::process::id()
        ));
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
        let dir = std::env::temp_dir().join(format!(
            "gearport-ui-no-state-{}",
            std::process::id()
        ));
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
}
