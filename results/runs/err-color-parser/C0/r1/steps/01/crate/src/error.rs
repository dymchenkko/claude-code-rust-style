use std::fmt;

/// The kind of problem found by [`parse_color`](crate::parse_color).
///
/// New kinds may be added in future minor releases, so `match` on this enum
/// must include a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input is empty or contains only spaces.
    Empty,
    /// A character that cannot start a color, such as a digit or punctuation.
    UnexpectedChar,
    /// A word that is not a known color name (and not `rgb`).
    UnknownName,
    /// A character after `#` that is not a hexadecimal digit.
    InvalidHexDigit,
    /// `#` followed by a number of hex digits other than 3 or 6.
    InvalidHexLength,
    /// `rgb` not immediately followed by `(`.
    ExpectedOpenParen,
    /// A decimal number was expected inside `rgb(...)`.
    ExpectedNumber,
    /// A number inside `rgb(...)` is greater than 255.
    OutOfRange,
    /// A `,` was expected between the numbers of `rgb(...)`.
    ExpectedComma,
    /// A `)` was expected after the third number of `rgb(...)`.
    ExpectedCloseParen,
    /// Extra characters follow an otherwise complete color.
    TrailingChars,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            ErrorKind::Empty => "empty color string",
            ErrorKind::UnexpectedChar => "unexpected character",
            ErrorKind::UnknownName => "unknown color name",
            ErrorKind::InvalidHexDigit => "invalid hex digit",
            ErrorKind::InvalidHexLength => "expected 3 or 6 hex digits",
            ErrorKind::ExpectedOpenParen => "expected '('",
            ErrorKind::ExpectedNumber => "expected a number from 0 to 255",
            ErrorKind::OutOfRange => "number is greater than 255",
            ErrorKind::ExpectedComma => "expected ','",
            ErrorKind::ExpectedCloseParen => "expected ')'",
            ErrorKind::TrailingChars => "unexpected characters after color",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// Error returned by [`parse_color`](crate::parse_color) when the text is not
/// a valid color.
///
/// It carries the byte offset in the *original, untrimmed* input where the
/// problem starts, and the [`ErrorKind`]. The offset always lies on a `char`
/// boundary and is at most `input.len()`; it equals `input.len()` when the
/// problem is that the input ended too early.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseColorError {
    offset: usize,
    kind: ErrorKind,
}

impl ParseColorError {
    pub(crate) fn new(offset: usize, kind: ErrorKind) -> Self {
        Self { offset, kind }
    }

    /// Byte offset in the original input where the problem starts.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Which kind of problem was found.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.offset)
    }
}

impl std::error::Error for ParseColorError {}
