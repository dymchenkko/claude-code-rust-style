//! The error type returned when a message cannot be created.

use std::fmt;

/// The reason a [`Message`](crate::Message) could not be created.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// An address does not contain exactly one `@` with text on both sides,
    /// or contains a line break.
    InvalidAddress(String),
    /// A custom header name is empty or contains characters other than
    /// printable ASCII excluding `:`.
    InvalidHeaderName(String),
    /// A subject or custom header value contains a line break.
    InvalidHeaderValue(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidAddress(address) => {
                write!(f, "invalid email address: {address:?}")
            }
            Error::InvalidHeaderName(name) => {
                write!(f, "invalid header name: {name:?}")
            }
            Error::InvalidHeaderValue(value) => {
                write!(f, "invalid header value: {value:?}")
            }
        }
    }
}

impl std::error::Error for Error {}
