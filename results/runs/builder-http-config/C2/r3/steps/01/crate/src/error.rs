use std::backtrace::Backtrace;
use std::fmt;

/// Why a [`ClientConfig`](crate::ClientConfig) could not be created.
///
/// Inspect the cause with the `is_*` methods. The [`Display`](fmt::Display)
/// output is meant for humans and its wording may change between releases.
#[derive(Debug)]
pub struct ConfigError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    InvalidBaseUrl(String),
    ZeroTimeout,
    TooManyRetries(u32),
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
        matches!(self.kind, ErrorKind::InvalidBaseUrl(_))
    }

    /// Returns `true` if the timeout was zero.
    #[must_use]
    pub fn is_zero_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroTimeout)
    }

    /// Returns `true` if more than 10 retries were requested.
    #[must_use]
    pub fn is_too_many_retries(&self) -> bool {
        matches!(self.kind, ErrorKind::TooManyRetries(_))
    }

    /// Returns `true` if the connection pool size was zero.
    #[must_use]
    pub fn is_zero_pool_size(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroPoolSize)
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::InvalidBaseUrl(url) => write!(
                f,
                "invalid base URL {url:?}: must start with `http://` or `https://`"
            ),
            ErrorKind::ZeroTimeout => f.write_str("timeout must be greater than zero"),
            ErrorKind::TooManyRetries(n) => {
                write!(f, "max retries must be at most 10, got {n}")
            }
            ErrorKind::ZeroPoolSize => {
                f.write_str("connection pool size must be greater than zero")
            }
        }
    }
}

impl std::error::Error for ConfigError {}
