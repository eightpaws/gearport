//! Minimal read-only SQLite b-tree reader for G HUB's `settings.db` (WP7 plan
//! stage). No SQLite stack, no writes: the file is opened read-only, the WAL
//! sidecar is replayed in memory through [`crate::wal::WalLog`] (the live WAL
//! holds newer committed pages than the main file), and only table-leaf
//! records of a caller-named table are returned.
//!
//! Format reference: sqlite.org/fileformat2.html (page header, cell layout,
//! overflow chains, record serial types). Verified against the live G HUB
//! database plus the synthetic databases in the unit tests.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

use crate::{
    sqlite_hdr::SqliteHeader,
    wal::{WalError, WalLog},
};

/// One decoded SQLite column value.
#[derive(Debug, Clone, PartialEq)]
pub enum SqliteValue {
    /// SQL NULL.
    Null,
    /// Signed 64-bit integer.
    Integer(i64),
    /// IEEE 754 double.
    Real(f64),
    /// UTF-8 text (lossy if malformed).
    Text(String),
    /// Raw bytes.
    Blob(Vec<u8>),
}

/// Failure modes of the read-only reader.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// The 100-byte header did not parse.
    #[error("SQLite header: {0}")]
    Header(#[from] crate::sqlite_hdr::HeaderError),
    /// The WAL sidecar failed to open.
    #[error("WAL: {0}")]
    Wal(#[from] WalError),
    /// Filesystem failure.
    #[error("I/O: {0}")]
    Io(#[from] std::io::Error),
    /// A page b-tree type other than table leaf/interior was reached.
    #[error("unsupported b-tree page type {0:#04x}")]
    PageType(u8),
    /// A page number is zero or past the database end.
    #[error("page {0} out of range")]
    PageOutOfRange(u32),
    /// A cell, record header, or overflow chain ended early.
    #[error("truncated cell or record")]
    Truncated,
    /// Structurally invalid b-tree data.
    #[error("malformed b-tree: {0}")]
    Malformed(&'static str),
}

/// Read-only view over one SQLite database file (plus its `-wal` sidecar).
pub struct Db {
    file: File,
    page_size: usize,
    usable_size: usize,
    page_count: u64,
    wal: Option<WalLog>,
}

impl Db {
    /// Open `path` read-only. The main file is only opened for reading; the
    /// WAL sidecar, when present and valid, is parsed in memory.
    pub fn open(path: &Path) -> Result<Self, DbError> {
        let header = SqliteHeader::open(path)?;
        let page_size = usize::try_from(header.page_size).map_err(|_| DbError::Truncated)?;
        let file = File::open(path)?;
        let wal_path = PathBuf::from(format!("{}-wal", path.display()));
        let wal = WalLog::open(&wal_path, header.page_size)?;
        let mut db = Self {
            file,
            page_size,
            usable_size: page_size,
            page_count: header.db_pages,
            wal,
        };
        // Page 1 carries the header. A committed WAL frame for page 1 may
        // update `db_pages` and the reserved-bytes field, so parse the
        // resolved page 1 rather than trusting the main-file header alone.
        let page1 = db.page(1)?;
        if page1.len() < 100 {
            return Err(DbError::Truncated);
        }
        let reserved = usize::from(page1[20]);
        if reserved >= page_size {
            return Err(DbError::Malformed("reserved space >= page size"));
        }
        db.usable_size = page_size - reserved;
        db.page_count = u64::from(u32::from_be_bytes([
            page1[28], page1[29], page1[30], page1[31],
        ]));
        Ok(db)
    }

    /// Page size in bytes.
    #[must_use]
    pub fn page_size(&self) -> usize {
        self.page_size
    }

    /// Committed page count from the resolved header.
    #[must_use]
    pub fn page_count(&self) -> u64 {
        self.page_count
    }

    /// Resolve one page: the last committed WAL frame wins over the main file.
    fn page(&mut self, pgno: u32) -> Result<Vec<u8>, DbError> {
        if pgno == 0 || u64::from(pgno) > self.page_count {
            return Err(DbError::PageOutOfRange(pgno));
        }
        if let Some(wal) = &self.wal
            && let Some(page) = wal.page(pgno)
            && page.len() == self.page_size
        {
            return Ok(page.to_vec());
        }
        let offset = u64::from(pgno - 1) * self.page_size as u64;
        self.file.seek(SeekFrom::Start(offset))?;
        let mut buf = vec![0u8; self.page_size];
        match self.file.read_exact(&mut buf) {
            Ok(()) => Ok(buf),
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                Err(DbError::PageOutOfRange(pgno))
            }
            Err(e) => Err(DbError::Io(e)),
        }
    }

    /// Table names present in `sqlite_master` (type = `table`).
    pub fn table_names(&mut self) -> Result<Vec<String>, DbError> {
        let mut names = Vec::new();
        for row in self.read_table(1)? {
            if let Some(SqliteValue::Text(kind)) = row.first()
                && kind == "table"
                && let Some(SqliteValue::Text(name)) = row.get(1)
            {
                names.push(name.clone());
            }
        }
        Ok(names)
    }

    /// Root page number of a table, or `None` when absent.
    pub fn table_root(&mut self, table: &str) -> Result<Option<u32>, DbError> {
        for row in self.read_table(1)? {
            let is_table = matches!(row.first(), Some(SqliteValue::Text(k)) if k == "table");
            let Some(SqliteValue::Text(name)) = row.get(1) else {
                continue;
            };
            if is_table
                && name == table
                && let Some(SqliteValue::Integer(root)) = row.get(3)
            {
                return Ok(Some(
                    u32::try_from(*root).map_err(|_| DbError::Malformed("bad rootpage"))?,
                ));
            }
        }
        Ok(None)
    }

    /// All rows of the table rooted at `root` as decoded records, in b-tree
    /// order (rowid ascending for table b-trees).
    pub fn read_table(&mut self, root: u32) -> Result<Vec<Vec<SqliteValue>>, DbError> {
        let mut payloads = Vec::new();
        self.walk_table(root, 0, &mut payloads)?;
        let mut rows = Vec::with_capacity(payloads.len());
        for payload in payloads {
            rows.push(decode_record(&payload)?);
        }
        Ok(rows)
    }

    fn walk_table(
        &mut self,
        pgno: u32,
        depth: usize,
        out: &mut Vec<Vec<u8>>,
    ) -> Result<(), DbError> {
        if depth > 64 {
            return Err(DbError::Malformed("b-tree deeper than 64 levels"));
        }
        let page = self.page(pgno)?;
        let hdr = if pgno == 1 { 100 } else { 0 };
        if hdr + 8 > page.len() {
            return Err(DbError::Truncated);
        }
        let kind = page[hdr];
        let ncells = usize::from(u16::from_be_bytes([page[hdr + 3], page[hdr + 4]]));
        match kind {
            0x0d => {
                let pointer_base = hdr + 8;
                for i in 0..ncells {
                    let ptr = pointer_base + i * 2;
                    if ptr + 2 > page.len() {
                        return Err(DbError::Truncated);
                    }
                    let cell_off = usize::from(u16::from_be_bytes([page[ptr], page[ptr + 1]]));
                    let payload = self.table_leaf_payload(&page, cell_off)?;
                    out.push(payload);
                }
            }
            0x05 => {
                let pointer_base = hdr + 12;
                if hdr + 12 > page.len() {
                    return Err(DbError::Truncated);
                }
                let mut children = Vec::with_capacity(ncells + 1);
                for i in 0..ncells {
                    let ptr = pointer_base + i * 2;
                    if ptr + 2 > page.len() {
                        return Err(DbError::Truncated);
                    }
                    let cell_off = usize::from(u16::from_be_bytes([page[ptr], page[ptr + 1]]));
                    if cell_off + 4 > page.len() {
                        return Err(DbError::Truncated);
                    }
                    children.push(u32::from_be_bytes([
                        page[cell_off],
                        page[cell_off + 1],
                        page[cell_off + 2],
                        page[cell_off + 3],
                    ]));
                }
                let right = u32::from_be_bytes([
                    page[hdr + 8],
                    page[hdr + 9],
                    page[hdr + 10],
                    page[hdr + 11],
                ]);
                children.push(right);
                for child in children {
                    self.walk_table(child, depth + 1, out)?;
                }
            }
            other => return Err(DbError::PageType(other)),
        }
        Ok(())
    }

    fn table_leaf_payload(&mut self, page: &[u8], cell_off: usize) -> Result<Vec<u8>, DbError> {
        if cell_off >= page.len() {
            return Err(DbError::Truncated);
        }
        let (payload_len, n1) = read_varint(&page[cell_off..])?;
        let payload_len =
            usize::try_from(payload_len).map_err(|_| DbError::Malformed("payload too large"))?;
        let (_rowid, n2) = read_varint(&page[cell_off + n1..])?;
        let start = cell_off + n1 + n2;
        let max_local = self.usable_size - 35;
        let local = local_payload_len(payload_len, self.usable_size, max_local);
        if start + local > page.len() {
            return Err(DbError::Truncated);
        }
        let mut payload = page[start..start + local].to_vec();
        if local < payload_len {
            let ov_off = start + local;
            if ov_off + 4 > page.len() {
                return Err(DbError::Truncated);
            }
            let mut ov = u32::from_be_bytes([
                page[ov_off],
                page[ov_off + 1],
                page[ov_off + 2],
                page[ov_off + 3],
            ]);
            let per_page = self.usable_size - 4;
            let mut hops = 0usize;
            while payload.len() < payload_len {
                if ov == 0 || hops > 10_000 {
                    return Err(DbError::Malformed("broken overflow chain"));
                }
                let ov_page = self.page(ov)?;
                if ov_page.len() < self.usable_size {
                    return Err(DbError::Truncated);
                }
                let next = u32::from_be_bytes([ov_page[0], ov_page[1], ov_page[2], ov_page[3]]);
                let remaining = payload_len - payload.len();
                let take = remaining.min(per_page);
                payload.extend_from_slice(&ov_page[4..4 + take]);
                ov = next;
                hops += 1;
            }
        }
        Ok(payload)
    }
}

fn local_payload_len(payload_len: usize, usable_size: usize, max_local: usize) -> usize {
    if payload_len <= max_local {
        return payload_len;
    }
    let min_local = ((usable_size - 12) * 32 / 255) - 23;
    let k = min_local + ((payload_len - min_local) % (usable_size - 4));
    if k <= max_local { k } else { min_local }
}

/// SQLite record decoder (header length, serial types, values).
pub fn decode_record(payload: &[u8]) -> Result<Vec<SqliteValue>, DbError> {
    let (header_len, n) = read_varint(payload)?;
    let header_len =
        usize::try_from(header_len).map_err(|_| DbError::Malformed("record header too large"))?;
    if header_len > payload.len() || header_len < n {
        return Err(DbError::Truncated);
    }
    let mut serials = Vec::new();
    let mut pos = n;
    while pos < header_len {
        let (serial, adv) = read_varint(&payload[pos..])?;
        serials.push(serial);
        pos += adv;
    }
    let mut values = Vec::with_capacity(serials.len());
    let mut data = header_len;
    for serial in serials {
        let len = match serial {
            0 | 8 | 9 => 0,
            1 => 1,
            2 => 2,
            3 => 3,
            4 => 4,
            5 => 6,
            6 | 7 => 8,
            s if s >= 12 => {
                usize::try_from((s - 12) / 2).map_err(|_| DbError::Malformed("value too large"))?
            }
            _ => return Err(DbError::Malformed("reserved serial type")),
        };
        if data + len > payload.len() {
            return Err(DbError::Truncated);
        }
        let bytes = &payload[data..data + len];
        let value = match serial {
            0 => SqliteValue::Null,
            1..=6 => SqliteValue::Integer(read_signed_be(bytes)),
            7 => {
                let arr: [u8; 8] = bytes.try_into().map_err(|_| DbError::Truncated)?;
                SqliteValue::Real(f64::from_be_bytes(arr))
            }
            8 => SqliteValue::Integer(0),
            9 => SqliteValue::Integer(1),
            s if s >= 12 && s % 2 == 0 => SqliteValue::Blob(bytes.to_vec()),
            _ => SqliteValue::Text(String::from_utf8_lossy(bytes).into_owned()),
        };
        values.push(value);
        data += len;
    }
    Ok(values)
}

fn read_signed_be(bytes: &[u8]) -> i64 {
    let mut v = 0u64;
    for &b in bytes {
        v = (v << 8) | u64::from(b);
    }
    let bits = bytes.len() * 8;
    if bits < 64 && !bytes.is_empty() && (bytes[0] & 0x80) != 0 {
        v |= u64::MAX << bits;
    }
    i64::from_ne_bytes(v.to_ne_bytes())
}

/// SQLite varint: big-endian 7-bit groups, 9th byte contributes 8 bits.
pub fn read_varint(bytes: &[u8]) -> Result<(u64, usize), DbError> {
    let mut value = 0u64;
    for (i, &byte) in bytes.iter().take(8).enumerate() {
        value = (value << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Ok((value, i + 1));
        }
    }
    let ninth = *bytes.get(8).ok_or(DbError::Truncated)?;
    value = (value << 8) | u64::from(ninth);
    Ok((value, 9))
}

#[cfg(test)]
pub(crate) mod test_db {
    use crate::sqlite_hdr::SQLITE_MAGIC;

    /// Encode one SQLite varint (the reader's inverse; enough for tests).
    pub(crate) fn encode_varint(mut value: u64) -> Vec<u8> {
        if value == 0 {
            return vec![0];
        }
        let mut groups = Vec::new();
        while value != 0 {
            groups.push((value & 0x7f) as u8);
            value >>= 7;
        }
        groups.reverse();
        let mut out = Vec::with_capacity(groups.len());
        for (i, b) in groups.iter().enumerate() {
            if i + 1 == groups.len() {
                out.push(*b);
            } else {
                out.push(*b | 0x80);
            }
        }
        out
    }

    /// Column value for the test record builder.
    pub(crate) enum TestVal<'a> {
        Null,
        Int(i64),
        Text(&'a str),
        Blob(&'a [u8]),
    }

    fn serial_and_bytes(val: &TestVal<'_>) -> (u64, Vec<u8>) {
        match val {
            TestVal::Null => (0, Vec::new()),
            TestVal::Int(v) => {
                let bytes = v.to_be_bytes();
                // Minimal integer width would be nicer; 8 bytes (type 6) is valid.
                (6, bytes.to_vec())
            }
            TestVal::Text(s) => (13 + 2 * s.len() as u64, s.as_bytes().to_vec()),
            TestVal::Blob(b) => (12 + 2 * b.len() as u64, b.to_vec()),
        }
    }

    /// Build a record payload (header + body).
    pub(crate) fn encode_record(cols: &[TestVal<'_>]) -> Vec<u8> {
        let mut body = Vec::new();
        let mut serials = Vec::new();
        for c in cols {
            let (serial, bytes) = serial_and_bytes(c);
            serials.extend_from_slice(&encode_varint(serial));
            body.extend_from_slice(&bytes);
        }
        // Header length includes its own varint; iterate to a fixed point.
        let mut header_len = serials.len() + 1;
        loop {
            let enc = encode_varint(header_len as u64);
            if enc.len() + serials.len() == header_len {
                let mut out = enc;
                out.extend_from_slice(&serials);
                out.extend_from_slice(&body);
                return out;
            }
            header_len = enc.len() + serials.len();
        }
    }

    /// Build one leaf/interior table page from complete cell byte strings.
    // Page sizes and cell counts are bounded by the fixed small test schema;
    // truncation within the header fields is impossible.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "test schema sizes are fixed and small"
    )]
    pub(crate) fn build_table_page(
        header_offset: usize,
        page_size: usize,
        cells: &[Vec<u8>],
    ) -> Vec<u8> {
        let mut page = vec![0u8; page_size];
        let kind = 0x0d;
        page[header_offset] = kind;
        page[header_offset + 3..header_offset + 5]
            .copy_from_slice(&(cells.len() as u16).to_be_bytes());
        let pointer_base = header_offset + 8;
        let mut content = page_size;
        for (i, cell) in cells.iter().enumerate() {
            content -= cell.len();
            page[content..content + cell.len()].copy_from_slice(cell);
            let ptr = pointer_base + i * 2;
            page[ptr..ptr + 2].copy_from_slice(&(content as u16).to_be_bytes());
        }
        page[header_offset + 5..header_offset + 7].copy_from_slice(&(content as u16).to_be_bytes());
        page
    }

    /// Build a table leaf cell with overflow pages when needed.
    /// Returns the cell bytes and any extra pages (page numbers are assigned
    /// by the caller via `extra_base_page`).
    pub(crate) fn build_cell(
        payload: &[u8],
        page_size: usize,
        extra_base: Option<u32>,
    ) -> (Vec<u8>, Vec<Vec<u8>>) {
        let usable = page_size;
        let max_local = usable - 35;
        let min_local = ((usable - 12) * 32 / 255) - 23;
        let local = if payload.len() <= max_local {
            payload.len()
        } else {
            let k = min_local + ((payload.len() - min_local) % (usable - 4));
            if k <= max_local { k } else { min_local }
        };
        let mut cell = encode_varint(payload.len() as u64);
        cell.extend_from_slice(&encode_varint(1)); // rowid
        cell.extend_from_slice(&payload[..local]);
        let mut extra_pages = Vec::new();
        if local < payload.len() {
            let base = extra_base.unwrap_or(3);
            cell.extend_from_slice(&base.to_be_bytes());
            let mut rest = &payload[local..];
            let mut pgno = base;
            while !rest.is_empty() {
                let take = rest.len().min(usable - 4);
                let mut page = vec![0u8; usable];
                let next = if take == rest.len() { 0 } else { pgno + 1 };
                page[0..4].copy_from_slice(&next.to_be_bytes());
                page[4..4 + take].copy_from_slice(&rest[..take]);
                extra_pages.push(page);
                rest = &rest[take..];
                pgno += 1;
            }
        }
        (cell, extra_pages)
    }

    /// Build a complete minimal database: schema page 1 + one data table page
    /// (plus overflow pages if the blob needs them). Returns the file bytes.
    // Same small fixed-schema bound as `build_table_page`: no truncation.
    #[expect(
        clippy::cast_possible_truncation,
        reason = "test schema sizes are fixed and small"
    )]
    pub(crate) fn build_db(page_size: usize, blob: &[u8]) -> Vec<u8> {
        // Page 1: sqlite_master with one row for table `data` at root page 2.
        let schema_row = encode_record(&[
            TestVal::Text("table"),
            TestVal::Text("data"),
            TestVal::Text("data"),
            TestVal::Int(2),
            TestVal::Text(
                "CREATE TABLE data(_id INTEGER PRIMARY KEY, _date_created datetime, file BLOB NOT NULL)",
            ),
        ]);
        let (schema_cell, _) = build_cell(&schema_row, page_size, None);
        let page1 = build_table_page(100, page_size, &[schema_cell]);

        let row = encode_record(&[TestVal::Int(1), TestVal::Null, TestVal::Blob(blob)]);
        let (cell, extra_pages) = build_cell(&row, page_size, Some(3));
        let page2 = build_table_page(0, page_size, &[cell]);

        let total_pages = 2 + extra_pages.len();
        let mut db = Vec::with_capacity(total_pages * page_size);
        db.extend_from_slice(&page1);
        db.extend_from_slice(&page2);
        for p in extra_pages {
            db.extend_from_slice(&p);
        }
        // Fill in the 100-byte header on page 1.
        db[..16].copy_from_slice(SQLITE_MAGIC);
        db[16..18].copy_from_slice(&(page_size as u16).to_be_bytes());
        db[18] = 1;
        db[19] = 1;
        db[20] = 0;
        db[28..32].copy_from_slice(&(total_pages as u32).to_be_bytes());
        db[56..60].copy_from_slice(&1u32.to_be_bytes()); // UTF-8
        db
    }
}

#[cfg(test)]
mod tests {
    use super::{Db, SqliteValue, read_varint, test_db};
    use std::path::PathBuf;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearport-migrate-sqlite-{name}-{}",
            std::process::id()
        ));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn varint_roundtrip() {
        for v in [
            0u64,
            1,
            127,
            128,
            16_383,
            16_384,
            1_000_000,
            u64::from(u32::MAX),
        ] {
            let enc = test_db::encode_varint(v);
            let (dec, n) = read_varint(&enc).expect("decode");
            assert_eq!(dec, v);
            assert_eq!(n, enc.len());
        }
    }

    #[test]
    fn reads_schema_and_table_rows() {
        let dir = temp_dir("read");
        let path = dir.join("settings.db");
        let blob = br#"{"hello":"world"}"#;
        std::fs::write(&path, test_db::build_db(512, blob)).expect("write db");
        let mut db = Db::open(&path).expect("open");
        let mut names = db.table_names().expect("names");
        names.sort();
        assert_eq!(names, vec!["data".to_string()]);
        let root = db.table_root("data").expect("root").expect("present");
        assert_eq!(root, 2);
        let rows = db.read_table(root).expect("rows");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0][0], SqliteValue::Integer(1));
        assert_eq!(rows[0][1], SqliteValue::Null);
        assert_eq!(rows[0][2], SqliteValue::Blob(blob.to_vec()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn follows_overflow_pages() {
        let dir = temp_dir("overflow");
        let path = dir.join("settings.db");
        // Payload much larger than one 512-byte page: several overflow pages.
        let blob: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&path, test_db::build_db(512, &blob)).expect("write db");
        let mut db = Db::open(&path).expect("open");
        assert!(db.page_count() > 2);
        let root = db.table_root("data").expect("root").expect("present");
        let rows = db.read_table(root).expect("rows");
        assert_eq!(rows[0][2], SqliteValue::Blob(blob));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rejects_missing_file() {
        let path = temp_dir("missing").join("nope.db");
        assert!(Db::open(&path).is_err());
    }
}
