use std::backtrace::Backtrace;
use std::fmt;

/// Error returned when a [`Message`](crate::Message) cannot be created.
///
/// A message is rejected when one of its addresses is malformed, or when its
/// subject or a custom header could not be rendered as a single header line.
/// Use [`is_invalid_address`](Self::is_invalid_address) and
/// [`is_invalid_header`](Self::is_invalid_header) to tell the cases apart, and
/// [`Display`](fmt::Display) for a human-readable description.
#[derive(Debug)]
pub struct MessageError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum ErrorKind {
    InvalidAddress {
        field: &'static str,
        address: String,
    },
    InvalidHeader {
        field: String,
        reason: &'static str,
    },
}

impl MessageError {
    pub(crate) fn invalid_address(field: &'static str, address: &str) -> Self {
        Self::new(ErrorKind::InvalidAddress {
            field,
            address: address.to_owned(),
        })
    }

    pub(crate) fn invalid_header(field: &str, reason: &'static str) -> Self {
        Self::new(ErrorKind::InvalidHeader {
            field: field.to_owned(),
            reason,
        })
    }

    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the message was rejected because an address is malformed.
    ///
    /// An address is valid when it contains exactly one `@` with non-empty text on
    /// both sides, and no line breaks.
    #[must_use]
    pub fn is_invalid_address(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidAddress { .. })
    }

    /// Returns `true` if the message was rejected because the subject or a custom
    /// header cannot be rendered as a single, well-formed header line.
    #[must_use]
    pub fn is_invalid_header(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidHeader { .. })
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for MessageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ErrorKind::InvalidAddress { field, address } => write!(
                f,
                "invalid {field} address {address:?}: expected exactly one '@' with text on both sides"
            ),
            ErrorKind::InvalidHeader { field, reason } => {
                write!(f, "invalid header {field:?}: {reason}")
            }
        }
    }
}

impl std::error::Error for MessageError {}
