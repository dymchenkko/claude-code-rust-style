use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;

/// What went wrong while parsing. Kept private so new kinds can be added.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    EmptyInput,
    UnexpectedChar,
    MissingUnit,
    UnknownUnit,
    Fractional,
    DuplicateUnit,
    OutOfOrder,
    Overflow,
}

impl Kind {
    const fn description(self) -> &'static str {
        match self {
            Self::EmptyInput => "duration is empty",
            Self::UnexpectedChar => "unexpected character, expected a number",
            Self::MissingUnit => "number is missing a unit (d, h, m, s or ms)",
            Self::UnknownUnit => "unknown unit, expected d, h, m, s or ms",
            Self::Fractional => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::OutOfOrder => "units must go from largest to smallest",
            Self::Overflow => "duration is too large",
        }
    }
}

/// Error returned by [`parse_duration`](crate::parse_duration) for invalid input.
///
/// Carries the byte [`offset`](Self::offset) into the input where the problem
/// starts, and allows querying the kind of problem via the `is_*` methods.
/// Exactly one of the `is_*` methods returns `true` for any given error.
///
/// The [`Display`](fmt::Display) output is a short English message suitable
/// for end users, e.g. `unknown unit, expected d, h, m, s or ms (at byte 5)`.
/// The alternate form (`{:#}`) additionally prints the backtrace if one was
/// captured (see [`std::backtrace`] for how to enable capturing); it is kept
/// out of the plain form so the message can be shown in a UI as-is.
///
/// # Examples
///
/// ```
/// let err = durparse::parse_duration("30m 1h").unwrap_err();
/// assert!(err.is_out_of_order());
/// assert_eq!(err.offset(), 4);
/// ```
#[derive(Debug)]
pub struct ParseError {
    kind: Kind,
    offset: usize,
    backtrace: Backtrace,
}

impl ParseError {
    pub(crate) fn new(kind: Kind, offset: usize) -> Self {
        Self {
            kind,
            offset,
            backtrace: Backtrace::capture(),
        }
    }

    /// Byte offset into the input where the problem starts.
    ///
    /// The offset always lies on a `char` boundary and is at most the input
    /// length, so it can be used to slice the original input directly.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns `true` if the input was empty or contained only spaces.
    #[must_use]
    pub fn is_empty_input(&self) -> bool {
        self.kind == Kind::EmptyInput
    }

    /// Returns `true` if a character appeared where a number was expected.
    ///
    /// For example `-5m`, `h` or the comma in `1h,30m`.
    #[must_use]
    pub fn is_unexpected_char(&self) -> bool {
        self.kind == Kind::UnexpectedChar
    }

    /// Returns `true` if a number was not directly followed by a unit.
    ///
    /// For example `90` or `5 m`. The offset points just past the number.
    #[must_use]
    pub fn is_missing_unit(&self) -> bool {
        self.kind == Kind::MissingUnit
    }

    /// Returns `true` if a unit was not one of `d`, `h`, `m`, `s` or `ms`.
    ///
    /// The offset points at the start of the unit.
    #[must_use]
    pub fn is_unknown_unit(&self) -> bool {
        self.kind == Kind::UnknownUnit
    }

    /// Returns `true` if a number had a fractional part, such as `1.5h`.
    #[must_use]
    pub fn is_fractional(&self) -> bool {
        self.kind == Kind::Fractional
    }

    /// Returns `true` if a unit appeared more than once, such as `1h 2h`.
    ///
    /// The offset points at the start of the repeated component.
    #[must_use]
    pub fn is_duplicate_unit(&self) -> bool {
        self.kind == Kind::DuplicateUnit
    }

    /// Returns `true` if units were not ordered from largest to smallest.
    ///
    /// The offset points at the start of the component whose unit is larger
    /// than its predecessor's, e.g. at `1h` in `30m 1h`.
    #[must_use]
    pub fn is_out_of_order(&self) -> bool {
        self.kind == Kind::OutOfOrder
    }

    /// Returns `true` if the total exceeds `u64::MAX` nanoseconds.
    ///
    /// The offset points at the start of the component that caused the
    /// overflow.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == Kind::Overflow
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.kind.description(), self.offset)?;
        if f.alternate() && self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}
