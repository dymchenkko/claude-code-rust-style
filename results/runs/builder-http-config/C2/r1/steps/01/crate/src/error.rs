use std::backtrace::Backtrace;
use std::fmt;

/// An error returned when a [`ClientConfig`](crate::ClientConfig) would be invalid.
///
/// Use the `is_*` methods to find out which setting was rejected.
#[derive(Debug)]
pub struct ConfigError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorKind {
    InvalidBaseUrl(String),
    ZeroTimeout,
    TooManyRetries(u32),
    ZeroPoolSize,
}

impl ConfigError {
    pub(crate) fn invalid_base_url(url: &str) -> Self {
        Self::new(ErrorKind::InvalidBaseUrl(url.to_owned()))
    }

    pub(crate) fn zero_timeout() -> Self {
        Self::new(ErrorKind::ZeroTimeout)
    }

    pub(crate) fn too_many_retries(retries: u32) -> Self {
        Self::new(ErrorKind::TooManyRetries(retries))
    }

    pub(crate) fn zero_pool_size() -> Self {
        Self::new(ErrorKind::ZeroPoolSize)
    }

    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the base URL did not start with `http://` or `https://`.
    #[must_use]
    pub fn is_invalid_base_url(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidBaseUrl(_))
    }

    /// Returns `true` if the timeout was zero.
    #[must_use]
    pub fn is_zero_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroTimeout)
    }

    /// Returns `true` if the maximum number of retries exceeded the allowed limit.
    #[must_use]
    pub fn is_too_many_retries(&self) -> bool {
        matches!(self.kind, ErrorKind::TooManyRetries(_))
    }

    /// Returns `true` if the connection pool size was zero.
    #[must_use]
    pub fn is_zero_pool_size(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroPoolSize)
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if backtraces are enabled, for
    /// example via the `RUST_BACKTRACE` environment variable.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::InvalidBaseUrl(url) => write!(
                f,
                "invalid base URL {url:?}: must start with \"http://\" or \"https://\""
            ),
            ErrorKind::ZeroTimeout => f.write_str("timeout must be greater than zero"),
            ErrorKind::TooManyRetries(n) => write!(
                f,
                "max retries is {n}, but at most {} are allowed",
                crate::config::MAX_RETRIES_LIMIT
            ),
            ErrorKind::ZeroPoolSize => {
                f.write_str("connection pool size must be greater than zero")
            }
        }
    }
}

impl std::error::Error for ConfigError {}
