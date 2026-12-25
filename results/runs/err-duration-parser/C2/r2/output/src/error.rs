//! The error type returned by [`parse_duration`](crate::parse_duration).

use std::backtrace::Backtrace;
use std::fmt;

/// What went wrong while parsing. Kept private so new kinds can be added
/// without breaking callers; callers query it through `ParseError::is_*`.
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
            Self::UnexpectedCharacter => "unexpected character",
            Self::MissingUnit => "number is missing a unit",
            Self::UnknownUnit => "unknown unit",
            Self::FractionalNumber => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::UnitOutOfOrder => "units must go from largest to smallest",
            Self::Overflow => "duration is too large",
        }
    }
}

/// The input to [`parse_duration`](crate::parse_duration) is not a valid duration.
///
/// Use [`offset`](Self::offset) to find where in the input the problem starts,
/// and the `is_*` methods to find out which kind of problem it is. The
/// [`Display`](fmt::Display) implementation produces a short, human-readable
/// message that includes both.
///
/// New kinds of problems may be added in future minor releases; code that
/// branches on the `is_*` methods should have a fallback case.
///
/// # Examples
///
/// ```
/// use durparse::parse_duration;
///
/// let err = parse_duration("30m1h").unwrap_err();
/// assert!(err.is_unit_out_of_order());
/// assert_eq!(err.offset(), 3);
/// assert_eq!(err.to_string(), "invalid duration at byte 3: units must go from largest to smallest");
/// ```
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

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// The offset is always on a `char` boundary and at most the length of the
    /// input, so it can be used to slice the input string. It equals the input
    /// length when the problem is that the input ended too early.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if backtraces are enabled through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    /// Returns `true` if the input was empty.
    #[must_use]
    pub fn is_empty_input(&self) -> bool {
        self.kind == ErrorKind::Empty
    }

    /// Returns `true` if a character appeared where a number or a separating
    /// space was expected, such as the `-` in `-5s`, the `,` in `1h,30m`, or a
    /// leading or trailing space.
    #[must_use]
    pub fn is_unexpected_character(&self) -> bool {
        self.kind == ErrorKind::UnexpectedCharacter
    }

    /// Returns `true` if a number was not followed by a unit, such as `90`.
    ///
    /// The offset points just past the number.
    #[must_use]
    pub fn is_missing_unit(&self) -> bool {
        self.kind == ErrorKind::MissingUnit
    }

    /// Returns `true` if a number was followed by an unrecognized unit, such as
    /// `5x` or `5sec`.
    ///
    /// The offset points at the start of the unit.
    #[must_use]
    pub fn is_unknown_unit(&self) -> bool {
        self.kind == ErrorKind::UnknownUnit
    }

    /// Returns `true` if a number had a fractional part, such as `1.5h`.
    ///
    /// The offset points at the decimal point.
    #[must_use]
    pub fn is_fractional_number(&self) -> bool {
        self.kind == ErrorKind::FractionalNumber
    }

    /// Returns `true` if a unit appeared more than once, such as `1h 2h`.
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

    /// Returns `true` if the duration is too large to represent as a `u64`
    /// number of nanoseconds.
    ///
    /// The offset points at the start of the component that made the total
    /// too large.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == ErrorKind::Overflow
    }
}

impl fmt::Debug for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseError")
            .field("kind", &self.kind)
            .field("offset", &self.offset)
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid duration at byte {}: {}",
            self.offset,
            self.kind.description()
        )
    }
}

impl std::error::Error for ParseError {}
