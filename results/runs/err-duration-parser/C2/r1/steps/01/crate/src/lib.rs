//! Parse human-written durations such as `1h30m`.
//!
//! The entry point is [`parse_duration`], which turns text like `90s`,
//! `1h30m`, `2d 4h` or `250ms` into a [`Duration`]. When the text is not a
//! valid duration it returns a [`ParseDurationError`] that tells you which byte
//! of the input the problem starts at and what kind of problem it is, so it
//! can be highlighted in a text field.
//!
//! # Format
//!
//! - A duration is one or more *components*. Each component is a non-negative
//!   decimal integer followed directly by a unit: `d` (days), `h` (hours),
//!   `m` (minutes), `s` (seconds) or `ms` (milliseconds). Units are
//!   case-sensitive.
//! - Components may be written together (`1h30m`) or separated by one or more
//!   ASCII spaces (`1h 30m`). Leading and trailing spaces, and other
//!   whitespace, are not accepted.
//! - Each unit may appear at most once, and units must appear from largest to
//!   smallest.
//! - The total must fit in a `u64` number of nanoseconds (about 584 years).
//!
//! # Examples
//!
//! ```
//! use std::time::Duration;
//! use durparse::parse_duration;
//!
//! assert_eq!(parse_duration("1h30m")?, Duration::from_secs(90 * 60));
//! assert_eq!(parse_duration("2d 4h")?, Duration::from_secs(52 * 60 * 60));
//! assert_eq!(parse_duration("250ms")?, Duration::from_millis(250));
//!
//! let err = parse_duration("30m1h").unwrap_err();
//! assert!(err.is_unit_out_of_order());
//! assert_eq!(err.offset(), 3);
//! # Ok::<(), durparse::ParseDurationError>(())
//! ```

use std::time::Duration;

mod error;

use error::ErrorKind;
pub use error::ParseDurationError;

/// Units in the order they must appear, with their length in nanoseconds.
const UNITS: [(&str, u64); 5] = [
    ("d", 86_400 * NANOS_PER_SEC),
    ("h", 3_600 * NANOS_PER_SEC),
    ("m", 60 * NANOS_PER_SEC),
    ("s", NANOS_PER_SEC),
    ("ms", 1_000_000),
];

const NANOS_PER_SEC: u64 = 1_000_000_000;

/// Parses a human-written duration such as `1h30m` into a [`Duration`].
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseDurationError`] if `input` is not a valid duration. The
/// error's [`offset`](ParseDurationError::offset) is the byte offset in
/// `input` where the problem starts, and its `is_*` methods tell which kind of
/// problem it is:
///
/// - [`is_empty`](ParseDurationError::is_empty): `input` is empty.
/// - [`is_unexpected_character`](ParseDurationError::is_unexpected_character):
///   something other than a digit appears where a component should start,
///   such as `-5s`, `1h,30m` or a leading or trailing space.
/// - [`is_missing_unit`](ParseDurationError::is_missing_unit): a number has no
///   unit, such as `90`.
/// - [`is_unknown_unit`](ParseDurationError::is_unknown_unit): a unit is not
///   one of `d`, `h`, `m`, `s` or `ms`, such as `5w`.
/// - [`is_fractional_number`](ParseDurationError::is_fractional_number): a
///   number has a fractional part, such as `1.5h`.
/// - [`is_duplicate_unit`](ParseDurationError::is_duplicate_unit): a unit is
///   repeated, such as `1h2h`.
/// - [`is_unit_out_of_order`](ParseDurationError::is_unit_out_of_order): a unit
///   follows a smaller one, such as `30m1h`.
/// - [`is_overflow`](ParseDurationError::is_overflow): the total does not fit
///   in a `u64` number of nanoseconds.
///
/// When several problems are present, the one that starts earliest in the
/// input is reported.
///
/// # Examples
///
/// ```
/// use std::time::Duration;
/// use durparse::parse_duration;
///
/// assert_eq!(parse_duration("90s")?, Duration::from_secs(90));
///
/// let err = parse_duration("1.5h").unwrap_err();
/// assert!(err.is_fractional_number());
/// assert_eq!(err.offset(), 1);
/// # Ok::<(), durparse::ParseDurationError>(())
/// ```
pub fn parse_duration(input: &str) -> Result<Duration, ParseDurationError> {
    if input.is_empty() {
        return Err(ParseDurationError::new(ErrorKind::Empty, 0));
    }

    let bytes = input.as_bytes();
    let mut pos = 0;
    let mut total: u64 = 0;
    let mut previous_rank: Option<usize> = None;

    loop {
        let start = pos;

        // Number.
        let digits_end = pos
            + bytes[pos..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        if digits_end == pos {
            return Err(ParseDurationError::new(ErrorKind::UnexpectedCharacter, pos));
        }
        let value: u64 = input[pos..digits_end]
            .parse()
            // All digits, so the only possible failure is a value above `u64::MAX`.
            .map_err(|_too_large| ParseDurationError::new(ErrorKind::Overflow, start))?;
        pos = digits_end;

        if bytes.get(pos) == Some(&b'.') {
            return Err(ParseDurationError::new(ErrorKind::FractionalNumber, pos));
        }

        // Unit: the longest run of alphabetic characters, so that e.g. `5min`
        // is reported as one unknown unit rather than `m` followed by junk.
        let unit_len: usize = input[pos..]
            .chars()
            .take_while(|c| c.is_alphabetic())
            .map(char::len_utf8)
            .sum();
        if unit_len == 0 {
            return Err(ParseDurationError::new(ErrorKind::MissingUnit, pos));
        }
        let unit = &input[pos..pos + unit_len];
        let Some(rank) = UNITS.iter().position(|&(name, _)| name == unit) else {
            return Err(ParseDurationError::new(ErrorKind::UnknownUnit, pos));
        };
        pos += unit_len;

        match previous_rank {
            Some(prev) if rank == prev => {
                return Err(ParseDurationError::new(ErrorKind::DuplicateUnit, start));
            }
            Some(prev) if rank < prev => {
                return Err(ParseDurationError::new(ErrorKind::UnitOutOfOrder, start));
            }
            _ => previous_rank = Some(rank),
        }

        total = value
            .checked_mul(UNITS[rank].1)
            .and_then(|nanos| total.checked_add(nanos))
            .ok_or_else(|| ParseDurationError::new(ErrorKind::Overflow, start))?;

        // Separator.
        let separator_start = pos;
        pos += bytes[pos..].iter().take_while(|&&b| b == b' ').count();
        if pos == bytes.len() {
            if pos != separator_start {
                return Err(ParseDurationError::new(
                    ErrorKind::UnexpectedCharacter,
                    separator_start,
                ));
            }
            return Ok(Duration::from_nanos(total));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(input: &str) -> Duration {
        parse_duration(input).unwrap_or_else(|e| panic!("{input:?} should parse: {e}"))
    }

    fn err(input: &str) -> ParseDurationError {
        match parse_duration(input) {
            Ok(d) => panic!("{input:?} should fail, got {d:?}"),
            Err(e) => e,
        }
    }

    fn assert_err(input: &str, offset: usize, check: fn(&ParseDurationError) -> bool) {
        let e = err(input);
        assert!(check(&e), "{input:?}: wrong kind: {e:?}");
        assert_eq!(e.offset(), offset, "{input:?}: wrong offset: {e:?}");
    }

    #[test]
    fn single_components() {
        assert_eq!(ok("90s"), Duration::from_secs(90));
        assert_eq!(ok("250ms"), Duration::from_millis(250));
        assert_eq!(ok("5m"), Duration::from_secs(300));
        assert_eq!(ok("2h"), Duration::from_secs(7_200));
        assert_eq!(ok("3d"), Duration::from_secs(3 * 86_400));
        assert_eq!(ok("0s"), Duration::ZERO);
        assert_eq!(ok("007s"), Duration::from_secs(7));
    }

    #[test]
    fn multiple_components() {
        assert_eq!(ok("1h30m"), Duration::from_secs(5_400));
        assert_eq!(ok("2d 4h"), Duration::from_secs(2 * 86_400 + 4 * 3_600));
        assert_eq!(ok("1h  30m"), Duration::from_secs(5_400));
        assert_eq!(ok("1h 30m5s"), Duration::from_secs(5_405));
        assert_eq!(
            ok("1d2h3m4s5ms"),
            Duration::from_millis((((86_400 + 2 * 3_600) + 3 * 60) + 4) * 1_000 + 5)
        );
        assert_eq!(ok("1m1ms"), Duration::from_millis(60_001));
        assert_eq!(ok("1s 999ms"), Duration::from_millis(1_999));
    }

    #[test]
    fn large_component_values_are_allowed() {
        assert_eq!(ok("90m"), Duration::from_secs(5_400));
        assert_eq!(ok("1500ms"), Duration::from_millis(1_500));
    }

    #[test]
    fn empty() {
        assert_err("", 0, ParseDurationError::is_empty);
    }

    #[test]
    fn unexpected_character() {
        assert_err(" ", 0, ParseDurationError::is_unexpected_character);
        assert_err(" 1h", 0, ParseDurationError::is_unexpected_character);
        assert_err("1h ", 2, ParseDurationError::is_unexpected_character);
        assert_err("1h30m  ", 5, ParseDurationError::is_unexpected_character);
        assert_err("-5s", 0, ParseDurationError::is_unexpected_character);
        assert_err("+5s", 0, ParseDurationError::is_unexpected_character);
        assert_err("1h,30m", 2, ParseDurationError::is_unexpected_character);
        assert_err("1h\t30m", 2, ParseDurationError::is_unexpected_character);
        assert_err("h", 0, ParseDurationError::is_unexpected_character);
        assert_err("1h ms", 3, ParseDurationError::is_unexpected_character);
    }

    #[test]
    fn missing_unit() {
        assert_err("90", 2, ParseDurationError::is_missing_unit);
        assert_err("1h30", 4, ParseDurationError::is_missing_unit);
        assert_err("1h30 m", 4, ParseDurationError::is_missing_unit);
        assert_err("5-s", 1, ParseDurationError::is_missing_unit);
    }

    #[test]
    fn unknown_unit() {
        assert_err("5w", 1, ParseDurationError::is_unknown_unit);
        assert_err("5min", 1, ParseDurationError::is_unknown_unit);
        assert_err("5H", 1, ParseDurationError::is_unknown_unit);
        assert_err("1h 30x", 5, ParseDurationError::is_unknown_unit);
        assert_err("1hm", 1, ParseDurationError::is_unknown_unit);
        // Offsets are in bytes, not characters.
        assert_err("1h5µs", 3, ParseDurationError::is_unknown_unit);
        assert_err("é1s", 0, ParseDurationError::is_unexpected_character);
        assert_err("1sé", 1, ParseDurationError::is_unknown_unit);
    }

    #[test]
    fn fractional_number() {
        assert_err("1.5h", 1, ParseDurationError::is_fractional_number);
        assert_err("1h 0.5m", 4, ParseDurationError::is_fractional_number);
        assert_err("1.h", 1, ParseDurationError::is_fractional_number);
    }

    #[test]
    fn duplicate_unit() {
        assert_err("1h2h", 2, ParseDurationError::is_duplicate_unit);
        assert_err("1h 30m 2m", 7, ParseDurationError::is_duplicate_unit);
        assert_err("1ms2ms", 3, ParseDurationError::is_duplicate_unit);
    }

    #[test]
    fn unit_out_of_order() {
        assert_err("30m1h", 3, ParseDurationError::is_unit_out_of_order);
        assert_err("1ms 1s", 4, ParseDurationError::is_unit_out_of_order);
        assert_err("1h 1d", 3, ParseDurationError::is_unit_out_of_order);
        assert_err("1s1m", 2, ParseDurationError::is_unit_out_of_order);
    }

    #[test]
    fn overflow() {
        // u64::MAX nanoseconds is 18_446_744_073_709_551_615.
        assert_eq!(
            ok("18446744073709ms"),
            Duration::from_millis(18_446_744_073_709)
        );
        assert_err("18446744073710ms", 0, ParseDurationError::is_overflow);
        assert_err("213504d", 0, ParseDurationError::is_overflow);
        assert_eq!(ok("213503d"), Duration::from_secs(213_503 * 86_400));
        assert_err("213503d 24h", 8, ParseDurationError::is_overflow);
        assert_err("99999999999999999999s", 0, ParseDurationError::is_overflow);
        assert_err(
            "1h 99999999999999999999ms",
            3,
            ParseDurationError::is_overflow,
        );
    }

    #[test]
    fn largest_representable_total() {
        // 213503d 23h 34m 33s 709ms = 18_446_744_073_709 ms, the largest
        // whole-millisecond total that fits.
        assert_eq!(
            ok("213503d 23h 34m 33s 709ms"),
            Duration::from_millis(18_446_744_073_709)
        );
        assert_err(
            "213503d 23h 34m 33s 710ms",
            20,
            ParseDurationError::is_overflow,
        );
    }

    #[test]
    fn earliest_problem_is_reported() {
        assert_err("1x 2y", 1, ParseDurationError::is_unknown_unit);
        assert_err("30m1h2x", 3, ParseDurationError::is_unit_out_of_order);
    }

    #[test]
    fn exactly_one_kind_is_reported() {
        for input in ["", " ", "90", "5w", "1.5h", "1h2h", "30m1h", "300000d"] {
            let e = err(input);
            let kinds = [
                e.is_empty(),
                e.is_unexpected_character(),
                e.is_missing_unit(),
                e.is_unknown_unit(),
                e.is_fractional_number(),
                e.is_duplicate_unit(),
                e.is_unit_out_of_order(),
                e.is_overflow(),
            ];
            assert_eq!(kinds.iter().filter(|&&k| k).count(), 1, "{input:?}: {e:?}");
        }
    }

    #[test]
    fn offset_is_within_input() {
        for input in ["", "1h ", "90", "1h30", "é", "1hé"] {
            let e = err(input);
            assert!(e.offset() <= input.len());
            assert!(input.is_char_boundary(e.offset()));
        }
    }

    #[test]
    fn display_mentions_offset_and_problem() {
        let message = err("1h 30x").to_string();
        assert_eq!(message, "invalid duration at byte 5: unknown unit");
    }

    #[test]
    fn error_is_send_sync_and_static() {
        fn assert_traits<T: Send + Sync + std::error::Error + 'static>() {}
        assert_traits::<ParseDurationError>();
    }
}
