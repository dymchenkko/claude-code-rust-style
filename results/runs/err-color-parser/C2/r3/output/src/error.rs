use std::error::Error;
use std::fmt;

/// The kind of problem found while parsing a color string.
///
/// This enum is `#[non_exhaustive]`: new kinds may be added in minor
/// releases, so matches on it need a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseColorErrorKind {
    /// The input is empty or contains only spaces.
    Empty,
    /// The input is not a hex color, an `rgb(...)` color or a known name.
    UnknownFormat,
    /// A character after `#` is not a hex digit.
    InvalidHexDigit,
    /// The number of hex digits after `#` is neither 3 nor 6.
    InvalidHexLength,
    /// `rgb` is not followed by `(`.
    ExpectedOpenParen,
    /// A decimal channel value was expected.
    ExpectedNumber,
    /// A `,` between channel values was expected.
    ExpectedComma,
    /// The closing `)` of `rgb(...)` was expected.
    ExpectedCloseParen,
    /// A channel value is greater than 255.
    OutOfRange,
    /// Unexpected characters follow an otherwise complete color.
    TrailingCharacters,
}

impl ParseColorErrorKind {
    fn description(self) -> &'static str {
        match self {
            Self::Empty => "empty color",
            Self::UnknownFormat => "unrecognized color format",
            Self::InvalidHexDigit => "invalid hex digit",
            Self::InvalidHexLength => "expected 3 or 6 hex digits",
            Self::ExpectedOpenParen => "expected `(`",
            Self::ExpectedNumber => "expected a number from 0 to 255",
            Self::ExpectedComma => "expected `,`",
            Self::ExpectedCloseParen => "expected `)`",
            Self::OutOfRange => "channel value is greater than 255",
            Self::TrailingCharacters => "unexpected characters after color",
        }
    }
}

impl fmt::Display for ParseColorErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// The error returned when a color string is invalid.
///
/// It carries the [kind](Self::kind) of problem and the byte
/// [offset](Self::offset) into the original input where the problem starts.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseColorError {
    kind: ParseColorErrorKind,
    offset: usize,
}

impl ParseColorError {
    pub(crate) fn new(kind: ParseColorErrorKind, offset: usize) -> Self {
        Self { kind, offset }
    }

    /// Returns which kind of problem was found.
    #[must_use]
    pub fn kind(&self) -> ParseColorErrorKind {
        self.kind
    }

    /// Returns the byte offset in the original input where the problem starts.
    ///
    /// The offset counts any leading spaces and always lies on a `char`
    /// boundary, so it can be used to slice the input. When the problem is
    /// that the color ended too early, the offset points just past its last
    /// non-space character.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid color at byte {}: {}", self.offset, self.kind)
    }
}

impl Error for ParseColorError {}
