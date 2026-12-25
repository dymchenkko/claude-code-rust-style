use std::backtrace::Backtrace;
use std::fmt;

/// An error returned when a [`ClientConfig`](crate::ClientConfig) has
/// invalid settings.
///
/// Use the `is_*` methods to find out which setting was rejected.
#[derive(Debug)]
pub struct ConfigError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
pub(crate) enum ErrorKind {
    InvalidBaseUrl(String),
    ZeroTimeout,
    TooManyRetries { requested: u32, limit: u32 },
    ZeroPoolSize,
}

impl ConfigError {
    pub(crate) fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the base URL does not start with `http://` or
    /// `https://`.
    #[must_use]
    pub fn is_invalid_base_url(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidBaseUrl(_))
    }

    /// Returns `true` if the timeout was zero.
    #[must_use]
    pub fn is_zero_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroTimeout)
    }

    /// Returns `true` if max retries was greater than 10.
    #[must_use]
    pub fn is_too_many_retries(&self) -> bool {
        matches!(self.kind, ErrorKind::TooManyRetries { .. })
    }

    /// Returns `true` if the pool size was zero.
    #[must_use]
    pub fn is_zero_pool_size(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroPoolSize)
    }

    /// The backtrace captured when the error was created.
    ///
    /// Only populated if backtraces are enabled, e.g. via `RUST_BACKTRACE=1`.
    #[must_use]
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
            ErrorKind::TooManyRetries { requested, limit } => {
                write!(f, "max retries is {requested}, but must be at most {limit}")
            }
            ErrorKind::ZeroPoolSize => {
                f.write_str("connection pool size must be greater than zero")
            }
        }
    }
}

impl std::error::Error for ConfigError {}
