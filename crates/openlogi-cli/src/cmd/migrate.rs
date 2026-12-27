//! `openlogi migrate` — read-only detection of the Logitech configuration
//! sources Gearport imports from (WP7).
//!
//! The probing and the report itself live in `gearport-migrate`
//! (contract: `docs/specs/migrate-contract.md` §1.1, Appendix A); this
//! module only wires the CLI surface onto it. The report is read-only by
//! construction — no file is written, and no secret value can reach the
//! output ([`gearport_migrate::secrets`]). Exit codes follow the contract
//! §7: `0` — a source was found, `2` — nothing installed.

use std::{fmt::Write as _, process::ExitCode};

use anyhow::{Context, Result};
use clap::{Args, Subcommand};
use gearport_migrate::detect::{DetectionReport, Source};

#[derive(Debug, Subcommand)]
pub enum MigrateCmd {
    /// Detect installed G HUB / LGS configuration sources (read-only).
    Detect(DetectArgs),
}

#[derive(Debug, Args)]
pub struct DetectArgs {
    /// Sources to probe.
    #[arg(long, value_enum, default_value = "both")]
    pub source: Source,
    /// Emit the DetectionReport as JSON (no secret values by design).
    #[arg(long)]
    pub json: bool,
}

impl MigrateCmd {
    /// Run the subcommand and report the process exit status.
    pub fn run(self) -> Result<ExitCode> {
        match self {
            Self::Detect(args) => detect(&args),
        }
    }
}

fn detect(args: &DetectArgs) -> Result<ExitCode> {
    let report = DetectionReport::detect(args.source);
    println!(
        "{}",
        render(&report, args.json).context("serialize DetectionReport")?
    );
    if found_any(&report) {
        Ok(ExitCode::SUCCESS)
    } else {
        // Contract §7: `2` — no source installed.
        Ok(ExitCode::from(2))
    }
}

/// The contract §7 predicate: a source counts as found when either probe
/// reported one.
fn found_any(report: &DetectionReport) -> bool {
    report.ghub.present || report.lgs.present
}

/// Render the report for stdout: pretty JSON with `--json`, a compact
/// human summary otherwise. Pure — the caller prints, so tests can assert
/// on the text without touching a terminal.
fn render(report: &DetectionReport, json: bool) -> Result<String> {
    if json {
        return report.to_json().context("serialize DetectionReport");
    }

    let mut out = String::new();
    out.push_str("openlogi migrate detect\n");
    let _ = writeln!(
        out,
        "  G HUB: {}",
        if report.ghub.present {
            "found"
        } else {
            "not found"
        }
    );
    if let Some(db) = &report.ghub.settings_db {
        let _ = writeln!(out, "    {db}");
        if let Some(size) = report.ghub.size_bytes {
            let _ = writeln!(out, "    size: {size} B");
        }
        if let Some(sha) = &report.ghub.sha256 {
            let _ = writeln!(out, "    sha256: {sha}");
        }
        if let Some(wal) = report.ghub.wal_bytes {
            let _ = writeln!(out, "    wal: {wal} B");
        }
        if let Some(version) = report.ghub.user_version {
            let _ = writeln!(out, "    user_version: {version}");
        }
        if !report.ghub.header_ok {
            out.push_str("    WARNING: settings.db is not a readable SQLite header\n");
        }
    }
    let _ = writeln!(
        out,
        "  LGS:   {}",
        if report.lgs.present {
            "found"
        } else {
            "not found"
        }
    );
    if let Some(version) = &report.lgs.version {
        let _ = writeln!(out, "    version: {version}");
    }
    if let Some(dir) = &report.lgs.install_dir {
        let _ = writeln!(out, "    install: {dir}");
    }
    if let Some(dir) = &report.lgs.data_dir {
        let _ = writeln!(out, "    data:    {dir}");
    }
    let _ = writeln!(out, "    profiles: {}", report.lgs.profile_files);
    if report.conflict_ghub_lgs {
        out.push_str(
            "  CONFLICT: G HUB and LGS are both present; pick one with \
             --source before planning\n",
        );
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use clap::{Parser, ValueEnum};
    use gearport_migrate::{detect::SilentModeMarkers, ghub::GhubDetection, lgs::LgsDetection};

    use super::super::Command;
    use super::*;

    /// The real `openlogi` parser surface, so tests exercise the shipped
    /// wiring rather than a mocked command tree.
    #[derive(Parser, Debug)]
    struct Harness {
        #[command(subcommand)]
        cmd: Command,
    }

    fn parse(args: &[&str]) -> Command {
        Harness::try_parse_from(args).expect("parse").cmd
    }

    /// A not-probed report: nothing installed, nothing probed.
    fn empty_report() -> DetectionReport {
        DetectionReport {
            schema_version: 1,
            kind: "gearport-migration-detection",
            generated_at: "2026-12-28T00:00:00Z".to_string(),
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
    fn migrate_detect_is_wired_into_the_command_tree() {
        assert!(matches!(
            parse(&["openlogi", "migrate", "detect"]),
            Command::Migrate(MigrateCmd::Detect(_))
        ));
    }

    #[test]
    fn migrate_detect_defaults_to_both_sources_and_plain_text() {
        let Command::Migrate(MigrateCmd::Detect(args)) = parse(&["openlogi", "migrate", "detect"])
        else {
            panic!("expected migrate detect");
        };
        assert_eq!(args.source, Source::Both, "default source is `both`");
        assert!(!args.json);
    }

    #[test]
    fn migrate_detect_accepts_source_and_json_flags() {
        let Command::Migrate(MigrateCmd::Detect(args)) =
            parse(&["openlogi", "migrate", "detect", "--source", "lgs", "--json"])
        else {
            panic!("expected migrate detect");
        };
        assert_eq!(args.source, Source::Lgs);
        assert!(args.json);

        let Command::Migrate(MigrateCmd::Detect(args)) =
            parse(&["openlogi", "migrate", "detect", "--source", "ghub"])
        else {
            panic!("expected migrate detect");
        };
        assert_eq!(args.source, Source::Ghub);
        assert!(!args.json);
    }

    #[test]
    fn migrate_detect_rejects_an_unknown_source() {
        Harness::try_parse_from(["openlogi", "migrate", "detect", "--source", "nope"])
            .expect_err("an unknown source must be rejected");
    }

    #[test]
    fn migrate_detect_help_discloses_the_source_and_json_flags() {
        let help = Harness::try_parse_from(["openlogi", "migrate", "detect", "--help"])
            .expect_err("help exits without probing");
        let text = help.to_string();
        assert!(text.contains("--source"), "missing --source: {text}");
        assert!(text.contains("--json"), "missing --json: {text}");
    }

    #[test]
    fn render_json_is_contract_shaped() {
        let report = empty_report();
        let json = render(&report, true).expect("JSON render");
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
    fn render_human_lists_both_sources_and_the_conflict_warning() {
        let mut report = empty_report();
        let text = render(&report, false).expect("human render");
        assert!(text.contains("G HUB: not found"), "{text}");
        assert!(text.contains("LGS:   not found"), "{text}");
        assert!(!text.contains("CONFLICT"), "{text}");

        report.ghub.present = true;
        report.lgs.present = true;
        report.conflict_ghub_lgs = true;
        let text = render(&report, false).expect("human render");
        assert!(text.contains("CONFLICT"), "{text}");
        // A conflict is only a warning in the human output; the exit code
        // decision lives in the contract predicate, tested below.
        assert!(found_any(&report));
    }

    #[test]
    fn found_any_is_the_contract_section_7_exit_predicate() {
        assert!(!found_any(&empty_report()), "nothing installed is exit 2");
        let mut report = empty_report();
        report.ghub.present = true;
        assert!(found_any(&report));
        report.ghub.present = false;
        report.lgs.present = true;
        assert!(found_any(&report));
    }

    #[test]
    fn source_values_are_the_contract_cli_surface() {
        assert!(Source::value_variants().contains(&Source::Ghub));
        assert!(Source::value_variants().contains(&Source::Lgs));
        assert!(Source::value_variants().contains(&Source::Both));
    }
}
