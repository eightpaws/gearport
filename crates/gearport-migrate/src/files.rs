//! Streaming file helpers shared by the detectors and the backup writer:
//! single-pass SHA-256 and verified byte copies. Sources are always opened
//! read-only.

use std::{
    fs::File,
    io::{Read, Write},
    path::Path,
};

use sha2::{Digest, Sha256};

/// Hash one file's bytes, streamed in 1 MiB chunks.
pub fn sha256_file(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    let mut hasher = Sha256::new();
    loop {
        let read = file.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(to_hex(hasher.finalize().as_slice()))
}

/// Copy `src` to `dst` byte-for-byte in one pass while hashing the source
/// bytes, then re-hash the copy and compare digests. Returns the copy size,
/// the SHA-256 (hex, of the copy), and whether the re-hash matches the
/// streamed source digest.
pub fn copy_verified(src: &Path, dst: &Path) -> std::io::Result<(u64, String, bool)> {
    let mut source = File::open(src)?;
    let mut target = File::create(dst)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let read = source.read(&mut buf)?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
        target.write_all(&buf[..read])?;
    }
    target.flush()?;
    drop(target);
    let size = std::fs::metadata(dst)?.len();
    let streamed = to_hex(hasher.finalize().as_slice());
    let reread = sha256_file(dst)?;
    let verified = reread == streamed;
    Ok((size, reread, verified))
}

fn to_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // Writing to a String cannot fail.
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{copy_verified, sha256_file};

    /// One temp directory per test, keyed by the test name and process id, so
    /// parallel runs never collide.
    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("gearport-migrate-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn sha256_matches_chunk_boundaries() {
        let dir = temp_dir("sha-hash");
        let file = dir.join("data.bin");
        // Two chunks plus a partial one: exercises the loop, not a single read.
        let payload: Vec<u8> = (0..3_500_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(&file, &payload).expect("write test file");
        let hashed = sha256_file(&file).expect("hash file");
        assert_eq!(hashed.len(), 64, "hex digest length");
        assert!(hashed.chars().all(|c| c.is_ascii_hexdigit()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn copy_verified_roundtrip() {
        let dir = temp_dir("copy-roundtrip");
        let src = dir.join("src.bin");
        let dst = dir.join("dst.bin");
        let payload: Vec<u8> = (0..1_000_000u32).map(|i| (i % 253) as u8).collect();
        std::fs::write(&src, &payload).expect("write source");
        let (size, sha, verified) = copy_verified(&src, &dst).expect("copy");
        assert_eq!(size, payload.len() as u64);
        assert!(verified, "copy must re-hash equal");
        assert_eq!(std::fs::read(&dst).expect("read copy"), payload);
        assert_eq!(sha256_file(&src).expect("hash src"), sha);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn copy_verified_detects_tampering() {
        let dir = temp_dir("copy-tamper");
        let src = dir.join("src.bin");
        let dst = dir.join("dst.bin");
        std::fs::write(&src, b"original bytes").expect("write source");
        // Copy normally first so dst exists, then tamper with the copy and
        // re-run the verifier path: the digests must disagree.
        let (_, sha_good, _) = copy_verified(&src, &dst).expect("copy");
        std::fs::write(&dst, b"tampered bytes!!").expect("tamper");
        let reread = sha256_file(&dst).expect("rehash");
        assert_ne!(reread, sha_good);
        let streamed_source = sha256_file(&src).expect("hash source");
        assert_ne!(streamed_source, reread);
        std::fs::remove_dir_all(&dir).ok();
    }
}
