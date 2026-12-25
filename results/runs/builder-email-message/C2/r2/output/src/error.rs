use std::backtrace::Backtrace;
use std::fmt;

/// Error returned when a [`Message`](crate::Message) cannot be created.
///
/// Use the `is_*` methods to find out what went wrong. The [`Display`](fmt::Display)
/// output names the offending field and value and is meant for humans; its exact
/// wording is not part of the stable API.
#[derive(Debug)]
pub struct MessageError {
    kind: ErrorKind,
    field: String,
    value: String,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    /// An address is not of the form `local@domain`.
    Address,
    /// A custom header name is empty, malformed, or reserved.
    HeaderName,
    /// A subject or header value contains a line break.
    HeaderValue,
}

impl MessageError {
    pub(crate) fn new(kind: ErrorKind, field: &str, value: &str) -> Self {
        Self {
            kind,
            field: field.to_owned(),
            value: value.to_owned(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if an address is not of the form `local@domain`.
    ///
    /// An address must contain exactly one `@` with text on both sides and no
    /// line breaks or other control characters.
    #[must_use]
    pub fn is_invalid_address(&self) -> bool {
        self.kind == ErrorKind::Address
    }

    /// Returns `true` if a custom header name is empty, malformed, or reserved.
    ///
    /// Header names must consist of printable ASCII characters other than `:`
    /// and space, and must not be one of the headers the message manages itself
    /// (`From`, `To`, `Cc`, `Bcc`, `Reply-To`, `Subject`).
    #[must_use]
    pub fn is_invalid_header_name(&self) -> bool {
        self.kind == ErrorKind::HeaderName
    }

    /// Returns `true` if the subject or a custom header value contains a line break.
    #[must_use]
    pub fn is_invalid_header_value(&self) -> bool {
        self.kind == ErrorKind::HeaderValue
    }

    /// Returns the part of the message that was rejected, such as `"Cc"` or `"Subject"`.
    ///
    /// For custom header names and values this is the header name as supplied.
    #[must_use]
    pub fn field(&self) -> &str {
        &self.field
    }

    /// Returns the rejected value as supplied.
    #[must_use]
    pub fn value(&self) -> &str {
        &self.value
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
        let reason = match self.kind {
            ErrorKind::Address => {
                "address must contain exactly one `@` with text on both sides and no control characters"
            }
            ErrorKind::HeaderName => {
                "header name must be non-empty printable ASCII without `:` or spaces, and not a reserved header"
            }
            ErrorKind::HeaderValue => "value must not contain line breaks",
        };
        write!(f, "invalid {} {:?}: {reason}", self.field, self.value)
    }
}

impl std::error::Error for MessageError {}
