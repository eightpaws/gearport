//! `gearport-migrate` CLI: read-only detection and verified backup of the two
//! Logitech configuration sources.
//!
//! Exit codes follow the migration contract (`docs/specs/migrate-contract.md`
//! §7): `0` — успеха, `2` — нет источника, `6` — бэкап не совпал по SHA-256.

use std::{path::PathBuf, process::ExitCode};

use anyhow::Context;
use clap::{Parser, Subcommand};
use gearport_migrate::{
    backup::{self, BackupReport},
    detect::{DetectionReport, Source},
    options_plus,
    plan::{self, MigrationPlan},
};

#[derive(Parser)]
#[command(
    name = "gearport-migrate",
    version,
    about = "Read-only G HUB / LGS 9.04 / Options+ detection and settings.db backup (WP7, wave 0.2)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Detect installed G HUB / LGS sources (read-only).
    Detect {
        /// Sources to probe.
        #[arg(long, value_enum, default_value = "both")]
        source: Source,
        /// Emit the DetectionReport as JSON (no secret values by design).
        #[arg(long)]
        json: bool,
    },
    /// Byte-copy settings.db + WAL/SHM with SHA-256 verification.
    /// Writes only into the destination directory; sources stay read-only.
    Backup {
        /// Destination directory (default: %TEMP%\gearport-migrate-<pid>).
        #[arg(long)]
        dest: Option<PathBuf>,
        /// Replace files that already exist in the destination directory
        /// instead of refusing.
        #[arg(long)]
        force: bool,
        /// Emit the BackupReport as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Build a read-only MigrationPlan from G HUB settings.db.
    Plan {
        /// Path to settings.db (default: %LOCALAPPDATA%\LGHUB\settings.db).
        #[arg(long)]
        db: Option<PathBuf>,
        /// Emit the MigrationPlan as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Logi Options+ read-only detection and plan (wave 0.2).
    OptionsPlus {
        #[command(subcommand)]
        action: OptionsPlusCommand,
    },
}

#[derive(Subcommand)]
enum OptionsPlusCommand {
    /// Detect Options+ footprints (read-only); NotInstalled when absent.
    Detect {
        /// Emit the detection result as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Build a read-only plan from the Options+ data directory.
    Plan {
        /// Data directory (default: %LOCALAPPDATA%\Logitech\OptionsPlus).
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Emit the OptionsPlusPlan as JSON.
        #[arg(long)]
        json: bool,
    },
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(&cli) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: &Cli) -> anyhow::Result<ExitCode> {
    match &cli.command {
        Command::Detect { source, json } => {
            let report = DetectionReport::detect(*source);
            if *json {
                println!("{}", report.to_json().context("serialize DetectionReport")?);
            } else {
                print_detect_human(&report);
            }
            if report.ghub.present || report.lgs.present {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(2))
            }
        }
        Command::Backup { dest, force, json } => {
            let ghub_dir = std::env::var_os("LOCALAPPDATA")
                .map(|local| PathBuf::from(local).join("LGHUB"))
                .context("LOCALAPPDATA is not set; G HUB exists only on Windows")?;
            let dest = dest.clone().unwrap_or_else(|| {
                std::env::temp_dir().join(format!("gearport-migrate-{}", std::process::id()))
            });
            let report = backup::backup_ghub_settings_with(&ghub_dir, &dest, *force)
                .context("backup settings.db")?;
            if *json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&report).context("serialize BackupReport")?
                );
            } else {
                print_backup_human(&report);
            }
            if report.all_verified {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(6))
            }
        }
        Command::Plan { db, json } => {
            let db = if let Some(path) = db {
                path.clone()
            } else {
                let local = std::env::var_os("LOCALAPPDATA")
                    .context("LOCALAPPDATA is not set; G HUB exists only on Windows")?;
                PathBuf::from(local).join("LGHUB").join("settings.db")
            };
            let plan = plan::plan(&db);
            if *json {
                println!("{}", plan.to_json().context("serialize MigrationPlan")?);
            } else {
                print_plan_human(&plan);
            }
            if plan.ok {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(2))
            }
        }
        Command::OptionsPlus { action } => run_options_plus(action),
    }
}

/// The wave 0.2 Options+ branch: read-only `detect` / `plan`.
fn run_options_plus(action: &OptionsPlusCommand) -> anyhow::Result<ExitCode> {
    match action {
        OptionsPlusCommand::Detect { json } => {
            let detection = options_plus::detect();
            if *json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&detection)
                        .context("serialize OptionsPlus detection")?
                );
            } else if matches!(detection, options_plus::OptionsPlus::Installed(_)) {
                println!("Options+: Installed");
                if let options_plus::OptionsPlus::Installed(install) = &detection {
                    if let Some(version) = &install.version {
                        println!("  version: {version}");
                    }
                    if let Some(dir) = &install.data_dir {
                        println!("  data:    {dir}");
                    }
                    if let Some(config) = &install.config_file {
                        println!("  config:  {config}");
                    }
                    println!("  profiles: {}", install.profile_files);
                }
            } else {
                println!("Options+: NotInstalled");
            }
            if matches!(detection, options_plus::OptionsPlus::Installed(_)) {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(2))
            }
        }
        OptionsPlusCommand::Plan { dir, json } => {
            let dir = if let Some(path) = dir {
                path.clone()
            } else {
                let local = std::env::var_os("LOCALAPPDATA")
                    .context("LOCALAPPDATA is not set; Options+ exists only on Windows")?;
                PathBuf::from(local).join("Logitech").join("OptionsPlus")
            };
            let plan = options_plus::plan(&dir);
            if *json {
                println!("{}", plan.to_json().context("serialize OptionsPlusPlan")?);
            } else {
                print_options_plus_plan_human(&plan);
            }
            if plan.ok {
                Ok(ExitCode::SUCCESS)
            } else {
                Ok(ExitCode::from(2))
            }
        }
    }
}

fn print_plan_human(plan: &MigrationPlan) {
    println!("gearport-migrate plan");
    println!("  db: {}", plan.db);
    for error in &plan.errors {
        println!("  ERROR: {error}");
    }
    println!("  devices: {}", plan.devices.len());
    println!("  profiles: {}", plan.profiles.len());
    let assignments: usize = plan.profiles.iter().map(|p| p.assignments.len()).sum();
    println!("  assignments: {assignments}");
    println!("  unmapped: {}", plan.unmapped_assignments.len());
}

fn print_detect_human(report: &DetectionReport) {
    println!("gearport-migrate detect");
    println!(
        "  G HUB: {}",
        if report.ghub.present {
            "found"
        } else {
            "not found"
        }
    );
    if let Some(db) = &report.ghub.settings_db {
        println!("    {db}");
        if let Some(size) = report.ghub.size_bytes {
            println!("    size: {size} B");
        }
        if let Some(sha) = &report.ghub.sha256 {
            println!("    sha256: {sha}");
        }
        if let Some(wal) = report.ghub.wal_bytes {
            println!("    wal: {wal} B");
        }
        if let Some(version) = report.ghub.user_version {
            println!("    user_version: {version}");
        }
        if !report.ghub.header_ok {
            println!("    WARNING: settings.db is not a readable SQLite header");
        }
    }
    println!(
        "  LGS:   {}",
        if report.lgs.present {
            "found"
        } else {
            "not found"
        }
    );
    if let Some(version) = &report.lgs.version {
        println!("    version: {version}");
    }
    if let Some(dir) = &report.lgs.install_dir {
        println!("    install: {dir}");
    }
    if let Some(dir) = &report.lgs.data_dir {
        println!("    data:    {dir}");
    }
    println!("    profiles: {}", report.lgs.profile_files);
    if report.conflict_ghub_lgs {
        println!(
            "  CONFLICT: G HUB and LGS are both present; pick one with --source before planning"
        );
    }
}

fn print_options_plus_plan_human(plan: &options_plus::OptionsPlusPlan) {
    println!("gearport-migrate options-plus plan");
    println!("  data: {}", plan.data_dir);
    for error in &plan.errors {
        println!("  ERROR: {error}");
    }
    println!("  devices: {}", plan.devices.len());
    println!("  profiles: {}", plan.profiles.len());
    println!("  assignments: {}", plan.assignments.len());
    println!("  unmapped: {}", plan.unmapped_assignments.len());
}

fn print_backup_human(report: &BackupReport) {
    println!("gearport-migrate backup");
    println!("  dest: {}", report.dest_dir);
    for entry in &report.entries {
        println!("  {} {}", entry.source, entry.backup);
        println!("    size: {} B", entry.size_bytes);
        println!("    sha256: {}", entry.sha256);
        println!(
            "    verified: {}",
            if entry.verified { "yes" } else { "NO" }
        );
    }
}
