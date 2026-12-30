//! Vendor-disable request handling inside the agent process.
//!
//! `execute` is the single entry the agent's IPC server calls for
//! `Agent::run_guard`: it answers the vendor service/process/autostart
//! whitelist and journal defined by `gearport-guard`. The host effects go
//! through the whitelist's own backends — `ScVendorBackend` (the registry
//! `Start` writes and `taskkill`) on Windows and `MemoryBackend` in
//! tests — so every step stays exercisable without a host.
//!
//! The confirmation gate is the first decision of every write: a mutating
//! request whose `confirm` is `false` is refused before any host effect,
//! and a read never mutates. A host that is not Windows answers
//! `Unsupported`.
//!
//! The apply records its rollback journal before the first write and
//! persists it atomically as `vendor-journal.json` under the agent's data
//! directory; the rollback walks that record in reverse, restoring each
//! value exactly as the apply saw it.
//!
//! Returns the versioned JSON report shape (`kind` + `schema_version`)
//! like the other agent handlers do, but a refusal carries an empty
//! report by design.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use openlogi_ipc::{GuardCommandError, GuardRequest, GuardResponse};
use serde_json::{Map, Value, json};

use gearport_guard::{
    ApplyError, HKCU_RUN, RollbackValue, SetValueError, VendorAction, VendorBackend, VendorJournal,
    VendorJournalEntry, VendorPlan, apply_plan, journal_for, vendor_rollback,
};

#[cfg(windows)]
use gearport_guard::{ScVendorBackend, sc::observe};

/// The journal file the apply persists, under the agent's data directory.
const JOURNAL_FILE: &str = "vendor-journal.json";

/// The version of the JSON reports this module emits.
const GUARD_JSON_SCHEMA_VERSION: u32 = 1;

/// Run one vendor-disable request. Blocking host work; callers on an async
/// runtime run it on a blocking thread (the agent server does).
#[must_use]
#[expect(
    clippy::needless_pass_by_value,
    reason = "the IPC server owns the request; taking it by value matches the handler contract"
)]
pub fn execute(request: GuardRequest) -> GuardResponse {
    match request {
        GuardRequest::Scan => scan(),
        GuardRequest::Apply { confirm } => {
            if !confirm {
                return refusal(GuardCommandError::ConfirmationRequired);
            }
            apply()
        }
        GuardRequest::Rollback { confirm } => {
            if !confirm {
                return refusal(GuardCommandError::ConfirmationRequired);
            }
            rollback()
        }
    }
}

/// The whitelist scan against this host, or `NotFound` when the host
/// names nothing: the whitelist is the answer, never a guess.
#[cfg(windows)]
fn scan() -> GuardResponse {
    let observed = match observe() {
        Ok(observed) => observed,
        Err(error) => return refusal(set_value_error(&error)),
    };
    match plan_for(
        &observed.services,
        &observed.processes,
        &observed.run_values,
    ) {
        Ok(plan) => success(&scan_report(&plan)),
        Err(error) => refusal(error),
    }
}

/// The fresh plan applied and journaled against this host.
#[cfg(windows)]
fn apply() -> GuardResponse {
    let path = match journal_path() {
        Ok(path) => path,
        Err(error) => return refusal(error),
    };
    let observed = match observe() {
        Ok(observed) => observed,
        Err(error) => return refusal(set_value_error(&error)),
    };
    let plan = match plan_for(
        &observed.services,
        &observed.processes,
        &observed.run_values,
    ) {
        Ok(plan) => plan,
        Err(error) => return refusal(error),
    };
    match apply_and_persist(&mut ScVendorBackend, &plan, &path) {
        Ok(journal) => success(&journal_report("apply", &journal)),
        Err(error) => refusal(error),
    }
}

/// The newest journal record rolled back against this host, exactly.
#[cfg(windows)]
fn rollback() -> GuardResponse {
    match journal_path().and_then(|path| rollback_from_journal(&path, &mut ScVendorBackend)) {
        Ok(journal) => success(&journal_report("rollback", &journal)),
        Err(error) => refusal(error),
    }
}

/// The data directory's journal path; the host that cannot resolve one
/// cannot record a rollback, so the error is this step's contract.
#[cfg(windows)]
fn journal_path() -> Result<PathBuf, GuardCommandError> {
    openlogi_core::paths::data_dir()
        .map(|dir| dir.join(JOURNAL_FILE))
        .map_err(|error| GuardCommandError::Host {
            kind: "host".into(),
            message: format!("could not resolve the data directory: {error}"),
        })
}

/// Observations not whitelisted: the plan scan names, or `NotFound` when
/// the whitelist sees nothing to do.
fn plan_for(
    services: &BTreeMap<String, u32>,
    processes: &[String],
    run_values: &BTreeMap<String, String>,
) -> Result<VendorPlan, GuardCommandError> {
    let plan = VendorPlan::build(services, processes, run_values, HKCU_RUN).map_err(|error| {
        GuardCommandError::Host {
            kind: "service".into(),
            message: error.to_string(),
        }
    })?;
    if plan.actions.is_empty() {
        return Err(GuardCommandError::NotFound);
    }
    Ok(plan)
}

/// Snapshot the plan's previous values, persist the record, then apply:
/// the file must exist before the first write, so a failed apply still
/// rolls back exactly (§9.4).
fn apply_and_persist(
    backend: &mut dyn VendorBackend,
    plan: &VendorPlan,
    path: &Path,
) -> Result<VendorJournal, GuardCommandError> {
    let journal = journal_for(backend, plan).map_err(|error| apply_error(&error))?;
    persist_journal(&journal, path).map_err(|error| GuardCommandError::Journal {
        message: error.to_string(),
    })?;
    apply_plan(backend, plan).map_err(|error| apply_error(&error))?;
    Ok(journal)
}

/// Reads the newest journal and restores each record in reverse, exactly
/// as the apply saw it; a missing or unreadable record is a `Journal`
/// error, not a `Host` one.
fn rollback_from_journal(
    path: &Path,
    backend: &mut dyn VendorBackend,
) -> Result<VendorJournal, GuardCommandError> {
    let journal = read_journal(path)?;
    if journal.entries.is_empty() {
        return Err(GuardCommandError::Journal {
            message: "the journal records nothing to roll back".into(),
        });
    }
    vendor_rollback(&journal, backend).map_err(|error| apply_error(&error))?;
    Ok(journal)
}

/// Reads the journal at `path`; the record is the contract, so its failure
/// is `Journal`, never `Host`.
fn read_journal(path: &Path) -> Result<VendorJournal, GuardCommandError> {
    let text = std::fs::read_to_string(path).map_err(|error| GuardCommandError::Journal {
        message: format!("{}: {error}", path.display()),
    })?;
    serde_json::from_str(&text).map_err(|error| GuardCommandError::Journal {
        message: format!("{}: {error}", path.display()),
    })
}

/// Writes `journal` to `path` atomically: the bytes land beside the file
/// and the rename replaces the record, so a reader never sees a half
/// journal.
fn persist_journal(journal: &VendorJournal, path: &Path) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(journal)?;
    let staged = path.with_extension("tmp");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match std::fs::write(&staged, &text).and_then(|()| std::fs::rename(&staged, path)) {
        Ok(()) => Ok(()),
        Err(error) => {
            let _ = std::fs::remove_file(&staged);
            Err(error)
        }
    }
}

/// The backend's refusal as a `Host` error: `taskkill`, `service`, or the
/// value's own name says which surface failed.
fn set_value_error(error: &SetValueError) -> GuardCommandError {
    let kind = match error.name.as_str() {
        "taskkill" => "process",
        "service" => "service",
        _ => "autostart",
    };
    GuardCommandError::Host {
        kind: kind.into(),
        message: error.reason.clone(),
    }
}

/// A failed phase (snapshot, apply, rollback) as a `Host` error: the
/// action's verb says which surface failed.
fn apply_error(error: &ApplyError) -> GuardCommandError {
    let kind = if error.action.starts_with("kill") {
        "process"
    } else if error.action.contains("HKCU") {
        "autostart"
    } else {
        "service"
    };
    GuardCommandError::Host {
        kind: kind.into(),
        message: error.to_string(),
    }
}

/// `kind` + `schema_version` in front of the step's fields: every report
/// this module emits names itself and the schema it was written against.
fn versioned(kind: &str, fields: Map<String, Value>) -> Value {
    let mut report = Map::new();
    report.insert("kind".into(), json!(kind));
    report.insert("schema_version".into(), json!(GUARD_JSON_SCHEMA_VERSION));
    report.extend(fields);
    Value::Object(report)
}

/// A served response carrying `report`.
fn success(report: &Value) -> GuardResponse {
    GuardResponse {
        ok: true,
        json: report.to_string(),
        error: None,
    }
}

fn refusal(error: GuardCommandError) -> GuardResponse {
    GuardResponse {
        ok: false,
        json: String::new(),
        error: Some(error),
    }
}

/// The scan report: the plan entries the whitelist names on this host.
fn scan_report(plan: &VendorPlan) -> Value {
    let mut fields = Map::new();
    fields.insert(
        "actions".into(),
        Value::Array(plan.actions.iter().map(action_json).collect()),
    );
    versioned("scan", fields)
}

/// The apply/rollback report: the journal records the step read or wrote.
fn journal_report(kind: &str, journal: &VendorJournal) -> Value {
    let mut fields = Map::new();
    fields.insert(
        "journal".into(),
        Value::Array(journal.entries.iter().map(entry_json).collect()),
    );
    versioned(kind, fields)
}

/// One plan action as a report object.
fn action_json(action: &VendorAction) -> Value {
    match action {
        VendorAction::DisableService { name } => json!({
            "kind": "disable-service",
            "name": name,
        }),
        VendorAction::KillProcess { image } => json!({
            "kind": "kill-process",
            "name": image,
        }),
        VendorAction::RemoveRunValue {
            key,
            name,
            previous,
        } => json!({
            "kind": "remove-run-value",
            "key": key,
            "name": name,
            "previous": previous,
        }),
    }
}

/// One journal record as a report object.
fn entry_json(entry: &VendorJournalEntry) -> Value {
    json!({
        "kind": entry.kind,
        "key": entry.key,
        "name": entry.name,
        "previous": previous_json(entry.previous.as_ref()),
    })
}

/// The record's previous value, typed as it was observed.
fn previous_json(previous: Option<&RollbackValue>) -> Value {
    match previous {
        Some(RollbackValue::Dword(start)) => json!({"kind": "dword", "value": start}),
        Some(RollbackValue::Text(text)) => json!({"kind": "text", "value": text}),
        Some(RollbackValue::Absent) => json!({"kind": "absent"}),
        None => Value::Null,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gearport_guard::VendorMemoryBackend;

    /// A Logitech-shaped host observation: one disableable service, one
    /// running vendor process, one autostart value.
    fn observation() -> (BTreeMap<String, u32>, Vec<String>, BTreeMap<String, String>) {
        let mut services = BTreeMap::new();
        services.insert("LGHUBUpdaterService".into(), 2u32);
        let processes = vec!["lghub.exe".to_string()];
        let mut run_values = BTreeMap::new();
        run_values.insert("LGHUB".into(), r"C:\Logi\lghub.exe".to_string());
        (services, processes, run_values)
    }

    #[test]
    fn a_write_without_confirmation_is_refused_before_any_host_effect() {
        let response = execute(GuardRequest::Apply { confirm: false });
        assert!(!response.ok);
        assert_eq!(
            response.error,
            Some(GuardCommandError::ConfirmationRequired)
        );

        let response = execute(GuardRequest::Rollback { confirm: false });
        assert!(!response.ok);
        assert_eq!(
            response.error,
            Some(GuardCommandError::ConfirmationRequired)
        );
    }

    #[test]
    fn an_empty_scan_is_not_found_and_an_observed_host_builds_a_plan() {
        let error =
            plan_for(&BTreeMap::new(), &[], &BTreeMap::new()).expect_err("пустое наблюдение");
        assert_eq!(error, GuardCommandError::NotFound);
        let (services, processes, run_values) = observation();
        let plan = plan_for(&services, &processes, &run_values).expect("план");
        assert_eq!(plan.actions.len(), 3);
        let report = scan_report(&plan);
        assert_eq!(report.get("kind"), Some(&json!("scan")));
        assert_eq!(
            report.get("schema_version"),
            Some(&json!(GUARD_JSON_SCHEMA_VERSION))
        );
        assert_eq!(
            report
                .get("actions")
                .and_then(Value::as_array)
                .map(Vec::len),
            Some(3)
        );
    }

    #[test]
    fn apply_persists_the_journal_and_rollback_restores_exact_values() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(JOURNAL_FILE);
        let mut backend = VendorMemoryBackend::empty();
        backend.observe_service("LGHUBUpdaterService", 2);
        backend.run_value(HKCU_RUN, "LGHUB", r"C:\Logi\lghub.exe");
        let (services, processes, run_values) = observation();
        let plan = plan_for(&services, &processes, &run_values).expect("план");

        let journal = apply_and_persist(&mut backend, &plan, &path).expect("применение");
        assert_eq!(backend.peek_service("LGHUBUpdaterService"), Some(4));
        assert!(backend.peek_run_value(HKCU_RUN, "LGHUB").is_none());
        // Запись на диске - тот же журнал, что и в памяти.
        assert_eq!(read_journal(&path).expect("чтение журнала"), journal);

        let rolled = rollback_from_journal(&path, &mut backend).expect("откат");
        assert_eq!(rolled, journal);
        assert_eq!(
            backend.peek_service("LGHUBUpdaterService"),
            Some(2),
            "EXACT-возврат `Start`"
        );
        assert_eq!(
            backend.peek_run_value(HKCU_RUN, "LGHUB").as_deref(),
            Some(r"C:\Logi\lghub.exe"),
            "EXACT-возврат `Run`"
        );
    }

    #[test]
    fn a_rollback_without_a_record_refuses_before_touching_the_host() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join(JOURNAL_FILE);
        let mut backend = VendorMemoryBackend::empty();
        backend.observe_service("LGHUBUpdaterService", 2);
        let error = rollback_from_journal(&path, &mut backend).expect_err("нет журнала");
        assert!(matches!(error, GuardCommandError::Journal { .. }));
        assert_eq!(backend.peek_service("LGHUBUpdaterService"), Some(2));
    }
}
