//! Shared asset registry types + HTTP fetch helpers for Gearport's asset mirrors.
//!
//! Consumers:
//!
//! - `gearport` (CLI): bulk-pulls the whole registry at packaging time
//!   (`gearport assets sync`).
//! - `gearport-desktop`: pulls only the connected device's files at startup
//!   (runtime safety net + dev convenience).
//!
//! No filesystem layout opinions live here — both consumers decide where
//! files end up. This crate stays I/O-light: parsing, HTTP, hashing.

pub mod bundled;
mod error;
pub mod http;
pub mod index;
pub mod manifest;
pub mod metadata;
#[cfg(feature = "net")]
mod source;

pub use error::AssetError;
pub use http::{cached_matches, read_bytes, sha256_hex, sha256_of_file};
#[cfg(feature = "net")]
pub use http::{AssetClient, FetchOutcome};
pub use index::{
    BUTTONS_RENDER_FILES, DeviceEntry, FRONT_RENDER_FILES, FileEntry, INDEX_NAME, Index,
    METADATA_FILES,
};
pub use manifest::{DepotManifest, ManifestDevice, ManifestResource, variant_model_id};
pub use metadata::{Assignment, ImageEntry, Metadata, Origin, Point};
#[cfg(feature = "net")]
pub use source::{AssetRegistry, AssetSource};
