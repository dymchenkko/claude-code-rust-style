//! Parse human-written durations such as `90s`, `1h30m`, `2d 4h` and `250ms`.
//!
//! The crate exposes a single entry point, [`parse_duration`], which turns text into a
//! [`std::time::Duration`], and a single error type, [`ParseError`], which reports where
//! in the input the problem starts and what kind of problem it is.
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//!
//! # fn main() -> Result<(), durparse::ParseError> {
//! assert_eq!(durparse::parse_duration("1h30m")?, Duration::from_secs(90 * 60));
//! assert_eq!(durparse::parse_duration("2d 4h")?, Duration::from_secs(52 * 60 * 60));
//! assert_eq!(durparse::parse_duration("250ms")?, Duration::from_millis(250));
//! # Ok(())
//! # }
//! ```
//!
//! # Format
//!
//! A duration consists of one or more *components*. Each component is a non-negative
//! decimal integer immediately followed by a unit:
//!
//! | Unit | Meaning      |
//! | ---- | ------------ |
//! | `d`  | days         |
//! | `h`  | hours        |
//! | `m`  | minutes      |
//! | `s`  | seconds      |
//! | `ms` | milliseconds |
//!
//! The following rules apply:
//!
//! - Components may be written together (`1h30m`) or separated by one or more ASCII
//!   spaces (`1h 30m`). Spaces before the first and after the last component are ignored.
//! - No space is allowed between a number and its unit (`5 m` is invalid).
//! - Units are case-sensitive (`5H` is invalid).
//! - Each unit appears at most once, and units appear from largest to smallest
//!   (`1h30m` is valid, `30m1h` and `1h1h` are not).
//! - Numbers may have leading zeros (`05m`), and zero values are allowed (`0s`).
//! - Fractions (`1.5h`), signs (`-5s`, `+5s`) and other characters are rejected.
//! - A day is always exactly 24 hours; there is no calendar or time zone awareness.
//! - The total, measured in nanoseconds, must fit in a `u64` (about 584 years).
//!
//! # Error reporting
//!
//! Every failure produces a [`ParseError`]. [`ParseError::offset`] gives the byte offset into
//! the original input at which the problem starts, which is suitable for highlighting the
//! offending part of a text field. The kind of problem is queried through the `is_*` methods,
//! for example [`ParseError::is_unknown_unit`]. The [`Display`](std::fmt::Display)
//! implementation renders a short English description including the offset.

use std::backtrace::Backtrace;
use std::fmt;
use std::time::Duration;

/// Nanoseconds in one millisecond.
const NANOS_PER_MILLI: u64 = 1_000_000;
/// Nanoseconds in one second.
const NANOS_PER_SEC: u64 = 1_000 * NANOS_PER_MILLI;
/// Nanoseconds in one minute.
const NANOS_PER_MIN: u64 = 60 * NANOS_PER_SEC;
/// Nanoseconds in one hour.
const NANOS_PER_HOUR: u64 = 60 * NANOS_PER_MIN;
/// Nanoseconds in one day; days are fixed 24-hour periods.
const NANOS_PER_DAY: u64 = 24 * NANOS_PER_HOUR;

/// Parses a human-written duration such as `1h30m` into a [`Duration`].
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
///
/// # fn main() -> Result<(), durparse::ParseError> {
/// assert_eq!(durparse::parse_duration("90s")?, Duration::from_secs(90));
/// assert_eq!(durparse::parse_duration("1m 500ms")?, Duration::from_millis(60_500));
/// # Ok(())
/// # }
/// ```
///
/// Reporting a problem to the user:
///
/// ```
/// let err = durparse::parse_duration("1h 30x").unwrap_err();
/// assert!(err.is_unknown_unit());
/// assert_eq!(err.offset(), 5);
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] if the input is not a valid duration. Its
/// [`offset`](ParseError::offset) points at the start of the problem, and the following
/// methods identify the kind of problem:
///
/// - [`is_empty_input`](ParseError::is_empty_input): the input is empty or contains only spaces.
/// - [`is_missing_number`](ParseError::is_missing_number): a component does not start with a digit.
/// - [`is_missing_unit`](ParseError::is_missing_unit): a number is not followed by a unit.
/// - [`is_unknown_unit`](ParseError::is_unknown_unit): a number is followed by an unrecognized unit.
/// - [`is_fractional`](ParseError::is_fractional): a number has a fractional part.
/// - [`is_duplicate_unit`](ParseError::is_duplicate_unit): a unit appears more than once.
/// - [`is_out_of_order`](ParseError::is_out_of_order): a unit appears after a smaller unit.
/// - [`is_overflow`](ParseError::is_overflow): the total does not fit in `u64` nanoseconds.
pub fn parse_duration(input: impl AsRef<str>) -> Result<Duration, ParseError> {
    parse(input.as_ref())
}

fn parse(input: &str) -> Result<Duration, ParseError> {
    let bytes = input.as_bytes();
    let mut pos = skip_spaces(bytes, 0);
    if pos == bytes.len() {
        return Err(ParseError::new(ErrorKind::EmptyInput, 0));
    }

    let mut total: u64 = 0;
    let mut previous: Option<Unit> = None;
    // Bit `unit as u8` is set once that unit has been seen anywhere in the input.
    let mut seen: u8 = 0;

    while pos < bytes.len() {
        let start = pos;

        while bytes.get(pos).is_some_and(u8::is_ascii_digit) {
            pos += 1;
        }
        if pos == start {
            return Err(ParseError::new(ErrorKind::MissingNumber, start));
        }
        let digits = &input[start..pos];

        if bytes.get(pos) == Some(&b'.') {
            return Err(ParseError::new(ErrorKind::Fractional, pos));
        }

        // A unit is the maximal run of alphabetic characters, so `5hm` reports the unknown
        // unit `hm` rather than parsing `5h` and then failing on `m`.
        let unit_start = pos;
        let unit_end = input[unit_start..]
            .char_indices()
            .find(|&(_, c)| !c.is_alphabetic())
            .map_or(input.len(), |(i, _)| unit_start + i);
        if unit_end == unit_start {
            return Err(ParseError::new(ErrorKind::MissingUnit, unit_start));
        }
        let unit = Unit::from_symbol(&input[unit_start..unit_end])
            .ok_or_else(|| ParseError::new(ErrorKind::UnknownUnit, unit_start))?;

        if seen & unit.bit() != 0 {
            return Err(ParseError::new(ErrorKind::DuplicateUnit, start));
        }
        if previous.is_some_and(|previous| unit < previous) {
            return Err(ParseError::new(ErrorKind::OutOfOrder, start));
        }
        seen |= unit.bit();
        previous = Some(unit);

        // `digits` is non-empty and all ASCII digits, so parsing can only fail on overflow.
        total = digits
            .parse::<u64>()
            .ok()
            .and_then(|value| value.checked_mul(unit.nanos()))
            .and_then(|nanos| total.checked_add(nanos))
            .ok_or_else(|| ParseError::new(ErrorKind::Overflow, start))?;

        pos = skip_spaces(bytes, unit_end);
    }

    Ok(Duration::from_nanos(total))
}

/// Returns the first position at or after `pos` that is not an ASCII space.
fn skip_spaces(bytes: &[u8], mut pos: usize) -> usize {
    while bytes.get(pos) == Some(&b' ') {
        pos += 1;
    }
    pos
}

/// A duration unit; variants are declared from largest to smallest so `Ord` reflects the
/// order in which units must appear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Day,
    Hour,
    Minute,
    Second,
    Milli,
}

impl Unit {
    fn from_symbol(symbol: &str) -> Option<Self> {
        match symbol {
            "d" => Some(Self::Day),
            "h" => Some(Self::Hour),
            "m" => Some(Self::Minute),
            "s" => Some(Self::Second),
            "ms" => Some(Self::Milli),
            _ => None,
        }
    }

    fn bit(self) -> u8 {
        1 << (self as u8)
    }

    fn nanos(self) -> u64 {
        match self {
            Self::Day => NANOS_PER_DAY,
            Self::Hour => NANOS_PER_HOUR,
            Self::Minute => NANOS_PER_MIN,
            Self::Second => NANOS_PER_SEC,
            Self::Milli => NANOS_PER_MILLI,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    EmptyInput,
    MissingNumber,
    MissingUnit,
    UnknownUnit,
    Fractional,
    DuplicateUnit,
    OutOfOrder,
    Overflow,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            Self::EmptyInput => "duration is empty",
            Self::MissingNumber => "expected a number",
            Self::MissingUnit => "expected a unit (d, h, m, s or ms) after the number",
            Self::UnknownUnit => "unknown unit, expected d, h, m, s or ms",
            Self::Fractional => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::OutOfOrder => "units must go from largest to smallest",
            Self::Overflow => "duration is too large",
        }
    }
}

/// An error returned by [`parse_duration`] when the input is not a valid duration.
///
/// The error records the byte offset in the input where the problem starts, available via
/// [`offset`](Self::offset), and the kind of problem, queried with the `is_*` methods. New
/// kinds of problems may be added in future releases, so callers should not assume that
/// exactly one of the current `is_*` methods returns `true`.
///
/// [`Display`](fmt::Display) renders a single-line English message suitable for showing
/// to end users. A backtrace is captured when enabled through `RUST_BACKTRACE` or
/// `RUST_LIB_BACKTRACE`; it is available via [`backtrace`](Self::backtrace) and in the
/// [`Debug`] output, but not in the `Display` output.
///
/// # Examples
///
/// ```
/// let err = durparse::parse_duration("30m1h").unwrap_err();
/// assert!(err.is_out_of_order());
/// assert_eq!(err.offset(), 3);
/// assert_eq!(err.to_string(), "units must go from largest to smallest at byte 3");
/// ```
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    offset: usize,
    backtrace: Backtrace,
}

impl ParseError {
    fn new(kind: ErrorKind, offset: usize) -> Self {
        Self {
            kind,
            offset,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the byte offset in the input at which the problem starts.
    ///
    /// The offset always lies on a `char` boundary and is at most the input length. It
    /// equals the input length when the problem is that the input ended too early, for
    /// example in `5` (missing unit).
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated when enabled through `RUST_LIB_BACKTRACE` or
    /// `RUST_BACKTRACE`; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }

    /// Returns `true` if the input was empty or contained only spaces.
    #[must_use]
    pub fn is_empty_input(&self) -> bool {
        self.kind == ErrorKind::EmptyInput
    }

    /// Returns `true` if a component did not start with a digit, as in `h` or `-5s`.
    #[must_use]
    pub fn is_missing_number(&self) -> bool {
        self.kind == ErrorKind::MissingNumber
    }

    /// Returns `true` if a number was not directly followed by a unit, as in `5` or `5 m`.
    #[must_use]
    pub fn is_missing_unit(&self) -> bool {
        self.kind == ErrorKind::MissingUnit
    }

    /// Returns `true` if a number was followed by an unrecognized unit, as in `5w`.
    #[must_use]
    pub fn is_unknown_unit(&self) -> bool {
        self.kind == ErrorKind::UnknownUnit
    }

    /// Returns `true` if a number had a fractional part, as in `1.5h`.
    #[must_use]
    pub fn is_fractional(&self) -> bool {
        self.kind == ErrorKind::Fractional
    }

    /// Returns `true` if a unit appeared more than once, as in `1h1h`.
    #[must_use]
    pub fn is_duplicate_unit(&self) -> bool {
        self.kind == ErrorKind::DuplicateUnit
    }

    /// Returns `true` if a unit appeared after a smaller unit, as in `30m1h`.
    #[must_use]
    pub fn is_out_of_order(&self) -> bool {
        self.kind == ErrorKind::OutOfOrder
    }

    /// Returns `true` if the total does not fit in a `u64` number of nanoseconds.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == ErrorKind::Overflow
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind.description(), self.offset)
    }
}

impl std::error::Error for ParseError {}
