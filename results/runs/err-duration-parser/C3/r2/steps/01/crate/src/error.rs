use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

/// The category of a [`ParseError`]; kept private so new kinds can be added later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Empty,
    UnexpectedChar,
    MissingUnit,
    UnknownUnit,
    Fractional,
    DuplicateUnit,
    MisorderedUnit,
    Overflow,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            Self::Empty => "duration is empty",
            Self::UnexpectedChar => "expected a number",
            Self::MissingUnit => "number is missing a unit",
            Self::UnknownUnit => "unknown unit",
            Self::Fractional => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::MisorderedUnit => "units must go from largest to smallest",
            Self::Overflow => "duration is too large",
        }
    }
}

/// Error returned when [`parse_duration`](crate::parse_duration) rejects its input.
///
/// Every error carries the byte [`offset`](Self::offset) in the input where the problem
/// starts, and exactly one of the `is_*` methods returns `true` to tell which kind of
/// problem it is. The offset always lies on a `char` boundary and is at most the input
/// length, so it can be used to slice the input.
///
/// # Examples
///
/// ```
/// let err = durparse::parse_duration("30m1h").unwrap_err();
/// assert!(err.is_misordered_unit());
/// assert_eq!(err.offset(), 4);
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

    /// Byte offset into the input where the problem starts.
    ///
    /// What the offset points at depends on the kind of error:
    ///
    /// - empty input (including input made only of spaces): `0`,
    /// - unexpected character: that character,
    /// - missing unit: the position right after the number, where the unit was expected,
    /// - unknown, duplicate or misordered unit: the first character of the unit,
    /// - fractional number: the decimal point,
    /// - overflow: the first digit of the component that made the total too large.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns `true` if the input was empty or contained only spaces.
    #[must_use]
    pub fn is_empty_input(&self) -> bool {
        self.kind == ErrorKind::Empty
    }

    /// Returns `true` if a number was expected but another character was found.
    ///
    /// This covers inputs such as `h`, `-5s`, `1h, 2m` or `1h\t2m`.
    #[must_use]
    pub fn is_unexpected_char(&self) -> bool {
        self.kind == ErrorKind::UnexpectedChar
    }

    /// Returns `true` if a number was not directly followed by a unit, as in `90` or `1h30`.
    #[must_use]
    pub fn is_missing_unit(&self) -> bool {
        self.kind == ErrorKind::MissingUnit
    }

    /// Returns `true` if a number was followed by an unrecognized unit, as in `5x` or `1hr`.
    #[must_use]
    pub fn is_unknown_unit(&self) -> bool {
        self.kind == ErrorKind::UnknownUnit
    }

    /// Returns `true` if a number had a fractional part, as in `1.5h`.
    #[must_use]
    pub fn is_fractional(&self) -> bool {
        self.kind == ErrorKind::Fractional
    }

    /// Returns `true` if a unit appeared more than once, as in `1h 2h`.
    #[must_use]
    pub fn is_duplicate_unit(&self) -> bool {
        self.kind == ErrorKind::DuplicateUnit
    }

    /// Returns `true` if a unit appeared after a smaller one, as in `30m1h`.
    #[must_use]
    pub fn is_misordered_unit(&self) -> bool {
        self.kind == ErrorKind::MisorderedUnit
    }

    /// Returns `true` if the total does not fit in a `u64` number of nanoseconds.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == ErrorKind::Overflow
    }
}

impl Display for ParseError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind.description(), self.offset)?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}

// Errors must be usable across threads and in async code.
const _: () = {
    const fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ParseError>();
};
