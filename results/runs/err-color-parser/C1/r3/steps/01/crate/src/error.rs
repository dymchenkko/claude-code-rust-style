//! Error type returned when a color string is invalid.

use std::error::Error;
use std::fmt;

/// The kind of problem found in an invalid color string.
///
/// New variants may be added in future releases, so matches on this type
/// must include a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input is empty or contains only spaces.
    Empty,
    /// The input does not start with `#`, `rgb(`, or a color name.
    UnrecognizedFormat,
    /// The input looks like a name but is not a supported color name.
    UnknownName,
    /// A character after `#` is not a hexadecimal digit.
    InvalidHexDigit,
    /// The number of hex digits after `#` is neither 3 nor 6.
    InvalidHexLength,
    /// `rgb` is not immediately followed by `(`.
    ExpectedOpenParen,
    /// A decimal number was expected inside `rgb(...)`.
    ExpectedNumber,
    /// A `,` was expected between two components of `rgb(...)`.
    ExpectedComma,
    /// A `)` was expected after the third component of `rgb(...)`.
    ExpectedCloseParen,
    /// A component of `rgb(...)` is greater than 255.
    ValueOutOfRange,
    /// A complete color is followed by unexpected characters.
    TrailingCharacters,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            Self::Empty => "color string is empty",
            Self::UnrecognizedFormat => "unrecognized color format",
            Self::UnknownName => "unknown color name",
            Self::InvalidHexDigit => "invalid hexadecimal digit",
            Self::InvalidHexLength => "expected 3 or 6 hexadecimal digits",
            Self::ExpectedOpenParen => "expected '('",
            Self::ExpectedNumber => "expected a decimal number",
            Self::ExpectedComma => "expected ','",
            Self::ExpectedCloseParen => "expected ')'",
            Self::ValueOutOfRange => "value is greater than 255",
            Self::TrailingCharacters => "unexpected characters after color",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// An error returned by [`parse_color`](crate::parse_color) for invalid
/// input.
///
/// It records where the problem starts, as a byte offset into the original
/// input (leading spaces included), and what kind of problem it is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseColorError {
    offset: usize,
    kind: ErrorKind,
}

impl ParseColorError {
    pub(crate) fn new(offset: usize, kind: ErrorKind) -> Self {
        Self { offset, kind }
    }

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// The offset is always on a `char` boundary and at most the input
    /// length. It equals the input length when the input ends too early.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns the kind of problem.
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte offset {}", self.kind, self.offset)
    }
}

impl Error for ParseColorError {}
