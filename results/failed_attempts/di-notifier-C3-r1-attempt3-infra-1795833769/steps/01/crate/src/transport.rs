//! The delivery abstraction (provided; do not modify).

use std::fmt;

/// Delivers a message to a recipient.
pub trait Transport: Send + Sync {
    /// Sends `message` to `recipient`.
    fn send(&self, recipient: &str, message: &str) -> Result<(), TransportError>;
}

/// A delivery failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportError {
    /// Why delivery failed.
    pub reason: String,
}

impl fmt::Display for TransportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "delivery failed: {}", self.reason)
    }
}

impl std::error::Error for TransportError {}
