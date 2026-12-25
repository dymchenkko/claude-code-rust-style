//! ISBN-13 parsing and representation.

use std::backtrace::Backtrace;
use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const ISBN_LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` always holds exactly 13 ASCII digits with a valid checksum.
/// It displays as those digits without hyphens, e.g. `9780306406157`.
///
/// Ordering is by the digit sequence, which is also numeric order.
///
/// # Example
///
/// ```
/// use bookshop::Isbn;
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// assert_eq!(isbn.to_string(), "9780306406157");
/// assert_eq!(isbn, Isbn::parse("9780306406157").unwrap());
/// ```
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Isbn {
    /// ASCII digits, `b'0'..=b'9'`.
    digits: [u8; ISBN_LEN],
}

impl Isbn {
    /// Parses an ISBN-13 from text.
    ///
    /// The text must consist of ASCII digits and hyphens. Hyphens may appear
    /// anywhere (including leading, trailing or repeated) and are ignored.
    /// After removing hyphens there must be exactly 13 digits, and the
    /// checksum must hold: weighting the digits alternately 1 and 3 from the
    /// left, their sum must be a multiple of 10.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseIsbnError`]; the checks run in this order and the first
    /// failure is reported:
    ///
    /// 1. [`ParseIsbnError::is_invalid_character`] if the text contains
    ///    anything other than ASCII digits and hyphens (including whitespace).
    /// 2. [`ParseIsbnError::is_invalid_length`] if there are not exactly 13
    ///    digits.
    /// 3. [`ParseIsbnError::is_invalid_checksum`] if the checksum is wrong.
    pub fn parse(text: impl AsRef<str>) -> Result<Self, ParseIsbnError> {
        let text = text.as_ref();

        if let Some((index, character)) = text
            .char_indices()
            .find(|&(_, c)| c != '-' && !c.is_ascii_digit())
        {
            return Err(ParseIsbnError::new(ErrorKind::Character {
                character,
                index,
            }));
        }

        let mut digits = [0_u8; ISBN_LEN];
        let mut count = 0_usize;
        for byte in text.bytes().filter(u8::is_ascii_digit) {
            if let Some(slot) = digits.get_mut(count) {
                *slot = byte;
            }
            count += 1;
        }
        if count != ISBN_LEN {
            return Err(ParseIsbnError::new(ErrorKind::Length { digits: count }));
        }

        let sum: u32 = digits
            .iter()
            .zip([1_u32, 3].into_iter().cycle())
            .map(|(&d, weight)| u32::from(d - b'0') * weight)
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(ParseIsbnError::new(ErrorKind::Checksum));
        }

        Ok(Self { digits })
    }

    /// Returns the 13 digits as a string, without hyphens.
    #[must_use]
    pub fn as_str(&self) -> &str {
        // The array only ever contains ASCII digits, so this cannot fail.
        std::str::from_utf8(&self.digits).unwrap_or_default()
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Isbn").field(&self.as_str()).finish()
    }
}

impl FromStr for Isbn {
    type Err = ParseIsbnError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for Isbn {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// The text could not be parsed as an ISBN-13.
///
/// Use [`is_invalid_length`](Self::is_invalid_length),
/// [`is_invalid_character`](Self::is_invalid_character) and
/// [`is_invalid_checksum`](Self::is_invalid_checksum) to find out what went
/// wrong. Exactly one of them returns `true`.
#[derive(Debug)]
pub struct ParseIsbnError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    Length { digits: usize },
    Character { character: char, index: usize },
    Checksum,
}

impl ParseIsbnError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the text did not contain exactly 13 digits.
    #[must_use]
    pub const fn is_invalid_length(&self) -> bool {
        matches!(self.kind, ErrorKind::Length { .. })
    }

    /// Returns `true` if the text contained a character other than a digit or hyphen.
    #[must_use]
    pub const fn is_invalid_character(&self) -> bool {
        matches!(self.kind, ErrorKind::Character { .. })
    }

    /// Returns `true` if the text had 13 digits but the checksum was wrong.
    #[must_use]
    pub const fn is_invalid_checksum(&self) -> bool {
        matches!(self.kind, ErrorKind::Checksum)
    }

    /// Returns the number of digits found, for an invalid-length error.
    #[must_use]
    pub const fn digit_count(&self) -> Option<usize> {
        match self.kind {
            ErrorKind::Length { digits } => Some(digits),
            _ => None,
        }
    }

    /// Returns the offending character and its byte offset, for an invalid-character error.
    #[must_use]
    pub const fn invalid_character(&self) -> Option<(char, usize)> {
        match self.kind {
            ErrorKind::Character { character, index } => Some((character, index)),
            _ => None,
        }
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub const fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ParseIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::Length { digits } => {
                write!(f, "invalid ISBN-13: expected 13 digits, found {digits}")
            }
            ErrorKind::Character { character, index } => write!(
                f,
                "invalid ISBN-13: unexpected character {character:?} at byte {index}"
            ),
            ErrorKind::Checksum => f.write_str("invalid ISBN-13: checksum does not match"),
        }
    }
}

impl std::error::Error for ParseIsbnError {}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "9780306406157";

    #[test]
    fn parses_plain_digits() {
        let isbn = Isbn::parse(VALID).unwrap();
        assert_eq!(isbn.as_str(), VALID);
    }

    #[test]
    fn parses_with_hyphens_anywhere() {
        for text in [
            "978-0-306-40615-7",
            "-9780306406157-",
            "9--7-8-0-3-0-6-4-0-6-1-5-7",
            "978030640615-7",
        ] {
            let isbn = Isbn::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(isbn.as_str(), VALID, "{text}");
        }
    }

    #[test]
    fn accepts_string_and_from_str() {
        let owned = String::from(VALID);
        assert_eq!(Isbn::parse(&owned).unwrap(), VALID.parse::<Isbn>().unwrap());
    }

    #[test]
    fn displays_digits_without_hyphens() {
        let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
        assert_eq!(isbn.to_string(), VALID);
        assert_eq!(format!("{isbn:?}"), "Isbn(\"9780306406157\")");
    }

    #[test]
    fn other_valid_isbns() {
        for text in ["978-3-16-148410-0", "9780000000002", "0000000000000"] {
            assert!(Isbn::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn rejects_wrong_length() {
        for (text, count) in [
            ("", 0),
            ("---", 0),
            ("978030640615", 12),
            ("97803064061570", 14),
            ("978-0-306-40615", 12),
        ] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_length(), "{text}: {err}");
            assert!(!err.is_invalid_character() && !err.is_invalid_checksum());
            assert_eq!(err.digit_count(), Some(count), "{text}");
        }
    }

    #[test]
    fn rejects_invalid_characters() {
        for (text, ch, index) in [
            ("978030640615X", 'X', 12),
            (" 9780306406157", ' ', 0),
            ("978 0 306 40615 7", ' ', 3),
            ("978\u{2013}0306406157", '\u{2013}', 3),
            ("97803064061５7", '５', 11),
            ("+9780306406157", '+', 0),
        ] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_character(), "{text}: {err}");
            assert!(!err.is_invalid_length() && !err.is_invalid_checksum());
            assert_eq!(err.invalid_character(), Some((ch, index)), "{text}");
        }
    }

    #[test]
    fn invalid_character_takes_precedence_over_length() {
        assert!(Isbn::parse("abc").unwrap_err().is_invalid_character());
    }

    #[test]
    fn rejects_bad_checksum() {
        for text in ["9780306406158", "978-0-306-40615-0", "9780306406175"] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_checksum(), "{text}: {err}");
            assert!(!err.is_invalid_length() && !err.is_invalid_character());
            assert_eq!(err.digit_count(), None);
            assert_eq!(err.invalid_character(), None);
        }
    }

    #[test]
    fn error_messages() {
        assert_eq!(
            Isbn::parse("123").unwrap_err().to_string(),
            "invalid ISBN-13: expected 13 digits, found 3"
        );
        assert_eq!(
            Isbn::parse("12a").unwrap_err().to_string(),
            "invalid ISBN-13: unexpected character 'a' at byte 2"
        );
        assert_eq!(
            Isbn::parse("9780306406158").unwrap_err().to_string(),
            "invalid ISBN-13: checksum does not match"
        );
    }

    #[test]
    fn compares_hashes_and_clones() {
        use std::collections::HashSet;

        let a = Isbn::parse("978-0-306-40615-7").unwrap();
        let b = a.clone();
        let c = Isbn::parse("978-3-16-148410-0").unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a < c);

        let set: HashSet<Isbn> = [a, b, c].into_iter().collect();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn types_are_send_and_sync() {
        const fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Isbn>();
        assert_send_sync::<ParseIsbnError>();
    }
}
