//! The duration parser.

use std::time::Duration;

use crate::error::{ErrorKind, ParseError};

const NANOS_PER_MILLI: u64 = 1_000_000;
const NANOS_PER_SECOND: u64 = 1_000 * NANOS_PER_MILLI;
const NANOS_PER_MINUTE: u64 = 60 * NANOS_PER_SECOND;
const NANOS_PER_HOUR: u64 = 60 * NANOS_PER_MINUTE;
const NANOS_PER_DAY: u64 = 24 * NANOS_PER_HOUR;

/// A unit, declared from largest to smallest so that `Ord` reflects the
/// required order of appearance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Days,
    Hours,
    Minutes,
    Seconds,
    Millis,
}

impl Unit {
    fn from_suffix(suffix: &str) -> Option<Self> {
        match suffix {
            "d" => Some(Self::Days),
            "h" => Some(Self::Hours),
            "m" => Some(Self::Minutes),
            "s" => Some(Self::Seconds),
            "ms" => Some(Self::Millis),
            _ => None,
        }
    }

    const fn nanos(self) -> u64 {
        match self {
            Self::Days => NANOS_PER_DAY,
            Self::Hours => NANOS_PER_HOUR,
            Self::Minutes => NANOS_PER_MINUTE,
            Self::Seconds => NANOS_PER_SECOND,
            Self::Millis => NANOS_PER_MILLI,
        }
    }
}

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or `250ms`.
///
/// See the [crate documentation](crate) for the full format.
///
/// # Errors
///
/// Returns a [`ParseError`] if `input` is not a valid duration. The error
/// reports the byte offset where the problem starts and which kind of problem
/// it is: empty input, an unexpected character, a number without a unit, an
/// unknown unit, a fractional number, a repeated unit, units out of order, or
/// a total that does not fit in a `u64` number of nanoseconds.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use durparse::parse_duration;
///
/// assert_eq!(parse_duration("90s")?, Duration::from_secs(90));
/// assert_eq!(parse_duration("1h 30m 15s")?, Duration::from_secs(5415));
///
/// let err = parse_duration("1.5h").unwrap_err();
/// assert!(err.is_fractional_number());
/// assert_eq!(err.offset(), 1);
/// # Ok::<(), durparse::ParseError>(())
/// ```
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    if input.is_empty() {
        return Err(ParseError::new(ErrorKind::Empty, 0));
    }

    let bytes = input.as_bytes();
    let len = bytes.len();
    let mut pos = 0;
    let mut total: u64 = 0;
    let mut previous: Option<Unit> = None;

    loop {
        // Number.
        let start = pos;
        let digits_end = start + count_while(&bytes[start..], u8::is_ascii_digit);
        if digits_end == start {
            let kind =
                if bytes[start] == b'.' && bytes.get(start + 1).is_some_and(u8::is_ascii_digit) {
                    ErrorKind::FractionalNumber
                } else {
                    ErrorKind::UnexpectedCharacter
                };
            return Err(ParseError::new(kind, start));
        }
        if bytes.get(digits_end) == Some(&b'.') {
            return Err(ParseError::new(ErrorKind::FractionalNumber, digits_end));
        }

        // Unit: the run of alphabetic characters after the number. Using
        // Unicode `is_alphabetic` makes inputs such as `5µs` report an unknown
        // unit rather than a missing one.
        let unit_end = input[digits_end..]
            .char_indices()
            .find(|&(_, c)| !c.is_alphabetic())
            .map_or(len, |(i, _)| digits_end + i);
        if unit_end == digits_end {
            return Err(ParseError::new(ErrorKind::MissingUnit, digits_end));
        }
        let unit = Unit::from_suffix(&input[digits_end..unit_end])
            .ok_or_else(|| ParseError::new(ErrorKind::UnknownUnit, digits_end))?;

        if let Some(previous) = previous {
            if unit == previous {
                return Err(ParseError::new(ErrorKind::DuplicateUnit, start));
            }
            if unit < previous {
                return Err(ParseError::new(ErrorKind::UnitOutOfOrder, start));
            }
        }
        previous = Some(unit);

        // The slice holds only ASCII digits, so parsing can only fail on overflow.
        total = input[start..digits_end]
            .parse::<u64>()
            .ok()
            .and_then(|value| value.checked_mul(unit.nanos()))
            .and_then(|nanos| total.checked_add(nanos))
            .ok_or_else(|| ParseError::new(ErrorKind::Overflow, start))?;

        // Separator: either nothing (`1h30m`) or one or more spaces.
        pos = unit_end;
        if pos == len {
            break;
        }
        let spaces_end = pos + count_while(&bytes[pos..], |&b| b == b' ');
        if spaces_end == len || (spaces_end == pos && !bytes[pos].is_ascii_digit()) {
            return Err(ParseError::new(ErrorKind::UnexpectedCharacter, pos));
        }
        pos = spaces_end;
    }

    Ok(Duration::from_nanos(total))
}

fn count_while(bytes: &[u8], predicate: impl Fn(&u8) -> bool) -> usize {
    bytes.iter().take_while(|b| predicate(b)).count()
}
