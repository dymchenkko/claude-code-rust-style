//! Parse human-written durations such as `1h30m`.
//!
//! The entry point is [`parse_duration`]:
//!
//! ```
//! use std::time::Duration;
//!
//! assert_eq!(durparse::parse_duration("1h30m"), Ok(Duration::from_secs(5400)));
//! assert_eq!(durparse::parse_duration("2d 4h"), Ok(Duration::from_secs(187_200)));
//! assert_eq!(durparse::parse_duration("250ms"), Ok(Duration::from_millis(250)));
//! ```
//!
//! # Format
//!
//! A duration is one or more components. Each component is a non-negative decimal integer
//! (ASCII digits only) followed directly by a unit:
//!
//! | Unit | Meaning      |
//! |------|--------------|
//! | `d`  | days         |
//! | `h`  | hours        |
//! | `m`  | minutes      |
//! | `s`  | seconds      |
//! | `ms` | milliseconds |
//!
//! Components may be written together (`1h30m`) or separated by one or more ASCII spaces
//! (`1h 30m`). Spaces are not permitted before the first component, after the last component,
//! or between a number and its unit. Each unit may appear at most once, and units must appear
//! from largest to smallest. The total must be representable as a whole number of nanoseconds
//! in a `u64`.
//!
//! # Errors
//!
//! When the input is invalid, [`parse_duration`] returns a [`ParseError`] that reports the
//! [kind](ParseError::kind) of problem and the [byte offset](ParseError::offset) in the input
//! where the problem starts, so the caller can point at it in a text field.

use std::error::Error;
use std::fmt;
use std::time::Duration;

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or `250ms`.
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] describing the first problem found in `input`, including the byte
/// offset at which that problem starts.
///
/// # Examples
///
/// ```
/// use durparse::{parse_duration, ParseErrorKind};
///
/// let err = parse_duration("30m1h").unwrap_err();
/// assert_eq!(err.kind(), ParseErrorKind::UnitOutOfOrder);
/// assert_eq!(err.offset(), 4);
/// ```
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    if input.is_empty() {
        return Err(ParseError::new(ParseErrorKind::Empty, 0));
    }

    let bytes = input.as_bytes();
    let mut pos = 0;
    // The most recently seen unit; every later unit must be strictly smaller.
    let mut previous_unit: Option<Unit> = None;
    let mut total_nanos: u64 = 0;

    loop {
        // Number.
        let number_start = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_digit() {
            pos += 1;
        }
        if pos == number_start {
            return Err(ParseError::new(ParseErrorKind::UnexpectedCharacter, pos));
        }
        let value: u64 = input[number_start..pos]
            .parse()
            .map_err(|_| ParseError::new(ParseErrorKind::Overflow, number_start))?;

        // Unit.
        let unit_start = pos;
        let unit_len = input[unit_start..]
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(input.len() - unit_start);
        pos += unit_len;
        if unit_len == 0 {
            let kind = if bytes.get(unit_start) == Some(&b'.') {
                ParseErrorKind::FractionalNumber
            } else {
                ParseErrorKind::MissingUnit
            };
            return Err(ParseError::new(kind, unit_start));
        }
        let unit = Unit::from_symbol(&input[unit_start..pos])
            .ok_or(ParseError::new(ParseErrorKind::UnknownUnit, unit_start))?;
        if let Some(previous) = previous_unit {
            if unit == previous {
                return Err(ParseError::new(ParseErrorKind::DuplicateUnit, unit_start));
            }
            if unit > previous {
                return Err(ParseError::new(ParseErrorKind::UnitOutOfOrder, unit_start));
            }
        }
        previous_unit = Some(unit);

        total_nanos = value
            .checked_mul(unit.nanos())
            .and_then(|nanos| total_nanos.checked_add(nanos))
            .ok_or(ParseError::new(ParseErrorKind::Overflow, number_start))?;

        // Separator or end of input.
        if pos == bytes.len() {
            break;
        }
        while pos < bytes.len() && bytes[pos] == b' ' {
            pos += 1;
        }
        if pos == bytes.len() {
            // Trailing spaces: point at the first one.
            let trailing_start = input.trim_end_matches(' ').len();
            return Err(ParseError::new(
                ParseErrorKind::UnexpectedCharacter,
                trailing_start,
            ));
        }
    }

    Ok(Duration::from_nanos(total_nanos))
}

/// An error returned by [`parse_duration`] when its input is not a valid duration.
///
/// It reports which kind of problem was found and the byte offset in the input where the
/// problem starts.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParseError {
    kind: ParseErrorKind,
    offset: usize,
}

impl ParseError {
    fn new(kind: ParseErrorKind, offset: usize) -> Self {
        Self { kind, offset }
    }

    /// Returns the kind of problem that was found.
    pub fn kind(&self) -> ParseErrorKind {
        self.kind
    }

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// The offset is always at a `char` boundary and is at most the length of the input. It
    /// equals the length of the input when the problem is that the input ended too early (for
    /// example, a number at the end of the input with no unit).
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

/// The kind of problem reported by a [`ParseError`].
///
/// New kinds may be added in future releases, so `match` expressions on this type need a
/// wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// The input was empty. The offset is 0.
    Empty,
    /// A character appeared where a number was expected, such as a sign, a letter, or a space
    /// before the first or after the last component. The offset is that of the character.
    UnexpectedCharacter,
    /// A number was not followed by a unit. The offset is where the unit was expected.
    MissingUnit,
    /// A number was followed by an unrecognized unit. The offset is the start of the unit.
    UnknownUnit,
    /// A number had a fractional part, such as `1.5h`. The offset is that of the decimal point.
    FractionalNumber,
    /// A unit appeared more than once. The offset is the start of the second occurrence.
    DuplicateUnit,
    /// A unit appeared after a smaller unit. The offset is the start of the out-of-order unit.
    UnitOutOfOrder,
    /// The total does not fit in a `u64` number of nanoseconds. The offset is the start of the
    /// component that made the total too large.
    Overflow,
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Empty => "empty duration",
            Self::UnexpectedCharacter => "expected a number",
            Self::MissingUnit => "missing unit (expected d, h, m, s or ms)",
            Self::UnknownUnit => "unknown unit (expected d, h, m, s or ms)",
            Self::FractionalNumber => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::UnitOutOfOrder => "units must go from largest to smallest",
            Self::Overflow => "duration is too large",
        };
        f.write_str(message)
    }
}

/// A duration unit. Variants are declared from smallest to largest so that the derived
/// ordering compares unit sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Millisecond,
    Second,
    Minute,
    Hour,
    Day,
}

impl Unit {
    fn from_symbol(symbol: &str) -> Option<Self> {
        match symbol {
            "ms" => Some(Self::Millisecond),
            "s" => Some(Self::Second),
            "m" => Some(Self::Minute),
            "h" => Some(Self::Hour),
            "d" => Some(Self::Day),
            _ => None,
        }
    }

    fn nanos(self) -> u64 {
        const MILLI: u64 = 1_000_000;
        const SECOND: u64 = 1_000 * MILLI;
        match self {
            Self::Millisecond => MILLI,
            Self::Second => SECOND,
            Self::Minute => 60 * SECOND,
            Self::Hour => 60 * 60 * SECOND,
            Self::Day => 24 * 60 * 60 * SECOND,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn err(input: &str) -> (ParseErrorKind, usize) {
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
        assert_eq!(parse_duration("2d 4h"), Ok(Duration::from_secs(187_200)));
        assert_eq!(parse_duration("1m   5s"), Ok(Duration::from_secs(65)));
        assert_eq!(
            parse_duration("1d2h3m4s5ms"),
            Ok(Duration::from_millis(
                ((86_400 + 7200 + 180 + 4) * 1000) + 5
            ))
        );
        assert_eq!(parse_duration("1m 1ms"), Ok(Duration::from_millis(60_001)));
    }

    #[test]
    fn rejects_empty_input() {
        assert_eq!(err(""), (ParseErrorKind::Empty, 0));
    }

    #[test]
    fn rejects_missing_number_or_bad_spacing() {
        assert_eq!(err("h"), (ParseErrorKind::UnexpectedCharacter, 0));
        assert_eq!(err("-5s"), (ParseErrorKind::UnexpectedCharacter, 0));
        assert_eq!(err("+5s"), (ParseErrorKind::UnexpectedCharacter, 0));
        assert_eq!(err(" 5s"), (ParseErrorKind::UnexpectedCharacter, 0));
        assert_eq!(err("   "), (ParseErrorKind::UnexpectedCharacter, 0));
        assert_eq!(err("5s  "), (ParseErrorKind::UnexpectedCharacter, 2));
        assert_eq!(err("5s,3ms"), (ParseErrorKind::UnexpectedCharacter, 2));
        assert_eq!(err("5s\t3ms"), (ParseErrorKind::UnexpectedCharacter, 2));
    }

    #[test]
    fn rejects_missing_unit() {
        assert_eq!(err("5"), (ParseErrorKind::MissingUnit, 1));
        assert_eq!(err("1h30"), (ParseErrorKind::MissingUnit, 4));
        assert_eq!(err("5 s"), (ParseErrorKind::MissingUnit, 1));
        assert_eq!(err("5-s"), (ParseErrorKind::MissingUnit, 1));
    }

    #[test]
    fn rejects_unknown_unit() {
        assert_eq!(err("5x"), (ParseErrorKind::UnknownUnit, 1));
        assert_eq!(err("1h5sec"), (ParseErrorKind::UnknownUnit, 3));
        assert_eq!(err("5H"), (ParseErrorKind::UnknownUnit, 1));
        assert_eq!(err("5us"), (ParseErrorKind::UnknownUnit, 1));
        assert_eq!(err("5µs"), (ParseErrorKind::UnknownUnit, 1));
    }

    #[test]
    fn rejects_fractional_number() {
        assert_eq!(err("1.5h"), (ParseErrorKind::FractionalNumber, 1));
        assert_eq!(err("1h 2.5m"), (ParseErrorKind::FractionalNumber, 4));
    }

    #[test]
    fn rejects_duplicate_unit() {
        assert_eq!(err("1h2h"), (ParseErrorKind::DuplicateUnit, 3));
        assert_eq!(err("1ms 2ms"), (ParseErrorKind::DuplicateUnit, 5));
    }

    #[test]
    fn rejects_out_of_order_units() {
        assert_eq!(err("30m1h"), (ParseErrorKind::UnitOutOfOrder, 4));
        assert_eq!(err("1ms 1s"), (ParseErrorKind::UnitOutOfOrder, 5));
        assert_eq!(err("1s1m"), (ParseErrorKind::UnitOutOfOrder, 3));
    }

    #[test]
    fn accepts_maximum_and_rejects_overflow() {
        let max = u64::MAX;
        assert_eq!(
            parse_duration("18446744073ms"),
            Ok(Duration::from_millis(18_446_744_073))
        );
        // u64::MAX nanoseconds is 213503d 23h 34m 33s 709.551615ms.
        assert_eq!(
            parse_duration("213503d 23h 34m 33s 709ms"),
            Ok(Duration::from_nanos(max - max % 1_000_000))
        );
        assert_eq!(
            err("213503d 23h 34m 33s 710ms"),
            (ParseErrorKind::Overflow, 20)
        );
        assert_eq!(err("213504d"), (ParseErrorKind::Overflow, 0));
        assert_eq!(
            err("1h 99999999999999999999999s"),
            (ParseErrorKind::Overflow, 3)
        );
    }

    #[test]
    fn offsets_are_byte_offsets() {
        // "é" is two bytes in UTF-8.
        assert_eq!(err("5é"), (ParseErrorKind::UnknownUnit, 1));
        assert_eq!(err("1h é"), (ParseErrorKind::UnexpectedCharacter, 3));
        assert_eq!(err("1hé"), (ParseErrorKind::UnknownUnit, 1));
    }

    #[test]
    fn reports_first_problem() {
        assert_eq!(err("1x 30m1h"), (ParseErrorKind::UnknownUnit, 1));
    }

    #[test]
    fn displays_error() {
        let e = parse_duration("30m1h").unwrap_err();
        assert_eq!(
            e.to_string(),
            "units must go from largest to smallest at byte offset 4"
        );
        let boxed: Box<dyn Error> = Box::new(e);
        assert!(boxed.source().is_none());
    }
}
