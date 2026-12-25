//! Error type for rejected configurations.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};
use std::time::Duration;

/// Why a configuration was rejected.
#[derive(Debug)]
enum ErrorKind {
    InvalidBaseUrl(String),
    ZeroTimeout,
    TooManyRetries { requested: u32, max: u32 },
    ZeroPoolSize,
}

/// A configuration setting was outside its valid range.
///
/// Returned by [`ClientConfig::new`](crate::ClientConfig::new) and
/// [`ClientConfigBuilder::build`](crate::ClientConfigBuilder::build).
/// Use the `is_*` methods to find out which setting was rejected.
#[derive(Debug)]
pub struct ConfigError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ConfigError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    pub(crate) fn invalid_base_url(url: &str) -> Self {
        Self::new(ErrorKind::InvalidBaseUrl(url.to_owned()))
    }

    pub(crate) fn zero_timeout() -> Self {
        Self::new(ErrorKind::ZeroTimeout)
    }

    pub(crate) fn too_many_retries(requested: u32, max: u32) -> Self {
        Self::new(ErrorKind::TooManyRetries { requested, max })
    }

    pub(crate) fn zero_pool_size() -> Self {
        Self::new(ErrorKind::ZeroPoolSize)
    }

    /// Returns `true` if the base URL did not start with `http://` or `https://`.
    #[must_use]
    pub fn is_invalid_base_url(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidBaseUrl(_))
    }

    /// Returns `true` if the timeout was [`Duration::ZERO`].
    #[must_use]
    pub fn is_zero_timeout(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroTimeout)
    }

    /// Returns `true` if more retries were requested than allowed.
    #[must_use]
    pub fn is_too_many_retries(&self) -> bool {
        matches!(self.kind, ErrorKind::TooManyRetries { .. })
    }

    /// Returns `true` if the connection pool size was zero.
    #[must_use]
    pub fn is_zero_pool_size(&self) -> bool {
        matches!(self.kind, ErrorKind::ZeroPoolSize)
    }
}

impl Display for ConfigError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::InvalidBaseUrl(url) => write!(
                f,
                "invalid base URL {url:?}: must start with \"http://\" or \"https://\""
            )?,
            ErrorKind::ZeroTimeout => write!(
                f,
                "invalid timeout {:?}: must be greater than zero",
                Duration::ZERO
            )?,
            ErrorKind::TooManyRetries { requested, max } => {
                write!(f, "invalid max retries {requested}: must be at most {max}")?;
            }
            ErrorKind::ZeroPoolSize => {
                f.write_str("invalid connection pool size 0: must be greater than zero")?;
            }
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ConfigError {}
