//! `detect` orchestration: the [`DetectionReport`] of the migration contract
//! Appendix A (`docs/specs/migrate-contract.md`).
//!
//! WP7 scope: install detection, SQLite header facts, SHA-256 digests, and
//! the backup path ([`crate::backup`]). Blob-level JSON validation — the
//! `profiles`/`known_devices` counts inside `data.file` — is deferred to the
//! plan stage and is therefore absent from this report; the contract reserves
//! the fields for it. No secret value can reach the JSON: the sections carry
//! paths, sizes, digests, version strings, and whitelisted registry flags
//! only ([`crate::secrets`], [`crate::lgs`]).

use serde::Serialize;

use crate::{ghub, lgs, timestamp};

/// Which sources [`DetectionReport::detect`] probes.
#[derive(Copy, Clone, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum Source {
    /// G HUB only.
    Ghub,
    /// LGS only.
    Lgs,
    /// Both (default).
    Both,
}

/// Silent-mode registry markers of the LGS HKCU key (contract Appendix A).
#[derive(Debug, Serialize)]
pub struct SilentModeMarkers {
    /// `Analytics` DWORD value (0 = default/off).
    pub analytics: u32,
    /// `AnalyticsFirstTime` DWORD value (0 = default/off).
    pub analytics_first_time: u32,
}

/// The detection report. Field names follow the contract Appendix A; the
/// sections carry additive fields (sizes, digests, header facts) for the
/// WP7 scope.
#[derive(Debug, Serialize)]
pub struct DetectionReport {
    /// Protocol version, always `1`.
    pub schema_version: u8,
    /// Discriminator, always `"gearport-migration-detection"`.
    pub kind: &'static str,
    /// UTC generation time, RFC 3339.
    pub generated_at: String,
    /// G HUB section.
    pub ghub: ghub::GhubDetection,
    /// LGS section.
    pub lgs: lgs::LgsDetection,
    /// True when both sources are present: the same setup can be imported
    /// from either, so the user must pick one (`--source`) before planning.
    pub conflict_ghub_lgs: bool,
    /// Silent-mode markers from the LGS HKCU key.
    pub silent_mode_markers: SilentModeMarkers,
}

impl DetectionReport {
    /// Run detection. Read-only: no file is written anywhere.
    #[must_use]
    pub fn detect(source: Source) -> Self {
        let ghub = match source {
            Source::Ghub | Source::Both => ghub::detect(),
            Source::Lgs => ghub::GhubDetection::not_probed(),
        };
        let lgs = match source {
            Source::Lgs | Source::Both => lgs::detect(),
            Source::Ghub => lgs::LgsDetection::not_probed(),
        };
        Self {
            schema_version: 1,
            kind: "gearport-migration-detection",
            generated_at: timestamp::utc_now(),
            conflict_ghub_lgs: ghub.present && lgs.present,
            silent_mode_markers: SilentModeMarkers {
                analytics: lgs.analytics.unwrap_or(0),
                analytics_first_time: lgs.analytics_first_time.unwrap_or(0),
            },
            ghub,
            lgs,
        }
    }

    /// Serialize to pretty JSON.
    pub fn to_json(&self) -> serde_json::Result<String> {
        serde_json::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        detect::{DetectionReport, SilentModeMarkers, Source},
        ghub::GhubDetection,
        lgs::LgsDetection,
        timestamp,
    };

    /// An empty-world report: nothing installed, nothing probed.
    fn empty_report() -> DetectionReport {
        DetectionReport {
            schema_version: 1,
            kind: "gearport-migration-detection",
            generated_at: timestamp::utc_now(),
            ghub: GhubDetection::not_probed(),
            lgs: LgsDetection::not_probed(),
            conflict_ghub_lgs: false,
            silent_mode_markers: SilentModeMarkers {
                analytics: 0,
                analytics_first_time: 0,
            },
        }
    }

    #[test]
    fn empty_report_shape() {
        let json = empty_report().to_json().expect("serialize");
        let value: serde_json::Value = serde_json::from_str(&json).expect("parse");
        assert_eq!(value["schema_version"], 1);
        assert_eq!(value["kind"], "gearport-migration-detection");
        assert_eq!(value["ghub"]["present"], false);
        assert_eq!(value["lgs"]["present"], false);
        assert_eq!(value["conflict_ghub_lgs"], false);
        assert_eq!(value["silent_mode_markers"]["analytics"], 0);
        assert_eq!(value["silent_mode_markers"]["analytics_first_time"], 0);
    }

    #[test]
    fn json_carries_no_secret_shaped_tokens() {
        // The report must never carry a secret-shaped key name, even when
        // paths or names are synthetic.
        let json = empty_report().to_json().expect("serialize").to_lowercase();
        for token in [
            "serial",
            "token",
            "hostid",
            "credential",
            "password",
            "apikey",
            "privatekey",
        ] {
            assert!(!json.contains(token), "JSON must not contain {token}");
        }
    }

    #[test]
    fn source_enum_cli_surface() {
        // The CLI surface is `--source ghub|lgs|both` (clap ValueEnum).
        use clap::ValueEnum;
        let variants = Source::value_variants();
        assert!(variants.contains(&Source::Ghub));
        assert!(variants.contains(&Source::Lgs));
        assert!(variants.contains(&Source::Both));
        assert_eq!(Source::from_str("ghub", false), Ok(Source::Ghub));
        assert_eq!(Source::from_str("lgs", false), Ok(Source::Lgs));
        assert_eq!(Source::from_str("both", false), Ok(Source::Both));
        Source::from_str("nope", false).expect_err("invalid variant must not parse");
    }
}
