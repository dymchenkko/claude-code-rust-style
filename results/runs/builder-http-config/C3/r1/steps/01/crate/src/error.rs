use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};
use std::time::Duration;

/// The reason a [`ClientConfig`](crate::ClientConfig) could not be created.
#[derive(Debug)]
pub(crate) enum ErrorKind {
    BaseUrl(String),
    Timeout(Duration),
    MaxRetries { value: u32, limit: u32 },
    PoolSize,
}

/// Error returned when a [`ClientConfig`](crate::ClientConfig) is invalid.
///
/// Use the `is_*` methods to find out which setting was rejected. The
/// [`Display`] output contains a human-readable description of the problem.
#[derive(Debug)]
pub struct ConfigError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ConfigError {
    pub(crate) fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the base URL lacks an `http://` or `https://` scheme.
    #[must_use]
    pub fn is_base_url(&self) -> bool {
        matches!(self.kind, ErrorKind::BaseUrl(_))
    }

    /// Returns `true` if the timeout was zero.
    #[must_use]
    pub fn is_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::Timeout(_))
    }

    /// Returns `true` if the maximum number of retries exceeded the limit.
    #[must_use]
    pub fn is_max_retries(&self) -> bool {
        matches!(self.kind, ErrorKind::MaxRetries { .. })
    }

    /// Returns `true` if the connection pool size was zero.
    #[must_use]
    pub fn is_pool_size(&self) -> bool {
        matches!(self.kind, ErrorKind::PoolSize)
    }
}

impl Display for ConfigError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::BaseUrl(url) => {
                write!(
                    f,
                    "invalid base URL {url:?}: must start with `http://` or `https://`"
                )?;
            }
            ErrorKind::Timeout(timeout) => {
                write!(f, "invalid timeout {timeout:?}: must be non-zero")?;
            }
            ErrorKind::MaxRetries { value, limit } => {
                write!(f, "invalid max retries {value}: must be at most {limit}")?;
            }
            ErrorKind::PoolSize => {
                f.write_str("invalid connection pool size 0: must be non-zero")?;
            }
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nBacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigError {}
