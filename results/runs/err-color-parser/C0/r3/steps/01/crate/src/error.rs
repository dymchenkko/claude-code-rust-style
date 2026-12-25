use std::fmt;

/// The kind of problem found while parsing a color string.
///
/// New variants may be added in future versions, so matches on this enum
/// must include a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input is empty or contains only spaces. The offset is `input.len()`.
    Empty,
    /// The input does not start with `#`, `rgb`, or a known color name.
    UnknownFormat,
    /// A character after `#` is not a hexadecimal digit.
    InvalidHexDigit,
    /// The number of hex digits after `#` is neither 3 nor 6.
    InvalidHexLength,
    /// `rgb` is not followed by `(`.
    ExpectedOpenParen,
    /// A decimal number was expected inside `rgb(...)`.
    ExpectedNumber,
    /// A `,` was expected between two numbers inside `rgb(...)`.
    ExpectedComma,
    /// A `)` was expected after the third number inside `rgb(...)`.
    ExpectedCloseParen,
    /// A number inside `rgb(...)` is greater than 255.
    ValueOutOfRange,
    /// A complete color was parsed but more characters follow it.
    TrailingCharacters,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            ErrorKind::Empty => "empty color string",
            ErrorKind::UnknownFormat => "unrecognized color format",
            ErrorKind::InvalidHexDigit => "invalid hexadecimal digit",
            ErrorKind::InvalidHexLength => "expected 3 or 6 hexadecimal digits",
            ErrorKind::ExpectedOpenParen => "expected '('",
            ErrorKind::ExpectedNumber => "expected a decimal number",
            ErrorKind::ExpectedComma => "expected ','",
            ErrorKind::ExpectedCloseParen => "expected ')'",
            ErrorKind::ValueOutOfRange => "color component is greater than 255",
            ErrorKind::TrailingCharacters => "unexpected characters after color",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// An error returned by [`parse_color`](crate::parse_color) for invalid input.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseError {
    offset: usize,
    kind: ErrorKind,
}

impl ParseError {
    pub(crate) fn new(kind: ErrorKind, offset: usize) -> Self {
        ParseError { offset, kind }
    }

    /// Byte offset into the original input (before trimming) where the
    /// problem starts.
    ///
    /// The offset is always a valid `char` boundary of the input and is at
    /// most `input.len()`. When more text was expected (for example a missing
    /// `)`), it points just past the last non-space character.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// The kind of problem.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.offset)
    }
}

impl std::error::Error for ParseError {}
