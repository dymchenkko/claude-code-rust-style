use std::time::Duration;

use crate::error::{ErrorKind, ParseError};

const NANOS_PER_MILLI: u64 = 1_000_000;
const NANOS_PER_SEC: u64 = 1_000 * NANOS_PER_MILLI;
const NANOS_PER_MIN: u64 = 60 * NANOS_PER_SEC;
const NANOS_PER_HOUR: u64 = 60 * NANOS_PER_MIN;
const NANOS_PER_DAY: u64 = 24 * NANOS_PER_HOUR;

/// A duration unit; variants are declared from largest to smallest so that the derived
/// `Ord` matches the required order of appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Days,
    Hours,
    Minutes,
    Seconds,
    Millis,
}

impl Unit {
    fn from_suffix(s: &str) -> Option<Self> {
        match s {
            "d" => Some(Self::Days),
            "h" => Some(Self::Hours),
            "m" => Some(Self::Minutes),
            "s" => Some(Self::Seconds),
            "ms" => Some(Self::Millis),
            _ => None,
        }
    }

    fn nanos(self) -> u64 {
        match self {
            Self::Days => NANOS_PER_DAY,
            Self::Hours => NANOS_PER_HOUR,
            Self::Minutes => NANOS_PER_MIN,
            Self::Seconds => NANOS_PER_SEC,
            Self::Millis => NANOS_PER_MILLI,
        }
    }
}

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or `250ms`.
///
/// See the [crate documentation](crate) for the full format.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
///
/// # fn main() -> Result<(), durparse::ParseError> {
/// let timeout = durparse::parse_duration("1m 30s")?;
/// assert_eq!(timeout, Duration::from_secs(90));
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] carrying the byte offset and kind of the first problem found:
///
/// - the input is empty or only spaces ([`ParseError::is_empty_input`]),
/// - a component does not start with a digit ([`ParseError::is_unexpected_char`]),
/// - a number has no unit ([`ParseError::is_missing_unit`]),
/// - a unit is not one of `d`, `h`, `m`, `s`, `ms` ([`ParseError::is_unknown_unit`]),
/// - a number has a fractional part ([`ParseError::is_fractional`]),
/// - a unit is repeated ([`ParseError::is_duplicate_unit`]),
/// - a unit follows a smaller one ([`ParseError::is_misordered_unit`]),
/// - the total exceeds `u64::MAX` nanoseconds ([`ParseError::is_overflow`]).
pub fn parse_duration(input: impl AsRef<str>) -> Result<Duration, ParseError> {
    let input = input.as_ref();
    let bytes = input.as_bytes();
    let len = bytes.len();

    let mut pos = 0;
    let mut total: u64 = 0;
    let mut prev: Option<Unit> = None;

    loop {
        while pos < len && bytes[pos] == b' ' {
            pos += 1;
        }
        if pos == len {
            break;
        }

        // Number. Overflow is remembered rather than reported immediately so that
        // problems with the unit (which make the component meaningless) take priority.
        let num_start = pos;
        if !bytes[pos].is_ascii_digit() {
            return Err(ParseError::new(ErrorKind::UnexpectedChar, pos));
        }
        let mut value = Some(0_u64);
        while pos < len && bytes[pos].is_ascii_digit() {
            let digit = u64::from(bytes[pos] - b'0');
            value = value
                .and_then(|v| v.checked_mul(10))
                .and_then(|v| v.checked_add(digit));
            pos += 1;
        }
        if pos < len && bytes[pos] == b'.' {
            return Err(ParseError::new(ErrorKind::Fractional, pos));
        }

        // Unit: the maximal run of alphabetic characters, so that `1hr` or `1µs` are
        // reported as unknown units rather than as stray characters.
        let unit_start = pos;
        let unit_end = input[unit_start..]
            .char_indices()
            .find(|&(_, c)| !c.is_alphabetic())
            .map_or(len, |(i, _)| unit_start + i);
        if unit_start == unit_end {
            return Err(ParseError::new(ErrorKind::MissingUnit, unit_start));
        }
        let unit = Unit::from_suffix(&input[unit_start..unit_end])
            .ok_or_else(|| ParseError::new(ErrorKind::UnknownUnit, unit_start))?;

        if let Some(prev) = prev {
            if unit == prev {
                return Err(ParseError::new(ErrorKind::DuplicateUnit, unit_start));
            }
            if unit < prev {
                return Err(ParseError::new(ErrorKind::MisorderedUnit, unit_start));
            }
        }

        total = value
            .and_then(|v| v.checked_mul(unit.nanos()))
            .and_then(|n| total.checked_add(n))
            .ok_or_else(|| ParseError::new(ErrorKind::Overflow, num_start))?;
        prev = Some(unit);
        pos = unit_end;
    }

    if prev.is_none() {
        return Err(ParseError::new(ErrorKind::Empty, 0));
    }
    Ok(Duration::from_nanos(total))
}
