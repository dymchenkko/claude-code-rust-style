use std::backtrace::Backtrace;
use std::fmt::{self, Display, Formatter};

use crate::config::MAX_RETRIES_LIMIT;

/// Error returned when a [`ClientConfig`](crate::ClientConfig) is invalid.
///
/// Use the `is_*` methods to find out which setting was rejected.
#[derive(Debug)]
pub struct ConfigError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    InvalidBaseUrl,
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
        matches!(self.kind, ErrorKind::InvalidBaseUrl)
    }

    /// Returns `true` if the timeout was zero.
    #[must_use]
    pub fn is_zero_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroTimeout)
    }

    /// Returns `true` if more retries than allowed were requested.
    #[must_use]
    pub fn is_too_many_retries(&self) -> bool {
        matches!(self.kind, ErrorKind::TooManyRetries(_))
    }

    /// Returns `true` if the connection pool size was zero.
    #[must_use]
    pub fn is_zero_pool_size(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroPoolSize)
    }
}

impl Display for ConfigError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::InvalidBaseUrl => {
                f.write_str("invalid base URL: must start with `http://` or `https://`")?;
            }
            ErrorKind::ZeroTimeout => f.write_str("invalid timeout: must be greater than zero")?,
            ErrorKind::TooManyRetries(n) => {
                write!(
                    f,
                    "invalid max retries: got {n}, at most {MAX_RETRIES_LIMIT} allowed"
                )?;
            }
            ErrorKind::ZeroPoolSize => {
                f.write_str("invalid connection pool size: must be greater than zero")?;
            }
        }
        if self.backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigError {}
