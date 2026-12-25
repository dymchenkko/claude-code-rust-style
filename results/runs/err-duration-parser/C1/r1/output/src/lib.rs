//! Parse human-written durations such as `1h30m`.
//!
//! # Format
//!
//! A duration is one or more *components*. Each component is a non-negative
//! decimal integer immediately followed by a unit:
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
//! ASCII spaces (`1h 30m`). Leading and trailing spaces are not accepted. Each
//! unit may appear at most once, and units must appear from largest to
//! smallest. The total must fit in a `u64` number of nanoseconds.
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//!
//! use durparse::{ErrorKind, parse_duration};
//!
//! assert_eq!(parse_duration("1h30m"), Ok(Duration::from_secs(90 * 60)));
//! assert_eq!(parse_duration("250ms"), Ok(Duration::from_millis(250)));
//!
//! let err = parse_duration("30m1h").unwrap_err();
//! assert_eq!(err.kind(), ErrorKind::UnitOutOfOrder);
//! assert_eq!(err.offset(), 3);
//! ```

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or `250ms`.
///
/// See the [crate-level documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found in `input`.
/// [`ParseError::offset`] gives the byte offset in `input` where the problem
/// starts and [`ParseError::kind`] tells which kind of problem it is.
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    Parser::new(input).parse()
}

/// The kind of problem found while parsing a duration.
///
/// New variants may be added in future releases, so matches on this type
/// need a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input is empty.
    ///
    /// The offset is always 0.
    Empty,
    /// A number was expected but something else was found, including the end
    /// of the input after a trailing space, a leading space, or a sign.
    ///
    /// The offset points at the unexpected character, or at the end of the
    /// input.
    ExpectedNumber,
    /// A number is not followed by a unit.
    ///
    /// The offset points just past the number, where the unit should start.
    MissingUnit,
    /// A number is followed by a unit that is not one of `d`, `h`, `m`, `s`
    /// or `ms`.
    ///
    /// The offset points at the start of the unit.
    UnknownUnit,
    /// A number has a fractional part, such as `1.5h`.
    ///
    /// The offset points at the decimal point.
    Fractional,
    /// A unit appears more than once, such as `1h 2h`.
    ///
    /// The offset points at the start of the repeated component.
    DuplicateUnit,
    /// A unit appears after a smaller unit, such as `30m1h`.
    ///
    /// The offset points at the start of the out-of-order component.
    UnitOutOfOrder,
    /// The duration does not fit in a `u64` number of nanoseconds.
    ///
    /// The offset points at the start of the component that made the total
    /// too large.
    Overflow,
}

impl ErrorKind {
    fn description(self) -> &'static str {
        match self {
            Self::Empty => "duration is empty",
            Self::ExpectedNumber => "expected a number",
            Self::MissingUnit => "number is missing a unit",
            Self::UnknownUnit => "unknown unit",
            Self::Fractional => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::UnitOutOfOrder => "units must go from largest to smallest",
            Self::Overflow => "duration is too large",
        }
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.description())
    }
}

/// An error returned by [`parse_duration`] when the input is invalid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParseError {
    kind: ErrorKind,
    offset: usize,
}

impl ParseError {
    fn new(kind: ErrorKind, offset: usize) -> Self {
        Self { kind, offset }
    }

    /// Returns the kind of problem found.
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// The offset is always on a `char` boundary and is at most the length of
    /// the input; it equals the length when the problem is at the end of the
    /// input.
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

/// A duration unit, ordered from largest to smallest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Days,
    Hours,
    Minutes,
    Seconds,
    Milliseconds,
}

impl Unit {
    fn from_symbol(symbol: &str) -> Option<Self> {
        match symbol {
            "d" => Some(Self::Days),
            "h" => Some(Self::Hours),
            "m" => Some(Self::Minutes),
            "s" => Some(Self::Seconds),
            "ms" => Some(Self::Milliseconds),
            _ => None,
        }
    }

    fn nanos(self) -> u64 {
        const NANOS_PER_MILLI: u64 = 1_000_000;
        const NANOS_PER_SECOND: u64 = 1_000 * NANOS_PER_MILLI;
        match self {
            Self::Days => 24 * 60 * 60 * NANOS_PER_SECOND,
            Self::Hours => 60 * 60 * NANOS_PER_SECOND,
            Self::Minutes => 60 * NANOS_PER_SECOND,
            Self::Seconds => NANOS_PER_SECOND,
            Self::Milliseconds => NANOS_PER_MILLI,
        }
    }
}

struct Parser<'a> {
    input: &'a str,
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self { input, pos: 0 }
    }

    fn parse(mut self) -> Result<Duration, ParseError> {
        if self.input.is_empty() {
            return Err(ParseError::new(ErrorKind::Empty, 0));
        }
        let mut total: u64 = 0;
        let mut previous_unit: Option<Unit> = None;
        loop {
            let start = self.pos;
            let (value, unit) = self.parse_component()?;
            if let Some(previous) = previous_unit {
                if unit == previous {
                    return Err(ParseError::new(ErrorKind::DuplicateUnit, start));
                }
                if unit < previous {
                    return Err(ParseError::new(ErrorKind::UnitOutOfOrder, start));
                }
            }
            previous_unit = Some(unit);
            total = value
                .checked_mul(unit.nanos())
                .and_then(|nanos| total.checked_add(nanos))
                .ok_or(ParseError::new(ErrorKind::Overflow, start))?;

            if self.pos == self.input.len() {
                return Ok(Duration::from_nanos(total));
            }
            // Components may be written together or separated by spaces.
            while self.rest().starts_with(' ') {
                self.pos += 1;
            }
        }
    }

    /// Parses one `<number><unit>` component starting at `self.pos`.
    fn parse_component(&mut self) -> Result<(u64, Unit), ParseError> {
        let start = self.pos;
        let digits_len = self.rest().bytes().take_while(u8::is_ascii_digit).count();
        if digits_len == 0 {
            return Err(ParseError::new(ErrorKind::ExpectedNumber, start));
        }
        let digits = &self.rest()[..digits_len];
        self.pos += digits_len;
        // Only ASCII digits remain, so the only possible failure is overflow.
        let value: u64 = digits
            .parse()
            .map_err(|_| ParseError::new(ErrorKind::Overflow, start))?;

        if self.rest().starts_with('.') {
            return Err(ParseError::new(ErrorKind::Fractional, self.pos));
        }

        let unit_start = self.pos;
        let unit_len: usize = self
            .rest()
            .chars()
            .take_while(|c| c.is_alphabetic())
            .map(char::len_utf8)
            .sum();
        if unit_len == 0 {
            return Err(ParseError::new(ErrorKind::MissingUnit, unit_start));
        }
        let symbol = &self.rest()[..unit_len];
        let unit =
            Unit::from_symbol(symbol).ok_or(ParseError::new(ErrorKind::UnknownUnit, unit_start))?;
        self.pos += unit_len;
        Ok((value, unit))
    }

    fn rest(&self) -> &'a str {
        &self.input[self.pos..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(kind: ErrorKind, offset: usize) -> Result<Duration, ParseError> {
        Err(ParseError::new(kind, offset))
    }

    #[test]
    fn parses_single_components() {
        assert_eq!(parse_duration("90s"), Ok(Duration::from_secs(90)));
        assert_eq!(parse_duration("250ms"), Ok(Duration::from_millis(250)));
        assert_eq!(parse_duration("5m"), Ok(Duration::from_secs(300)));
        assert_eq!(parse_duration("2h"), Ok(Duration::from_secs(7200)));
        assert_eq!(parse_duration("1d"), Ok(Duration::from_secs(86_400)));
        assert_eq!(parse_duration("0s"), Ok(Duration::ZERO));
        assert_eq!(parse_duration("007s"), Ok(Duration::from_secs(7)));
    }

    #[test]
    fn parses_combined_components() {
        assert_eq!(parse_duration("1h30m"), Ok(Duration::from_secs(5400)));
        assert_eq!(
            parse_duration("2d 4h"),
            Ok(Duration::from_secs(2 * 86_400 + 4 * 3600))
        );
        assert_eq!(
            parse_duration("1d2h3m4s5ms"),
            Ok(Duration::from_millis(
                86_400_000 + 2 * 3_600_000 + 3 * 60_000 + 4_000 + 5
            ))
        );
        assert_eq!(
            parse_duration("1m   1s 1ms"),
            Ok(Duration::from_millis(61_001))
        );
    }

    #[test]
    fn minutes_followed_by_milliseconds() {
        assert_eq!(parse_duration("1m5ms"), Ok(Duration::from_millis(60_005)));
        assert_eq!(parse_duration("1s5ms"), Ok(Duration::from_millis(1_005)));
    }

    #[test]
    fn rejects_empty_input() {
        assert_eq!(parse_duration(""), err(ErrorKind::Empty, 0));
    }

    #[test]
    fn rejects_missing_number() {
        assert_eq!(parse_duration("h"), err(ErrorKind::ExpectedNumber, 0));
        assert_eq!(parse_duration(" "), err(ErrorKind::ExpectedNumber, 0));
        assert_eq!(parse_duration(" 1s"), err(ErrorKind::ExpectedNumber, 0));
        assert_eq!(parse_duration("1s "), err(ErrorKind::ExpectedNumber, 3));
        assert_eq!(parse_duration("-1s"), err(ErrorKind::ExpectedNumber, 0));
        assert_eq!(parse_duration("+1s"), err(ErrorKind::ExpectedNumber, 0));
        assert_eq!(parse_duration("1h,2m"), err(ErrorKind::ExpectedNumber, 2));
        assert_eq!(parse_duration("1h\t2m"), err(ErrorKind::ExpectedNumber, 2));
    }

    #[test]
    fn rejects_missing_unit() {
        assert_eq!(parse_duration("90"), err(ErrorKind::MissingUnit, 2));
        assert_eq!(parse_duration("1h30"), err(ErrorKind::MissingUnit, 4));
        assert_eq!(parse_duration("1h30 m"), err(ErrorKind::MissingUnit, 4));
        assert_eq!(parse_duration("5-"), err(ErrorKind::MissingUnit, 1));
    }

    #[test]
    fn rejects_unknown_unit() {
        assert_eq!(parse_duration("5x"), err(ErrorKind::UnknownUnit, 1));
        assert_eq!(parse_duration("1h5sec"), err(ErrorKind::UnknownUnit, 3));
        assert_eq!(parse_duration("5H"), err(ErrorKind::UnknownUnit, 1));
        assert_eq!(parse_duration("5hm"), err(ErrorKind::UnknownUnit, 1));
        assert_eq!(parse_duration("1h5µs"), err(ErrorKind::UnknownUnit, 3));
    }

    #[test]
    fn rejects_fractional_numbers() {
        assert_eq!(parse_duration("1.5h"), err(ErrorKind::Fractional, 1));
        assert_eq!(parse_duration("1h 2.0m"), err(ErrorKind::Fractional, 4));
        assert_eq!(parse_duration("3."), err(ErrorKind::Fractional, 1));
    }

    #[test]
    fn rejects_duplicate_units() {
        assert_eq!(parse_duration("1h2h"), err(ErrorKind::DuplicateUnit, 2));
        assert_eq!(parse_duration("1s 2s"), err(ErrorKind::DuplicateUnit, 3));
    }

    #[test]
    fn rejects_out_of_order_units() {
        assert_eq!(parse_duration("30m1h"), err(ErrorKind::UnitOutOfOrder, 3));
        assert_eq!(parse_duration("1ms 1s"), err(ErrorKind::UnitOutOfOrder, 4));
        assert_eq!(
            parse_duration("1d 1s 1m"),
            err(ErrorKind::UnitOutOfOrder, 6)
        );
    }

    #[test]
    fn accepts_largest_representable_total() {
        let max_ms = u64::MAX / 1_000_000;
        let input = format!("{max_ms}ms");
        assert_eq!(
            parse_duration(&input),
            Ok(Duration::from_nanos(max_ms * 1_000_000))
        );
    }

    #[test]
    fn rejects_overflow() {
        let max_ms = u64::MAX / 1_000_000;
        let input = format!("{}ms", max_ms + 1);
        assert_eq!(parse_duration(&input), err(ErrorKind::Overflow, 0));
        // Number literal too large for u64.
        assert_eq!(
            parse_duration("1h 99999999999999999999s"),
            err(ErrorKind::Overflow, 3)
        );
        // Each component fits but the sum does not.
        let input = format!("1s {max_ms}ms");
        assert_eq!(parse_duration(&input), err(ErrorKind::Overflow, 3));
        assert_eq!(parse_duration("213504d"), err(ErrorKind::Overflow, 0));
        assert!(parse_duration("213503d").is_ok());
    }

    #[test]
    fn error_offset_is_on_char_boundary() {
        let input = "1h é";
        let e = parse_duration(input).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::ExpectedNumber);
        assert!(input.is_char_boundary(e.offset()));
        assert_eq!(e.offset(), 3);
    }

    #[test]
    fn error_display() {
        let e = parse_duration("30m1h").unwrap_err();
        assert_eq!(
            e.to_string(),
            "units must go from largest to smallest at byte 3"
        );
        assert_eq!(ErrorKind::Empty.to_string(), "duration is empty");
    }

    #[test]
    fn error_type_is_well_behaved() {
        fn assert_traits<T: Error + Send + Sync + Clone + 'static>() {}
        assert_traits::<ParseError>();
    }
}
