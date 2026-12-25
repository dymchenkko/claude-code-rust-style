use std::fmt;

/// The kind of problem found while parsing a color string.
///
/// New variants may be added in future releases, so matches on this enum
/// must include a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input is empty or contains only spaces.
    Empty,
    /// The input starts with a character that cannot begin any color form
    /// (not `#` and not a letter).
    UnexpectedCharacter,
    /// The input is a word that is not a known color name.
    UnknownName,
    /// A character after `#` is not a hexadecimal digit.
    InvalidHexDigit,
    /// The number of hex digits after `#` is neither 3 nor 6.
    InvalidHexLength,
    /// `rgb` is not immediately followed by `(`.
    ExpectedOpenParen,
    /// A decimal number was expected inside `rgb(...)`.
    ExpectedNumber,
    /// A `,` was expected between two numbers inside `rgb(...)`.
    ExpectedComma,
    /// A `)` was expected after the third number inside `rgb(...)`.
    ExpectedCloseParen,
    /// A number inside `rgb(...)` is greater than 255.
    ValueOutOfRange,
    /// Extra characters follow an otherwise complete color.
    TrailingCharacters,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            ErrorKind::Empty => "empty color string",
            ErrorKind::UnexpectedCharacter => "unexpected character",
            ErrorKind::UnknownName => "unknown color name",
            ErrorKind::InvalidHexDigit => "invalid hex digit",
            ErrorKind::InvalidHexLength => "hex color must have 3 or 6 digits",
            ErrorKind::ExpectedOpenParen => "expected `(`",
            ErrorKind::ExpectedNumber => "expected a number",
            ErrorKind::ExpectedComma => "expected `,`",
            ErrorKind::ExpectedCloseParen => "expected `)`",
            ErrorKind::ValueOutOfRange => "value must be between 0 and 255",
            ErrorKind::TrailingCharacters => "unexpected characters after color",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// The error returned by [`parse_color`](crate::parse_color) for invalid input.
///
/// It reports *what* went wrong ([`kind`](Self::kind)) and *where*
/// ([`offset`](Self::offset)).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseColorError {
    kind: ErrorKind,
    offset: usize,
}

impl ParseColorError {
    pub(crate) fn new(kind: ErrorKind, offset: usize) -> Self {
        Self { kind, offset }
    }

    /// The kind of problem.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Byte offset into the original input (leading spaces included) where
    /// the problem starts.
    ///
    /// The offset is always a valid UTF-8 character boundary of the input
    /// and is at most `input.len()`; it equals `input.len()` when the input
    /// ended too early.
    pub fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.offset)
    }
}

impl std::error::Error for ParseColorError {}
