//! Parse human-written durations such as `1h30m`.
//!
//! # Format
//!
//! A duration is one or more *components*. Each component is a non-negative
//! decimal integer (ASCII digits) followed directly by a unit:
//!
//! | unit | meaning      |
//! |------|--------------|
//! | `d`  | days         |
//! | `h`  | hours        |
//! | `m`  | minutes      |
//! | `s`  | seconds      |
//! | `ms` | milliseconds |
//!
//! Components may be written together (`1h30m`) or separated by one or more
//! ASCII spaces (`2d 4h`). Leading and trailing spaces are not accepted.
//! Each unit may appear at most once, and units must appear from largest to
//! smallest. The total must fit in a `u64` count of nanoseconds.
//!
//! ```
//! use std::time::Duration;
//! use durparse::parse_duration;
//!
//! assert_eq!(parse_duration("1h30m"), Ok(Duration::from_secs(5400)));
//! assert_eq!(parse_duration("250ms"), Ok(Duration::from_millis(250)));
//! ```
//!
//! # Errors
//!
//! On failure, [`parse_duration`] returns a [`ParseError`] that reports
//! *where* the problem starts ([`ParseError::offset`], a byte offset into the
//! input) and *what* the problem is ([`ParseError::kind`]).
//!
//! ```
//! use durparse::{parse_duration, ErrorKind};
//!
//! let err = parse_duration("1h 30x").unwrap_err();
//! assert_eq!(err.kind(), ErrorKind::UnknownUnit);
//! assert_eq!(err.offset(), 5);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// The kind of problem found while parsing a duration.
///
/// New variants may be added in future releases, so matches on this enum
/// must include a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input was empty.
    ///
    /// Offset: always `0`.
    Empty,
    /// A number was expected but something else was found (for example a
    /// sign, a letter, or a leading/trailing space).
    ///
    /// Offset: the unexpected character.
    ExpectedNumber,
    /// A number was not directly followed by a unit (`90`, `5 s`).
    ///
    /// Offset: the position just after the number, where the unit should be.
    MissingUnit,
    /// A number was followed by something that is not a known unit (`5x`).
    ///
    /// Offset: the start of the unrecognised unit.
    UnknownUnit,
    /// A number had a fractional part (`1.5h`). Only integers are accepted.
    ///
    /// Offset: the start of the number.
    FractionalNumber,
    /// A unit appeared more than once (`1h 2h`).
    ///
    /// Offset: the start of the component with the repeated unit.
    DuplicateUnit,
    /// A unit appeared after a smaller unit (`30m1h`).
    ///
    /// Offset: the start of the component that is out of order.
    UnitOutOfOrder,
    /// A number, or the total duration, is too large: the total must fit in
    /// a `u64` count of nanoseconds.
    ///
    /// Offset: the start of the component at which the limit was exceeded.
    Overflow,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            ErrorKind::Empty => "duration is empty",
            ErrorKind::ExpectedNumber => "expected a number",
            ErrorKind::MissingUnit => "number is missing a unit (d, h, m, s or ms)",
            ErrorKind::UnknownUnit => "unknown unit (expected d, h, m, s or ms)",
            ErrorKind::FractionalNumber => "fractional numbers are not allowed",
            ErrorKind::DuplicateUnit => "unit appears more than once",
            ErrorKind::UnitOutOfOrder => "units must go from largest to smallest",
            ErrorKind::Overflow => "duration is too large",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// An error returned by [`parse_duration`] when the input is invalid.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseError {
    kind: ErrorKind,
    offset: usize,
}

impl ParseError {
    fn new(kind: ErrorKind, offset: usize) -> Self {
        ParseError { kind, offset }
    }

    /// What kind of problem was found.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// The byte offset in the input where the problem starts.
    ///
    /// This is always on a `char` boundary and at most the input's length
    /// (it equals the length when the problem is that the input ended too
    /// early), so `&input[err.offset()..]` never panics.
    pub fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte offset {}", self.kind, self.offset)
    }
}

impl Error for ParseError {}

#[derive(Clone, Copy)]
enum Unit {
    Days,
    Hours,
    Minutes,
    Seconds,
    Millis,
}

impl Unit {
    fn from_str(s: &str) -> Option<Unit> {
        Some(match s {
            "d" => Unit::Days,
            "h" => Unit::Hours,
            "m" => Unit::Minutes,
            "s" => Unit::Seconds,
            "ms" => Unit::Millis,
            _ => return None,
        })
    }

    /// Larger units have smaller ranks.
    fn rank(self) -> u8 {
        self as u8
    }

    fn nanos(self) -> u64 {
        const MS: u64 = 1_000_000;
        const S: u64 = 1_000 * MS;
        match self {
            Unit::Days => 86_400 * S,
            Unit::Hours => 3_600 * S,
            Unit::Minutes => 60 * S,
            Unit::Seconds => S,
            Unit::Millis => MS,
        }
    }
}

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or `250ms`.
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem in `input` and the
/// byte offset at which it starts.
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    if input.is_empty() {
        return Err(ParseError::new(ErrorKind::Empty, 0));
    }

    let bytes = input.as_bytes();
    let mut pos = 0;
    let mut total: u64 = 0;
    // Rank of the last unit seen; the next unit must have a strictly greater rank.
    let mut last_rank: Option<u8> = None;

    loop {
        // --- number ---
        let start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == start {
            return Err(ParseError::new(ErrorKind::ExpectedNumber, start));
        }
        if bytes.get(pos) == Some(&b'.') {
            return Err(ParseError::new(ErrorKind::FractionalNumber, start));
        }
        let digits = &input[start..pos];

        // --- unit: everything up to the next digit, space, or end ---
        let unit_start = pos;
        let unit_len = input[unit_start..]
            .find(|c: char| c.is_ascii_digit() || c == ' ')
            .unwrap_or(input.len() - unit_start);
        pos += unit_len;
        if unit_len == 0 {
            return Err(ParseError::new(ErrorKind::MissingUnit, unit_start));
        }
        let unit = Unit::from_str(&input[unit_start..pos])
            .ok_or(ParseError::new(ErrorKind::UnknownUnit, unit_start))?;

        if let Some(last) = last_rank {
            if unit.rank() == last {
                return Err(ParseError::new(ErrorKind::DuplicateUnit, start));
            }
            if unit.rank() < last {
                return Err(ParseError::new(ErrorKind::UnitOutOfOrder, start));
            }
        }
        last_rank = Some(unit.rank());

        // --- accumulate ---
        let overflow = ParseError::new(ErrorKind::Overflow, start);
        let value: u64 = digits.parse().map_err(|_| overflow.clone())?;
        total = value
            .checked_mul(unit.nanos())
            .and_then(|n| total.checked_add(n))
            .ok_or(overflow)?;

        // --- separator ---
        if pos == bytes.len() {
            break;
        }
        while pos < bytes.len() && bytes[pos] == b' ' {
            pos += 1;
        }
        if pos == bytes.len() {
            // Trailing space(s): point at the first one.
            let first_space = input.trim_end_matches(' ').len();
            return Err(ParseError::new(ErrorKind::ExpectedNumber, first_space));
        }
    }

    Ok(Duration::from_nanos(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(s: &str) -> Duration {
        parse_duration(s).unwrap_or_else(|e| panic!("{s:?} failed: {e}"))
    }

    fn err(s: &str) -> (ErrorKind, usize) {
        let e = parse_duration(s).expect_err(s);
        assert!(s.is_char_boundary(e.offset()), "{s:?}: offset {}", e.offset());
        (e.kind(), e.offset())
    }

    #[test]
    fn single_components() {
        assert_eq!(ok("90s"), Duration::from_secs(90));
        assert_eq!(ok("250ms"), Duration::from_millis(250));
        assert_eq!(ok("5m"), Duration::from_secs(300));
        assert_eq!(ok("3h"), Duration::from_secs(3 * 3600));
        assert_eq!(ok("2d"), Duration::from_secs(2 * 86_400));
        assert_eq!(ok("0s"), Duration::ZERO);
        assert_eq!(ok("007s"), Duration::from_secs(7));
    }

    #[test]
    fn multiple_components() {
        assert_eq!(ok("1h30m"), Duration::from_secs(5400));
        assert_eq!(ok("2d 4h"), Duration::from_secs(2 * 86_400 + 4 * 3600));
        assert_eq!(ok("1m1s1ms"), Duration::from_millis(61_001));
        assert_eq!(ok("1h   5s"), Duration::from_secs(3605));
        assert_eq!(
            ok("1d 2h 3m 4s 5ms"),
            Duration::from_millis(((86_400 + 7200 + 180 + 4) * 1000) + 5)
        );
        // "m" followed by "s" is minutes then seconds only when separated by a number.
        assert_eq!(ok("1m 1ms"), Duration::from_millis(60_001));
    }

    #[test]
    fn empty() {
        assert_eq!(err(""), (ErrorKind::Empty, 0));
    }

    #[test]
    fn expected_number() {
        assert_eq!(err(" "), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err(" 5s"), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err("5s "), (ErrorKind::ExpectedNumber, 2));
        assert_eq!(err("5h  "), (ErrorKind::ExpectedNumber, 2));
        assert_eq!(err("-5s"), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err("+5s"), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err("s"), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err("1h x"), (ErrorKind::ExpectedNumber, 3));
        assert_eq!(err("1h\t5m"), (ErrorKind::UnknownUnit, 1));
    }

    #[test]
    fn missing_unit() {
        assert_eq!(err("90"), (ErrorKind::MissingUnit, 2));
        assert_eq!(err("1h30"), (ErrorKind::MissingUnit, 4));
        assert_eq!(err("5 s"), (ErrorKind::MissingUnit, 1));
    }

    #[test]
    fn unknown_unit() {
        assert_eq!(err("5x"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("1h 30x"), (ErrorKind::UnknownUnit, 5));
        assert_eq!(err("5H"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("5sec"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("1hm"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("5µs"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("1h5é"), (ErrorKind::UnknownUnit, 3));
    }

    #[test]
    fn fractional() {
        assert_eq!(err("1.5h"), (ErrorKind::FractionalNumber, 0));
        assert_eq!(err("1h 2.5m"), (ErrorKind::FractionalNumber, 3));
        assert_eq!(err("1.h"), (ErrorKind::FractionalNumber, 0));
        assert_eq!(err(".5h"), (ErrorKind::ExpectedNumber, 0));
    }

    #[test]
    fn duplicate_and_order() {
        assert_eq!(err("1h 2h"), (ErrorKind::DuplicateUnit, 3));
        assert_eq!(err("1s1s"), (ErrorKind::DuplicateUnit, 2));
        assert_eq!(err("30m1h"), (ErrorKind::UnitOutOfOrder, 3));
        assert_eq!(err("1ms 1s"), (ErrorKind::UnitOutOfOrder, 4));
        assert_eq!(err("1d 1s 1m"), (ErrorKind::UnitOutOfOrder, 6));
    }

    #[test]
    fn overflow() {
        let max = u64::MAX;
        assert_eq!(ok("18446744073709ms"), Duration::from_millis(18_446_744_073_709));
        // u64::MAX ns ≈ 213503 days.
        assert_eq!(ok("213503d"), Duration::from_secs(213_503 * 86_400));
        assert_eq!(err("213504d"), (ErrorKind::Overflow, 0));
        assert_eq!(err("213503d 1d"), (ErrorKind::DuplicateUnit, 8));
        assert!(parse_duration("213503d 23h").is_ok());
        assert_eq!(err("213503d 23h 35m"), (ErrorKind::Overflow, 12));
        assert_eq!(err(&format!("{max}s")), (ErrorKind::Overflow, 0));
        assert_eq!(err(&format!("1h {max}0ms")), (ErrorKind::Overflow, 3));
        assert_eq!(
            err("99999999999999999999999999999999s"),
            (ErrorKind::Overflow, 0)
        );
    }

    #[test]
    fn largest_representable() {
        // u64::MAX ns = 18_446_744_073.709_551_615 s.
        let d = ok("18446744073s 709ms");
        assert_eq!(d, Duration::from_millis(18_446_744_073_709));
        assert_eq!(err("18446744073s 710ms"), (ErrorKind::Overflow, 13));
        assert_eq!(err("18446744073710ms"), (ErrorKind::Overflow, 0));
    }

    #[test]
    fn first_error_wins() {
        // Out-of-order is reported before a later unknown unit.
        assert_eq!(err("1s 1m 5x"), (ErrorKind::UnitOutOfOrder, 3));
    }

    #[test]
    fn display() {
        let e = parse_duration("1h 30x").unwrap_err();
        assert_eq!(
            e.to_string(),
            "unknown unit (expected d, h, m, s or ms) at byte offset 5"
        );
        let _: &dyn Error = &e;
    }

    #[test]
    fn error_is_send_sync() {
        fn assert_traits<T: Send + Sync + 'static + Error>() {}
        assert_traits::<ParseError>();
    }
}
