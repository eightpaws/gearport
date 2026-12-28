//! Read-only Write-Ahead Log frames for the WP7 plan stage.
//!
//! G HUB keeps `settings.db` in WAL mode, and the live `-wal` file is
//! *newer* than the committed database file: a plan built from the main
//! file alone would read stale configuration (verified on the live host —
//! the committed blob and the WAL-resolved blob differ). This module
//! replays the WAL exactly like a read-only SQLite connection does:
//! frames are accepted only while their salts match the WAL header and the
//! cumulative checksum matches (Fibonacci-weighted, byte order fixed by the
//! WAL magic), and a page's value is its last valid frame at or before the
//! last commit frame. Nothing is written, checkpointed, or created.
//!
//! Format references: sqlite.org/fileformat2.html §4 (WAL file format,
//! checksum algorithm, reader algorithm). The lexer was verified offline
//! against a synthetic WAL and against the live G HUB `-wal`.

use std::{fs, io, path::Path};

/// Size of the WAL file header.
const WAL_HEADER_LEN: usize = 32;
/// Size of a WAL frame header.
const FRAME_HEADER_LEN: usize = 24;
/// WAL magic for a little-endian checksum byte order.
const MAGIC_LE: u32 = 0x377f_0682;
/// WAL magic for a big-endian checksum byte order.
const MAGIC_BE: u32 = 0x377f_0683;

/// Failure modes of [`WalLog::open`].
#[derive(Debug, thiserror::Error)]
pub enum WalError {
    /// The WAL page size does not match the database page size.
    #[error("WAL page size {0} does not match the database page size {1}")]
    PageSize(u32, u32),
    /// I/O error while reading the WAL file.
    #[error("I/O: {0}")]
    Io(#[from] io::Error),
}

/// A valid WAL frame: one page image plus its page number.
#[derive(Debug, Clone)]
struct Frame {
    pgno: u32,
    page: Vec<u8>,
}

/// The parsed, validated prefix of a write-ahead log.
#[derive(Debug)]
pub struct WalLog {
    frames: Vec<Frame>,
    /// Index of the last frame that carried a commit marker, if any.
    last_commit: Option<usize>,
}

impl WalLog {
    /// Open the WAL at `path` for read-only replay.
    ///
    /// A missing file, a bad magic, or a bad header checksum yields
    /// `Ok(None)`: the caller falls back to the committed database file.
    /// A corrupt frame (salt mismatch or checksum mismatch) ends the scan;
    /// frames before it stay valid.
    pub fn open(path: &Path, db_page_size: u32) -> Result<Option<WalLog>, WalError> {
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(WalError::Io(e)),
        };
        if bytes.len() < WAL_HEADER_LEN {
            return Ok(None);
        }
        let magic = be_u32(&bytes[0..4]);
        let little = match magic {
            MAGIC_LE => true,
            MAGIC_BE => false,
            _ => return Ok(None),
        };
        let page_size = be_u32(&bytes[8..12]);
        if page_size != db_page_size {
            return Err(WalError::PageSize(page_size, db_page_size));
        }
        let salt1 = be_u32(&bytes[16..20]);
        let salt2 = be_u32(&bytes[20..24]);
        let (ck1, ck2) = (be_u32(&bytes[24..28]), be_u32(&bytes[28..32]));
        let (mut s0, mut s1) = checksum(&bytes[..24], little, 0, 0);
        if s0 != ck1 || s1 != ck2 {
            // Stale or corrupt header: treat the WAL as unusable rather than
            // guessing at its content.
            return Ok(None);
        }
        let mut frames: Vec<Frame> = Vec::new();
        let mut last_commit = None;
        let mut off = WAL_HEADER_LEN;
        let frame_len = FRAME_HEADER_LEN + page_size as usize;
        while off + frame_len <= bytes.len() {
            let fh = &bytes[off..off + FRAME_HEADER_LEN];
            let pgno = be_u32(&fh[0..4]);
            let dbsize = be_u32(&fh[4..8]);
            if be_u32(&fh[8..12]) != salt1 || be_u32(&fh[12..16]) != salt2 {
                break;
            }
            let page = &bytes[off + FRAME_HEADER_LEN..off + frame_len];
            let (ns0, ns1) = checksum(&fh[..8], little, s0, s1);
            let (ns0, ns1) = checksum(page, little, ns0, ns1);
            if ns0 != be_u32(&fh[16..20]) || ns1 != be_u32(&fh[20..24]) {
                break;
            }
            s0 = ns0;
            s1 = ns1;
            if dbsize != 0 {
                last_commit = Some(frames.len());
            }
            frames.push(Frame {
                pgno,
                page: page.to_vec(),
            });
            off += frame_len;
        }
        Ok(Some(WalLog {
            frames,
            last_commit,
        }))
    }

    /// Latest committed content of page `pgno`, when the WAL holds one.
    #[must_use]
    pub fn page(&self, pgno: u32) -> Option<&[u8]> {
        let limit = self.last_commit? + 1;
        self.frames[..limit]
            .iter()
            .rev()
            .find(|f| f.pgno == pgno)
            .map(|f| f.page.as_slice())
    }

    /// Number of valid frames scanned in the WAL.
    #[must_use]
    pub fn frame_count(&self) -> usize {
        self.frames.len()
    }

    /// Whether any frame carried a commit marker.
    #[must_use]
    pub fn has_commit(&self) -> bool {
        self.last_commit.is_some()
    }
}

fn be_u32(b: &[u8]) -> u32 {
    u32::from_be_bytes([b[0], b[1], b[2], b[3]])
}

/// The WAL cumulative checksum: Fibonacci-weighted sums of 32-bit words,
/// with the word byte order fixed by the WAL magic. `s0`/`s1` seed a
/// running checksum so frames chain across updates.
fn checksum(data: &[u8], little: bool, s0: u32, s1: u32) -> (u32, u32) {
    let mut s0 = s0;
    let mut s1 = s1;
    let mut words = data.chunks(4);
    while let (Some(a), Some(b)) = (words.next(), words.next()) {
        let x = read_u32(a, little);
        let y = read_u32(b, little);
        s0 = s0.wrapping_add(x).wrapping_add(s1);
        s1 = s1.wrapping_add(y).wrapping_add(s0);
    }
    (s0, s1)
}

fn read_u32(b: &[u8], little: bool) -> u32 {
    if little {
        u32::from_le_bytes([b[0], b[1], b[2], b[3]])
    } else {
        u32::from_be_bytes([b[0], b[1], b[2], b[3]])
    }
}

#[cfg(test)]
pub(crate) fn test_wal(frames: &[(u32, u32, &[u8])], page_size: u32, magic: u32) -> Vec<u8> {
    // Synthetic WAL builder for tests: salts and cumulative checksums are
    // computed with the same functions the reader uses, so the tests exercise
    // frame plumbing (salts, commit markers, truncation), not the checksum
    // arithmetic itself — that is verified against the live G HUB WAL.
    let little = magic == MAGIC_LE;
    let salt1: u32 = 0x27d2_004f;
    let salt2: u32 = 0xe3eb_1e10;
    let header = [
        &magic.to_be_bytes()[..],
        &3_007_000u32.to_be_bytes()[..],
        &page_size.to_be_bytes()[..],
        &0u32.to_be_bytes()[..],
        &salt1.to_be_bytes()[..],
        &salt2.to_be_bytes()[..],
        &[0u8; 8][..],
    ]
    .concat();
    let (h0, h1) = checksum(&header[..24], little, 0, 0);
    let mut out = header.clone();
    out[24..28].copy_from_slice(&h0.to_be_bytes());
    out[28..32].copy_from_slice(&h1.to_be_bytes());
    // Frame checksums chain from the header checksum (sqlite.org/fileformat2 §4).
    let (mut s0, mut s1) = (h0, h1);
    for (pgno, dbsize, page) in frames {
        let mut fh = [0u8; FRAME_HEADER_LEN];
        fh[0..4].copy_from_slice(&pgno.to_be_bytes());
        fh[4..8].copy_from_slice(&dbsize.to_be_bytes());
        fh[8..12].copy_from_slice(&salt1.to_be_bytes());
        fh[12..16].copy_from_slice(&salt2.to_be_bytes());
        let (ms0, ms1) = checksum(&fh[..8], little, s0, s1);
        let (ms0, ms1) = checksum(page, little, ms0, ms1);
        s0 = ms0;
        s1 = ms1;
        fh[16..20].copy_from_slice(&ms0.to_be_bytes());
        fh[20..24].copy_from_slice(&ms1.to_be_bytes());
        out.extend_from_slice(&fh);
        out.extend_from_slice(page);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(bytes: u8) -> Vec<u8> {
        vec![bytes; 4096]
    }

    #[test]
    fn valid_log_resolves_last_committed_page() {
        let wal = test_wal(
            &[
                (2, 0, &page(1)),
                (2, 0, &page(2)),
                (3, 0, &page(3)),
                (1, 5, &page(4)),
            ],
            4096,
            MAGIC_LE,
        );
        let dir = std::env::temp_dir().join(format!("gearport-migrate-wal-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.db-wal");
        std::fs::write(&path, &wal).expect("write wal");
        let log = WalLog::open(&path, 4096).expect("open").expect("some wal");
        assert_eq!(log.frame_count(), 4);
        assert!(log.has_commit());
        // Page 2 was written twice: the later frame wins.
        assert_eq!(log.page(2), Some(&page(2)[..]));
        assert_eq!(log.page(3), Some(&page(3)[..]));
        assert_eq!(log.page(1), Some(&page(4)[..]));
        assert_eq!(log.page(99), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn frames_after_last_commit_are_ignored() {
        // Without a commit frame, no page is resolved (a reader sees only
        // committed transactions).
        let wal = test_wal(&[(2, 0, &page(7))], 4096, MAGIC_LE);
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-wal-nocommit-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.db-wal");
        std::fs::write(&path, &wal).expect("write wal");
        let log = WalLog::open(&path, 4096).expect("open").expect("some wal");
        assert!(!log.has_commit());
        assert_eq!(log.page(2), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn salt_mismatch_stops_the_scan() {
        // A frame from an older generation (different salts) ends the valid
        // prefix; earlier pages stay resolvable.
        let good = test_wal(&[(2, 5, &page(1)), (1, 0, &page(2))], 4096, MAGIC_LE);
        let mut stale = good.clone();
        // Overwrite the second frame's salt-1 with garbage (frame 2 starts
        // after the 32-byte header plus one 24+4096 frame; salt-1 is at +8).
        let off = WAL_HEADER_LEN + (FRAME_HEADER_LEN + 4096) + 8;
        stale[off..off + 4].copy_from_slice(&0xdead_beefu32.to_be_bytes());
        let dir =
            std::env::temp_dir().join(format!("gearport-migrate-wal-stale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.db-wal");
        std::fs::write(&path, &stale).expect("write wal");
        let log = WalLog::open(&path, 4096).expect("open").expect("some wal");
        // The corrupt frame stopped the scan; the first (commit) frame stays
        // valid because it precedes it.
        assert_eq!(log.frame_count(), 1);
        assert!(log.has_commit());
        assert_eq!(log.page(2), Some(&page(1)[..]));
        assert_eq!(log.page(1), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_file_is_none() {
        let path = std::env::temp_dir().join("gearport-migrate-wal-missing-settings.db-wal");
        std::fs::remove_file(&path).ok();
        let log = WalLog::open(&path, 4096).expect("open");
        assert!(log.is_none());
    }

    #[test]
    fn bad_header_checksum_is_none() {
        let mut wal = test_wal(&[(2, 0, &page(1)), (1, 5, &page(2))], 4096, MAGIC_BE);
        wal[24] ^= 0xff;
        let dir =
            std::env::temp_dir().join(format!("gearport-migrate-wal-badck-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.db-wal");
        std::fs::write(&path, &wal).expect("write wal");
        let log = WalLog::open(&path, 4096).expect("open");
        assert!(log.is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn page_size_mismatch_is_an_error() {
        let wal = test_wal(&[(2, 0, &page(1)), (1, 5, &page(2))], 4096, MAGIC_LE);
        let dir =
            std::env::temp_dir().join(format!("gearport-migrate-wal-ps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.db-wal");
        std::fs::write(&path, &wal).expect("write wal");
        let err = WalLog::open(&path, 512).expect_err("page size mismatch");
        assert!(matches!(err, WalError::PageSize(4096, 512)), "got {err:?}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn big_endian_magic_roundtrips() {
        // The checksum word order follows the magic: build with BE magic and
        // read back the same pages.
        let wal = test_wal(&[(2, 0, &page(1)), (1, 5, &page(2))], 4096, MAGIC_BE);
        let dir =
            std::env::temp_dir().join(format!("gearport-migrate-wal-be-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("settings.db-wal");
        std::fs::write(&path, &wal).expect("write wal");
        let log = WalLog::open(&path, 4096).expect("open").expect("some wal");
        assert_eq!(log.frame_count(), 2);
        assert_eq!(log.page(1), Some(&page(2)[..]));
        std::fs::remove_dir_all(&dir).ok();
    }
}
