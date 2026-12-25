//! Parse human-written durations such as `90s`, `1h30m`, `2d 4h` and `250ms`.
//!
//! # Format
//!
//! A duration is one or more *components*. Each component is a non-negative
//! decimal integer (ASCII digits only) followed directly by a unit:
//!
//! | Unit | Meaning      |
//! |------|--------------|
//! | `d`  | days         |
//! | `h`  | hours        |
//! | `m`  | minutes      |
//! | `s`  | seconds      |
//! | `ms` | milliseconds |
//!
//! * Components may be written together (`1h30m`) or separated by one or more
//!   ASCII spaces (`1h 30m`). No other separators are accepted, and the input
//!   must not begin or end with a space.
//! * Each unit may appear at most once, and units must appear from largest to
//!   smallest.
//! * The total must fit in a `u64` number of nanoseconds (about 584 years).
//!
//! # Errors
//!
//! On invalid input [`parse_duration`] returns a [`ParseError`] that reports
//! the byte offset in the input where the problem starts ([`ParseError::offset`])
//! and what kind of problem it is ([`ParseError::kind`]).
//!
//! ```
//! use durparse::{parse_duration, ErrorKind};
//! use std::time::Duration;
//!
//! assert_eq!(parse_duration("1h30m").unwrap(), Duration::from_secs(5400));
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
/// This enum is `#[non_exhaustive]`: new kinds may be added in minor releases,
/// so `match` expressions on it need a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input was empty. The offset is always 0.
    Empty,
    /// A number was expected but some other character was found, for example a
    /// leading or trailing space, a sign, or a stray separator such as `,`.
    /// The offset points at the unexpected character.
    ExpectedNumber,
    /// A number was not followed by a unit (`90`, `5 m`). The offset points
    /// just past the number, where the unit was expected.
    MissingUnit,
    /// A number was followed by something that is not a known unit (`5x`,
    /// `3hours`). The offset points at the start of the unit.
    UnknownUnit,
    /// A number had a fractional part (`1.5h`). The offset points at the start
    /// of the number.
    FractionalNumber,
    /// A unit appeared more than once (`1h 2h`). The offset points at the start
    /// of the repeated component.
    DuplicateUnit,
    /// A unit appeared after a smaller unit (`30m1h`). The offset points at the
    /// start of the misplaced component.
    UnitOutOfOrder,
    /// The number, or the running total, does not fit in a `u64` number of
    /// nanoseconds. The offset points at the start of the component that
    /// caused the overflow.
    Overflow,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            ErrorKind::Empty => "duration is empty",
            ErrorKind::ExpectedNumber => "expected a number",
            ErrorKind::MissingUnit => "number has no unit (expected d, h, m, s or ms)",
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

/// An error returned by [`parse_duration`] for invalid input.
///
/// Use [`offset`](ParseError::offset) and [`kind`](ParseError::kind) to show
/// the problem to the user. The `Display` output is a short English message
/// meant for humans; its exact wording is not part of the stable API.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseError {
    offset: usize,
    kind: ErrorKind,
}

impl ParseError {
    fn new(offset: usize, kind: ErrorKind) -> Self {
        ParseError { offset, kind }
    }

    /// The byte offset in the input where the problem starts.
    ///
    /// Always a valid `char` boundary of the input, and at most `input.len()`
    /// (equal to it when the problem is at the end of the input).
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// What kind of problem was found.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte offset {}", self.kind, self.offset)
    }
}

impl Error for ParseError {}

/// Units ordered largest to smallest; the index is used for ordering checks.
const UNITS: [(&str, u64); 5] = [
    ("d", 86_400_000_000_000),
    ("h", 3_600_000_000_000),
    ("m", 60_000_000_000),
    ("s", 1_000_000_000),
    ("ms", 1_000_000),
];

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or `250ms`.
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found, with the byte
/// offset where it starts.
///
/// # Examples
///
/// ```
/// use durparse::parse_duration;
/// use std::time::Duration;
///
/// assert_eq!(parse_duration("2d 4h").unwrap(), Duration::from_secs(2 * 86_400 + 4 * 3_600));
/// assert_eq!(parse_duration("250ms").unwrap(), Duration::from_millis(250));
/// assert!(parse_duration("30m1h").is_err());
/// ```
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    if input.is_empty() {
        return Err(ParseError::new(0, ErrorKind::Empty));
    }

    let bytes = input.as_bytes();
    let mut pos = 0;
    let mut total: u64 = 0;
    // Index into UNITS of the last unit seen.
    let mut last_unit: Option<usize> = None;

    loop {
        // Number.
        let start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == start {
            return Err(ParseError::new(start, ErrorKind::ExpectedNumber));
        }
        let digits_end = pos;
        if pos < bytes.len() && bytes[pos] == b'.' {
            return Err(ParseError::new(start, ErrorKind::FractionalNumber));
        }

        // Unit: a maximal run of alphabetic characters.
        let unit_str = &input[pos..];
        let unit_len = unit_str
            .char_indices()
            .find(|&(_, c)| !c.is_alphabetic())
            .map_or(unit_str.len(), |(i, _)| i);
        if unit_len == 0 {
            return Err(ParseError::new(pos, ErrorKind::MissingUnit));
        }
        let unit = &unit_str[..unit_len];
        let Some(unit_idx) = UNITS.iter().position(|&(name, _)| name == unit) else {
            return Err(ParseError::new(pos, ErrorKind::UnknownUnit));
        };
        pos += unit_len;

        match last_unit {
            Some(prev) if prev == unit_idx => {
                return Err(ParseError::new(start, ErrorKind::DuplicateUnit));
            }
            Some(prev) if prev > unit_idx => {
                return Err(ParseError::new(start, ErrorKind::UnitOutOfOrder));
            }
            _ => {}
        }
        last_unit = Some(unit_idx);

        let overflow = || ParseError::new(start, ErrorKind::Overflow);
        let value: u64 = input[start..digits_end].parse().map_err(|_| overflow())?;
        let nanos = value.checked_mul(UNITS[unit_idx].1).ok_or_else(overflow)?;
        total = total.checked_add(nanos).ok_or_else(overflow)?;

        // Separator: end of input, spaces before the next component, or the
        // next component directly.
        if pos == bytes.len() {
            break;
        }
        if bytes[pos] == b' ' {
            while pos < bytes.len() && bytes[pos] == b' ' {
                pos += 1;
            }
            if pos == bytes.len() {
                // Trailing space: point at the first trailing space.
                let trimmed = input.trim_end_matches(' ').len();
                return Err(ParseError::new(trimmed, ErrorKind::ExpectedNumber));
            }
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

    fn err(s: &str) -> (usize, ErrorKind) {
        let e = parse_duration(s).expect_err(s);
        assert!(e.offset() <= s.len() && s.is_char_boundary(e.offset()));
        (e.offset(), e.kind())
    }

    #[test]
    fn valid_examples() {
        assert_eq!(ok("90s"), Duration::from_secs(90));
        assert_eq!(ok("1h30m"), Duration::from_secs(5400));
        assert_eq!(ok("2d 4h"), Duration::from_secs(2 * 86_400 + 4 * 3_600));
        assert_eq!(ok("250ms"), Duration::from_millis(250));
        assert_eq!(ok("0s"), Duration::ZERO);
        assert_eq!(ok("007m"), Duration::from_secs(420));
        assert_eq!(
            ok("1d2h3m4s5ms"),
            Duration::new(86_400 + 7_200 + 180 + 4, 5_000_000)
        );
        assert_eq!(ok("1d  2h   3m 4s 5ms"), ok("1d2h3m4s5ms"));
        assert_eq!(ok("1m 1ms"), Duration::from_millis(60_001));
        assert_eq!(ok("1s1ms"), Duration::from_millis(1_001));
    }

    #[test]
    fn empty() {
        assert_eq!(err(""), (0, ErrorKind::Empty));
    }

    #[test]
    fn expected_number() {
        assert_eq!(err(" "), (0, ErrorKind::ExpectedNumber));
        assert_eq!(err(" 1s"), (0, ErrorKind::ExpectedNumber));
        assert_eq!(err("1s "), (2, ErrorKind::ExpectedNumber));
        assert_eq!(err("1h 30m  "), (6, ErrorKind::ExpectedNumber));
        assert_eq!(err("h"), (0, ErrorKind::ExpectedNumber));
        assert_eq!(err("-5s"), (0, ErrorKind::ExpectedNumber));
        assert_eq!(err("+5s"), (0, ErrorKind::ExpectedNumber));
        assert_eq!(err("1h,30m"), (2, ErrorKind::ExpectedNumber));
        assert_eq!(err("1h\t30m"), (2, ErrorKind::ExpectedNumber));
        assert_eq!(err("1h 30m\n"), (6, ErrorKind::ExpectedNumber));
        assert_eq!(err("1h é"), (3, ErrorKind::ExpectedNumber));
    }

    #[test]
    fn missing_unit() {
        assert_eq!(err("90"), (2, ErrorKind::MissingUnit));
        assert_eq!(err("1h 30"), (5, ErrorKind::MissingUnit));
        assert_eq!(err("5 m"), (1, ErrorKind::MissingUnit));
        assert_eq!(err("5-s"), (1, ErrorKind::MissingUnit));
    }

    #[test]
    fn unknown_unit() {
        assert_eq!(err("5x"), (1, ErrorKind::UnknownUnit));
        assert_eq!(err("1h 30x"), (5, ErrorKind::UnknownUnit));
        assert_eq!(err("3hours"), (1, ErrorKind::UnknownUnit));
        assert_eq!(err("5H"), (1, ErrorKind::UnknownUnit));
        assert_eq!(err("5us"), (1, ErrorKind::UnknownUnit));
        assert_eq!(err("5µs"), (1, ErrorKind::UnknownUnit));
        assert_eq!(err("1hm"), (1, ErrorKind::UnknownUnit));
    }

    #[test]
    fn fractional() {
        assert_eq!(err("1.5h"), (0, ErrorKind::FractionalNumber));
        assert_eq!(err("1h 2.5m"), (3, ErrorKind::FractionalNumber));
        assert_eq!(err("1.s"), (0, ErrorKind::FractionalNumber));
        assert_eq!(err(".5s"), (0, ErrorKind::ExpectedNumber));
    }

    #[test]
    fn duplicate_and_order() {
        assert_eq!(err("1h 2h"), (3, ErrorKind::DuplicateUnit));
        assert_eq!(err("1ms2ms"), (3, ErrorKind::DuplicateUnit));
        assert_eq!(err("30m1h"), (3, ErrorKind::UnitOutOfOrder));
        assert_eq!(err("1ms 1s"), (4, ErrorKind::UnitOutOfOrder));
        assert_eq!(err("1s 1m"), (3, ErrorKind::UnitOutOfOrder));
        assert_eq!(err("1d 1s 1h"), (6, ErrorKind::UnitOutOfOrder));
    }

    #[test]
    fn overflow_boundary() {
        // u64::MAX nanoseconds = 18_446_744_073_709_551_615 ns
        //                      = 18_446_744_073_709 ms + 551_615 ns.
        let max_ms = u64::MAX / 1_000_000;
        assert_eq!(ok(&format!("{max_ms}ms")), Duration::from_millis(max_ms));
        assert_eq!(err(&format!("{}ms", max_ms + 1)), (0, ErrorKind::Overflow));

        let max_d = u64::MAX / 86_400_000_000_000;
        assert_eq!(ok(&format!("{max_d}d")), Duration::from_secs(max_d * 86_400));
        assert_eq!(err(&format!("{}d", max_d + 1)), (0, ErrorKind::Overflow));

        // Each component fits but the sum does not.
        let s = format!("{max_d}d 1000h");
        assert_eq!(err(&s), (s.find("1000h").unwrap(), ErrorKind::Overflow));

        // Number too large for u64 at all.
        assert_eq!(err("1h 99999999999999999999999s"), (3, ErrorKind::Overflow));
    }

    #[test]
    fn first_error_wins() {
        assert_eq!(err("30m1h 5x"), (3, ErrorKind::UnitOutOfOrder));
        assert_eq!(err("1x 1.5h"), (1, ErrorKind::UnknownUnit));
    }

    #[test]
    fn error_traits() {
        let e = parse_duration("1h 30x").unwrap_err();
        assert_eq!(e.to_string(), "unknown unit (expected d, h, m, s or ms) at byte offset 5");
        let _: &dyn Error = &e;
        fn assert_traits<T: Send + Sync + 'static + Clone>() {}
        assert_traits::<ParseError>();
    }
}
