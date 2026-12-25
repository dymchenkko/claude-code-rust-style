//! Parse human-written durations such as `1h30m`.
//!
//! This crate turns short, human-friendly duration strings like `90s`, `1h30m`,
//! `2d 4h` or `250ms` into a [`std::time::Duration`].
//!
//! # Format
//!
//! - A duration is one or more *components*. Each component is a non-negative
//!   decimal integer followed directly (no space) by a unit:
//!
//!   | Unit | Meaning      |
//!   |------|--------------|
//!   | `d`  | days (24 h)  |
//!   | `h`  | hours        |
//!   | `m`  | minutes      |
//!   | `s`  | seconds      |
//!   | `ms` | milliseconds |
//!
//! - Components may be written together (`1h30m`) or separated by one or more
//!   ASCII spaces (`1h 30m`). Leading and trailing spaces are ignored.
//! - Each unit may appear at most once, and units must appear from largest to
//!   smallest (`1h30m` is valid, `30m1h` is not).
//! - The total must fit in a `u64` number of nanoseconds (roughly 584 years).
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use durparse::parse_duration;
//!
//! assert_eq!(parse_duration("1h30m")?, Duration::from_secs(90 * 60));
//! assert_eq!(parse_duration("2d 4h")?, Duration::from_secs(52 * 3600));
//! assert_eq!(parse_duration("250ms")?, Duration::from_millis(250));
//!
//! let err = parse_duration("1h30x").unwrap_err();
//! assert!(err.is_unknown_unit());
//! assert_eq!(err.offset(), 4);
//! # Ok::<(), durparse::ParseDurationError>(())
//! ```

use std::backtrace::Backtrace;
use std::fmt;
use std::time::Duration;

/// Parses a human-written duration such as `1h30m` into a [`Duration`].
///
/// See the [crate-level documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseDurationError`] if `input` is not a valid duration. The
/// error reports the byte offset in `input` where the problem starts
/// ([`ParseDurationError::offset`]) and which kind of problem was found
/// (the `is_*` methods on [`ParseDurationError`]):
///
/// - the input is empty or contains only spaces,
/// - a number is not followed by a unit,
/// - a unit is not one of `d`, `h`, `m`, `s`, `ms`,
/// - a number has a fractional part,
/// - a unit appears twice or units are not in largest-to-smallest order,
/// - a character that cannot start a component appears (for example `-` or `,`),
/// - the total does not fit in a `u64` number of nanoseconds.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use durparse::parse_duration;
///
/// assert_eq!(parse_duration("90s")?, Duration::from_secs(90));
///
/// let err = parse_duration("30m1h").unwrap_err();
/// assert!(err.is_out_of_order());
/// assert_eq!(err.offset(), 3);
/// # Ok::<(), durparse::ParseDurationError>(())
/// ```
pub fn parse_duration(input: &str) -> Result<Duration, ParseDurationError> {
    Parser::new(input).parse()
}

/// The units accepted by the parser, from largest to smallest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Days,
    Hours,
    Minutes,
    Seconds,
    Milliseconds,
}

impl Unit {
    fn from_suffix(suffix: &str) -> Option<Self> {
        match suffix {
            "d" => Some(Self::Days),
            "h" => Some(Self::Hours),
            "m" => Some(Self::Minutes),
            "s" => Some(Self::Seconds),
            "ms" => Some(Self::Milliseconds),
            _ => None,
        }
    }

    const fn nanos(self) -> u64 {
        const MS: u64 = 1_000_000;
        const S: u64 = 1_000 * MS;
        match self {
            Self::Days => 24 * 60 * 60 * S,
            Self::Hours => 60 * 60 * S,
            Self::Minutes => 60 * S,
            Self::Seconds => S,
            Self::Milliseconds => MS,
        }
    }
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    const fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn skip_spaces(&mut self) {
        let rest = self.rest();
        self.pos += rest.len() - rest.trim_start_matches(' ').len();
    }

    /// Advances over the longest prefix whose chars satisfy `pred`; returns it.
    fn take_while(&mut self, pred: impl Fn(char) -> bool) -> &'a str {
        let rest = self.rest();
        let len = rest.find(|c: char| !pred(c)).unwrap_or(rest.len());
        self.pos += len;
        &rest[..len]
    }

    fn parse(mut self) -> Result<Duration, ParseDurationError> {
        self.skip_spaces();
        if self.pos == self.input.len() {
            return Err(ParseDurationError::new(ErrorKind::Empty, 0));
        }

        let mut total: u64 = 0;
        let mut previous: Option<Unit> = None;

        while self.pos < self.input.len() {
            let start = self.pos;

            let digits = self.take_while(|c| c.is_ascii_digit());
            if digits.is_empty() {
                return Err(ParseDurationError::new(
                    ErrorKind::UnexpectedCharacter,
                    start,
                ));
            }

            if self.peek() == Some('.') {
                return Err(ParseDurationError::new(ErrorKind::Fractional, self.pos));
            }

            let unit_start = self.pos;
            let suffix = self.take_while(char::is_alphabetic);
            if suffix.is_empty() {
                return Err(ParseDurationError::new(ErrorKind::MissingUnit, unit_start));
            }
            let unit = Unit::from_suffix(suffix)
                .ok_or_else(|| ParseDurationError::new(ErrorKind::UnknownUnit, unit_start))?;

            if let Some(prev) = previous {
                if unit == prev {
                    return Err(ParseDurationError::new(ErrorKind::DuplicateUnit, start));
                }
                if unit < prev {
                    return Err(ParseDurationError::new(ErrorKind::OutOfOrder, start));
                }
            }
            previous = Some(unit);

            // `digits` is non-empty ASCII digits, so parsing only fails on overflow.
            total = digits
                .parse::<u64>()
                .ok()
                .and_then(|n| n.checked_mul(unit.nanos()))
                .and_then(|n| n.checked_add(total))
                .ok_or_else(|| ParseDurationError::new(ErrorKind::Overflow, start))?;

            self.skip_spaces();
        }

        Ok(Duration::from_nanos(total))
    }
}

/// The kind of problem found in the input. Kept private so new kinds can be
/// added without breaking callers; exposed through `is_*` methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    Empty,
    MissingUnit,
    UnknownUnit,
    Fractional,
    DuplicateUnit,
    OutOfOrder,
    UnexpectedCharacter,
    Overflow,
}

impl ErrorKind {
    const fn description(self) -> &'static str {
        match self {
            Self::Empty => "the duration is empty",
            Self::MissingUnit => "expected a unit (d, h, m, s or ms) after the number",
            Self::UnknownUnit => "unknown unit; expected d, h, m, s or ms",
            Self::Fractional => "fractional numbers are not supported",
            Self::DuplicateUnit => "this unit was already used",
            Self::OutOfOrder => "units must go from largest to smallest",
            Self::UnexpectedCharacter => "expected a number",
            Self::Overflow => "the duration is too large",
        }
    }
}

/// The error returned when [`parse_duration`] is given an invalid duration.
///
/// Use [`offset`](Self::offset) to find where in the input the problem starts
/// and the `is_*` methods to find out which kind of problem it is. The
/// [`Display`](fmt::Display) implementation produces a short English message
/// suitable for showing to end users.
///
/// # Examples
///
/// ```
/// use durparse::parse_duration;
///
/// let err = parse_duration("1h 1.5m").unwrap_err();
/// assert!(err.is_fractional());
/// assert_eq!(err.offset(), 4);
/// assert_eq!(err.to_string(), "fractional numbers are not supported (at byte 4)");
/// ```
pub struct ParseDurationError {
    kind: ErrorKind,
    offset: usize,
    backtrace: Backtrace,
}

impl ParseDurationError {
    fn new(kind: ErrorKind, offset: usize) -> Self {
        Self {
            kind,
            offset,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// The offset is always on a `char` boundary and at most the input length,
    /// so it can be used to slice the input.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns `true` if the input was empty or contained only spaces.
    #[must_use]
    pub fn is_empty_input(&self) -> bool {
        self.kind == ErrorKind::Empty
    }

    /// Returns `true` if a number was not directly followed by a unit, as in
    /// `90` or `5 s`. The offset points just past the number.
    #[must_use]
    pub fn is_missing_unit(&self) -> bool {
        self.kind == ErrorKind::MissingUnit
    }

    /// Returns `true` if a unit was not one of `d`, `h`, `m`, `s` or `ms`, as in
    /// `5w`. The offset points at the start of the unit.
    #[must_use]
    pub fn is_unknown_unit(&self) -> bool {
        self.kind == ErrorKind::UnknownUnit
    }

    /// Returns `true` if a number had a fractional part, as in `1.5h`. The
    /// offset points at the decimal point.
    #[must_use]
    pub fn is_fractional(&self) -> bool {
        self.kind == ErrorKind::Fractional
    }

    /// Returns `true` if a unit appeared more than once, as in `1h2h`. The
    /// offset points at the start of the repeated component.
    #[must_use]
    pub fn is_duplicate_unit(&self) -> bool {
        self.kind == ErrorKind::DuplicateUnit
    }

    /// Returns `true` if a unit was larger than the one before it, as in
    /// `30m1h`. The offset points at the start of the misplaced component.
    #[must_use]
    pub fn is_out_of_order(&self) -> bool {
        self.kind == ErrorKind::OutOfOrder
    }

    /// Returns `true` if a component did not start with a digit, as in `-5s`,
    /// `h` or `1h,30m`. The offset points at the offending character.
    #[must_use]
    pub fn is_unexpected_character(&self) -> bool {
        self.kind == ErrorKind::UnexpectedCharacter
    }

    /// Returns `true` if the total exceeded `u64::MAX` nanoseconds. The offset
    /// points at the start of the component that made it overflow.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == ErrorKind::Overflow
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// A backtrace is only actually captured when enabled through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Debug for ParseDurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseDurationError")
            .field("kind", &self.kind)
            .field("offset", &self.offset)
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl fmt::Display for ParseDurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} (at byte {})", self.kind.description(), self.offset)
    }
}

impl std::error::Error for ParseDurationError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unit_nanos_are_consistent() {
        assert_eq!(Unit::Days.nanos(), 24 * Unit::Hours.nanos());
        assert_eq!(Unit::Hours.nanos(), 60 * Unit::Minutes.nanos());
        assert_eq!(Unit::Minutes.nanos(), 60 * Unit::Seconds.nanos());
        assert_eq!(Unit::Seconds.nanos(), 1000 * Unit::Milliseconds.nanos());
    }

    #[test]
    fn units_are_ordered_largest_first() {
        assert!(Unit::Days < Unit::Hours);
        assert!(Unit::Hours < Unit::Minutes);
        assert!(Unit::Minutes < Unit::Seconds);
        assert!(Unit::Seconds < Unit::Milliseconds);
    }

    #[test]
    fn error_is_send_sync_static() {
        fn assert_traits<T: Send + Sync + 'static + std::error::Error>() {}
        assert_traits::<ParseDurationError>();
    }
}
