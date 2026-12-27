//! SQLite header facts read without a SQLite stack.
//!
//! G HUB's `settings.db` is a WAL-mode SQLite database whose entire
//! configuration is one JSON blob; WP7 detection only needs the first-page
//! header: prove the file is SQLite, then read the page geometry and the
//! `user_version` schema marker. Offsets follow sqlite.org/fileformat.html and
//! were verified offline against a `PRAGMA user_version` test database, and
//! against the real G HUB database (page size 4096, 22 pages, user_version 0).

use std::{fs::File, io::Read, path::Path};

/// Size of the SQLite database header (first 100 bytes of page 1).
pub const HEADER_LEN: usize = 100;

/// Magic string every SQLite database starts with.
pub const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Failure modes of [`SqliteHeader::open`].
#[derive(Debug, thiserror::Error)]
pub enum HeaderError {
    /// The file is too short to contain a header.
    #[error("database file shorter than {HEADER_LEN} bytes")]
    TooShort,
    /// The first 16 bytes are not the SQLite magic.
    #[error("not a SQLite database: magic mismatch")]
    Magic,
    /// The page size is not a power of two in 512..=65536: corrupted or not
    /// a database.
    #[error("unsupported page size {0}")]
    PageSize(u32),
    /// I/O error while reading the header.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
}

/// Facts parsed from the database header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct SqliteHeader {
    /// Page size in bytes.
    pub page_size: u32,
    /// Committed database size in pages (may lag a live WAL).
    pub db_pages: u64,
    /// `PRAGMA user_version` marker.
    pub user_version: u32,
    /// Header byte 18: file format write version (1 legacy, 2 WAL).
    pub write_version: u8,
    /// Header byte 19: file format read version (1 legacy, 2 WAL).
    pub read_version: u8,
}

impl SqliteHeader {
    /// Read and parse the database file at `path`.
    ///
    /// The file is opened read-only; nothing is written.
    pub fn open(path: &Path) -> Result<Self, HeaderError> {
        let mut file = File::open(path)?;
        let mut header = [0u8; HEADER_LEN];
        match file.read_exact(&mut header) {
            Ok(()) => Self::parse(&header),
            // A file shorter than the header is not a database we can read.
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Err(HeaderError::TooShort),
            Err(e) => Err(HeaderError::Io(e)),
        }
    }

    /// Parse raw header bytes.
    pub fn parse(header: &[u8; HEADER_LEN]) -> Result<Self, HeaderError> {
        if header[..16] != *SQLITE_MAGIC {
            return Err(HeaderError::Magic);
        }
        // A page-size field of 1 means 65536 (SQLite convention).
        let raw_page_size = u16::from_be_bytes([header[16], header[17]]);
        let page_size = if raw_page_size == 1 {
            65536
        } else {
            u32::from(raw_page_size)
        };
        if !(512..=65536).contains(&page_size) || !page_size.is_power_of_two() {
            return Err(HeaderError::PageSize(page_size));
        }
        Ok(Self {
            page_size,
            db_pages: u64::from(u32::from_be_bytes([
                header[28], header[29], header[30], header[31],
            ])),
            user_version: u32::from_be_bytes([header[60], header[61], header[62], header[63]]),
            write_version: header[18],
            read_version: header[19],
        })
    }
}

#[cfg(test)]
pub(crate) fn test_stub(user_version: u32, page_size: u16) -> [u8; HEADER_LEN] {
    let mut header = [0u8; HEADER_LEN];
    header[..16].copy_from_slice(SQLITE_MAGIC);
    header[16..18].copy_from_slice(&page_size.to_be_bytes());
    header[60..64].copy_from_slice(&user_version.to_be_bytes());
    header
}

#[cfg(test)]
mod tests {
    use super::{HEADER_LEN, HeaderError, SQLITE_MAGIC, SqliteHeader, test_stub};

    #[test]
    fn parses_a_valid_header() {
        let header = test_stub(42, 4096);
        let parsed = SqliteHeader::parse(&header).expect("parse");
        assert_eq!(parsed.page_size, 4096);
        assert_eq!(parsed.user_version, 42);
        assert_eq!(parsed.write_version, 0);
        assert_eq!(parsed.read_version, 0);
    }

    #[test]
    fn rejects_non_sqlite_magic() {
        let mut header = test_stub(0, 4096);
        header[0] = b'X';
        assert!(matches!(
            SqliteHeader::parse(&header),
            Err(HeaderError::Magic)
        ));
    }

    #[test]
    fn rejects_non_power_of_two_page_size() {
        let header = test_stub(0, 3000);
        assert!(matches!(
            SqliteHeader::parse(&header),
            Err(HeaderError::PageSize(3000))
        ));
    }

    #[test]
    fn rejects_zero_page_size() {
        let header = test_stub(0, 0);
        assert!(matches!(
            SqliteHeader::parse(&header),
            Err(HeaderError::PageSize(0))
        ));
    }

    #[test]
    fn page_size_one_maps_to_65536() {
        let header = test_stub(7, 1);
        let parsed = SqliteHeader::parse(&header).expect("parse");
        assert_eq!(parsed.page_size, 65536);
    }

    #[test]
    fn open_reads_a_real_file() {
        let dir = std::env::temp_dir().join(format!("gearport-migrate-hdr-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create dir");
        let db = dir.join("settings.db");
        std::fs::write(&db, test_stub(9, 512)).expect("write stub");
        let parsed = SqliteHeader::open(&db).expect("open");
        assert_eq!(parsed.user_version, 9);
        assert_eq!(parsed.page_size, 512);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn open_rejects_short_file() {
        let dir =
            std::env::temp_dir().join(format!("gearport-migrate-hdr-short-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create dir");
        let db = dir.join("short.db");
        std::fs::write(&db, &SQLITE_MAGIC[..8]).expect("write short file");
        let err = SqliteHeader::open(&db).expect_err("must fail");
        assert!(matches!(err, HeaderError::TooShort), "got {err:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn header_length_is_100_bytes() {
        // The parser must not read past the documented header size.
        assert_eq!(HEADER_LEN, 100);
    }
}
