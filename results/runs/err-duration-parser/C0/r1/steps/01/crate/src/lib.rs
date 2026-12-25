//! Parse human-written durations such as `1h30m`.
//!
//! ```
//! use std::time::Duration;
//! use durparse::parse_duration;
//!
//! assert_eq!(parse_duration("1h30m").unwrap(), Duration::from_secs(90 * 60));
//! assert_eq!(parse_duration("2d 4h").unwrap(), Duration::from_secs(52 * 3600));
//! assert_eq!(parse_duration("250ms").unwrap(), Duration::from_millis(250));
//! ```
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
//! Components may be written together (`1h30m`) or separated by ASCII spaces
//! (`1h 30m`). Leading and trailing spaces are ignored. Each unit may appear
//! at most once, and units must appear from largest to smallest. The total
//! must fit in a `u64` number of nanoseconds (about 584 years).
//!
//! # Errors
//!
//! On invalid input, [`parse_duration`] returns a [`ParseError`] that reports
//! *what* went wrong ([`ParseError::kind`]) and the byte offset *where* the
//! problem starts ([`ParseError::offset`]). The offset is always on a `char`
//! boundary of the input and at most `input.len()`, so it can be used to
//! slice the input or position a cursor in a text field.

#![warn(missing_docs)]

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or `250ms`.
///
/// See the [crate-level documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the kind and byte offset of the first
/// problem found in `input`.
///
/// ```
/// use durparse::{parse_duration, ParseErrorKind};
///
/// let err = parse_duration("1h 30x").unwrap_err();
/// assert_eq!(err.kind(), ParseErrorKind::UnknownUnit);
/// assert_eq!(err.offset(), 5);
/// ```
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    Parser::new(input).parse()
}

/// An error returned by [`parse_duration`] when the input is invalid.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ParseError {
    kind: ParseErrorKind,
    offset: usize,
}

impl ParseError {
    /// The kind of problem that was found.
    pub fn kind(&self) -> ParseErrorKind {
        self.kind
    }

    /// The byte offset in the input where the problem starts.
    ///
    /// The offset is always a `char` boundary and is at most the input's
    /// length. It equals the input's length when the problem is that the input
    /// ended too early (for example, a trailing number with no unit). The
    /// documentation of each [`ParseErrorKind`] variant states what the offset
    /// points at.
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

/// The kind of problem described by a [`ParseError`].
///
/// New variants may be added in future minor releases, so match on this enum
/// with a wildcard arm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// The input is empty or contains only spaces. The offset is `0`.
    Empty,
    /// A number was expected but something else was found, for example a
    /// unit with no number (`h`), a sign (`-5s`) or a stray character
    /// (`5s, 3m`). The offset points at the unexpected character.
    ExpectedNumber,
    /// A number is not directly followed by a unit (`90`, `5 s`). The offset
    /// points just past the number's last digit, where the unit should be.
    MissingUnit,
    /// A number is followed by letters that are not a known unit (`5x`,
    /// `5sec`). The offset points at the first letter of the unit.
    UnknownUnit,
    /// A number has a fractional part (`1.5h`). The offset points at the
    /// decimal point.
    Fractional,
    /// A unit appears more than once (`1h2h`). The offset points at the start
    /// of the repeated component.
    DuplicateUnit,
    /// Units are not in order from largest to smallest (`30m1h`). The offset
    /// points at the start of the out-of-order component.
    OutOfOrder,
    /// The total duration does not fit in a `u64` number of nanoseconds. The
    /// offset points at the start of the component that made it overflow.
    Overflow,
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let msg = match self {
            ParseErrorKind::Empty => "empty duration",
            ParseErrorKind::ExpectedNumber => "expected a number",
            ParseErrorKind::MissingUnit => "missing unit after number",
            ParseErrorKind::UnknownUnit => "unknown unit",
            ParseErrorKind::Fractional => "fractional numbers are not allowed",
            ParseErrorKind::DuplicateUnit => "unit appears more than once",
            ParseErrorKind::OutOfOrder => "units must go from largest to smallest",
            ParseErrorKind::Overflow => "duration is too large",
        };
        f.write_str(msg)
    }
}

/// Units ordered from largest to smallest; the index is the ordering rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Parser { input, pos: 0 }
    }

    fn err(kind: ParseErrorKind, offset: usize) -> ParseError {
        ParseError { kind, offset }
    }

    fn bytes(&self) -> &'a [u8] {
        self.input.as_bytes()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes().get(self.pos).copied()
    }

    fn skip_spaces(&mut self) {
        while self.peek() == Some(b' ') {
            self.pos += 1;
        }
    }

    fn parse(mut self) -> Result<Duration, ParseError> {
        let mut total: u64 = 0;
        let mut last_unit: Option<Unit> = None;

        self.skip_spaces();
        if self.pos == self.input.len() {
            return Err(Self::err(ParseErrorKind::Empty, 0));
        }

        while self.pos < self.input.len() {
            let start = self.pos;
            let (value, unit) = self.component()?;

            if let Some(prev) = last_unit {
                if unit == prev {
                    return Err(Self::err(ParseErrorKind::DuplicateUnit, start));
                }
                if unit < prev {
                    return Err(Self::err(ParseErrorKind::OutOfOrder, start));
                }
            }
            last_unit = Some(unit);

            total = value
                .checked_mul(unit.nanos())
                .and_then(|n| total.checked_add(n))
                .ok_or_else(|| Self::err(ParseErrorKind::Overflow, start))?;

            self.skip_spaces();
        }

        Ok(Duration::from_nanos(total))
    }

    /// Parses one `<digits><unit>` component starting at `self.pos`.
    fn component(&mut self) -> Result<(u64, Unit), ParseError> {
        let start = self.pos;

        // Number.
        let mut value: Option<u64> = Some(0);
        while let Some(b) = self.peek().filter(u8::is_ascii_digit) {
            value = value
                .and_then(|v| v.checked_mul(10))
                .and_then(|v| v.checked_add(u64::from(b - b'0')));
            self.pos += 1;
        }
        if self.pos == start {
            // `pos` is on a char boundary: we only ever advance over ASCII.
            return Err(Self::err(ParseErrorKind::ExpectedNumber, start));
        }
        let digits_end = self.pos;

        if self.peek() == Some(b'.') {
            return Err(Self::err(ParseErrorKind::Fractional, digits_end));
        }

        // Unit: a maximal run of ASCII letters.
        while self.peek().is_some_and(|b| b.is_ascii_alphabetic()) {
            self.pos += 1;
        }
        if self.pos == digits_end {
            return Err(Self::err(ParseErrorKind::MissingUnit, digits_end));
        }
        let unit = Unit::from_str(&self.input[digits_end..self.pos])
            .ok_or_else(|| Self::err(ParseErrorKind::UnknownUnit, digits_end))?;

        // A number too large for u64 cannot fit once scaled to nanoseconds,
        // so report it as overflow (after validating the unit).
        let value = value.ok_or_else(|| Self::err(ParseErrorKind::Overflow, start))?;
        Ok((value, unit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ParseErrorKind::*;

    fn ok(input: &str) -> Duration {
        parse_duration(input).unwrap_or_else(|e| panic!("{input:?}: {e}"))
    }

    fn err(input: &str) -> (ParseErrorKind, usize) {
        match parse_duration(input) {
            Ok(d) => panic!("{input:?} parsed as {d:?}, expected an error"),
            Err(e) => (e.kind(), e.offset()),
        }
    }

    const fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    #[test]
    fn single_components() {
        assert_eq!(ok("90s"), secs(90));
        assert_eq!(ok("5m"), secs(300));
        assert_eq!(ok("2h"), secs(7200));
        assert_eq!(ok("1d"), secs(86_400));
        assert_eq!(ok("250ms"), Duration::from_millis(250));
        assert_eq!(ok("0s"), Duration::ZERO);
        assert_eq!(ok("007s"), secs(7));
    }

    #[test]
    fn multiple_components() {
        assert_eq!(ok("1h30m"), secs(5400));
        assert_eq!(ok("2d 4h"), secs(2 * 86_400 + 4 * 3600));
        assert_eq!(ok("1d2h3m4s5ms"), Duration::new(86_400 + 7200 + 180 + 4, 5_000_000));
        assert_eq!(ok("1d 2h 3m 4s 5ms"), ok("1d2h3m4s5ms"));
        assert_eq!(ok("1m1ms"), Duration::from_millis(60_001));
        assert_eq!(ok("1h  30m"), secs(5400));
        assert_eq!(ok("1h 0m"), secs(3600));
    }

    #[test]
    fn surrounding_spaces_are_ignored() {
        assert_eq!(ok("  1h "), secs(3600));
    }

    #[test]
    fn empty() {
        assert_eq!(err(""), (Empty, 0));
        assert_eq!(err("   "), (Empty, 0));
    }

    #[test]
    fn missing_unit() {
        assert_eq!(err("90"), (MissingUnit, 2));
        assert_eq!(err("1h 30"), (MissingUnit, 5));
        assert_eq!(err("5 s"), (MissingUnit, 1));
        assert_eq!(err("5!"), (MissingUnit, 1));
    }

    #[test]
    fn unknown_unit() {
        assert_eq!(err("5x"), (UnknownUnit, 1));
        assert_eq!(err("5sec"), (UnknownUnit, 1));
        assert_eq!(err("1h 30M"), (UnknownUnit, 5));
        assert_eq!(err("5us"), (UnknownUnit, 1));
        assert_eq!(err("5mx"), (UnknownUnit, 1));
    }

    #[test]
    fn fractional() {
        assert_eq!(err("1.5h"), (Fractional, 1));
        assert_eq!(err("1h 2.5m"), (Fractional, 4));
        assert_eq!(err("1.h"), (Fractional, 1));
    }

    #[test]
    fn expected_number() {
        assert_eq!(err("h"), (ExpectedNumber, 0));
        assert_eq!(err("-5s"), (ExpectedNumber, 0));
        assert_eq!(err("+5s"), (ExpectedNumber, 0));
        assert_eq!(err(".5s"), (ExpectedNumber, 0));
        assert_eq!(err("5s,3m"), (ExpectedNumber, 2));
        assert_eq!(err("1h\t30m"), (ExpectedNumber, 2));
        assert_eq!(err("1hh"), (UnknownUnit, 1));
    }

    #[test]
    fn duplicate_unit() {
        assert_eq!(err("1h2h"), (DuplicateUnit, 2));
        assert_eq!(err("1h 30m 5m"), (DuplicateUnit, 7));
    }

    #[test]
    fn out_of_order() {
        assert_eq!(err("30m1h"), (OutOfOrder, 3));
        assert_eq!(err("1ms 1s"), (OutOfOrder, 4));
        assert_eq!(err("1s1d"), (OutOfOrder, 2));
    }

    #[test]
    fn overflow_boundary() {
        // u64::MAX nanoseconds = 18_446_744_073_709_551_615 ns.
        let max_ms = u64::MAX / 1_000_000;
        assert_eq!(ok(&format!("{max_ms}ms")), Duration::from_millis(max_ms));
        assert_eq!(err(&format!("{}ms", max_ms + 1)), (Overflow, 0));

        let max_s = u64::MAX / 1_000_000_000; // 18_446_744_073
        assert_eq!(ok(&format!("{max_s}s")), secs(max_s));
        assert_eq!(err(&format!("{}s", max_s + 1)), (Overflow, 0));

        // The sum overflows even though each component fits.
        let input = format!("{max_s}s 1000ms");
        assert_eq!(err(&input), (Overflow, input.find("1000").unwrap()));
    }

    #[test]
    fn overflow_huge_number() {
        assert_eq!(err("99999999999999999999999d"), (Overflow, 0));
        assert_eq!(err("1h 99999999999999999999999s"), (Overflow, 3));
    }

    #[test]
    fn earlier_errors_win() {
        // The number is huge but the unit is unknown: report the unit.
        assert_eq!(err("99999999999999999999999x"), (UnknownUnit, 23));
    }

    #[test]
    fn offsets_are_char_boundaries_with_non_ascii() {
        let input = "1h é";
        let e = parse_duration(input).unwrap_err();
        assert_eq!((e.kind(), e.offset()), (ExpectedNumber, 3));
        assert!(input.is_char_boundary(e.offset()));

        // Non-ASCII letters are not part of a unit.
        let input = "5é";
        let e = parse_duration(input).unwrap_err();
        assert_eq!((e.kind(), e.offset()), (MissingUnit, 1));
        assert!(input.is_char_boundary(e.offset()));

        // Unicode digits are not digits.
        assert_eq!(err("٣s"), (ExpectedNumber, 0));
    }

    #[test]
    fn error_display_and_traits() {
        let e = parse_duration("1h 30x").unwrap_err();
        assert_eq!(e.to_string(), "unknown unit at byte offset 5");
        let _: &dyn Error = &e;
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<ParseError>();
    }
}
