//! Backup of G HUB's `settings.db` and its WAL/SHM sidecars: byte-for-byte
//! copies with one-pass SHA-256 and re-hash verification. Writes go only to
//! the caller-chosen destination directory; sources are opened read-only.
//!
//! A copy taken while G HUB is running is not a consistent snapshot (WAL):
//! the plan stage checkpoints the private copy instead
//! (`docs/specs/migrate-contract.md` §6). This backup is for detection-time
//! preservation, not for reading.

use std::path::Path;

use serde::Serialize;

use crate::{files, timestamp};

/// One copied file and its verification.
#[derive(Debug, Serialize)]
pub struct BackupEntry {
    /// Path of the source file.
    pub source: String,
    /// Path of the copy in the destination directory.
    pub backup: String,
    /// Size in bytes.
    pub size_bytes: u64,
    /// SHA-256 (hex) of the copy; equals the streamed source digest when
    /// `verified`.
    pub sha256: String,
    /// True when the re-hashed copy matches the streamed source digest.
    pub verified: bool,
}

/// The backup report, also written as `<dest>/backup-manifest.json`.
#[derive(Debug, Serialize)]
pub struct BackupReport {
    /// Protocol version, always `1`.
    pub schema_version: u8,
    /// Discriminator.
    pub kind: &'static str,
    /// UTC creation time.
    pub created_at: String,
    /// Destination directory.
    pub dest_dir: String,
    /// One entry per copied file, `settings.db` first, then present sidecars.
    pub entries: Vec<BackupEntry>,
    /// True when every entry verified.
    pub all_verified: bool,
}

/// Failure modes of [`backup_ghub_settings`].
#[derive(Debug, thiserror::Error)]
pub enum BackupError {
    /// `settings.db` was not found in the G HUB directory.
    #[error("no settings.db in {0}")]
    NoSettingsDb(String),
    /// Refusing to overwrite an existing copy in `dest_dir` without an
    /// explicit `force` (audit finding 4: a re-run with the same `--dest`
    /// used to silently truncate the previous backup).
    #[error(
        "destination already contains {0}; refusing to overwrite - pass \
         --force to replace the existing backup"
    )]
    WouldOverwrite(String),
    /// Filesystem failure.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    /// JSON serialization failed.
    #[error("manifest serialization: {0}")]
    Json(#[from] serde_json::Error),
}

/// Files copied from the G HUB directory, in order. Only those that exist
/// are copied.
const FILES: [&str; 3] = ["settings.db", "settings.db-wal", "settings.db-shm"];

/// Copy the G HUB settings database (plus `-wal`/`-shm` when present) from
/// `ghub_dir` into `dest_dir`, verify each copy, and write
/// `backup-manifest.json`. Read-only toward the sources. Refuses to
/// overwrite files that already exist in `dest_dir` unless `force`.
pub fn backup_ghub_settings(ghub_dir: &Path, dest_dir: &Path) -> Result<BackupReport, BackupError> {
    backup_ghub_settings_with(ghub_dir, dest_dir, false)
}

/// [`backup_ghub_settings`] with an explicit `force`: `true` allows
/// [`copy_verified`] to truncate files that already exist in `dest_dir`;
/// `false` refuses with [`BackupError::WouldOverwrite`] before any copy.
pub fn backup_ghub_settings_with(
    ghub_dir: &Path,
    dest_dir: &Path,
    force: bool,
) -> Result<BackupReport, BackupError> {
    let db = ghub_dir.join("settings.db");
    if !db.is_file() {
        return Err(BackupError::NoSettingsDb(ghub_dir.display().to_string()));
    }
    if !force {
        for name in FILES {
            let dest = dest_dir.join(name);
            if dest.exists() {
                return Err(BackupError::WouldOverwrite(dest.display().to_string()));
            }
        }
    }
    std::fs::create_dir_all(dest_dir)?;
    let mut entries = Vec::new();
    for name in FILES {
        let source = ghub_dir.join(name);
        if !source.is_file() {
            continue;
        }
        let dest = dest_dir.join(name);
        let (size_bytes, sha256, verified) = files::copy_verified(&source, &dest)?;
        entries.push(BackupEntry {
            source: source.display().to_string(),
            backup: dest.display().to_string(),
            size_bytes,
            sha256,
            verified,
        });
    }
    let all_verified = entries.iter().all(|entry| entry.verified);
    let report = BackupReport {
        schema_version: 1,
        kind: "gearport-migration-backup",
        created_at: timestamp::utc_now(),
        dest_dir: dest_dir.display().to_string(),
        entries,
        all_verified,
    };
    std::fs::write(
        dest_dir.join("backup-manifest.json"),
        serde_json::to_string_pretty(&report)?,
    )?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{BackupError, backup_ghub_settings};
    use crate::{files, sqlite_hdr::test_stub};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-backup-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn copies_all_present_files_and_verifies() {
        let src = temp_dir("src");
        std::fs::write(src.join("settings.db"), test_stub(3, 4096)).expect("db");
        std::fs::write(src.join("settings.db-wal"), b"wal-bytes").expect("wal");
        let dest = temp_dir("dest");
        let report = backup_ghub_settings(&src, &dest).expect("backup");
        assert!(report.all_verified);
        assert_eq!(report.entries.len(), 2);
        assert!(report.entries[0].source.ends_with("settings.db"));
        assert_eq!(report.entries[0].size_bytes, 100);
        assert!(report.entries[1].source.ends_with("settings.db-wal"));
        assert!(dest.join("backup-manifest.json").is_file());
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dest.join("backup-manifest.json")).expect("read"),
        )
        .expect("parse manifest");
        assert_eq!(manifest["kind"], "gearport-migration-backup");
        assert_eq!(manifest["schema_version"], 1);
        let entries = manifest["entries"].as_array();
        assert_eq!(entries.map_or(0, Vec::len), 2);
        std::fs::remove_dir_all(&src).ok();
        std::fs::remove_dir_all(&dest).ok();
    }

    #[test]
    fn missing_settings_db_is_an_error() {
        let src = temp_dir("no-db");
        let dest = temp_dir("no-db-dest");
        let err = backup_ghub_settings(&src, &dest).expect_err("must fail");
        assert!(matches!(err, BackupError::NoSettingsDb(_)), "got {err:?}");
        std::fs::remove_dir_all(&src).ok();
        std::fs::remove_dir_all(&dest).ok();
    }

    #[test]
    fn sources_are_untouched() {
        let src = temp_dir("readonly");
        std::fs::write(src.join("settings.db"), test_stub(5, 4096)).expect("db");
        let before = files::sha256_file(&src.join("settings.db")).expect("hash");
        let dest = temp_dir("readonly-dest");
        backup_ghub_settings(&src, &dest).expect("backup");
        let after = files::sha256_file(&src.join("settings.db")).expect("hash");
        assert_eq!(before, after, "source must not change");
        std::fs::remove_dir_all(&src).ok();
        std::fs::remove_dir_all(&dest).ok();
    }

    #[test]
    fn existing_dest_files_are_refused_without_force() {
        let src = temp_dir("overwrite-src");
        std::fs::write(src.join("settings.db"), test_stub(3, 4096)).expect("db");
        let dest = temp_dir("overwrite-dest");
        std::fs::create_dir_all(&dest).expect("dest");
        let original = b"previous backup bytes".to_vec();
        std::fs::write(dest.join("settings.db"), &original).expect("existing file");
        let err = backup_ghub_settings(&src, &dest).expect_err("must refuse overwrite");
        assert!(matches!(err, BackupError::WouldOverwrite(_)), "got {err:?}");
        assert_eq!(
            std::fs::read(dest.join("settings.db")).expect("read"),
            original,
            "existing copy must be untouched"
        );
        // With `force` the copy replaces the file.
        let report = super::backup_ghub_settings_with(&src, &dest, true).expect("force backup");
        assert!(report.all_verified);
        assert_ne!(
            std::fs::read(dest.join("settings.db")).expect("read"),
            original,
            "force replaces the old copy"
        );
        std::fs::remove_dir_all(&src).ok();
        std::fs::remove_dir_all(&dest).ok();
    }
}
