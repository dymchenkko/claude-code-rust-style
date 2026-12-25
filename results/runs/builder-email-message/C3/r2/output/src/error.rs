use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

/// An error raised when an address or message part is invalid.
///
/// Use [`is_address`](Self::is_address), [`is_header`](Self::is_header) and
/// [`is_subject`](Self::is_subject) to find out which part was rejected.
#[derive(Debug)]
pub struct Error {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum ErrorKind {
    Address { input: String, reason: &'static str },
    HeaderName { name: String, reason: &'static str },
    HeaderValue { name: String },
    Subject,
}

impl Error {
    pub(crate) fn address(input: String, reason: &'static str) -> Self {
        Self::new(ErrorKind::Address { input, reason })
    }

    pub(crate) fn header_name(name: String, reason: &'static str) -> Self {
        Self::new(ErrorKind::HeaderName { name, reason })
    }

    pub(crate) fn header_value(name: String) -> Self {
        Self::new(ErrorKind::HeaderValue { name })
    }

    pub(crate) fn subject() -> Self {
        Self::new(ErrorKind::Subject)
    }

    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if an email address was invalid.
    #[must_use]
    pub fn is_address(&self) -> bool {
        matches!(self.kind, ErrorKind::Address { .. })
    }

    /// Returns `true` if a custom header had an invalid name or value.
    #[must_use]
    pub fn is_header(&self) -> bool {
        matches!(
            self.kind,
            ErrorKind::HeaderName { .. } | ErrorKind::HeaderValue { .. }
        )
    }

    /// Returns `true` if the subject was invalid.
    #[must_use]
    pub fn is_subject(&self) -> bool {
        matches!(self.kind, ErrorKind::Subject)
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::Address { input, reason } => {
                write!(f, "invalid email address {input:?}: {reason}")?;
            }
            ErrorKind::HeaderName { name, reason } => {
                write!(f, "invalid header name {name:?}: {reason}")?;
            }
            ErrorKind::HeaderValue { name } => {
                write!(
                    f,
                    "invalid value for header {name:?}: contains a line break"
                )?;
            }
            ErrorKind::Subject => f.write_str("invalid subject: contains a line break")?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {}
