//! Vendor-disable request handling inside the agent process.
//!
//! `execute` is the single entry the agent's IPC server calls for
//! `Agent::run_guard`: it answers the vendor service/process/autostart
//! whitelist and journal defined by `gearport-guard`. The host effects
//! (registry `Start` writes, `sc`/`taskkill`, `HKCU Run` removal) are not
//! wired into the agent yet, so every served step answers
//! `GuardCommandError::Unsupported` until the Windows backend lands.
//!
//! The confirmation gate is the first decision of every write: a mutating
//! request whose `confirm` is `false` is refused before any host effect,
//! and a read never mutates.
//!
//! Returns the versioned JSON report shape (`kind` + `schema_version`)
//! like the other agent handlers do, but a refusal carries an empty
//! report by design.

use openlogi_ipc::{GuardCommandError, GuardRequest, GuardResponse};

/// Run one vendor-disable request. Blocking host work; callers on an async
/// runtime run it on a blocking thread (the agent server does).
#[must_use]
pub fn execute(request: GuardRequest) -> GuardResponse {
    match request {
        // Read-only by contract: no host effect, and the whitelist scan
        // itself is not wired to `gearport-guard` yet.
        GuardRequest::Scan => refusal(GuardCommandError::Unsupported),
        GuardRequest::Apply { confirm } => {
            if !confirm {
                return refusal(GuardCommandError::ConfirmationRequired);
            }
            refusal(GuardCommandError::Host {
                kind: "apply".into(),
                message: "the guard host integration is not wired yet".into(),
            })
        }
        GuardRequest::Rollback { confirm } => {
            if !confirm {
                return refusal(GuardCommandError::ConfirmationRequired);
            }
            refusal(GuardCommandError::Host {
                kind: "rollback".into(),
                message: "the guard host integration is not wired yet".into(),
            })
        }
    }
}

fn refusal(error: GuardCommandError) -> GuardResponse {
    GuardResponse {
        ok: false,
        json: String::new(),
        error: Some(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_write_without_confirmation_is_refused_before_any_host_effect() {
        let response = execute(GuardRequest::Apply { confirm: false });
        assert!(!response.ok);
        assert_eq!(response.error, Some(GuardCommandError::ConfirmationRequired));

        let response = execute(GuardRequest::Rollback { confirm: false });
        assert!(!response.ok);
        assert_eq!(response.error, Some(GuardCommandError::ConfirmationRequired));
    }

    #[test]
    fn a_read_never_mutates_and_reports_unsupported_until_the_host_lands() {
        let response = execute(GuardRequest::Scan);
        assert!(!response.ok);
        assert_eq!(response.error, Some(GuardCommandError::Unsupported));
        assert!(response.json.is_empty());
    }
}