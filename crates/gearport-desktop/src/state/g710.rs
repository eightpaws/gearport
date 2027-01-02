//! G710+ control state: the agent's versioned JSON report as a typed view,
//! and the confirmation gate as an issue the panel can render.
//!
//! The agent answers [`gearport_ipc::Agent::run_g710`] with a versioned JSON
//! report (`kind` + `schema_version` + the step's payload). The GUI never
//! parses raw frames itself: it reads the report fields this module exposes,
//! so a schema bump is a change here and nowhere else.

use gearport_device_registry::g710::{G710_DRIVER_ID, G710_PRODUCT_ID};
use gearport_ipc::{G710CommandError, G710Response};
use serde_json::Value;

use super::DeviceRecord;

/// Which `DeviceRecord` is the G710+ (046d:c24d). One owner for both the
/// Home grouping and the panel gating: the snapshot supplies the
/// driver family (`G710_DRIVER_ID`), falling back to the raw product key
/// for a record that never carried one.
#[must_use]
pub fn is_g710_record(record: &DeviceRecord) -> bool {
    if record.driver_id.as_deref() == Some(G710_DRIVER_ID) {
        return true;
    }
    record.model_key == format!("raw:{G710_PRODUCT_ID:04x}")
}

/// One parsed agent report: the readable slice of a `Status`, `Backup`, or
/// write report. `None` fields are fields the agent did not report.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct G710Report {
    /// The `kind` the report names itself with (`gearport-g710-status`, …).
    pub kind: Option<String>,
    /// The device's own name, as the probe read it.
    pub device_name: Option<String>,
    /// The LED nibble as the wire byte answers it (hex, shift not removed).
    pub leds: Option<String>,
    /// The backlight brightness as the GET answered it (hex, `0xNN`).
    pub backlight: Option<String>,
    /// The game-mode state as a lowercase label (`on`/`off`).
    pub game_mode: Option<String>,
    /// How many M-keys the keyboard reports lit.
    pub m_keys_lit: Option<u32>,
    /// The agent's notes about the read or write.
    pub notes: Vec<String>,
    /// Whether a write session rolled its steps back.
    pub rolled_back: Option<bool>,
    /// How many steps a rollback took.
    pub rollback_steps: Option<usize>,
}

impl G710Report {
    /// Parse one report JSON into the typed view, or `None` when the payload
    /// is not a G710+ report at all.
    #[must_use]
    pub fn parse(json: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(json).ok()?;
        let text = |field: &str| {
            value
                .get(field)
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let array = |field: &str| {
            value
                .get(field)
                .and_then(Value::as_array)
                .map_or_default(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect()
                })
        };
        let count = |field: &str| {
            value.get(field).and_then(Value::as_array).map(Vec::len)
        };
        Some(Self {
            kind: text("kind"),
            device_name: text("device_name"),
            leds: text("leds"),
            backlight: text("backlight"),
            game_mode: text("game_mode"),
            m_keys_lit: value
                .get("m_keys_lit")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok()),
            notes: array("notes"),
            rolled_back: value.get("rolled_back").and_then(Value::as_bool),
            rollback_steps: count("rollback"),
        })
    }
}

/// Why a `run_g710` request did not come back served: the agent's refusal
/// (there is no agent-side "unreachable" variant; a dead agent never answers).
/// Each variant has one label key the panel renders.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum G710Issue {
    /// The write needs the user's confirmation before it is sent again.
    ConfirmationRequired,
    /// The live G710+ control transport is not available on this host.
    Unsupported,
    /// A rollback was asked for, but the agent recorded no pre-state to restore.
    NoSavedState,
    /// The device could not be reached or opened.
    Device {
        /// The transport's reason.
        message: String,
    },
    /// The payload could not be encoded into a feature frame.
    Encoding {
        /// The encoder's reason.
        message: String,
    },
    /// The device refused or failed a write the plan accepted.
    Write {
        /// The transport's reason.
        message: String,
    },
}

impl G710Issue {
    /// The catalog key of this issue's label.
    #[must_use]
    pub fn label_key(&self) -> &'static str {
        match self {
            Self::ConfirmationRequired => "g710.issue_confirmation_required",
            Self::Unsupported => "g710.issue_unsupported",
            Self::NoSavedState => "g710.issue_no_saved_state",
            Self::Device { .. } => "g710.issue_device",
            Self::Encoding { .. } => "g710.issue_encoding",
            Self::Write { .. } => "g710.issue_write",
        }
    }

    /// The interpolated reason, when the issue carries one.
    #[must_use]
    pub fn message(&self) -> Option<&str> {
        match self {
            Self::Device { message } | Self::Encoding { message } | Self::Write { message } => {
                Some(message)
            }
            Self::ConfirmationRequired | Self::Unsupported | Self::NoSavedState => None,
        }
    }
}

/// Map one agent answer to the issue the GUI shows, if any.
#[must_use]
pub fn issue_of(response: &G710Response) -> Option<G710Issue> {
    match &response.error {
        Some(G710CommandError::ConfirmationRequired) => Some(G710Issue::ConfirmationRequired),
        Some(G710CommandError::Unsupported) => Some(G710Issue::Unsupported),
        Some(G710CommandError::NoSavedState) => Some(G710Issue::NoSavedState),
        Some(G710CommandError::Device { message }) => {
            Some(G710Issue::Device { message: message.clone() })
        }
        Some(G710CommandError::Encoding { message }) => {
            Some(G710Issue::Encoding { message: message.clone() })
        }
        Some(G710CommandError::Write { message }) => {
            Some(G710Issue::Write { message: message.clone() })
        }
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The fixture is the exact shape `gearport-agent-core::g710` writes for a
    /// `Status` reply: `kind` + `schema_version` + the pre-state fields.
    const STATUS_JSON: &str = r#"{"kind":"gearport-g710-status","schema_version":1,"device_name":"Logitech G710+","leds":"30","backlight":"0x08","mapping":null,"game_mode":"off","m_keys_lit":2,"notes":["probe ok"],"frames":[]}"#;

    #[test]
    fn g710_report_reads_the_agent_status_fields() {
        let report = G710Report::parse(STATUS_JSON).expect("the fixture is a G710+ report");
        assert_eq!(report.kind.as_deref(), Some("gearport-g710-status"));
        assert_eq!(report.device_name.as_deref(), Some("Logitech G710+"));
        assert_eq!(report.leds.as_deref(), Some("30"));
        assert_eq!(report.backlight.as_deref(), Some("0x08"));
        assert_eq!(report.game_mode.as_deref(), Some("off"));
        assert_eq!(report.m_keys_lit, Some(2));
        assert_eq!(report.notes, vec!["probe ok".to_string()]);
    }

    #[test]
    fn g710_report_reads_the_write_rollback_fields() {
        let json = r#"{"kind":"gearport-g710-leds","schema_version":1,"pre_state":{},"steps":[],"rolled_back":true,"rollback":[{"id":1}],"cache":{}}"#;
        let report = G710Report::parse(json).expect("a write report");
        assert_eq!(report.rolled_back, Some(true));
        assert_eq!(report.rollback_steps, Some(1));
    }

    #[test]
    fn g710_issue_maps_the_confirmation_gate() {
        let response = G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::ConfirmationRequired),
        };
        let issue = issue_of(&response).expect("the refusal maps to an issue");
        assert_eq!(issue, G710Issue::ConfirmationRequired);
        assert_eq!(issue.label_key(), "g710.issue_confirmation_required");
        assert_eq!(issue.message(), None);
    }

    /// A rollback the agent cannot honor - nothing was recorded to restore -
    /// surfaces as its own issue, never as a generic device failure.
    #[test]
    fn g710_issue_maps_the_missing_rollback_record() {
        let response = G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::NoSavedState),
        };
        let issue = issue_of(&response).expect("the refusal maps to an issue");
        assert_eq!(issue, G710Issue::NoSavedState);
        assert_eq!(issue.label_key(), "g710.issue_no_saved_state");
        assert_eq!(issue.message(), None);
    }

    #[test]
    fn g710_issue_keeps_the_device_reason() {
        let response = G710Response {
            ok: false,
            json: String::new(),
            error: Some(G710CommandError::Device {
                message: "the G710+ is not connected".to_string(),
            }),
        };
        let issue = issue_of(&response).expect("the refusal maps to an issue");
        assert_eq!(
            issue,
            G710Issue::Device {
                message: "the G710+ is not connected".to_string()
            }
        );
        assert_eq!(issue.label_key(), "g710.issue_device");
    }

    /// The snapshot's driver family names a G710+ record; a record that
    /// never carried one falls back to its raw product key.
    #[test]
    fn is_g710_record_reads_the_snapshot_driver_identity() {
        use crate::state::Presence;
        use gearport_core::device::DeviceKind;

        let record = |driver_id: Option<&str>, model_key: &str| DeviceRecord {
            config_key: "test".to_string(),
            canonical_key: None,
            persistent: false,
            route_key: "test".to_string(),
            model_key: model_key.to_string(),
            model_name: "any display name".to_string(),
            display_name: "any display name".to_string(),
            asset: None,
            model_info: None,
            codename: None,
            wpid: None,
            serial_number: None,
            unit_id: [0; 4],
            driver_id: driver_id.map(str::to_string),
            registry_model_id: None,
            route: None,
            receiver_brand: None,
            capture_id: None,
            camera_pan_tilt: None,
            kind: DeviceKind::Unknown,
            capabilities: None,
            hidpp10: false,
            light_capabilities: None,
            slot: 0,
            presence: Presence::Listed(crate::state::Link::Online),
            battery: None,
            settings_revision: 0,
            stale_pairings: Vec::new(),
        };

        assert!(is_g710_record(&record(
            Some(gearport_device_registry::g710::G710_DRIVER_ID),
            "raw:ffff"
        )));
        assert!(is_g710_record(&record(None, "raw:c24d")));
        assert!(!is_g710_record(&record(None, "raw:ffff")));
    }
}