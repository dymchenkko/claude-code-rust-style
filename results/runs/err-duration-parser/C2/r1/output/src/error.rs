use std::backtrace::Backtrace;
use std::error::Error;
use std::fmt;

/// The reason a duration could not be parsed.
///
/// Kept private so new kinds can be added without breaking callers; use the
/// `is_*` methods on [`ParseDurationError`] instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Empty,
    UnexpectedCharacter,
    MissingUnit,
    UnknownUnit,
    FractionalNumber,
    DuplicateUnit,
    UnitOutOfOrder,
    Overflow,
}

impl ErrorKind {
    const fn description(self) -> &'static str {
        match self {
            Self::Empty => "input is empty",
            Self::UnexpectedCharacter => "unexpected character, expected a number",
            Self::MissingUnit => "number has no unit",
            Self::UnknownUnit => "unknown unit",
            Self::FractionalNumber => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::UnitOutOfOrder => "units must go from largest to smallest",
            Self::Overflow => "duration is too large",
        }
    }
}

/// Error returned by [`parse_duration`](crate::parse_duration) when the input
/// is not a valid duration.
///
/// The error reports *where* the problem starts, as a byte offset into the
/// input (see [`offset`](Self::offset)), and *what* the problem is, through the
/// `is_*` methods. Exactly one `is_*` method returns `true` for any error.
///
/// # Examples
///
/// ```
/// use durparse::parse_duration;
///
/// let err = parse_duration("1h 30x").unwrap_err();
/// assert!(err.is_unknown_unit());
/// assert_eq!(err.offset(), 5);
/// ```
#[derive(Debug)]
pub struct ParseDurationError {
    kind: ErrorKind,
    offset: usize,
    backtrace: Backtrace,
}

impl ParseDurationError {
    pub(crate) fn new(kind: ErrorKind, offset: usize) -> Self {
        Self {
            kind,
            offset,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// The offset always lies on a `char` boundary and is at most the length
    /// of the input; it equals the input length when the input ended too early
    /// (for example, a trailing number without a unit).
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns `true` if the input was empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kind == ErrorKind::Empty
    }

    /// Returns `true` if a character appeared where a number was expected,
    /// such as a sign, punctuation, or leading or trailing whitespace.
    ///
    /// The offset points at that character.
    #[must_use]
    pub fn is_unexpected_character(&self) -> bool {
        self.kind == ErrorKind::UnexpectedCharacter
    }

    /// Returns `true` if a number was not directly followed by a unit.
    ///
    /// The offset points just past the number, where the unit was expected.
    #[must_use]
    pub fn is_missing_unit(&self) -> bool {
        self.kind == ErrorKind::MissingUnit
    }

    /// Returns `true` if a number was followed by a unit other than `d`, `h`,
    /// `m`, `s` or `ms`.
    ///
    /// The offset points at the start of the unit.
    #[must_use]
    pub fn is_unknown_unit(&self) -> bool {
        self.kind == ErrorKind::UnknownUnit
    }

    /// Returns `true` if a number had a fractional part, such as `1.5h`.
    ///
    /// The offset points at the decimal separator.
    #[must_use]
    pub fn is_fractional_number(&self) -> bool {
        self.kind == ErrorKind::FractionalNumber
    }

    /// Returns `true` if a unit appeared more than once, such as `1h2h`.
    ///
    /// The offset points at the start of the repeated component.
    #[must_use]
    pub fn is_duplicate_unit(&self) -> bool {
        self.kind == ErrorKind::DuplicateUnit
    }

    /// Returns `true` if a unit appeared after a smaller unit, such as `30m1h`.
    ///
    /// The offset points at the start of the out-of-order component.
    #[must_use]
    pub fn is_unit_out_of_order(&self) -> bool {
        self.kind == ErrorKind::UnitOutOfOrder
    }

    /// Returns `true` if the total duration does not fit in a `u64` number of
    /// nanoseconds.
    ///
    /// The offset points at the start of the component that made the total
    /// too large.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == ErrorKind::Overflow
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// Capturing is controlled by the `RUST_BACKTRACE` and `RUST_LIB_BACKTRACE`
    /// environment variables; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ParseDurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid duration at byte {}: {}",
            self.offset,
            self.kind.description()
        )
    }
}

impl Error for ParseDurationError {}
