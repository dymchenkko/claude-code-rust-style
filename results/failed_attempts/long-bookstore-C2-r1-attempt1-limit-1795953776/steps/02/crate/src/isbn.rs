//! ISBN-13 parsing and validation.

use std::backtrace::Backtrace;
use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const ISBN_LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` can only be obtained through [`Isbn::parse`] (or the equivalent
/// [`FromStr`] / [`TryFrom<&str>`] impls), so every value is guaranteed to
/// have exactly 13 digits and a valid checksum.
///
/// It displays as its 13 digits without hyphens.
///
/// # Examples
///
/// ```
/// use bookshop::Isbn;
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// assert_eq!(isbn.to_string(), "9780306406157");
/// assert_eq!(isbn, Isbn::parse("9780306406157")?);
/// # Ok::<(), bookshop::IsbnError>(())
/// ```
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn {
    /// Digit values (0..=9), most significant first.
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
    /// Returns an [`IsbnError`] if the text is not a valid ISBN-13. Use its
    /// inspection methods to find out why:
    ///
    /// - [`IsbnError::is_invalid_character`] if the text contains anything other
    ///   than ASCII digits and hyphens (checked first);
    /// - [`IsbnError::is_invalid_length`] if it does not contain exactly 13 digits;
    /// - [`IsbnError::is_invalid_checksum`] if the check digit is wrong.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::Isbn;
    ///
    /// assert!(Isbn::parse("978-0-306-40615-7").is_ok());
    /// assert!(Isbn::parse("978-0-306-40615-8").unwrap_err().is_invalid_checksum());
    /// assert!(Isbn::parse("978-0-306-4061").unwrap_err().is_invalid_length());
    /// assert!(Isbn::parse("978 0 306 40615 7").unwrap_err().is_invalid_character());
    /// ```
    pub fn parse(text: impl AsRef<str>) -> Result<Self, IsbnError> {
        let text = text.as_ref();

        if let Some((position, character)) = text
            .char_indices()
            .find(|&(_, c)| !c.is_ascii_digit() && c != '-')
        {
            return Err(IsbnError::new(ErrorKind::Character {
                character,
                position,
            }));
        }

        let digit_count = text.bytes().filter(u8::is_ascii_digit).count();
        if digit_count != ISBN_LEN {
            return Err(IsbnError::new(ErrorKind::Length { digit_count }));
        }

        let mut digits = [0_u8; ISBN_LEN];
        for (slot, byte) in digits
            .iter_mut()
            .zip(text.bytes().filter(u8::is_ascii_digit))
        {
            *slot = byte - b'0';
        }

        let sum: u32 = digits
            .iter()
            .zip([1_u32, 3].into_iter().cycle())
            .map(|(&d, weight)| u32::from(d) * weight)
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(IsbnError::new(ErrorKind::Checksum));
        }

        Ok(Self { digits })
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for &d in &self.digits {
            write!(f, "{d}")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Isbn({self})")
    }
}

impl FromStr for Isbn {
    type Err = IsbnError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<&str> for Isbn {
    type Error = IsbnError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}

/// The error returned when text cannot be parsed as an [`Isbn`].
///
/// Use [`is_invalid_length`](Self::is_invalid_length),
/// [`is_invalid_character`](Self::is_invalid_character) and
/// [`is_invalid_checksum`](Self::is_invalid_checksum) to find out what went
/// wrong.
#[derive(Debug)]
pub struct IsbnError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    Length { digit_count: usize },
    Character { character: char, position: usize },
    Checksum,
}

impl IsbnError {
    fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns `true` if the text did not contain exactly 13 digits.
    #[must_use]
    pub fn is_invalid_length(&self) -> bool {
        matches!(self.kind, ErrorKind::Length { .. })
    }

    /// Returns `true` if the text contained a character other than an ASCII
    /// digit or a hyphen.
    #[must_use]
    pub fn is_invalid_character(&self) -> bool {
        matches!(self.kind, ErrorKind::Character { .. })
    }

    /// Returns `true` if the text had 13 digits but the check digit was wrong.
    #[must_use]
    pub fn is_invalid_checksum(&self) -> bool {
        matches!(self.kind, ErrorKind::Checksum)
    }

    /// Returns the backtrace captured when this error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::Length { digit_count } => write!(
                f,
                "invalid ISBN-13: expected {ISBN_LEN} digits, found {digit_count}"
            ),
            ErrorKind::Character {
                character,
                position,
            } => write!(
                f,
                "invalid ISBN-13: unexpected character {character:?} at byte {position}"
            ),
            ErrorKind::Checksum => f.write_str("invalid ISBN-13: checksum mismatch"),
        }
    }
}

impl std::error::Error for IsbnError {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn parses_plain_digits() {
        let isbn = Isbn::parse("9780306406157").unwrap();
        assert_eq!(isbn.to_string(), "9780306406157");
    }

    #[test]
    fn parses_with_hyphens_anywhere() {
        for text in [
            "978-0-306-40615-7",
            "-9780306406157",
            "9780306406157-",
            "9-7-8-0-3-0-6-4-0-6-1-5-7",
            "978--0306406157",
        ] {
            let isbn = Isbn::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(isbn.to_string(), "9780306406157", "{text}");
        }
    }

    #[test]
    fn accepts_other_valid_isbns() {
        for text in ["978-3-16-148410-0", "9781861972712", "9790000000001"] {
            assert!(Isbn::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn rejects_wrong_length() {
        for text in [
            "",
            "-",
            "---",
            "978030640615",
            "97803064061570",
            "978-0-306-4061",
        ] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_length(), "{text}: {err}");
            assert!(!err.is_invalid_character());
            assert!(!err.is_invalid_checksum());
        }
    }

    #[test]
    fn rejects_invalid_characters() {
        for text in [
            "978 0 306 40615 7",
            "978030640615X",
            "97803064061a57",
            "978_0306406157",
            "+9780306406157",
            "978\u{0663}306406157", // non-ASCII digit
            " 9780306406157",
            "abc",
        ] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_character(), "{text}: {err}");
            assert!(!err.is_invalid_length());
            assert!(!err.is_invalid_checksum());
        }
    }

    #[test]
    fn rejects_bad_checksum() {
        for text in ["9780306406158", "978-0-306-40615-0", "9780306406175"] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_checksum(), "{text}: {err}");
            assert!(!err.is_invalid_length());
            assert!(!err.is_invalid_character());
        }
    }

    #[test]
    fn error_messages_are_descriptive() {
        assert_eq!(
            Isbn::parse("123").unwrap_err().to_string(),
            "invalid ISBN-13: expected 13 digits, found 3"
        );
        assert_eq!(
            Isbn::parse("12x").unwrap_err().to_string(),
            "invalid ISBN-13: unexpected character 'x' at byte 2"
        );
        assert_eq!(
            Isbn::parse("9780306406158").unwrap_err().to_string(),
            "invalid ISBN-13: checksum mismatch"
        );
    }

    #[test]
    fn equality_and_hash_ignore_hyphens() {
        let a = Isbn::parse("978-0-306-40615-7").unwrap();
        let b = Isbn::parse("9780306406157").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.clone(), b);

        let set: HashSet<Isbn> = [a, b].into_iter().collect();
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn ordering_is_numeric() {
        let low = Isbn::parse("9780306406157").unwrap();
        let high = Isbn::parse("9790000000001").unwrap();
        assert!(low < high);
    }

    #[test]
    fn from_str_and_try_from_match_parse() {
        let parsed = Isbn::parse("9780306406157").unwrap();
        assert_eq!("9780306406157".parse::<Isbn>().unwrap(), parsed);
        assert_eq!(Isbn::try_from("9780306406157").unwrap(), parsed);
        assert!("bad".parse::<Isbn>().is_err());
    }

    #[test]
    fn debug_shows_digits() {
        let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
        assert_eq!(format!("{isbn:?}"), "Isbn(9780306406157)");
    }

    #[test]
    fn types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Isbn>();
        assert_send_sync::<IsbnError>();
    }
}
