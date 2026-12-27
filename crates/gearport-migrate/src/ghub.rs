//! G HUB detection: `%LOCALAPPDATA%\LGHUB` and its `settings.db` (+ `-wal`,
//! `-shm` sidecars). Strictly read-only: only the 100-byte SQLite header is
//! parsed here; the `data.file` JSON blob (profile/device counts) is a
//! plan-stage concern (`docs/specs/migrate-contract.md` §2.1).

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{files, sqlite_hdr::SqliteHeader};

/// Detection result for one G HUB install.
#[derive(Debug, Serialize)]
pub struct GhubDetection {
    /// `settings.db` was found.
    pub present: bool,
    /// Path of `settings.db` when present.
    pub settings_db: Option<String>,
    /// Size of `settings.db` in bytes.
    pub size_bytes: Option<u64>,
    /// SHA-256 (hex) of `settings.db`.
    pub sha256: Option<String>,
    /// Size of `settings.db-wal` in bytes when present.
    pub wal_bytes: Option<u64>,
    /// SHA-256 (hex) of `settings.db-wal` when present.
    pub wal_sha256: Option<String>,
    /// Size of `settings.db-shm` in bytes when present.
    pub shm_bytes: Option<u64>,
    /// The header parsed as SQLite with a valid page size.
    pub header_ok: bool,
    /// `PRAGMA user_version` when the header parsed.
    pub user_version: Option<u32>,
    /// Committed page count when the header parsed.
    pub db_pages: Option<u64>,
    /// Page size in bytes when the header parsed.
    pub page_size: Option<u32>,
}

impl GhubDetection {
    /// Result for a host without G HUB, or when the caller asked not to probe.
    #[must_use]
    pub fn not_probed() -> Self {
        Self {
            present: false,
            settings_db: None,
            size_bytes: None,
            sha256: None,
            wal_bytes: None,
            wal_sha256: None,
            shm_bytes: None,
            header_ok: false,
            user_version: None,
            db_pages: None,
            page_size: None,
        }
    }
}

/// Detect G HUB from the host environment (`%LOCALAPPDATA%\LGHUB`).
///
/// G HUB exists only on Windows; without `LOCALAPPDATA` the result is absent.
#[must_use]
pub fn detect() -> GhubDetection {
    match std::env::var_os("LOCALAPPDATA") {
        Some(local) => detect_in(&PathBuf::from(local).join("LGHUB")),
        None => GhubDetection::not_probed(),
    }
}

/// Detect inside one G HUB directory. Read-only: no file is created, and
/// `settings.db` is only opened for reading.
#[must_use]
pub fn detect_in(lghub_dir: &Path) -> GhubDetection {
    let db = lghub_dir.join("settings.db");
    let mut detection = GhubDetection::not_probed();
    let Ok(meta) = std::fs::metadata(&db) else {
        return detection;
    };
    detection.present = true;
    detection.settings_db = Some(display(&db));
    detection.size_bytes = Some(meta.len());
    detection.sha256 = files::sha256_file(&db).ok();
    // Header first: the sidecar facts below are only meaningful for a real
    // database file.
    if let Ok(header) = SqliteHeader::open(&db) {
        detection.header_ok = true;
        detection.user_version = Some(header.user_version);
        detection.db_pages = Some(header.db_pages);
        detection.page_size = Some(header.page_size);
    }
    let wal = lghub_dir.join("settings.db-wal");
    if let Ok(meta) = std::fs::metadata(&wal) {
        detection.wal_bytes = Some(meta.len());
        detection.wal_sha256 = files::sha256_file(&wal).ok();
    }
    let shm = lghub_dir.join("settings.db-shm");
    if let Ok(meta) = std::fs::metadata(&shm) {
        detection.shm_bytes = Some(meta.len());
    }
    detection
}

fn display(path: &Path) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::detect_in;
    use crate::{files, sqlite_hdr::test_stub};

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-ghub-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn absent_directory_is_absent() {
        let dir = temp_dir("absent");
        let detection = detect_in(&dir.join("no-such-lghub"));
        assert!(!detection.present);
        assert!(detection.settings_db.is_none());
        assert!(!detection.header_ok);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn present_with_sidecars() {
        let dir = temp_dir("present");
        std::fs::write(dir.join("settings.db"), test_stub(7, 4096)).expect("db");
        std::fs::write(dir.join("settings.db-wal"), b"wal-bytes").expect("wal");
        std::fs::write(dir.join("settings.db-shm"), b"shm").expect("shm");
        let detection = detect_in(&dir);
        assert!(detection.present);
        assert!(detection.header_ok);
        assert_eq!(detection.user_version, Some(7));
        assert_eq!(detection.page_size, Some(4096));
        assert!(detection.settings_db.is_some());
        assert_eq!(detection.size_bytes, Some(100));
        assert_eq!(detection.wal_bytes, Some(9));
        assert_eq!(detection.shm_bytes, Some(3));
        let expected_db = files::sha256_file(&dir.join("settings.db")).expect("hash");
        assert_eq!(detection.sha256.as_deref(), Some(expected_db.as_str()));
        let expected_wal = files::sha256_file(&dir.join("settings.db-wal")).expect("hash");
        assert_eq!(detection.wal_sha256.as_deref(), Some(expected_wal.as_str()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn non_sqlite_file_is_present_but_header_bad() {
        let dir = temp_dir("garbage");
        std::fs::write(dir.join("settings.db"), b"definitely not sqlite").expect("db");
        let detection = detect_in(&dir);
        assert!(detection.present);
        assert!(!detection.header_ok);
        assert!(detection.user_version.is_none());
        assert!(detection.sha256.is_some(), "a hash is still reported");
        std::fs::remove_dir_all(&dir).ok();
    }
}
