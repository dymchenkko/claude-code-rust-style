//! Parse human-written durations such as `90s`, `1h30m`, `2d 4h` and `250ms`.
//!
//! The single entry point is [`parse_duration`], which turns text into a
//! [`std::time::Duration`] or reports a [`ParseError`] that says *where* in the
//! input the problem starts and *what kind* of problem it is.
//!
//! # Format
//!
//! A duration is one or more *components*. Each component is a non-negative
//! decimal integer immediately followed by a unit:
//!
//! | Unit | Meaning      |
//! |------|--------------|
//! | `d`  | days (24 h)  |
//! | `h`  | hours        |
//! | `m`  | minutes      |
//! | `s`  | seconds      |
//! | `ms` | milliseconds |
//!
//! - Components may be written together (`1h30m`) or separated by one or more
//!   ASCII spaces (`1h 30m`). Leading and trailing spaces are ignored. No other
//!   whitespace or separator characters are accepted.
//! - There must be no space between a number and its unit (`5 s` is invalid).
//! - Each unit may appear at most once, and units must appear from largest to
//!   smallest (`1h30m` is valid, `30m1h` is not).
//! - Units are case-sensitive; `1H` is an unknown unit.
//! - The total, measured in nanoseconds, must fit in a `u64` (a little over
//!   584 years).
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use durparse::parse_duration;
//!
//! # fn main() -> Result<(), durparse::ParseError> {
//! assert_eq!(parse_duration("1h30m")?, Duration::from_secs(90 * 60));
//! assert_eq!(parse_duration("2d 4h")?, Duration::from_secs((2 * 24 + 4) * 3600));
//! assert_eq!(parse_duration("250ms")?, Duration::from_millis(250));
//! # Ok(())
//! # }
//! ```
//!
//! Reporting a problem back to the user:
//!
//! ```
//! use durparse::parse_duration;
//!
//! let err = parse_duration("1h 30x").unwrap_err();
//! assert!(err.is_unknown_unit());
//! assert_eq!(err.offset(), 5); // byte offset of `x`
//! assert_eq!(err.to_string(), "unknown unit at byte 5");
//! ```

use std::fmt;
use std::time::Duration;

/// Parses a human-written duration such as `1h30m` into a [`Duration`].
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use durparse::parse_duration;
///
/// # fn main() -> Result<(), durparse::ParseError> {
/// assert_eq!(parse_duration("90s")?, Duration::from_secs(90));
/// assert_eq!(parse_duration("1m 1s 1ms")?, Duration::from_millis(61_001));
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] when the input is not a valid duration. The error's
/// [`offset`](ParseError::offset) is the byte position where the problem
/// starts, and one of its `is_*` methods identifies the kind of problem:
///
/// - [`is_empty_input`](ParseError::is_empty_input): the input is empty or
///   contains only spaces.
/// - [`is_unexpected_char`](ParseError::is_unexpected_char): a character
///   appears where a number was expected, e.g. `-5s` or `1h,30m`.
/// - [`is_missing_unit`](ParseError::is_missing_unit): a number is not
///   directly followed by a unit, e.g. `30` or `5 s`.
/// - [`is_unknown_unit`](ParseError::is_unknown_unit): the unit is not one of
///   `d`, `h`, `m`, `s`, `ms`.
/// - [`is_fractional`](ParseError::is_fractional): the number has a fractional
///   part, e.g. `1.5h`.
/// - [`is_duplicate_unit`](ParseError::is_duplicate_unit): a unit appears more
///   than once, e.g. `1h 2h`.
/// - [`is_out_of_order`](ParseError::is_out_of_order): a unit is larger than
///   one before it, e.g. `30m1h`.
/// - [`is_overflow`](ParseError::is_overflow): the total does not fit in a
///   `u64` number of nanoseconds.
pub fn parse_duration(input: impl AsRef<str>) -> Result<Duration, ParseError> {
    parse(input.as_ref())
}

fn parse(input: &str) -> Result<Duration, ParseError> {
    let bytes = input.as_bytes();
    let mut pos = skip_spaces(bytes, 0);
    if pos == bytes.len() {
        return Err(ParseError::new(Kind::EmptyInput, 0));
    }

    let mut total: u64 = 0;
    let mut seen = UnitSet::default();
    let mut smallest: Option<Unit> = None;

    while pos < bytes.len() {
        let start = pos;

        let digits_end = start
            + bytes[start..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        if digits_end == start {
            return Err(ParseError::new(Kind::UnexpectedChar, start));
        }
        if bytes.get(digits_end) == Some(&b'.') {
            return Err(ParseError::new(Kind::Fractional, start));
        }
        let value = parse_digits(&bytes[start..digits_end])
            .ok_or(ParseError::new(Kind::Overflow, start))?;

        let suffix_len: usize = input[digits_end..]
            .chars()
            .take_while(|c| c.is_alphabetic())
            .map(char::len_utf8)
            .sum();
        if suffix_len == 0 {
            return Err(ParseError::new(Kind::MissingUnit, digits_end));
        }
        let unit_end = digits_end + suffix_len;
        let unit = Unit::from_suffix(&input[digits_end..unit_end])
            .ok_or(ParseError::new(Kind::UnknownUnit, digits_end))?;

        if seen.contains(unit) {
            return Err(ParseError::new(Kind::DuplicateUnit, start));
        }
        if smallest.is_some_and(|prev| unit < prev) {
            return Err(ParseError::new(Kind::OutOfOrder, start));
        }
        seen.insert(unit);
        smallest = Some(unit);

        total = value
            .checked_mul(unit.nanos())
            .and_then(|nanos| total.checked_add(nanos))
            .ok_or(ParseError::new(Kind::Overflow, start))?;

        pos = skip_spaces(bytes, unit_end);
    }

    Ok(Duration::from_nanos(total))
}

/// Returns the index of the first non-space byte at or after `pos`.
fn skip_spaces(bytes: &[u8], pos: usize) -> usize {
    pos + bytes[pos..].iter().take_while(|&&b| b == b' ').count()
}

/// Parses a non-empty run of ASCII digits, returning `None` on `u64` overflow.
fn parse_digits(digits: &[u8]) -> Option<u64> {
    digits.iter().try_fold(0_u64, |acc, &d| {
        acc.checked_mul(10)?.checked_add(u64::from(d - b'0'))
    })
}

/// A duration unit. Variants are declared from largest to smallest, so the
/// derived `Ord` ranks larger units first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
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
        const MS: u64 = 1_000_000;
        const S: u64 = 1_000 * MS;
        match self {
            Self::Days => 24 * 60 * 60 * S,
            Self::Hours => 60 * 60 * S,
            Self::Minutes => 60 * S,
            Self::Seconds => S,
            Self::Millis => MS,
        }
    }
}

/// A small bit set of [`Unit`]s.
#[derive(Clone, Copy, Debug, Default)]
struct UnitSet(u8);

impl UnitSet {
    fn contains(self, unit: Unit) -> bool {
        self.0 & (1 << unit as u8) != 0
    }

    fn insert(&mut self, unit: Unit) {
        self.0 |= 1 << unit as u8;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Kind {
    EmptyInput,
    UnexpectedChar,
    MissingUnit,
    UnknownUnit,
    Fractional,
    DuplicateUnit,
    OutOfOrder,
    Overflow,
}

impl Kind {
    const fn description(self) -> &'static str {
        match self {
            Self::EmptyInput => "empty duration",
            Self::UnexpectedChar => "unexpected character, expected a number",
            Self::MissingUnit => "missing unit",
            Self::UnknownUnit => "unknown unit",
            Self::Fractional => "fractional numbers are not supported",
            Self::DuplicateUnit => "unit appears more than once",
            Self::OutOfOrder => "units must go from largest to smallest",
            Self::Overflow => "duration is too large",
        }
    }
}

/// The error returned by [`parse_duration`] when the input is not a valid duration.
///
/// It carries the byte [`offset`](Self::offset) where the problem starts and
/// exposes the kind of problem through `is_*` methods. Exactly one `is_*`
/// method returns `true` for any given error. More kinds may be added in
/// future releases, so callers should keep a fallback branch.
///
/// The [`Display`](fmt::Display) output is a short English sentence suitable
/// for showing to end users, e.g. `missing unit at byte 2`.
///
/// # Examples
///
/// ```
/// use durparse::parse_duration;
///
/// let input = "1h30";
/// let err = parse_duration(input).unwrap_err();
/// assert!(err.is_missing_unit());
/// // The unit should have started right after `30`.
/// assert_eq!(err.offset(), input.len());
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ParseError {
    kind: Kind,
    offset: usize,
}

impl ParseError {
    const fn new(kind: Kind, offset: usize) -> Self {
        Self { kind, offset }
    }

    /// Returns the byte offset in the input where the problem starts.
    ///
    /// The offset always lies on a `char` boundary and is at most the input's
    /// length; it equals the length when the input ended too early.
    #[must_use]
    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Returns `true` if the input was empty or contained only spaces.
    #[must_use]
    pub fn is_empty_input(&self) -> bool {
        self.kind == Kind::EmptyInput
    }

    /// Returns `true` if a character appeared where a number was expected.
    ///
    /// The offset points at the offending character, e.g. the `-` in `-5s`.
    #[must_use]
    pub fn is_unexpected_char(&self) -> bool {
        self.kind == Kind::UnexpectedChar
    }

    /// Returns `true` if a number was not directly followed by a unit.
    ///
    /// The offset points just past the number, where the unit was expected.
    #[must_use]
    pub fn is_missing_unit(&self) -> bool {
        self.kind == Kind::MissingUnit
    }

    /// Returns `true` if a unit was not one of `d`, `h`, `m`, `s` or `ms`.
    ///
    /// The offset points at the first character of the unit.
    #[must_use]
    pub fn is_unknown_unit(&self) -> bool {
        self.kind == Kind::UnknownUnit
    }

    /// Returns `true` if a number had a fractional part, such as `1.5h`.
    ///
    /// The offset points at the start of the number.
    #[must_use]
    pub fn is_fractional(&self) -> bool {
        self.kind == Kind::Fractional
    }

    /// Returns `true` if a unit appeared more than once, such as `1h 2h`.
    ///
    /// The offset points at the start of the repeated component.
    #[must_use]
    pub fn is_duplicate_unit(&self) -> bool {
        self.kind == Kind::DuplicateUnit
    }

    /// Returns `true` if a unit was larger than one before it, such as `30m1h`.
    ///
    /// The offset points at the start of the misplaced component.
    #[must_use]
    pub fn is_out_of_order(&self) -> bool {
        self.kind == Kind::OutOfOrder
    }

    /// Returns `true` if the total does not fit in a `u64` number of nanoseconds.
    ///
    /// The offset points at the start of the component that pushed the total
    /// (or a single number) past the limit.
    #[must_use]
    pub fn is_overflow(&self) -> bool {
        self.kind == Kind::Overflow
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at byte {}", self.kind.description(), self.offset)
    }
}

impl std::error::Error for ParseError {}
