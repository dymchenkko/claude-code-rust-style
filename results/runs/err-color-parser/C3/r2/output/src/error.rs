use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

/// Internal classification of a parse failure.
///
/// Not public so new failure kinds can be added without breaking callers;
/// [`ParseError`] exposes one `is_*` method per kind instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Empty,
    UnknownName,
    InvalidHexDigit,
    HexLength,
    OutOfRange,
    MissingParen,
    Unexpected,
}

impl ErrorKind {
    fn describe(self) -> &'static str {
        match self {
            Self::Empty => "no color given",
            Self::UnknownName => "unknown color name",
            Self::InvalidHexDigit => "invalid hex digit",
            Self::HexLength => "hex color must have 3 or 6 digits",
            Self::OutOfRange => "channel value must be between 0 and 255",
            Self::MissingParen => "missing parenthesis",
            Self::Unexpected => "unexpected character",
        }
    }
}

/// Error returned when a string is not a valid color.
///
/// Carries the byte offset where the problem starts, measured in the
/// original input (including any leading whitespace), and the kind of
/// problem, queried through the `is_*` methods. Exactly one `is_*` method
/// returns `true` for any given error.
///
/// # Examples
///
/// ```
/// let err = colorparse::parse_color("rgb(10, 300, 0)").unwrap_err();
/// assert!(err.is_out_of_range());
/// assert_eq!(err.offset(), 8);
/// ```
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    offset: usize,
    backtrace: Backtrace,
}

impl ParseError {
    pub(crate) fn new(kind: ErrorKind, offset: usize) -> Self {
        Self {
            kind,
            offset,
            backtrace: Backtrace::capture(),
        }
    }

    /// Byte offset in the input where the problem starts.
    ///
    /// The offset always lies on a `char` boundary and may equal the input
    /// length when the input ends too early (e.g. a missing `)`).
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// The input is empty or contains only whitespace.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kind == ErrorKind::Empty
    }

    /// The input is a word that is not a known color name.
    ///
    /// The offset points at the start of the word.
    #[must_use]
    pub fn is_unknown_name(&self) -> bool {
        self.kind == ErrorKind::UnknownName
    }

    /// A character after `#` is not a hex digit.
    ///
    /// The offset points at the offending character.
    #[must_use]
    pub fn is_invalid_hex_digit(&self) -> bool {
        self.kind == ErrorKind::InvalidHexDigit
    }

    /// A `#` color has a number of hex digits other than 3 or 6.
    ///
    /// The offset points at the `#`.
    #[must_use]
    pub fn is_hex_length(&self) -> bool {
        self.kind == ErrorKind::HexLength
    }

    /// An `rgb(...)` channel value is greater than 255.
    ///
    /// The offset points at the first digit of the number.
    #[must_use]
    pub fn is_out_of_range(&self) -> bool {
        self.kind == ErrorKind::OutOfRange
    }

    /// The `(` after `rgb` or the closing `)` is missing.
    ///
    /// The offset points where the parenthesis was expected.
    #[must_use]
    pub fn is_missing_paren(&self) -> bool {
        self.kind == ErrorKind::MissingParen
    }

    /// Any other syntax problem: a missing number or comma, or extra text.
    ///
    /// The offset points at the unexpected character, or at the end of the
    /// input if a number or comma is missing there.
    #[must_use]
    pub fn is_unexpected(&self) -> bool {
        self.kind == ErrorKind::Unexpected
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid color: {} at byte {}",
            self.kind.describe(),
            self.offset
        )?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}
