//! Error type returned when a [`ClientConfig`](crate::ClientConfig) cannot be created.

use std::backtrace::Backtrace;
use std::fmt;
use std::time::Duration;

/// An error indicating that a [`ClientConfig`](crate::ClientConfig) could not be created
/// because one of its settings is invalid.
///
/// Use the `is_*` methods to find out which setting was rejected. The [`Display`](fmt::Display)
/// output is intended for humans and its exact wording is not part of the stable API.
///
/// # Examples
///
/// ```
/// use httpconf::ClientConfig;
///
/// let err = ClientConfig::new("ftp://example.com").unwrap_err();
/// assert!(err.is_invalid_base_url());
/// ```
#[derive(Debug)]
pub struct ConfigError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

/// Internal discriminant. Kept private so new variants can be added without breaking users.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    InvalidBaseUrl { url: String },
    ZeroTimeout,
    TooManyRetries { requested: u32, max: u32 },
    ZeroPoolSize,
}

impl ConfigError {
    pub(crate) fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the base URL does not start with `http://` or `https://`.
    #[must_use]
    pub fn is_invalid_base_url(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidBaseUrl { .. })
    }

    /// Returns `true` if the timeout was [`Duration::ZERO`].
    #[must_use]
    pub fn is_zero_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroTimeout)
    }

    /// Returns `true` if the maximum number of retries exceeded
    /// [`ClientConfig::MAX_RETRIES_LIMIT`](crate::ClientConfig::MAX_RETRIES_LIMIT).
    #[must_use]
    pub fn is_too_many_retries(&self) -> bool {
        matches!(self.kind, ErrorKind::TooManyRetries { .. })
    }

    /// Returns `true` if the connection pool size was zero.
    #[must_use]
    pub fn is_zero_pool_size(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroPoolSize)
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::InvalidBaseUrl { url } => write!(
                f,
                "invalid base URL {url:?}: must start with \"http://\" or \"https://\""
            ),
            ErrorKind::ZeroTimeout => write!(
                f,
                "invalid timeout {:?}: must be greater than zero",
                Duration::ZERO
            ),
            ErrorKind::TooManyRetries { requested, max } => {
                write!(f, "invalid max retries {requested}: must be at most {max}")
            }
            ErrorKind::ZeroPoolSize => {
                write!(f, "invalid connection pool size 0: must be at least 1")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_mentions_offending_value() {
        let err = ConfigError::new(ErrorKind::TooManyRetries {
            requested: 11,
            max: 10,
        });
        let msg = err.to_string();
        assert!(msg.contains("11"), "{msg}");
        assert!(msg.contains("10"), "{msg}");
    }

    #[test]
    fn error_is_send_sync_static() {
        fn assert_bounds<T: Send + Sync + 'static>() {}
        assert_bounds::<ConfigError>();
    }
}
