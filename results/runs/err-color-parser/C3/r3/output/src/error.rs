use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

/// The category of problem found in a color string.
///
/// Kept private so new categories can be added without breaking callers;
/// [`ParseError`] exposes one `is_*` query per variant instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Empty,
    UnknownFormat,
    InvalidHexDigit,
    HexLength,
    ExpectedNumber,
    OutOfRange,
    ExpectedComma,
    MissingParen,
    TrailingInput,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            Self::Empty => "the color is empty",
            Self::UnknownFormat => "not a known color name, `#` hex color or `rgb(...)` color",
            Self::InvalidHexDigit => "expected a hexadecimal digit",
            Self::HexLength => "a hex color needs exactly 3 or 6 digits",
            Self::ExpectedNumber => "expected a decimal number from 0 to 255",
            Self::OutOfRange => "the number is greater than 255",
            Self::ExpectedComma => "expected `,`",
            Self::MissingParen => "expected `)`",
            Self::TrailingInput => "unexpected text after the color",
        }
    }
}

/// Error returned when a color string cannot be parsed.
///
/// It reports where the problem starts, as a byte offset into the original
/// input passed to [`parse_color`](crate::parse_color) (leading spaces
/// included), and which kind of problem it is, via the `is_*` methods.
/// Offsets always fall on a `char` boundary, so `&input[err.offset()..]`
/// never panics.
///
/// # Examples
///
/// ```
/// let err = colorparse::parse_color("rgb(10, 300, 0)").unwrap_err();
/// assert_eq!(err.offset(), 8);
/// assert!(err.is_out_of_range());
/// ```
#[derive(Debug)]
pub struct ParseError {
    offset: usize,
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ParseError {
    pub(crate) fn new(kind: ErrorKind, offset: usize) -> Self {
        Self {
            offset,
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Byte offset in the original input where the problem starts.
    ///
    /// When the input ends too early (for example `rgb(1, 2, 3` or an
    /// all-space string), this is the input's length.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// The input is empty or contains only spaces.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kind == ErrorKind::Empty
    }

    /// The input is not a known name and starts with neither `#` nor `rgb(`.
    #[must_use]
    pub fn is_unknown_format(&self) -> bool {
        self.kind == ErrorKind::UnknownFormat
    }

    /// A character after `#` is not a hexadecimal digit.
    #[must_use]
    pub fn is_invalid_hex_digit(&self) -> bool {
        self.kind == ErrorKind::InvalidHexDigit
    }

    /// A hex color has a digit count other than 3 or 6; offset points at `#`.
    #[must_use]
    pub fn is_hex_length(&self) -> bool {
        self.kind == ErrorKind::HexLength
    }

    /// An `rgb(...)` component is missing or is not a decimal integer.
    #[must_use]
    pub fn is_expected_number(&self) -> bool {
        self.kind == ErrorKind::ExpectedNumber
    }

    /// An `rgb(...)` component is greater than 255.
    #[must_use]
    pub fn is_out_of_range(&self) -> bool {
        self.kind == ErrorKind::OutOfRange
    }

    /// A `,` between `rgb(...)` components is missing.
    #[must_use]
    pub fn is_expected_comma(&self) -> bool {
        self.kind == ErrorKind::ExpectedComma
    }

    /// The closing `)` of `rgb(...)` is missing or not where expected.
    ///
    /// This includes a fourth component, as in `rgb(1, 2, 3, 4)`.
    #[must_use]
    pub fn is_missing_paren(&self) -> bool {
        self.kind == ErrorKind::MissingParen
    }

    /// Extra text follows an otherwise complete color, as in `rgb(1, 2, 3) x`.
    #[must_use]
    pub fn is_trailing_input(&self) -> bool {
        self.kind == ErrorKind::TrailingInput
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid color at byte {}: {}",
            self.offset,
            self.kind.description()
        )?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}
