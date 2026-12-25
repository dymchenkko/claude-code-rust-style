//! Parse human-written durations such as `90s`, `1h30m`, `2d 4h` and `250ms`.
//!
//! # Format
//!
//! A duration is one or more *components*. Each component is a non-negative
//! decimal integer followed directly by a unit:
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
//!   ASCII spaces (`1h 30m`). Leading and trailing spaces, and any other
//!   whitespace, are not accepted.
//! * Each unit may appear at most once, and units must appear from largest to
//!   smallest (`1h30m` is valid, `30m1h` is not).
//! * The total, measured in nanoseconds, must fit in a `u64`.
//!
//! # Example
//!
//! ```
//! use std::time::Duration;
//! use durparse::{parse_duration, ParseErrorKind};
//!
//! assert_eq!(parse_duration("1h30m").unwrap(), Duration::from_secs(5400));
//!
//! let err = parse_duration("1h30x").unwrap_err();
//! assert_eq!(err.offset(), 4);
//! assert_eq!(err.kind(), ParseErrorKind::UnknownUnit);
//! ```

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Parses a human-written duration such as `1h30m` or `2d 4h`.
///
/// See the [crate-level documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found, including the
/// byte offset in `input` where that problem starts.
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    if input.is_empty() {
        return Err(ParseError::new(ParseErrorKind::Empty, 0));
    }

    let bytes = input.as_bytes();
    let mut pos = 0;
    let mut total_nanos: u64 = 0;
    // The unit of the previous component; each new unit must be strictly smaller.
    let mut previous: Option<Unit> = None;

    loop {
        // --- number ---
        let component_start = pos;
        let digits_end = scan(bytes, pos, |b| b.is_ascii_digit());
        if digits_end == pos {
            return Err(ParseError::new(ParseErrorKind::ExpectedNumber, pos));
        }
        if bytes.get(digits_end) == Some(&b'.') {
            return Err(ParseError::new(ParseErrorKind::Fractional, digits_end));
        }
        // Parsing only fails here on overflow: the slice is non-empty ASCII digits.
        let value: Option<u64> = input[pos..digits_end].parse().ok();
        pos = digits_end;

        // --- unit ---
        let unit_end = input[pos..]
            .char_indices()
            .find(|&(_, c)| !c.is_alphabetic())
            .map_or(input.len(), |(i, _)| pos + i);
        if unit_end == pos {
            return Err(ParseError::new(ParseErrorKind::MissingUnit, pos));
        }
        let unit = Unit::from_str(&input[pos..unit_end])
            .ok_or(ParseError::new(ParseErrorKind::UnknownUnit, pos))?;
        pos = unit_end;

        // --- ordering ---
        if let Some(prev) = previous {
            if unit == prev {
                return Err(ParseError::new(ParseErrorKind::DuplicateUnit, component_start));
            }
            if unit > prev {
                return Err(ParseError::new(ParseErrorKind::OutOfOrder, component_start));
            }
        }
        previous = Some(unit);

        // --- accumulate ---
        total_nanos = value
            .and_then(|v| v.checked_mul(unit.nanos()))
            .and_then(|n| n.checked_add(total_nanos))
            .ok_or(ParseError::new(ParseErrorKind::Overflow, component_start))?;

        // --- separator ---
        if pos == bytes.len() {
            break;
        }
        // Spaces are optional between components; anything after them must be
        // another component, which the number check at the top of the loop enforces.
        pos = scan(bytes, pos, |b| b == b' ');
    }

    Ok(Duration::from_nanos(total_nanos))
}

/// Returns the index of the first byte at or after `start` not matching `pred`.
fn scan(bytes: &[u8], start: usize, pred: impl Fn(u8) -> bool) -> usize {
    bytes[start..]
        .iter()
        .position(|&b| !pred(b))
        .map_or(bytes.len(), |i| start + i)
}

/// Units ordered from smallest to largest so that `Ord` matches magnitude.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Millisecond,
    Second,
    Minute,
    Hour,
    Day,
}

impl Unit {
    fn from_str(s: &str) -> Option<Unit> {
        Some(match s {
            "ms" => Unit::Millisecond,
            "s" => Unit::Second,
            "m" => Unit::Minute,
            "h" => Unit::Hour,
            "d" => Unit::Day,
            _ => return None,
        })
    }

    fn nanos(self) -> u64 {
        const MS: u64 = 1_000_000;
        match self {
            Unit::Millisecond => MS,
            Unit::Second => 1_000 * MS,
            Unit::Minute => 60 * 1_000 * MS,
            Unit::Hour => 60 * 60 * 1_000 * MS,
            Unit::Day => 24 * 60 * 60 * 1_000 * MS,
        }
    }
}

/// An error returned by [`parse_duration`] when the input is invalid.
///
/// It reports *what* went wrong ([`kind`](ParseError::kind)) and *where*
/// ([`offset`](ParseError::offset)), so callers can point at the problem in
/// the original text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParseError {
    kind: ParseErrorKind,
    offset: usize,
}

impl ParseError {
    fn new(kind: ParseErrorKind, offset: usize) -> Self {
        ParseError { kind, offset }
    }

    /// The kind of problem found.
    pub fn kind(&self) -> ParseErrorKind {
        self.kind
    }

    /// The byte offset in the input where the problem starts.
    ///
    /// This is always a valid `char` boundary in the input and is at most
    /// `input.len()` (it equals `input.len()` when the input ends too early).
    /// See each [`ParseErrorKind`] variant for exactly where it points.
    pub fn offset(&self) -> usize {
        self.offset
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind, self.offset)
    }
}

impl Error for ParseError {}

/// The kind of problem reported by a [`ParseError`].
///
/// This enum is `#[non_exhaustive]`: new kinds may be added in minor releases,
/// so `match` statements on it need a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// The input was empty. Offset is `0`.
    Empty,
    /// A number was expected but something else (or the end of input) was
    /// found, e.g. `h`, `-5s`, ` 5s`, `1h,30m` or `1h ` (trailing space).
    /// Offset points at the unexpected character, or at the end of input.
    ExpectedNumber,
    /// A number was not followed by a unit, e.g. `90` or `1h30`.
    /// Offset points just past the number, where the unit should be.
    MissingUnit,
    /// A number was followed by a word that is not a known unit, e.g. `5x`
    /// or `5sec`. Offset points at the start of that word.
    UnknownUnit,
    /// The number had a fractional part, e.g. `1.5h`. Offset points at the
    /// decimal point.
    Fractional,
    /// A unit appeared more than once, e.g. `1h2h`. Offset points at the start
    /// of the repeated component.
    DuplicateUnit,
    /// Units were not in largest-to-smallest order, e.g. `30m1h`. Offset
    /// points at the start of the out-of-order component.
    OutOfOrder,
    /// The total duration in nanoseconds does not fit in a `u64`. Offset points
    /// at the start of the component that made it overflow.
    Overflow,
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ParseErrorKind::Empty => "empty duration",
            ParseErrorKind::ExpectedNumber => "expected a number",
            ParseErrorKind::MissingUnit => "missing unit (expected d, h, m, s or ms)",
            ParseErrorKind::UnknownUnit => "unknown unit (expected d, h, m, s or ms)",
            ParseErrorKind::Fractional => "fractional numbers are not allowed",
            ParseErrorKind::DuplicateUnit => "unit appears more than once",
            ParseErrorKind::OutOfOrder => "units must go from largest to smallest",
            ParseErrorKind::Overflow => "duration is too large",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ParseErrorKind::*;

    fn ok(input: &str) -> Duration {
        parse_duration(input).unwrap_or_else(|e| panic!("{input:?} failed: {e}"))
    }

    fn err(input: &str) -> (ParseErrorKind, usize) {
        match parse_duration(input) {
            Ok(d) => panic!("{input:?} unexpectedly parsed as {d:?}"),
            Err(e) => (e.kind(), e.offset()),
        }
    }

    #[test]
    fn single_components() {
        assert_eq!(ok("90s"), Duration::from_secs(90));
        assert_eq!(ok("250ms"), Duration::from_millis(250));
        assert_eq!(ok("5m"), Duration::from_secs(300));
        assert_eq!(ok("2h"), Duration::from_secs(7200));
        assert_eq!(ok("1d"), Duration::from_secs(86_400));
        assert_eq!(ok("0s"), Duration::ZERO);
        assert_eq!(ok("007s"), Duration::from_secs(7));
    }

    #[test]
    fn multiple_components() {
        assert_eq!(ok("1h30m"), Duration::from_secs(5400));
        assert_eq!(ok("2d 4h"), Duration::from_secs(2 * 86_400 + 4 * 3600));
        assert_eq!(ok("1h  30m"), Duration::from_secs(5400));
        assert_eq!(
            ok("1d2h3m4s5ms"),
            Duration::from_millis(((86_400 + 2 * 3600 + 3 * 60 + 4) * 1000) + 5)
        );
        assert_eq!(ok("1m 1ms"), Duration::from_millis(60_001));
        // Larger values than the next unit up are fine.
        assert_eq!(ok("90m"), Duration::from_secs(5400));
    }

    #[test]
    fn empty() {
        assert_eq!(err(""), (Empty, 0));
    }

    #[test]
    fn expected_number() {
        assert_eq!(err(" "), (ExpectedNumber, 0));
        assert_eq!(err("h"), (ExpectedNumber, 0));
        assert_eq!(err("-5s"), (ExpectedNumber, 0));
        assert_eq!(err("+5s"), (ExpectedNumber, 0));
        assert_eq!(err(" 5s"), (ExpectedNumber, 0));
        assert_eq!(err("5s "), (ExpectedNumber, 3));
        assert_eq!(err("1h,30m"), (ExpectedNumber, 2));
        assert_eq!(err("1h\t30m"), (ExpectedNumber, 2));
    }

    #[test]
    fn missing_unit() {
        assert_eq!(err("90"), (MissingUnit, 2));
        assert_eq!(err("1h30"), (MissingUnit, 4));
        assert_eq!(err("1 h"), (MissingUnit, 1));
        assert_eq!(err("5-"), (MissingUnit, 1));
    }

    #[test]
    fn unknown_unit() {
        assert_eq!(err("5x"), (UnknownUnit, 1));
        assert_eq!(err("5sec"), (UnknownUnit, 1));
        assert_eq!(err("5H"), (UnknownUnit, 1));
        assert_eq!(err("5hm"), (UnknownUnit, 1));
        assert_eq!(err("1h 30x"), (UnknownUnit, 5));
        // Non-ASCII letters are reported as one unit word; offsets are bytes.
        assert_eq!(err("5µs"), (UnknownUnit, 1));
        assert_eq!(err("é1h 5µs"), (ExpectedNumber, 0));
    }

    #[test]
    fn fractional() {
        assert_eq!(err("1.5h"), (Fractional, 1));
        assert_eq!(err("1h 2.5m"), (Fractional, 4));
        assert_eq!(err("1.h"), (Fractional, 1));
    }

    #[test]
    fn duplicate_unit() {
        assert_eq!(err("1h2h"), (DuplicateUnit, 2));
        assert_eq!(err("1s 2s"), (DuplicateUnit, 3));
    }

    #[test]
    fn out_of_order() {
        assert_eq!(err("30m1h"), (OutOfOrder, 3));
        assert_eq!(err("1ms 1s"), (OutOfOrder, 4));
        assert_eq!(err("1h 1d"), (OutOfOrder, 3));
    }

    #[test]
    fn overflow_boundary() {
        assert_eq!(ok("18446744073709ms"), Duration::from_millis(18_446_744_073_709));
        assert_eq!(err("18446744073710ms"), (Overflow, 0));
        // u64::MAX nanos ≈ 213503.98 days.
        assert_eq!(ok("213503d"), Duration::from_secs(213_503 * 86_400));
        assert_eq!(err("213504d"), (Overflow, 0));
    }

    #[test]
    fn overflow_from_sum() {
        // Each component fits on its own, but the total does not.
        // 213503d leaves ~23h34m of headroom, so 23h fits and 59m (byte 12) overflows.
        assert_eq!(ok("213503d 23h"), Duration::from_secs(213_503 * 86_400 + 23 * 3600));
        assert_eq!(err("213503d 23h 59m 59s"), (Overflow, 12));
    }

    #[test]
    fn overflow_number_too_long() {
        assert_eq!(err("99999999999999999999999s"), (Overflow, 0));
        assert_eq!(err("1h 99999999999999999999999s"), (Overflow, 3));
    }

    #[test]
    fn first_error_wins() {
        // Unknown unit is detected before the later out-of-order component.
        assert_eq!(err("5x 1d"), (UnknownUnit, 1));
    }

    #[test]
    fn error_display_and_traits() {
        let e = parse_duration("1h30x").unwrap_err();
        assert_eq!(
            e.to_string(),
            "unknown unit (expected d, h, m, s or ms) at byte 4"
        );
        let _: &dyn Error = &e;
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<ParseError>();
    }
}
