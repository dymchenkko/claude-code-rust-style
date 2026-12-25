//! Parse human-written durations such as `1h30m`.
//!
//! Reference solution following the Google Rust style guide.

use std::fmt;
use std::time::Duration;

/// Units from largest to smallest, with their length in nanoseconds.
const UNITS: [(&str, u64); 5] = [
    ("d", 86_400_000_000_000),
    ("h", 3_600_000_000_000),
    ("m", 60_000_000_000),
    ("s", 1_000_000_000),
    ("ms", 1_000_000),
];

/// The kind of problem found while parsing a duration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ParseErrorKind {
    /// The input contains no components.
    Empty,
    /// A component does not start with a digit, or is fractional.
    InvalidNumber,
    /// A number is not followed by a unit.
    MissingUnit,
    /// The unit is not one of `d`, `h`, `m`, `s`, `ms`.
    UnknownUnit,
    /// A unit appears twice.
    DuplicateUnit,
    /// A unit appears after a smaller one.
    OutOfOrder,
    /// The total does not fit in a `u64` number of nanoseconds.
    Overflow,
}

/// Error returned by [`parse_duration`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[must_use]
pub struct ParseDurationError {
    offset: usize,
    kind: ParseErrorKind,
}

impl ParseDurationError {
    /// Byte offset in the input where the problem starts.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// The kind of problem.
    pub fn kind(&self) -> ParseErrorKind {
        self.kind
    }
}

impl fmt::Display for ParseDurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ParseErrorKind::Empty => "empty duration",
            ParseErrorKind::InvalidNumber => "invalid number",
            ParseErrorKind::MissingUnit => "missing unit",
            ParseErrorKind::UnknownUnit => "unknown unit",
            ParseErrorKind::DuplicateUnit => "duplicate unit",
            ParseErrorKind::OutOfOrder => "units out of order",
            ParseErrorKind::Overflow => "duration too large",
        };
        write!(f, "{what} at byte {}", self.offset)
    }
}

impl std::error::Error for ParseDurationError {}

/// Parses a duration such as `1h30m` or `2d 4h`.
///
/// # Errors
///
/// Returns [`ParseDurationError`] with the byte offset and kind of the first problem found.
pub fn parse_duration(input: &str) -> Result<Duration, ParseDurationError> {
    let bytes = input.as_bytes();
    let err = |offset, kind| ParseDurationError { offset, kind };
    let mut i = 0;
    let mut total: u64 = 0;
    let mut last_rank: Option<usize> = None;
    let mut components = 0;

    loop {
        while i < bytes.len() && bytes[i] == b' ' {
            i += 1;
        }
        if i == bytes.len() {
            break;
        }
        let number_start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == number_start {
            return Err(err(number_start, ParseErrorKind::InvalidNumber));
        }
        let number: u64 = input[number_start..i]
            .parse()
            .map_err(|_| err(number_start, ParseErrorKind::Overflow))?;
        let unit_start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            return Err(err(i, ParseErrorKind::InvalidNumber));
        }
        let unit = &input[unit_start..i];
        if unit.is_empty() {
            return Err(err(unit_start, ParseErrorKind::MissingUnit));
        }
        let Some(rank) = UNITS.iter().position(|(name, _)| *name == unit) else {
            return Err(err(unit_start, ParseErrorKind::UnknownUnit));
        };
        match last_rank {
            Some(last) if last == rank => return Err(err(unit_start, ParseErrorKind::DuplicateUnit)),
            Some(last) if last > rank => return Err(err(unit_start, ParseErrorKind::OutOfOrder)),
            _ => {}
        }
        last_rank = Some(rank);
        total = number
            .checked_mul(UNITS[rank].1)
            .and_then(|n| total.checked_add(n))
            .ok_or_else(|| err(number_start, ParseErrorKind::Overflow))?;
        components += 1;
    }

    if components == 0 {
        return Err(err(0, ParseErrorKind::Empty));
    }
    Ok(Duration::from_nanos(total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_offset_and_kind() {
        let e = parse_duration("1h 5x").unwrap_err();
        assert_eq!((e.offset(), e.kind()), (4, ParseErrorKind::UnknownUnit));
    }
}
