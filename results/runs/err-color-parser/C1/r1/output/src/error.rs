//! The error returned when a color string cannot be parsed.

use std::error::Error;
use std::fmt;

/// The kind of problem found while parsing a color string.
///
/// New kinds may be added in future releases, so matches on this enum need a
/// wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseColorErrorKind {
    /// The input is empty or contains only spaces. The offset is always 0.
    Empty,
    /// The input starts with a word that is neither a known color name nor
    /// `rgb`.
    UnknownName,
    /// The input does not start with `#`, a color name or `rgb(`.
    UnrecognizedFormat,
    /// A character after `#` is not a hexadecimal digit.
    InvalidHexDigit,
    /// The number of hexadecimal digits after `#` is neither 3 nor 6.
    InvalidHexLength,
    /// `rgb` is not immediately followed by `(`.
    ExpectedOpenParen,
    /// A decimal number was expected inside `rgb(...)`.
    ExpectedNumber,
    /// A number inside `rgb(...)` is greater than 255.
    ComponentOutOfRange,
    /// A `,` was expected between two numbers inside `rgb(...)`.
    ExpectedComma,
    /// A `)` was expected after the third number inside `rgb(...)`.
    ExpectedCloseParen,
    /// A complete color was parsed, but more characters follow it.
    TrailingCharacters,
}

impl ParseColorErrorKind {
    fn description(self) -> &'static str {
        match self {
            Self::Empty => "empty color string",
            Self::UnknownName => "unknown color name",
            Self::UnrecognizedFormat => "unrecognized color format",
            Self::InvalidHexDigit => "invalid hexadecimal digit",
            Self::InvalidHexLength => "expected 3 or 6 hexadecimal digits",
            Self::ExpectedOpenParen => "expected '('",
            Self::ExpectedNumber => "expected a number",
            Self::ComponentOutOfRange => "number is greater than 255",
            Self::ExpectedComma => "expected ','",
            Self::ExpectedCloseParen => "expected ')'",
            Self::TrailingCharacters => "unexpected characters after color",
        }
    }
}

impl fmt::Display for ParseColorErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// An error returned by [`parse_color`](crate::parse_color) when the input is
/// not a valid color.
///
/// It reports where the problem starts, as a byte offset into the original
/// input (leading spaces included), and what kind of problem it is. The offset
/// always lies on a `char` boundary and is at most the input length; it equals
/// the end of the color text when more input was expected.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseColorError {
    offset: usize,
    kind: ParseColorErrorKind,
}

impl ParseColorError {
    pub(crate) fn new(offset: usize, kind: ParseColorErrorKind) -> Self {
        Self { offset, kind }
    }

    /// Returns the byte offset in the input where the problem starts.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns the kind of problem.
    #[must_use]
    pub fn kind(&self) -> ParseColorErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid color at byte {}: {}", self.offset, self.kind)
    }
}

impl Error for ParseColorError {}
