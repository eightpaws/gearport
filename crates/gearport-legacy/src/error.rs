//! Error type shared by every G710+ report decoder.

use thiserror::Error;

/// Failures of the read-only G710+ decoders.
///
/// Unknown wire values are errors, never silent fallbacks, so a future
/// firmware one revision older or newer than the spec cannot be mistaken for
/// a known value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
#[non_exhaustive]
pub enum LegacyError {
    /// The payload length differs from what the spec documents for this
    /// report or feature.
    #[error("expected {expected} bytes, got {got}")]
    BadLength {
        /// The documented payload length in bytes.
        expected: usize,
        /// The length actually received.
        got: usize,
    },
    /// A code byte fell outside the documented range for its field.
    #[error("0x{code:02x} is not a valid {context} code")]
    UnknownCode {
        /// Name of the field the code belongs to, e.g. `"G key"`.
        context: &'static str,
        /// The offending code as read from the wire.
        code: u8,
    },
}
