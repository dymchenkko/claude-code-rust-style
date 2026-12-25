//! Error types.

use std::backtrace::Backtrace;
use std::error::Error;
use std::fmt;

/// The error returned when a string is not a valid email address.
///
/// See [`Address`](crate::Address) for what counts as valid.
#[derive(Debug)]
pub struct AddressError {
    address: String,
    problem: AddressProblem,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AddressProblem {
    AtCount,
    EmptyPart,
    LineBreak,
}

impl AddressError {
    pub(crate) fn new(address: String, problem: AddressProblem) -> Self {
        Self {
            address,
            problem,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the address that was rejected.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when backtraces are enabled, for
    /// example via the `RUST_BACKTRACE` environment variable.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let reason = match self.problem {
            AddressProblem::AtCount => "it must contain exactly one '@'",
            AddressProblem::EmptyPart => "it must have text on both sides of the '@'",
            AddressProblem::LineBreak => "it must not contain line breaks",
        };
        write!(f, "invalid email address {:?}: {reason}", self.address)
    }
}

impl Error for AddressError {}

/// The error returned when a [`Message`](crate::Message) cannot be created.
///
/// Use the `is_*` methods to find out which part of the message was invalid.
#[derive(Debug)]
pub struct MessageError(Box<Inner>);

// Boxed so that `Result<_, MessageError>` stays pointer-sized.
#[derive(Debug)]
struct Inner {
    kind: MessageErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug)]
enum MessageErrorKind {
    Address {
        field: &'static str,
        source: AddressError,
    },
    Subject,
    HeaderName {
        name: String,
    },
    HeaderValue {
        name: String,
    },
}

impl MessageError {
    pub(crate) fn address(field: &'static str, source: AddressError) -> Self {
        Self::from_kind(MessageErrorKind::Address { field, source })
    }

    pub(crate) fn subject() -> Self {
        Self::from_kind(MessageErrorKind::Subject)
    }

    pub(crate) fn header_name(name: String) -> Self {
        Self::from_kind(MessageErrorKind::HeaderName { name })
    }

    pub(crate) fn header_value(name: String) -> Self {
        Self::from_kind(MessageErrorKind::HeaderValue { name })
    }

    fn from_kind(kind: MessageErrorKind) -> Self {
        Self(Box::new(Inner {
            kind,
            backtrace: Backtrace::capture(),
        }))
    }

    /// Returns `true` if one of the addresses (`From`, `To`, `Cc`, `Bcc` or
    /// `Reply-To`) was invalid.
    ///
    /// The underlying [`AddressError`] is available through
    /// [`Error::source`].
    #[must_use]
    pub fn is_invalid_address(&self) -> bool {
        matches!(self.0.kind, MessageErrorKind::Address { .. })
    }

    /// Returns `true` if the subject contained a line break.
    #[must_use]
    pub fn is_invalid_subject(&self) -> bool {
        matches!(self.0.kind, MessageErrorKind::Subject)
    }

    /// Returns `true` if a custom header had an invalid name or value.
    #[must_use]
    pub fn is_invalid_header(&self) -> bool {
        matches!(
            self.0.kind,
            MessageErrorKind::HeaderName { .. } | MessageErrorKind::HeaderValue { .. }
        )
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when backtraces are enabled, for
    /// example via the `RUST_BACKTRACE` environment variable.
    pub fn backtrace(&self) -> &Backtrace {
        &self.0.backtrace
    }
}

impl fmt::Display for MessageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.0.kind {
            MessageErrorKind::Address { field, source } => {
                write!(f, "invalid {field} address {:?}", source.address())
            }
            MessageErrorKind::Subject => f.write_str("subject must not contain line breaks"),
            MessageErrorKind::HeaderName { name } => write!(
                f,
                "invalid header name {name:?}: it must be non-empty printable ASCII without ':' or spaces"
            ),
            MessageErrorKind::HeaderValue { name } => {
                write!(f, "value of header {name:?} must not contain line breaks")
            }
        }
    }
}

impl Error for MessageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match &self.0.kind {
            MessageErrorKind::Address { source, .. } => Some(source),
            _ => None,
        }
    }
}
