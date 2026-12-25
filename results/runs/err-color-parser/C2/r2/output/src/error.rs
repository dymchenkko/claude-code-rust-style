use std::backtrace::Backtrace;
use std::fmt;

/// The kind of problem found in a color string. Kept private so new kinds can be added
/// without breaking callers; query it through the `is_*` methods on [`ParseColorError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Empty,
    UnknownFormat,
    InvalidHexDigit,
    InvalidHexLength,
    ExpectedNumber,
    OutOfRange,
    ExpectedComma,
    MissingParenthesis,
    TrailingCharacters,
}

/// The error returned by [`parse_color`](crate::parse_color) when the text is not a
/// valid color.
///
/// It reports where the problem starts ([`offset`](Self::offset)) and what kind of
/// problem it is (the `is_*` methods), so a user interface can highlight the faulty
/// part of the input.
///
/// # Example
///
/// ```
/// use colorparse::parse_color;
///
/// let err = parse_color("#12g456").unwrap_err();
/// assert!(err.is_invalid_hex_digit());
/// assert_eq!(err.offset(), 3);
/// ```
pub struct ParseColorError {
    kind: ErrorKind,
    offset: usize,
    backtrace: Backtrace,
}

impl ParseColorError {
    pub(crate) fn new(kind: ErrorKind, offset: usize) -> Self {
        Self {
            kind,
            offset,
            backtrace: Backtrace::capture(),
        }
    }

    /// Byte offset into the original input (including any leading spaces) where the
    /// problem starts.
    ///
    /// The offset is always on a `char` boundary and at most the input's length. It
    /// equals the length when the problem is that the input ends too early.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// The input is empty or contains only spaces.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kind == ErrorKind::Empty
    }

    /// The input is not a known color name and does not start like any supported form.
    #[must_use]
    pub fn is_unknown_format(&self) -> bool {
        self.kind == ErrorKind::UnknownFormat
    }

    /// A character after `#` is not a hex digit. The offset points at that character.
    #[must_use]
    pub fn is_invalid_hex_digit(&self) -> bool {
        self.kind == ErrorKind::InvalidHexDigit
    }

    /// The `#` is followed by a number of hex digits other than 3 or 6. The offset
    /// points at the `#`.
    #[must_use]
    pub fn is_invalid_hex_length(&self) -> bool {
        self.kind == ErrorKind::InvalidHexLength
    }

    /// A decimal number was expected inside `rgb(...)` but something else was found.
    #[must_use]
    pub fn is_expected_number(&self) -> bool {
        self.kind == ErrorKind::ExpectedNumber
    }

    /// A component inside `rgb(...)` is greater than 255. The offset points at the
    /// first digit of that number.
    #[must_use]
    pub fn is_out_of_range(&self) -> bool {
        self.kind == ErrorKind::OutOfRange
    }

    /// A comma between components inside `rgb(...)` is missing, for example because
    /// fewer than three components were given.
    #[must_use]
    pub fn is_expected_comma(&self) -> bool {
        self.kind == ErrorKind::ExpectedComma
    }

    /// The `(` after `rgb` or the `)` after the third component is missing, for
    /// example because more than three components were given.
    #[must_use]
    pub fn is_missing_parenthesis(&self) -> bool {
        self.kind == ErrorKind::MissingParenthesis
    }

    /// A valid color is followed by extra characters other than spaces.
    #[must_use]
    pub fn is_trailing_characters(&self) -> bool {
        self.kind == ErrorKind::TrailingCharacters
    }

    /// The backtrace captured when the error was created.
    ///
    /// It is only populated when backtraces are enabled, for example through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    fn description(&self) -> &'static str {
        match self.kind {
            ErrorKind::Empty => "color string is empty",
            ErrorKind::UnknownFormat => "unknown color format or name",
            ErrorKind::InvalidHexDigit => "invalid hex digit",
            ErrorKind::InvalidHexLength => "hex color must have 3 or 6 digits",
            ErrorKind::ExpectedNumber => "expected a decimal number",
            ErrorKind::OutOfRange => "color component is greater than 255",
            ErrorKind::ExpectedComma => "expected a comma",
            ErrorKind::MissingParenthesis => "missing parenthesis",
            ErrorKind::TrailingCharacters => "unexpected characters after color",
        }
    }
}

impl fmt::Debug for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseColorError")
            .field("kind", &self.kind)
            .field("offset", &self.offset)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for ParseColorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte offset {}", self.description(), self.offset)
    }
}

impl std::error::Error for ParseColorError {}
