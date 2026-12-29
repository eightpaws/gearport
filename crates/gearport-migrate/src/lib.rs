//! Gearport migration toolkit (WP7): read-only detection of the Logitech
//! configuration sources Gearport imports from — G HUB, Logitech Gaming
//! Software 9.04, and (wave 0.2) Logi Options+ — and a verified byte-copy
//! backup of G HUB's `settings.db`.
//!
//! Contract: `docs/specs/migrate-contract.md` (WP7, Appendix A). Sources are
//! never written to — the only write path is the caller-chosen backup
//! directory ([`backup`]). No secret value leaves the crate: reports carry
//! paths, sizes, SHA-256 digests, and whitelisted registry flags only
//! ([`secrets`], [`lgs`]).

pub mod backup;
pub mod convert;
pub mod detect;
pub mod files;
pub mod ghub;
pub mod lgs;
pub mod lgs_plan;
pub mod live;
pub mod options_plus;
pub mod plan;
pub mod rollback_manifest;
pub mod sandbox;
pub mod secrets;
pub mod sqlite_hdr;
pub mod sqlite_ro;
pub mod timestamp;
pub mod wal;

pub use detect::{DetectionReport, Source};
