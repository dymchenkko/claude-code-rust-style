//! Parse human-written durations such as `90s`, `1h30m`, `2d 4h` and `250ms`.
//!
//! The single entry point is [`parse_duration`], which turns text into a
//! [`std::time::Duration`] or reports a [`ParseError`] saying what is wrong and where.
//!
//! # Format
//!
//! A duration is one or more *components*. Each component is a non-negative integer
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
//! Components are written together (`1h30m`) or separated by one or more ASCII spaces
//! (`1h 30m`). The input may not start or end with a space. Each unit may appear at most
//! once, and units must go from largest to smallest. The total must fit in a `u64` count
//! of nanoseconds (about 584 years).
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use durparse::parse_duration;
//!
//! assert_eq!(parse_duration("1h30m")?, Duration::from_secs(90 * 60));
//! assert_eq!(parse_duration("250ms")?, Duration::from_millis(250));
//!
//! let err = parse_duration("30m1h").unwrap_err();
//! assert!(err.is_unit_out_of_order());
//! assert_eq!(err.offset(), 3);
//! # Ok::<(), durparse::ParseError>(())
//! ```

mod error;

use std::time::Duration;

use error::ErrorKind;
pub use error::ParseError;

/// A duration unit. Variants are declared from largest to smallest, so the derived
/// ordering puts larger units first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Days,
    Hours,
    Minutes,
    Seconds,
    Millis,
}

impl Unit {
    fn from_text(text: &str) -> Option<Self> {
        match text {
            "d" => Some(Self::Days),
            "h" => Some(Self::Hours),
            "m" => Some(Self::Minutes),
            "s" => Some(Self::Seconds),
            "ms" => Some(Self::Millis),
            _ => None,
        }
    }

    fn nanos(self) -> u64 {
        const NANOS_PER_SEC: u64 = 1_000_000_000;
        match self {
            Self::Days => 86_400 * NANOS_PER_SEC,
            Self::Hours => 3_600 * NANOS_PER_SEC,
            Self::Minutes => 60 * NANOS_PER_SEC,
            Self::Seconds => NANOS_PER_SEC,
            Self::Millis => 1_000_000,
        }
    }
}

/// Parses a human-written duration such as `90s`, `1h30m`, `2d 4h` or `250ms`.
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] if `input` is not a valid duration. The error reports the byte
/// offset where the problem starts and which kind of problem it is: empty input, a missing
/// number, a fractional number, a missing or unknown unit, a repeated or out-of-order unit,
/// or a total too large for a `u64` count of nanoseconds.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use durparse::parse_duration;
///
/// assert_eq!(parse_duration("2d 4h")?, Duration::from_secs(52 * 3600));
///
/// let err = parse_duration("1h 90").unwrap_err();
/// assert!(err.is_missing_unit());
/// assert_eq!(err.offset(), 3);
/// # Ok::<(), durparse::ParseError>(())
/// ```
pub fn parse_duration(input: &str) -> Result<Duration, ParseError> {
    if input.is_empty() {
        return Err(ParseError::new(ErrorKind::EmptyInput, 0));
    }

    let mut pos = 0;
    let mut total: u64 = 0;
    let mut previous: Option<Unit> = None;

    loop {
        let start = pos;
        let digits_end = scan(input, start, |c| c.is_ascii_digit());
        if digits_end == start {
            return Err(ParseError::new(ErrorKind::ExpectedNumber, start));
        }
        if input[digits_end..].starts_with('.') {
            return Err(ParseError::new(ErrorKind::FractionalNumber, start));
        }

        // The unit runs until the next digit, space or end of input, so that `5µs` or
        // `1h,2m` are reported as unknown units rather than something more confusing.
        let unit_end = scan(input, digits_end, |c| !c.is_ascii_digit() && c != ' ');
        if unit_end == digits_end {
            return Err(ParseError::new(ErrorKind::MissingUnit, start));
        }
        let unit = Unit::from_text(&input[digits_end..unit_end])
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

        // The text is all ASCII digits, so parsing can only fail by overflowing.
        total = input[start..digits_end]
            .parse::<u64>()
            .ok()
            .and_then(|n| n.checked_mul(unit.nanos()))
            .and_then(|n| total.checked_add(n))
            .ok_or_else(|| ParseError::new(ErrorKind::Overflow, start))?;

        pos = scan(input, unit_end, |c| c == ' ');
        if unit_end == input.len() {
            return Ok(Duration::from_nanos(total));
        }
        if pos == input.len() {
            // Trailing spaces: another component was expected.
            return Err(ParseError::new(ErrorKind::ExpectedNumber, unit_end));
        }
    }
}

/// Returns the byte offset of the first `char` at or after `from` that does not satisfy
/// `predicate`, or the input length if all do.
fn scan(input: &str, from: usize, predicate: impl Fn(char) -> bool) -> usize {
    input[from..]
        .char_indices()
        .find(|&(_, c)| !predicate(c))
        .map_or(input.len(), |(i, _)| from + i)
}
