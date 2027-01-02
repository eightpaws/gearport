//! Device artwork bundled inside the binary for devices the remote asset
//! registry does not cover.
//!
//! The registry index is fetched from the Gearport asset mirrors, so a
//! device no depot answers to renders the synthetic silhouette even online,
//! and every device renders it offline until a sync lands. The G710+ is
//! exactly that case: a raw-HID keyboard with no HID++ model info and no
//! registry depot. Its illustration ships here as compiled-in bytes; the
//! consumer materializes them into the local asset cache and wraps the file
//! in a resolved-asset view, so the normal render path draws it unchanged.
//!
//! Identity facts mirrored here (driver-family id, pixel dimensions) are
//! owned elsewhere - `gearport-device-registry` for the driver id, the
//! illustration source for the dimensions - and pinned by tests on both
//! sides so the copies cannot drift silently.

use std::path::{Path, PathBuf};

/// One device image shipped inside the binary.
#[derive(Debug)]
pub struct BundledArt {
    /// Driver-family identifier the art serves. Mirrors the corresponding
    /// constant in `gearport-device-registry`; compared case-insensitively.
    pub driver_id: &'static str,
    /// Registry `type` string for this device, normalized by consumers
    /// through `DeviceKind::from_registry_type`.
    pub registry_type: &'static str,
    /// Declared pixel width of [`Self::png`].
    pub width: u32,
    /// Declared pixel height of [`Self::png`].
    pub height: u32,
    /// The PNG bytes, embedded at compile time.
    pub png: &'static [u8],
}

/// G710+ keyboard illustration (source: `design/device-images/g710-plus.png`).
const G710_PLUS_PNG: &[u8] = include_bytes!("../../../design/device-images/g710-plus.png");

/// Every bundled artwork, in a stable order.
pub const BUNDLED_ART: &[BundledArt] = &[BundledArt {
    driver_id: "g710-legacy",
    registry_type: "KEYBOARD",
    width: 1400,
    height: 540,
    png: G710_PLUS_PNG,
}];

/// Find the bundled art serving `driver_id`, case-insensitively.
#[must_use]
pub fn find_by_driver_id(driver_id: &str) -> Option<&'static BundledArt> {
    BUNDLED_ART
        .iter()
        .find(|art| art.driver_id.eq_ignore_ascii_case(driver_id))
}

/// Write [`BundledArt::png`] under `dir` as `<driver_id>.png` and return the
/// path. A file already present with the expected byte length is kept as is -
/// resolution runs on every inventory rebuild, so the steady state must stay
/// a single `stat`; a differing length means a stale or truncated copy and is
/// replaced.
pub fn materialize(art: &BundledArt, dir: &Path) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{}.png", art.driver_id));
    let keep = std::fs::metadata(&path)
        .is_ok_and(|meta| meta.len() == u64::try_from(art.png.len()).unwrap_or(u64::MAX));
    if !keep {
        std::fs::write(&path, art.png)?;
    }
    Ok(path)
}

/// The PNG IHDR width/height as big-endian `u32`s at bytes 16..24, after
/// the 8-byte signature, the 4-byte chunk length, and the `IHDR` tag.
#[cfg(test)]
fn ihdr_dimensions(png: &[u8]) -> Option<(u32, u32)> {
    let header = png.get(8..)?.get(4..)?.strip_prefix(b"IHDR")?;
    let width = u32::from_be_bytes(header.get(..4)?.try_into().ok()?);
    let height = u32::from_be_bytes(header.get(4..8)?.try_into().ok()?);
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::{BUNDLED_ART, find_by_driver_id, materialize};

    #[test]
    fn declared_dimensions_match_the_embedded_png_header() {
        for art in BUNDLED_ART {
            let (width, height) = super::ihdr_dimensions(art.png)
                .unwrap_or_else(|| panic!("{} is not a PNG", art.driver_id));
            assert_eq!(
                (width, height),
                (art.width, art.height),
                "{} declares stale dimensions",
                art.driver_id
            );
        }
    }

    #[test]
    fn finds_art_by_driver_id_case_insensitively() {
        assert!(find_by_driver_id("g710-legacy").is_some());
        assert!(find_by_driver_id("G710-LEGACY").is_some());
        assert!(find_by_driver_id("unknown-driver").is_none());
    }

    #[test]
    fn materialize_writes_the_png_once_and_replaces_a_truncated_copy() {
        let dir = tempfile::tempdir().expect("create temp dir");
        let art = find_by_driver_id("g710-legacy").expect("bundled G710+ art");
        let path = materialize(art, dir.path()).expect("materialize");
        assert_eq!(path, dir.path().join("g710-legacy.png"));
        assert_eq!(std::fs::read(&path).expect("read written png"), art.png);

        // A truncated copy from an interrupted write must be replaced, while
        // an intact one stays untouched (no rewrite on every rebuild).
        std::fs::write(&path, b"truncated").expect("truncate");
        let again = materialize(art, dir.path()).expect("rematerialize");
        assert_eq!(std::fs::read(&again).expect("read rewritten png"), art.png);
    }
}
