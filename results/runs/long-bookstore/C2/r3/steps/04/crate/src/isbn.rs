//! ISBN-13 parsing and validation.

use std::backtrace::Backtrace;
use std::fmt;
use std::str::FromStr;

/// The number of digits in an ISBN-13.
const ISBN_LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` can only be created through [`Isbn::parse`] (or [`str::parse`]),
/// so every value is guaranteed to have 13 digits and a correct checksum.
///
/// It displays as its 13 digits without hyphens, regardless of how the
/// original text was formatted. Two `Isbn`s are equal if their digits are
/// equal, so `"978-0-306-40615-7"` and `"9780306406157"` parse to equal values.
///
/// # Examples
///
/// ```
/// use bookshop::Isbn;
///
/// let a = Isbn::parse("978-0-306-40615-7").unwrap();
/// let b = Isbn::parse("9780306406157").unwrap();
/// assert_eq!(a, b);
/// assert_eq!(a.to_string(), "9780306406157");
/// ```
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn {
    /// ASCII digits, without hyphens.
    digits: [u8; ISBN_LEN],
}

impl Isbn {
    /// Parses an ISBN-13 from text.
    ///
    /// The text must contain exactly 13 ASCII digits. Hyphens may appear in
    /// any position and are ignored. The digits, weighted alternately 1 and 3
    /// from the left, must sum to a multiple of 10.
    ///
    /// # Errors
    ///
    /// Returns a [`ParseIsbnError`] if:
    ///
    /// - the text contains a character that is neither an ASCII digit nor a
    ///   hyphen ([`ParseIsbnError::is_invalid_character`]),
    /// - the text does not contain exactly 13 digits
    ///   ([`ParseIsbnError::is_invalid_length`]), or
    /// - the checksum does not hold ([`ParseIsbnError::is_invalid_checksum`]).
    ///
    /// Problems are reported in that order of precedence.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::Isbn;
    ///
    /// assert!(Isbn::parse("978-0-306-40615-7").is_ok());
    /// assert!(Isbn::parse("978-0-306-40615-X").unwrap_err().is_invalid_character());
    /// assert!(Isbn::parse("978-0-306-40615").unwrap_err().is_invalid_length());
    /// assert!(Isbn::parse("978-0-306-40615-8").unwrap_err().is_invalid_checksum());
    /// ```
    pub fn parse(text: impl AsRef<str>) -> Result<Self, ParseIsbnError> {
        Self::parse_str(text.as_ref())
    }

    fn parse_str(text: &str) -> Result<Self, ParseIsbnError> {
        if let Some((position, character)) = text
            .char_indices()
            .find(|&(_, c)| !c.is_ascii_digit() && c != '-')
        {
            return Err(ParseIsbnError::new(ErrorKind::Character {
                character,
                position,
            }));
        }

        let digit_count = text.bytes().filter(u8::is_ascii_digit).count();
        if digit_count != ISBN_LEN {
            return Err(ParseIsbnError::new(ErrorKind::Length { digit_count }));
        }

        let mut digits = [0_u8; ISBN_LEN];
        for (slot, digit) in digits
            .iter_mut()
            .zip(text.bytes().filter(u8::is_ascii_digit))
        {
            *slot = digit;
        }

        let sum: u32 = digits
            .iter()
            .zip([1, 3].into_iter().cycle())
            .map(|(&d, weight)| u32::from(d - b'0') * weight)
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(ParseIsbnError::new(ErrorKind::Checksum));
        }

        Ok(Self { digits })
    }

    /// Returns the 13 digits of this ISBN as a string, without hyphens.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::Isbn;
    ///
    /// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    /// assert_eq!(isbn.as_str(), "9780306406157");
    /// ```
    #[must_use]
    #[expect(
        clippy::missing_panics_doc,
        reason = "the digits are always ASCII, so conversion cannot fail"
    )]
    pub fn as_str(&self) -> &str {
        // Invariant: `digits` only ever holds ASCII digits, which are valid UTF-8.
        std::str::from_utf8(&self.digits).expect("ISBN digits are always ASCII")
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
        Self::parse_str(s)
    }
}

impl AsRef<str> for Isbn {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// The error returned when text is not a valid ISBN-13.
///
/// Use [`is_invalid_character`](Self::is_invalid_character),
/// [`is_invalid_length`](Self::is_invalid_length) and
/// [`is_invalid_checksum`](Self::is_invalid_checksum) to find out what went
/// wrong.
#[derive(Debug)]
pub struct ParseIsbnError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    Character { character: char, position: usize },
    Length { digit_count: usize },
    Checksum,
}

impl ParseIsbnError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the text contained a character that is neither an
    /// ASCII digit nor a hyphen.
    #[must_use]
    pub fn is_invalid_character(&self) -> bool {
        matches!(self.kind, ErrorKind::Character { .. })
    }

    /// Returns `true` if the text did not contain exactly 13 digits.
    #[must_use]
    pub fn is_invalid_length(&self) -> bool {
        matches!(self.kind, ErrorKind::Length { .. })
    }

    /// Returns `true` if the text had 13 digits but their checksum was wrong.
    #[must_use]
    pub fn is_invalid_checksum(&self) -> bool {
        matches!(self.kind, ErrorKind::Checksum)
    }

    /// Returns the offending character and its byte offset in the input, if
    /// this error is due to an invalid character.
    #[must_use]
    pub fn invalid_character(&self) -> Option<(char, usize)> {
        match self.kind {
            ErrorKind::Character {
                character,
                position,
            } => Some((character, position)),
            ErrorKind::Length { .. } | ErrorKind::Checksum => None,
        }
    }

    /// Returns the number of digits found, if this error is due to a wrong
    /// length.
    #[must_use]
    pub fn digit_count(&self) -> Option<usize> {
        match self.kind {
            ErrorKind::Length { digit_count } => Some(digit_count),
            ErrorKind::Character { .. } | ErrorKind::Checksum => None,
        }
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for ParseIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::Character {
                character,
                position,
            } => write!(
                f,
                "invalid ISBN: unexpected character {character:?} at byte {position}"
            ),
            ErrorKind::Length { digit_count } => write!(
                f,
                "invalid ISBN: expected {ISBN_LEN} digits, found {digit_count}"
            ),
            ErrorKind::Checksum => f.write_str("invalid ISBN: checksum does not match"),
        }
    }
}

impl std::error::Error for ParseIsbnError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const VALID: &str = "9780306406157";

    #[test]
    fn parses_plain_digits() {
        let isbn = Isbn::parse(VALID).unwrap();
        assert_eq!(isbn.to_string(), VALID);
    }

    #[test]
    fn parses_with_hyphens_in_any_position() {
        for text in [
            "978-0-306-40615-7",
            "-9780306406157-",
            "9-7-8-0-3-0-6-4-0-6-1-5-7",
            "978--0306406157",
            "978030640615-7",
        ] {
            let isbn = Isbn::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(isbn.to_string(), VALID, "{text}");
        }
    }

    #[test]
    fn parses_other_valid_isbns() {
        for text in ["978-3-16-148410-0", "9781861972712", "9790000000001"] {
            assert!(Isbn::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn from_str_matches_parse() {
        let parsed: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(parsed, Isbn::parse(VALID).unwrap());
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
            assert!(!err.is_invalid_character());
            assert!(!err.is_invalid_checksum());
            assert_eq!(err.digit_count(), Some(count), "{text}");
        }
    }

    #[test]
    fn rejects_non_digit_characters() {
        for (text, bad, pos) in [
            ("978-0-306-40615-X", 'X', 16),
            ("978 0306406157", ' ', 3),
            (" 9780306406157", ' ', 0),
            ("9780306406157\n", '\n', 13),
            ("978_0306406157", '_', 3),
            ("978\u{0663}306406157", '\u{0663}', 3), // Arabic-Indic digit three
            ("+9780306406157", '+', 0),
        ] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_character(), "{text:?}: {err}");
            assert!(!err.is_invalid_length());
            assert!(!err.is_invalid_checksum());
            assert_eq!(err.invalid_character(), Some((bad, pos)), "{text:?}");
        }
    }

    #[test]
    fn invalid_character_takes_precedence_over_length() {
        let err = Isbn::parse("12X").unwrap_err();
        assert!(err.is_invalid_character());
    }

    #[test]
    fn rejects_bad_checksum() {
        for text in ["9780306406158", "978-0-306-40615-0", "9780306406175"] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_checksum(), "{text}: {err}");
            assert!(!err.is_invalid_character());
            assert!(!err.is_invalid_length());
            assert_eq!(err.invalid_character(), None);
            assert_eq!(err.digit_count(), None);
        }
    }

    #[test]
    fn every_wrong_check_digit_is_rejected() {
        for d in (b'0'..=b'9').filter(|&d| d != b'7') {
            let mut text = VALID.as_bytes().to_vec();
            text[12] = d;
            let text = String::from_utf8(text).unwrap();
            assert!(
                Isbn::parse(&text).unwrap_err().is_invalid_checksum(),
                "{text}"
            );
        }
    }

    #[test]
    fn equality_and_hashing_ignore_hyphens() {
        let a = Isbn::parse("978-0-306-40615-7").unwrap();
        let b = Isbn::parse(VALID).unwrap();
        let c = Isbn::parse("978-3-16-148410-0").unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);

        let set: HashSet<Isbn> = [a, b, c].into_iter().collect();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn ordering_follows_digits() {
        let low = Isbn::parse("978-0-306-40615-7").unwrap();
        let high = Isbn::parse("978-3-16-148410-0").unwrap();
        assert!(low < high);
    }

    #[test]
    fn clone_is_equal() {
        let a = Isbn::parse(VALID).unwrap();
        let b = a.clone();
        assert_eq!(a, b);
    }

    #[test]
    fn debug_shows_digits() {
        let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
        assert_eq!(format!("{isbn:?}"), "Isbn(\"9780306406157\")");
    }

    #[test]
    fn error_messages_are_descriptive() {
        let msg = Isbn::parse("978X").unwrap_err().to_string();
        assert!(msg.contains("'X'"), "{msg}");
        let msg = Isbn::parse("978").unwrap_err().to_string();
        assert!(msg.contains("found 3"), "{msg}");
        let msg = Isbn::parse("9780306406158").unwrap_err().to_string();
        assert!(msg.contains("checksum"), "{msg}");
    }

    #[test]
    fn error_is_send_sync_and_std_error() {
        fn assert_traits<T: std::error::Error + Send + Sync + 'static>() {}
        assert_traits::<ParseIsbnError>();
    }
}
