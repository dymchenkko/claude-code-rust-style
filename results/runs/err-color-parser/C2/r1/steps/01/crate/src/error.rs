//! The error type returned when a color string cannot be parsed.

use std::error::Error;
use std::fmt;

/// The error returned by [`parse_color`](crate::parse_color) for invalid input.
///
/// It tells where the problem starts, as a byte offset into the original
/// input (including any leading whitespace), and what kind of problem it is.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, ParseColorErrorKind};
///
/// let input = "#12x456";
/// let err = parse_color(input).unwrap_err();
/// assert_eq!(err.kind(), ParseColorErrorKind::InvalidHexDigit);
/// assert_eq!(&input[err.offset()..], "x456");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseColorError {
    kind: ParseColorErrorKind,
    offset: usize,
}

impl ParseColorError {
    pub(crate) const fn new(kind: ParseColorErrorKind, offset: usize) -> Self {
        Self { kind, offset }
    }

    /// Returns the kind of problem found in the input.
    #[must_use]
    pub const fn kind(&self) -> ParseColorErrorKind {
        self.kind
    }

    /// Returns the byte offset in the original input where the problem starts.
    ///
    /// The offset always lies on a `char` boundary and is at most the length
    /// of the input, so it can be used to slice the input. It equals the input
    /// length when the input ended too early.
    #[must_use]
    pub const fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte offset {}", self.kind, self.offset)
    }
}

impl Error for ParseColorError {}

/// The kind of problem described by a [`ParseColorError`].
///
/// New kinds may be added in future releases, so matches on this type need a
/// wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseColorErrorKind {
    /// The input is empty or contains only whitespace.
    ///
    /// The offset is the input length.
    Empty,
    /// The input does not start with `#`, `rgb(` or a known color name.
    ///
    /// The offset is the start of the unrecognized text.
    UnknownFormat,
    /// A character after `#` is not a hex digit.
    ///
    /// The offset is that character.
    InvalidHexDigit,
    /// The number of hex digits after `#` is neither 3 nor 6.
    ///
    /// The offset is the `#`.
    InvalidHexLength,
    /// A decimal number was expected inside `rgb(...)` but not found.
    ///
    /// The offset is where the number should start.
    ExpectedNumber,
    /// A number inside `rgb(...)` is greater than 255.
    ///
    /// The offset is the first digit of the number.
    NumberOutOfRange,
    /// A comma was expected between two numbers inside `rgb(...)`.
    ///
    /// The offset is where the comma should be.
    ExpectedComma,
    /// The `(` after `rgb` is missing.
    ///
    /// The offset is where the `(` should be.
    MissingOpenParen,
    /// The `)` after the third number in `rgb(...)` is missing.
    ///
    /// The offset is where the `)` should be.
    MissingCloseParen,
    /// Unexpected text follows an otherwise valid color.
    ///
    /// The offset is the start of the extra text.
    TrailingInput,
}

impl fmt::Display for ParseColorErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            Self::Empty => "empty color string",
            Self::UnknownFormat => "unknown color format",
            Self::InvalidHexDigit => "invalid hex digit",
            Self::InvalidHexLength => "hex color must have 3 or 6 digits",
            Self::ExpectedNumber => "expected a decimal number",
            Self::NumberOutOfRange => "number must be between 0 and 255",
            Self::ExpectedComma => "expected ','",
            Self::MissingOpenParen => "expected '('",
            Self::MissingCloseParen => "expected ')'",
            Self::TrailingInput => "unexpected text after color",
        };
        f.write_str(msg)
    }
}
