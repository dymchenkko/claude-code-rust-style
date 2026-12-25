use std::error::Error;
use std::fmt::{self, Display, Formatter};

/// The category of problem that made a color string invalid.
///
/// New kinds may be added in minor releases, so `match` statements need a
/// wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The text is empty or contains only spaces.
    Empty,
    /// The text is not a hex color, an `rgb(...)` color, or a known color name.
    UnknownFormat,
    /// A character after `#` is not a hexadecimal digit.
    InvalidHexDigit,
    /// The number of hex digits after `#` is neither 3 nor 6.
    HexLength,
    /// The `(` after `rgb` is missing.
    ExpectedOpenParen,
    /// A decimal channel value was expected but something else was found.
    ExpectedNumber,
    /// A `,` between channel values was expected but something else was found.
    ExpectedComma,
    /// The closing `)` is missing, or more than three values were given.
    ExpectedCloseParen,
    /// A channel value is greater than 255.
    OutOfRange,
    /// Extra characters follow an otherwise complete `rgb(...)` color.
    TrailingInput,
}

impl Display for ErrorKind {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let text = match self {
            Self::Empty => "empty color string",
            Self::UnknownFormat => "unrecognized color format",
            Self::InvalidHexDigit => "invalid hex digit",
            Self::HexLength => "hex color must have 3 or 6 digits",
            Self::ExpectedOpenParen => "expected `(`",
            Self::ExpectedNumber => "expected a number from 0 to 255",
            Self::ExpectedComma => "expected `,`",
            Self::ExpectedCloseParen => "expected `)`",
            Self::OutOfRange => "channel value is greater than 255",
            Self::TrailingInput => "unexpected characters after color",
        };
        f.write_str(text)
    }
}

/// The error returned when a color string cannot be parsed.
///
/// It reports [what went wrong](ParseError::kind) and the
/// [byte offset](ParseError::offset) in the original input where the problem
/// starts, so a user interface can highlight the faulty part of the text.
///
/// # Examples
///
/// ```
/// use colorparse::{parse_color, ErrorKind};
///
/// let err = parse_color("rgb(10, 300, 0)").unwrap_err();
/// assert_eq!(err.kind(), ErrorKind::OutOfRange);
/// assert_eq!(err.offset(), 8);
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParseError {
    kind: ErrorKind,
    offset: usize,
}

impl ParseError {
    pub(crate) fn new(kind: ErrorKind, offset: usize) -> Self {
        Self { kind, offset }
    }

    /// Returns the category of the problem.
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Returns the byte offset in the original input where the problem starts.
    ///
    /// The offset always lies on a `char` boundary and is at most the input
    /// length. It equals the input length when more text was expected, e.g.
    /// for a missing closing `)`.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.offset)
    }
}

impl Error for ParseError {}
