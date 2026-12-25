//! The error type returned when a color string is invalid.

use std::error::Error;
use std::fmt;

/// The kind of problem found in an invalid color string.
///
/// New kinds may be added in future versions, so matches on this type need a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseColorErrorKind {
    /// The text is empty or contains only spaces.
    Empty,
    /// The text is not a hex color, an `rgb(...)` color or a known color name.
    UnknownFormat,
    /// A character after `#` is not a hex digit.
    InvalidHexDigit,
    /// The number of hex digits after `#` is neither 3 nor 6.
    InvalidHexLength,
    /// `rgb` is not followed by `(`.
    ExpectedOpenParen,
    /// A decimal number was expected inside `rgb(...)`.
    ExpectedNumber,
    /// A number inside `rgb(...)` is greater than 255.
    ValueOutOfRange,
    /// A `,` was expected between two numbers inside `rgb(...)`.
    ExpectedComma,
    /// A `)` was expected after the third number inside `rgb(...)`.
    ExpectedCloseParen,
    /// Unexpected text follows an otherwise complete color.
    TrailingCharacters,
}

impl fmt::Display for ParseColorErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let description = match self {
            Self::Empty => "empty color string",
            Self::UnknownFormat => "unknown color format",
            Self::InvalidHexDigit => "invalid hex digit",
            Self::InvalidHexLength => "hex color must have 3 or 6 digits",
            Self::ExpectedOpenParen => "expected '('",
            Self::ExpectedNumber => "expected a number",
            Self::ValueOutOfRange => "value must be between 0 and 255",
            Self::ExpectedComma => "expected ','",
            Self::ExpectedCloseParen => "expected ')'",
            Self::TrailingCharacters => "unexpected characters after color",
        };
        f.write_str(description)
    }
}

/// An error returned by [`parse_color`](crate::parse_color) when the text is not a valid color.
///
/// It carries the byte offset in the original text where the problem starts, suitable for
/// highlighting, and the [`ParseColorErrorKind`] of problem.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseColorError {
    offset: usize,
    kind: ParseColorErrorKind,
}

impl ParseColorError {
    pub(crate) fn new(offset: usize, kind: ParseColorErrorKind) -> Self {
        Self { offset, kind }
    }

    /// Returns the byte offset in the original text where the problem starts.
    ///
    /// The offset counts leading spaces and always lies on a `char` boundary. It equals the
    /// text length when the problem is that the text ends too early.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns the kind of problem.
    pub fn kind(&self) -> ParseColorErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.offset)
    }
}

impl Error for ParseColorError {}
