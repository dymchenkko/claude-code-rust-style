//! Parse human-written durations such as `90s`, `1h30m`, `2d 4h` and `250ms`.
//!
//! The crate exposes a single entry point, [`parse_duration`], which turns text
//! into a [`std::time::Duration`], and a [`ParseError`] that tells the caller
//! where in the input a problem starts and what kind of problem it is.
//!
//! # Format
//!
//! A duration consists of one or more *components*. Each component is a
//! non-negative decimal integer (ASCII digits, leading zeros allowed) followed
//! directly by one of these units:
//!
//! | Unit | Meaning      |
//! |------|--------------|
//! | `d`  | days (24 h)  |
//! | `h`  | hours        |
//! | `m`  | minutes      |
//! | `s`  | seconds      |
//! | `ms` | milliseconds |
//!
//! Rules:
//!
//! - Components may be written together (`1h30m`) or separated by one or more
//!   ASCII spaces (`1h 30m`). Leading and trailing spaces are ignored. Other
//!   whitespace, such as tabs or newlines, is rejected.
//! - Units are case-sensitive.
//! - Each unit may appear at most once, and units must appear from largest to
//!   smallest: `1h30m` is valid, `30m1h` is not.
//! - The total must fit into a `u64` number of nanoseconds (roughly 584
//!   years). This bound is stricter than what [`Duration`] itself can hold, so
//!   every successfully parsed value can be converted to nanoseconds losslessly.
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//!
//! # fn main() -> Result<(), durparse::ParseError> {
//! assert_eq!(durparse::parse_duration("1h30m")?, Duration::from_secs(90 * 60));
//! assert_eq!(durparse::parse_duration("2d 4h")?, Duration::from_secs(52 * 3600));
//! assert_eq!(durparse::parse_duration("250ms")?, Duration::from_millis(250));
//! # Ok(())
//! # }
//! ```
//!
//! Reporting a problem back to a user:
//!
//! ```
//! let err = durparse::parse_duration("1h 30x").unwrap_err();
//! assert!(err.is_unknown_unit());
//! assert_eq!(err.offset(), 5); // byte offset of `x`
//! ```

mod error;

use std::time::Duration;

use error::Kind;
#[doc(inline)]
pub use error::ParseError;

/// Duration units, declared from largest to smallest.
///
/// The derived `Ord` follows declaration order and is used to enforce the
/// "largest to smallest" rule.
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

    /// Bit identifying this unit in a set of already seen units.
    const fn bit(self) -> u8 {
        1 << self as u8
    }

    const fn nanos(self) -> u64 {
        const MILLI: u64 = 1_000_000;
        const SECOND: u64 = 1_000 * MILLI;
        match self {
            Self::Days => 24 * 60 * 60 * SECOND,
            Self::Hours => 60 * 60 * SECOND,
            Self::Minutes => 60 * SECOND,
            Self::Seconds => SECOND,
            Self::Millis => MILLI,
        }
    }
}

/// Parses a human-written duration such as `1h30m` or `2d 4h`.
///
/// See the [crate-level documentation](crate#format) for the accepted format.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
///
/// # fn main() -> Result<(), durparse::ParseError> {
/// assert_eq!(durparse::parse_duration("90s")?, Duration::from_secs(90));
/// assert_eq!(durparse::parse_duration("1m 500ms")?, Duration::from_millis(60_500));
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] carrying the byte offset where the first problem
/// starts. The kind of problem can be queried on the error:
///
/// - [`is_empty_input`](ParseError::is_empty_input): the input is empty or
///   only spaces (offset `0`).
/// - [`is_unexpected_char`](ParseError::is_unexpected_char): a character
///   appears where a number or a space was expected, e.g. `-5m` or `1h,2m`.
/// - [`is_missing_unit`](ParseError::is_missing_unit): a number is not
///   directly followed by a unit, e.g. `90` or `1h 30` (offset just after the
///   number).
/// - [`is_unknown_unit`](ParseError::is_unknown_unit): the unit is not one of
///   `d`, `h`, `m`, `s`, `ms`, e.g. `5x` (offset of the unit).
/// - [`is_fractional`](ParseError::is_fractional): the number has a fractional
///   part, e.g. `1.5h` (offset of the number).
/// - [`is_duplicate_unit`](ParseError::is_duplicate_unit): a unit occurs more
///   than once, e.g. `1h 2h` (offset of the repeated component).
/// - [`is_out_of_order`](ParseError::is_out_of_order): a unit is larger than
///   the one before it, e.g. `30m 1h` (offset of the offending component).
/// - [`is_overflow`](ParseError::is_overflow): the total exceeds `u64::MAX`
///   nanoseconds (offset of the component that made it overflow).
pub fn parse_duration(input: impl AsRef<str>) -> Result<Duration, ParseError> {
    parse(input.as_ref()).map(Duration::from_nanos)
}

fn parse(input: &str) -> Result<u64, ParseError> {
    let bytes = input.as_bytes();
    let mut pos = 0;
    let mut total: u64 = 0;
    let mut previous: Option<Unit> = None;
    let mut seen: u8 = 0;

    loop {
        while bytes.get(pos) == Some(&b' ') {
            pos += 1;
        }
        let Some(&first) = bytes.get(pos) else { break };
        let start = pos;

        if !first.is_ascii_digit() {
            let kind = if first == b'.' && bytes.get(pos + 1).is_some_and(u8::is_ascii_digit) {
                Kind::Fractional
            } else {
                Kind::UnexpectedChar
            };
            return Err(ParseError::new(kind, start));
        }

        // `None` once the number itself no longer fits into a `u64`.
        let mut value = Some(0_u64);
        while let Some(digit) = bytes.get(pos).filter(|b| b.is_ascii_digit()) {
            value = value
                .and_then(|v| v.checked_mul(10))
                .and_then(|v| v.checked_add(u64::from(digit - b'0')));
            pos += 1;
        }
        if bytes.get(pos) == Some(&b'.') {
            return Err(ParseError::new(Kind::Fractional, start));
        }

        let unit_start = pos;
        let unit_len = input[pos..]
            .find(|c: char| !c.is_alphabetic())
            .unwrap_or(input.len() - pos);
        if unit_len == 0 {
            return Err(ParseError::new(Kind::MissingUnit, unit_start));
        }
        pos += unit_len;
        let unit = Unit::from_suffix(&input[unit_start..pos])
            .ok_or_else(|| ParseError::new(Kind::UnknownUnit, unit_start))?;

        // A repeated unit is reported as such even when it is also out of
        // order (`1h 30m 1h`), as that is the more helpful message.
        if seen & unit.bit() != 0 {
            return Err(ParseError::new(Kind::DuplicateUnit, start));
        }
        if previous.is_some_and(|prev| unit < prev) {
            return Err(ParseError::new(Kind::OutOfOrder, start));
        }
        seen |= unit.bit();
        previous = Some(unit);

        total = value
            .and_then(|v| v.checked_mul(unit.nanos()))
            .and_then(|n| total.checked_add(n))
            .ok_or_else(|| ParseError::new(Kind::Overflow, start))?;
    }

    if previous.is_none() {
        return Err(ParseError::new(Kind::EmptyInput, 0));
    }
    Ok(total)
}
