//! Parse human-written durations such as `1h30m`.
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
//! Components may be written together (`1h30m`) or separated by one or more
//! ASCII spaces (`2d 4h`). Leading and trailing spaces are not allowed. Each
//! unit may appear at most once, and units must appear from largest to
//! smallest. The total must be representable as a `u64` number of
//! nanoseconds (about 584 years).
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
//! let err = parse_duration("1h 30x").unwrap_err();
//! assert_eq!(err.kind(), ErrorKind::UnknownUnit);
//! assert_eq!(err.offset(), 5);
//! ```

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or
/// `250ms`.
///
/// See the [crate-level documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] if `input` is not a valid duration. The error
/// reports what went wrong ([`ParseError::kind`]) and the byte offset in
/// `input` where the problem starts ([`ParseError::offset`]).
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    Parser::new(input).parse()
}

/// An error returned by [`parse_duration`] when the input is not a valid
/// duration.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParseError {
    kind: ErrorKind,
    offset: usize,
}

impl ParseError {
    fn new(kind: ErrorKind, offset: usize) -> Self {
        Self { kind, offset }
    }

    /// Returns the kind of problem found in the input.
    #[must_use]
    pub fn kind(&self) -> ErrorKind {
        self.kind
    }

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// The offset always lies on a `char` boundary of the input and is at
    /// most the input's length. It equals the input's length when the input
    /// ended unexpectedly.
    #[must_use]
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
/// New variants may be added in future minor releases, so matches on this
/// type must include a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// The input is empty.
    ///
    /// The offset is `0`.
    Empty,
    /// A number was expected but something else was found, such as a sign,
    /// a stray letter, a leading or trailing space, or the end of the input.
    ///
    /// The offset points at the unexpected character, or at the end of the
    /// input.
    ExpectedNumber,
    /// A number is not followed by a unit, as in `90` or `1h30`.
    ///
    /// The offset points at the start of the number.
    MissingUnit,
    /// A number is followed by something that is not a known unit, as in
    /// `5x` or `5sec`.
    ///
    /// The offset points at the start of the unit.
    UnknownUnit,
    /// A number has a fractional part, as in `1.5h`.
    ///
    /// The offset points at the start of the number.
    FractionalNumber,
    /// A unit appears more than once, as in `1h2h`.
    ///
    /// The offset points at the start of the repeated component.
    DuplicateUnit,
    /// A unit appears after a smaller unit, as in `30m1h`.
    ///
    /// The offset points at the start of the out-of-order component.
    UnitOutOfOrder,
    /// The duration is too large: its total in nanoseconds does not fit in
    /// a `u64`.
    ///
    /// The offset points at the start of the component that made the total
    /// too large.
    Overflow,
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            ErrorKind::Empty => "empty duration",
            ErrorKind::ExpectedNumber => "expected a number",
            ErrorKind::MissingUnit => "number has no unit",
            ErrorKind::UnknownUnit => "unknown unit",
            ErrorKind::FractionalNumber => "fractional numbers are not allowed",
            ErrorKind::DuplicateUnit => "unit appears more than once",
            ErrorKind::UnitOutOfOrder => "units must go from largest to smallest",
            ErrorKind::Overflow => "duration is too large",
        };
        f.write_str(message)
    }
}

/// A duration unit. Variants are declared from largest to smallest, so the
/// derived ordering compares units by size in reverse.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
            "d" => Some(Unit::Days),
            "h" => Some(Unit::Hours),
            "m" => Some(Unit::Minutes),
            "s" => Some(Unit::Seconds),
            "ms" => Some(Unit::Milliseconds),
            _ => None,
        }
    }

    fn nanos(self) -> u64 {
        const NANOS_PER_MILLI: u64 = 1_000_000;
        const NANOS_PER_SEC: u64 = 1_000 * NANOS_PER_MILLI;
        match self {
            Unit::Days => 24 * 60 * 60 * NANOS_PER_SEC,
            Unit::Hours => 60 * 60 * NANOS_PER_SEC,
            Unit::Minutes => 60 * NANOS_PER_SEC,
            Unit::Seconds => NANOS_PER_SEC,
            Unit::Milliseconds => NANOS_PER_MILLI,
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

        let mut total_nanos: u64 = 0;
        let mut previous_unit: Option<Unit> = None;
        loop {
            let component_start = self.pos;
            let (value, unit) = self.parse_component()?;

            if let Some(previous) = previous_unit {
                if unit == previous {
                    return Err(ParseError::new(ErrorKind::DuplicateUnit, component_start));
                }
                if unit < previous {
                    return Err(ParseError::new(ErrorKind::UnitOutOfOrder, component_start));
                }
            }
            previous_unit = Some(unit);

            total_nanos = value
                .checked_mul(unit.nanos())
                .and_then(|nanos| total_nanos.checked_add(nanos))
                .ok_or(ParseError::new(ErrorKind::Overflow, component_start))?;

            if self.pos == self.input.len() {
                return Ok(Duration::from_nanos(total_nanos));
            }
            // Components may be separated by any number of spaces. A
            // trailing space is caught by the next `parse_component` call.
            self.skip_while(|b| b == b' ');
        }
    }

    /// Parses one `<number><unit>` component starting at `self.pos`.
    fn parse_component(&mut self) -> Result<(u64, Unit), ParseError> {
        let number_start = self.pos;
        let digits = self.skip_while(|b| b.is_ascii_digit());
        if digits.is_empty() {
            return Err(ParseError::new(ErrorKind::ExpectedNumber, number_start));
        }

        let rest = &self.input.as_bytes()[self.pos..];
        if let [b'.', next, ..] = rest
            && next.is_ascii_digit()
        {
            return Err(ParseError::new(ErrorKind::FractionalNumber, number_start));
        }

        let unit_start = self.pos;
        let suffix = self.skip_while(|b| !b.is_ascii_digit() && b != b' ');
        if suffix.is_empty() {
            return Err(ParseError::new(ErrorKind::MissingUnit, number_start));
        }
        let unit =
            Unit::from_suffix(suffix).ok_or(ParseError::new(ErrorKind::UnknownUnit, unit_start))?;

        // `digits` is non-empty and all ASCII digits, so the only possible
        // parse failure is overflow.
        let value: u64 = digits
            .parse()
            .map_err(|_| ParseError::new(ErrorKind::Overflow, number_start))?;
        Ok((value, unit))
    }

    /// Advances past every byte matching `predicate` and returns the skipped
    /// text.
    ///
    /// `predicate` must return `false` for every non-ASCII byte that is not
    /// meant to be consumed, and only ever stops at ASCII bytes, so the
    /// returned slice always lies on `char` boundaries.
    fn skip_while(&mut self, predicate: impl Fn(u8) -> bool) -> &'a str {
        let start = self.pos;
        let len = self.input.as_bytes()[start..]
            .iter()
            .take_while(|&&b| predicate(b))
            .count();
        self.pos += len;
        &self.input[start..self.pos]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(input: &str) -> (ErrorKind, usize) {
        let e = parse_duration(input).expect_err(input);
        (e.kind(), e.offset())
    }

    #[test]
    fn parses_single_components() {
        assert_eq!(parse_duration("90s"), Ok(Duration::from_secs(90)));
        assert_eq!(parse_duration("250ms"), Ok(Duration::from_millis(250)));
        assert_eq!(parse_duration("5m"), Ok(Duration::from_secs(300)));
        assert_eq!(parse_duration("2h"), Ok(Duration::from_secs(7200)));
        assert_eq!(parse_duration("3d"), Ok(Duration::from_secs(3 * 86_400)));
        assert_eq!(parse_duration("0s"), Ok(Duration::ZERO));
        assert_eq!(parse_duration("007s"), Ok(Duration::from_secs(7)));
    }

    #[test]
    fn parses_multiple_components() {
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
            parse_duration("1m   500ms"),
            Ok(Duration::from_millis(60_500))
        );
        assert_eq!(parse_duration("1h 30m5s"), Ok(Duration::from_secs(5405)));
    }

    #[test]
    fn allows_components_to_exceed_their_natural_range() {
        assert_eq!(parse_duration("90m"), Ok(Duration::from_secs(5400)));
        assert_eq!(parse_duration("1m 90s"), Ok(Duration::from_secs(150)));
    }

    #[test]
    fn rejects_empty_input() {
        assert_eq!(err(""), (ErrorKind::Empty, 0));
    }

    #[test]
    fn rejects_missing_numbers() {
        assert_eq!(err(" "), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err("h"), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err("-5s"), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err("+5s"), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err(" 5s"), (ErrorKind::ExpectedNumber, 0));
        assert_eq!(err("5s "), (ErrorKind::ExpectedNumber, 3));
        assert_eq!(err(".5s"), (ErrorKind::ExpectedNumber, 0));
    }

    #[test]
    fn rejects_missing_units() {
        assert_eq!(err("90"), (ErrorKind::MissingUnit, 0));
        assert_eq!(err("1h30"), (ErrorKind::MissingUnit, 2));
        assert_eq!(err("1h 30 5s"), (ErrorKind::MissingUnit, 3));
    }

    #[test]
    fn rejects_unknown_units() {
        assert_eq!(err("5x"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("5sec"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("5H"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("5us"), (ErrorKind::UnknownUnit, 1));
        assert_eq!(err("1h 5µs"), (ErrorKind::UnknownUnit, 4));
        assert_eq!(err("5.s"), (ErrorKind::UnknownUnit, 1));
        // Only ASCII spaces separate components.
        assert_eq!(err("1h\t5m"), (ErrorKind::UnknownUnit, 1));
    }

    #[test]
    fn rejects_fractional_numbers() {
        assert_eq!(err("1.5h"), (ErrorKind::FractionalNumber, 0));
        assert_eq!(err("1h 0.5m"), (ErrorKind::FractionalNumber, 3));
    }

    #[test]
    fn rejects_duplicate_units() {
        assert_eq!(err("1h2h"), (ErrorKind::DuplicateUnit, 2));
        assert_eq!(err("1s 2s"), (ErrorKind::DuplicateUnit, 3));
    }

    #[test]
    fn rejects_out_of_order_units() {
        assert_eq!(err("30m1h"), (ErrorKind::UnitOutOfOrder, 3));
        assert_eq!(err("5ms 1s"), (ErrorKind::UnitOutOfOrder, 4));
        assert_eq!(err("1h 2s 3m"), (ErrorKind::UnitOutOfOrder, 6));
    }

    #[test]
    fn accepts_largest_representable_duration() {
        let max = format!("{}ms", u64::MAX / 1_000_000);
        assert_eq!(
            parse_duration(&max),
            Ok(Duration::from_millis(u64::MAX / 1_000_000))
        );
        assert_eq!(
            parse_duration("213503d 23h 34m 33s 709ms"),
            Ok(Duration::from_nanos(u64::MAX - u64::MAX % 1_000_000))
        );
    }

    #[test]
    fn rejects_overflow() {
        // A number too large for a `u64` on its own.
        assert_eq!(err("99999999999999999999s"), (ErrorKind::Overflow, 0));
        // A component that overflows when converted to nanoseconds.
        assert_eq!(err("213504d"), (ErrorKind::Overflow, 0));
        // Components that are each valid but overflow when summed.
        assert_eq!(err("213503d 24h"), (ErrorKind::Overflow, 8));
        assert_eq!(err("213503d 23h 34m 33s 710ms"), (ErrorKind::Overflow, 20));
    }

    #[test]
    fn error_offsets_are_char_boundaries() {
        for input in ["é", "1hé", "1h é", "5µs", "1h30m é"] {
            let e = parse_duration(input).expect_err(input);
            assert!(input.is_char_boundary(e.offset()), "{input:?}: {e:?}");
        }
    }

    #[test]
    fn error_display_includes_kind_and_offset() {
        let e = parse_duration("1h 30x").unwrap_err();
        assert_eq!(e.to_string(), "unknown unit at byte offset 5");
    }

    #[test]
    fn error_is_std_error() {
        fn assert_error<E: Error + Send + Sync + 'static>() {}
        assert_error::<ParseError>();
    }
}
