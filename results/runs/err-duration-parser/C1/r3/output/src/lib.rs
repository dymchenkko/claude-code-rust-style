//! Parse human-written durations such as `1h30m`.
//!
//! # Format
//!
//! A duration is one or more *components*. Each component is a non-negative
//! decimal integer (ASCII digits `0`-`9`) followed directly by a unit:
//!
//! | Unit | Meaning      |
//! |------|--------------|
//! | `d`  | days         |
//! | `h`  | hours        |
//! | `m`  | minutes      |
//! | `s`  | seconds      |
//! | `ms` | milliseconds |
//!
//! Components may be written together (`1h30m`) or separated by one or more
//! ASCII space characters (`1h 30m`). Leading and trailing spaces are not
//! accepted; callers that want to tolerate them should trim the input first.
//!
//! Each unit may appear at most once, and units must appear from largest to
//! smallest. The total must fit in a `u64` number of nanoseconds (roughly 584
//! years).
//!
//! # Example
//!
//! ```
//! use std::time::Duration;
//!
//! use durparse::{ParseErrorKind, parse_duration};
//!
//! assert_eq!(parse_duration("1h30m"), Ok(Duration::from_secs(5400)));
//!
//! let err = parse_duration("1h30x").unwrap_err();
//! assert_eq!(err.offset(), 4);
//! assert_eq!(err.kind(), ParseErrorKind::UnknownUnit);
//! ```

#![warn(missing_docs)]

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// The kind of problem found while parsing a duration.
///
/// New kinds may be added in future releases, so matches on this type must
/// include a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// The input is empty.
    ///
    /// The offset is always 0.
    Empty,
    /// A component was expected but something other than a digit was found,
    /// for example a unit with no number (`h`), a sign (`-5s`), a stray
    /// character (`1h,30m`), or a space at the start or end of the input.
    ///
    /// The offset points at the unexpected character, or at the end of the
    /// input if the input ends where a component was expected.
    ExpectedNumber,
    /// A number is not followed by a unit (`90`).
    ///
    /// The offset points just past the last digit, where the unit should be.
    MissingUnit,
    /// A number is followed by a unit that is not recognized (`5w`).
    ///
    /// The offset points at the first character of the unit.
    UnknownUnit,
    /// A number has a fractional part (`1.5h`).
    ///
    /// The offset points at the decimal point.
    Fractional,
    /// A unit appears more than once (`1h 2h`).
    ///
    /// The offset points at the start of the repeated component.
    DuplicateUnit,
    /// A unit appears after a smaller unit (`30m1h`).
    ///
    /// The offset points at the start of the out-of-order component.
    OutOfOrder,
    /// The duration is too long to represent as a `u64` number of nanoseconds.
    ///
    /// The offset points at the start of the component that made the total
    /// too large.
    Overflow,
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Empty => "duration is empty",
            Self::ExpectedNumber => "expected a number",
            Self::MissingUnit => "missing unit (expected d, h, m, s or ms)",
            Self::UnknownUnit => "unknown unit (expected d, h, m, s or ms)",
            Self::Fractional => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::OutOfOrder => "units must go from largest to smallest",
            Self::Overflow => "duration is too long",
        };
        f.write_str(message)
    }
}

/// An error returned by [`parse_duration`] when the input is not a valid
/// duration.
///
/// The error records the [kind](ParseErrorKind) of problem and the byte
/// offset in the input where it starts. The offset is always at most the
/// length of the input and always lies on a `char` boundary, so it can be
/// used to slice the input.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParseError {
    offset: usize,
    kind: ParseErrorKind,
}

impl ParseError {
    fn new(offset: usize, kind: ParseErrorKind) -> Self {
        Self { offset, kind }
    }

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// See the documentation of each [`ParseErrorKind`] variant for exactly
    /// where the offset points.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns the kind of problem.
    pub fn kind(&self) -> ParseErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.offset)
    }
}

impl Error for ParseError {}

/// A unit of time, ordered from largest to smallest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Day,
    Hour,
    Minute,
    Second,
    Millisecond,
}

impl Unit {
    const COUNT: usize = 5;

    fn from_text(text: &str) -> Option<Self> {
        match text {
            "d" => Some(Self::Day),
            "h" => Some(Self::Hour),
            "m" => Some(Self::Minute),
            "s" => Some(Self::Second),
            "ms" => Some(Self::Millisecond),
            _ => None,
        }
    }

    fn nanos(self) -> u128 {
        const NANOS_PER_MILLI: u128 = 1_000_000;
        const NANOS_PER_SEC: u128 = 1_000 * NANOS_PER_MILLI;
        match self {
            Self::Day => 24 * 60 * 60 * NANOS_PER_SEC,
            Self::Hour => 60 * 60 * NANOS_PER_SEC,
            Self::Minute => 60 * NANOS_PER_SEC,
            Self::Second => NANOS_PER_SEC,
            Self::Millisecond => NANOS_PER_MILLI,
        }
    }
}

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or
/// `250ms`.
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found if `text` is
/// not a valid duration.
pub fn parse_duration(text: &str) -> Result<Duration, ParseError> {
    if text.is_empty() {
        return Err(ParseError::new(0, ParseErrorKind::Empty));
    }

    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut total: u128 = 0;
    let mut seen = [false; Unit::COUNT];
    let mut previous: Option<Unit> = None;

    loop {
        let component_start = pos;

        // Number.
        let digits_end = scan(bytes, pos, |b| b.is_ascii_digit());
        if digits_end == pos {
            return Err(ParseError::new(pos, ParseErrorKind::ExpectedNumber));
        }
        // `None` means the number alone exceeds the nanosecond limit.
        let value = parse_number(&text[pos..digits_end]);
        pos = digits_end;

        if bytes.get(pos) == Some(&b'.') {
            return Err(ParseError::new(pos, ParseErrorKind::Fractional));
        }

        // Unit. Take every following alphabetic character so that, for
        // example, `5min` reports `min` as an unknown unit rather than
        // accepting `m` and then failing at `in`.
        let unit_end = text[pos..]
            .char_indices()
            .find(|&(_, c)| !c.is_alphabetic())
            .map_or(text.len(), |(i, _)| pos + i);
        if unit_end == pos {
            return Err(ParseError::new(pos, ParseErrorKind::MissingUnit));
        }
        let unit = Unit::from_text(&text[pos..unit_end])
            .ok_or_else(|| ParseError::new(pos, ParseErrorKind::UnknownUnit))?;
        pos = unit_end;

        if seen[unit as usize] {
            return Err(ParseError::new(
                component_start,
                ParseErrorKind::DuplicateUnit,
            ));
        }
        if previous.is_some_and(|p| unit < p) {
            return Err(ParseError::new(component_start, ParseErrorKind::OutOfOrder));
        }
        seen[unit as usize] = true;
        previous = Some(unit);

        // `value` is at most `u64::MAX` and the largest unit is under 2^47
        // nanoseconds, so neither the product nor the sum can overflow a
        // `u128`.
        total = value
            .map(|v| total + v * unit.nanos())
            .filter(|&t| t <= u128::from(u64::MAX))
            .ok_or_else(|| ParseError::new(component_start, ParseErrorKind::Overflow))?;

        // Separator.
        if pos == bytes.len() {
            break;
        }
        pos = scan(bytes, pos, |b| b == b' ');
    }

    // `total` was checked to fit in a `u64` above.
    Ok(Duration::from_nanos(total as u64))
}

/// Returns the index of the first byte at or after `start` that does not
/// satisfy `predicate`, or `bytes.len()` if there is none.
fn scan(bytes: &[u8], start: usize, predicate: impl Fn(u8) -> bool) -> usize {
    bytes[start..]
        .iter()
        .position(|&b| !predicate(b))
        .map_or(bytes.len(), |i| start + i)
}

/// Parses a non-empty string of ASCII digits, returning `None` if the value
/// exceeds `u64::MAX`.
fn parse_number(digits: &str) -> Option<u128> {
    digits.bytes().try_fold(0u128, |acc, b| {
        let acc = acc * 10 + u128::from(b - b'0');
        (acc <= u128::from(u64::MAX)).then_some(acc)
    })
}
