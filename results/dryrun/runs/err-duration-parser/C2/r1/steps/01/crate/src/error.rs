//! The error returned when parsing a duration fails.

use std::backtrace::Backtrace;
use std::fmt;

/// An error returned by [`parse_duration`](crate::parse_duration) when its input is not a
/// valid duration.
///
/// Every error carries the byte [`offset`](Self::offset) into the input where the problem
/// starts, suitable for placing a cursor or highlight in a text field. The kind of problem
/// can be queried with the `is_*` methods; exactly one of them returns `true` for any
/// given error.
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
pub struct ParseError {
    kind: ErrorKind,
    offset: usize,
    backtrace: Backtrace,
}

/// The kind of a [`ParseError`]. Kept private so new kinds can be added without breaking
/// callers; callers query the kind through the `is_*` methods on [`ParseError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    EmptyInput,
    ExpectedNumber,
    FractionalNumber,
    MissingUnit,
    UnknownUnit,
    DuplicateUnit,
    UnitOutOfOrder,
    Overflow,
}

impl ParseError {
    pub(crate) fn new(kind: ErrorKind, offset: usize) -> Self {
        Self {
            kind,
            offset,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the byte offset into the input where the problem starts.
    ///
    /// The offset is always on a `char` boundary and at most the input's length; it equals
    /// the input's length when the input ended where more was expected.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns `true` if the input was empty.
    #[must_use]
    pub fn is_empty_input(&self) -> bool {
        self.kind == ErrorKind::EmptyInput
    }

    /// Returns `true` if a number was expected but something else was found, such as a
    /// leading or trailing space, a sign, or a unit with no number before it.
    ///
    /// The offset points at the unexpected text, or at the end of the input.
    #[must_use]
    pub fn is_expected_number(&self) -> bool {
        self.kind == ErrorKind::ExpectedNumber
    }

    /// Returns `true` if a component's number had a fractional part, as in `1.5h`.
    ///
    /// The offset points at the start of the number.
    #[must_use]
    pub fn is_fractional_number(&self) -> bool {
        self.kind == ErrorKind::FractionalNumber
    }

    /// Returns `true` if a number was not directly followed by a unit, as in `90` or `90 s`.
    ///
    /// The offset points at the start of the number.
    #[must_use]
    pub fn is_missing_unit(&self) -> bool {
        self.kind == ErrorKind::MissingUnit
    }

    /// Returns `true` if a number was followed by something other than `d`, `h`, `m`, `s`
    /// or `ms`.
    ///
    /// The offset points at the start of the unrecognized unit.
    #[must_use]
    pub fn is_unknown_unit(&self) -> bool {
        self.kind == ErrorKind::UnknownUnit
    }

    /// Returns `true` if a unit appeared more than once, as in `1m 2m`.
    ///
    /// The offset points at the start of the repeated component.
    #[must_use]
    pub fn is_duplicate_unit(&self) -> bool {
        self.kind == ErrorKind::DuplicateUnit
    }

    /// Returns `true` if a unit appeared after a smaller unit, as in `30m1h`.
    ///
    /// The offset points at the start of the misplaced component.
    #[must_use]
    pub fn is_unit_out_of_order(&self) -> bool {
        self.kind == ErrorKind::UnitOutOfOrder
    }

    /// Returns `true` if the total duration does not fit in a `u64` count of nanoseconds.
    ///
    /// The offset points at the start of the component that made the total too large.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == ErrorKind::Overflow
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when enabled through `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self.kind {
            ErrorKind::EmptyInput => "duration is empty",
            ErrorKind::ExpectedNumber => "expected a number",
            ErrorKind::FractionalNumber => "fractional numbers are not supported",
            ErrorKind::MissingUnit => "number has no unit",
            ErrorKind::UnknownUnit => "unknown unit (expected d, h, m, s or ms)",
            ErrorKind::DuplicateUnit => "unit appears more than once",
            ErrorKind::UnitOutOfOrder => "units must go from largest to smallest",
            ErrorKind::Overflow => "duration is too large",
        };
        write!(f, "{message} at byte offset {}", self.offset)
    }
}

impl std::error::Error for ParseError {}
