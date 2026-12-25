//! Parse human-written durations such as `1h30m`.
//!
//! Reference solution following Microsoft's Pragmatic Rust Guidelines.

use std::backtrace::Backtrace;
use std::fmt;
use std::time::Duration;

const UNITS: [(&str, u64); 5] = [
    ("d", 86_400_000_000_000),
    ("h", 3_600_000_000_000),
    ("m", 60_000_000_000),
    ("s", 1_000_000_000),
    ("ms", 1_000_000),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ErrorKind {
    Empty,
    InvalidNumber,
    MissingUnit,
    UnknownUnit,
    DuplicateUnit,
    OutOfOrder,
    Overflow,
}

/// Error returned by [`parse_duration`].
#[derive(Debug)]
pub struct ParseDurationError {
    offset: usize,
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ParseDurationError {
    pub(crate) fn new(offset: usize, kind: ErrorKind) -> Self {
        Self { offset, kind, backtrace: Backtrace::capture() }
    }

    /// Byte offset in the input where the problem starts.
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// The input contained no components.
    pub fn is_empty_input(&self) -> bool {
        self.kind == ErrorKind::Empty
    }

    /// A number was malformed or too large.
    pub fn is_invalid_number(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidNumber | ErrorKind::Overflow)
    }

    /// A unit was missing, unknown, repeated or out of order.
    pub fn is_invalid_unit(&self) -> bool {
        matches!(
            self.kind,
            ErrorKind::MissingUnit | ErrorKind::UnknownUnit | ErrorKind::DuplicateUnit | ErrorKind::OutOfOrder
        )
    }
}

impl fmt::Display for ParseDurationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ErrorKind::Empty => "empty duration",
            ErrorKind::InvalidNumber => "invalid number",
            ErrorKind::MissingUnit => "missing unit",
            ErrorKind::UnknownUnit => "unknown unit",
            ErrorKind::DuplicateUnit => "duplicate unit",
            ErrorKind::OutOfOrder => "units out of order",
            ErrorKind::Overflow => "duration too large",
        };
        writeln!(f, "{what} at byte {}", self.offset)?;
        write!(f, "{}", self.backtrace)
    }
}

impl std::error::Error for ParseDurationError {}

/// Parses a duration such as `1h30m` or `2d 4h`.
///
/// # Errors
///
/// Returns [`ParseDurationError`] describing the first problem found.
pub fn parse_duration(input: impl AsRef<str>) -> Result<Duration, ParseDurationError> {
    let input = input.as_ref();
    let bytes = input.as_bytes();
    let err = ParseDurationError::new;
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
            return Err(err(number_start, ErrorKind::InvalidNumber));
        }
        let number: u64 = input[number_start..i]
            .parse()
            .map_err(|_| err(number_start, ErrorKind::Overflow))?;
        let unit_start = i;
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        if i < bytes.len() && bytes[i] == b'.' {
            return Err(err(i, ErrorKind::InvalidNumber));
        }
        let unit = &input[unit_start..i];
        if unit.is_empty() {
            return Err(err(unit_start, ErrorKind::MissingUnit));
        }
        let Some(rank) = UNITS.iter().position(|(name, _)| *name == unit) else {
            return Err(err(unit_start, ErrorKind::UnknownUnit));
        };
        match last_rank {
            Some(last) if last == rank => return Err(err(unit_start, ErrorKind::DuplicateUnit)),
            Some(last) if last > rank => return Err(err(unit_start, ErrorKind::OutOfOrder)),
            _ => {}
        }
        last_rank = Some(rank);
        total = number
            .checked_mul(UNITS[rank].1)
            .and_then(|n| total.checked_add(n))
            .ok_or_else(|| err(number_start, ErrorKind::Overflow))?;
        components += 1;
    }

    if components == 0 {
        return Err(err(0, ErrorKind::Empty));
    }
    Ok(Duration::from_nanos(total))
}
