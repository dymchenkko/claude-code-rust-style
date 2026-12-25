//! ISBN-13 parsing and validation.

use std::backtrace::Backtrace;
use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const ISBN_LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` can only be obtained through [`Isbn::parse`] (or [`str::parse`]),
/// so every value is guaranteed to hold exactly 13 digits with a valid checksum.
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
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Isbn {
    digits: [u8; ISBN_LEN],
}

impl Isbn {
    /// Parses an ISBN-13 from text.
    ///
    /// The text must contain exactly 13 ASCII digits. Hyphens may appear in any
    /// position and are ignored. No other characters (including whitespace)
    /// are accepted.
    ///
    /// The checksum is verified: weighting the digits alternately 1 and 3 from
    /// the left, the weighted sum of all 13 digits must be a multiple of 10.
    ///
    /// # Errors
    ///
    /// Returns an [`IsbnError`] if the text is not a valid ISBN-13. Use
    /// [`IsbnError::is_invalid_character`], [`IsbnError::is_wrong_length`] and
    /// [`IsbnError::is_bad_checksum`] to find out why. Invalid characters are
    /// reported in preference to a wrong length, and a wrong length in
    /// preference to a bad checksum.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::Isbn;
    ///
    /// assert!(Isbn::parse("978-0-306-40615-7").is_ok());
    /// assert!(Isbn::parse("978-0-306-40615-8").unwrap_err().is_bad_checksum());
    /// assert!(Isbn::parse("978-0-306").unwrap_err().is_wrong_length());
    /// assert!(Isbn::parse("978 0 306 40615 7").unwrap_err().is_invalid_character());
    /// ```
    pub fn parse(text: &str) -> Result<Self, IsbnError> {
        let mut digits = [0_u8; ISBN_LEN];
        let mut count = 0_usize;

        for (index, c) in text.char_indices() {
            match c {
                '-' => {}
                '0'..='9' => {
                    if let Some(slot) = digits.get_mut(count) {
                        // `c` is an ASCII digit, so this cannot truncate.
                        *slot = c as u8 - b'0';
                    }
                    count += 1;
                }
                other => {
                    return Err(IsbnError::new(ErrorKind::InvalidCharacter {
                        character: other,
                        index,
                    }));
                }
            }
        }

        if count != ISBN_LEN {
            return Err(IsbnError::new(ErrorKind::WrongLength { digits: count }));
        }

        let sum: u32 = digits
            .iter()
            .zip([1_u32, 3].into_iter().cycle())
            .map(|(&d, weight)| u32::from(d) * weight)
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(IsbnError::new(ErrorKind::BadChecksum));
        }

        Ok(Self { digits })
    }
}

impl FromStr for Isbn {
    type Err = IsbnError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for d in self.digits {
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

/// The reason an ISBN failed to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    InvalidCharacter { character: char, index: usize },
    WrongLength { digits: usize },
    BadChecksum,
}

/// An error returned when text is not a valid ISBN-13.
///
/// Inspect the cause with [`is_invalid_character`](Self::is_invalid_character),
/// [`is_wrong_length`](Self::is_wrong_length) and
/// [`is_bad_checksum`](Self::is_bad_checksum). Exactly one of these returns
/// `true`.
#[derive(Debug)]
pub struct IsbnError {
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl IsbnError {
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
        matches!(self.kind, ErrorKind::InvalidCharacter { .. })
    }

    /// Returns `true` if the text did not contain exactly 13 digits.
    #[must_use]
    pub fn is_wrong_length(&self) -> bool {
        matches!(self.kind, ErrorKind::WrongLength { .. })
    }

    /// Returns `true` if the text had 13 digits but the checksum was wrong.
    #[must_use]
    pub fn is_bad_checksum(&self) -> bool {
        matches!(self.kind, ErrorKind::BadChecksum)
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::InvalidCharacter { character, index } => write!(
                f,
                "invalid ISBN: unexpected character {character:?} at byte {index}"
            ),
            ErrorKind::WrongLength { digits } => write!(
                f,
                "invalid ISBN: expected {ISBN_LEN} digits, found {digits}"
            ),
            ErrorKind::BadChecksum => f.write_str("invalid ISBN: checksum does not match"),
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
        for text in ["978-3-16-148410-0", "9780000000002", "9791234567896"] {
            assert!(Isbn::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn from_str_matches_parse() {
        let isbn: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(isbn, Isbn::parse("9780306406157").unwrap());
    }

    #[test]
    fn rejects_bad_checksum() {
        for last in ['0', '1', '2', '3', '4', '5', '6', '8', '9'] {
            let text = format!("978030640615{last}");
            let err = Isbn::parse(&text).unwrap_err();
            assert!(err.is_bad_checksum(), "{text}");
            assert!(!err.is_wrong_length());
            assert!(!err.is_invalid_character());
        }
    }

    #[test]
    fn rejects_wrong_length() {
        for text in [
            "",
            "-",
            "978030640615",
            "97803064061570",
            "978-0-306-40615-7-1",
        ] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_wrong_length(), "{text:?}");
            assert!(!err.is_bad_checksum());
            assert!(!err.is_invalid_character());
        }
    }

    #[test]
    fn rejects_invalid_characters() {
        for text in [
            "978030640615X",
            "978 0306406157",
            " 9780306406157",
            "9780306406157\n",
            "978_0306406157",
            "978\u{0663}306406157", // Arabic-Indic digit three
            "abc",
        ] {
            let err = Isbn::parse(text).unwrap_err();
            assert!(err.is_invalid_character(), "{text:?}");
            assert!(!err.is_wrong_length());
            assert!(!err.is_bad_checksum());
        }
    }

    #[test]
    fn error_messages_are_descriptive() {
        let msg = Isbn::parse("97803X").unwrap_err().to_string();
        assert!(msg.contains("'X'") && msg.contains("byte 5"), "{msg}");
        let msg = Isbn::parse("978").unwrap_err().to_string();
        assert!(msg.contains("found 3"), "{msg}");
        let msg = Isbn::parse("9780306406158").unwrap_err().to_string();
        assert!(msg.contains("checksum"), "{msg}");
    }

    #[test]
    fn equal_isbns_hash_equal() {
        let a = Isbn::parse("978-0-306-40615-7").unwrap();
        let b = Isbn::parse("9780306406157").unwrap();
        let c = Isbn::parse("978-3-16-148410-0").unwrap();
        let set: HashSet<Isbn> = [a.clone(), b, c.clone()].into_iter().collect();
        assert_eq!(set.len(), 2);
        assert!(set.contains(&a) && set.contains(&c));
        assert_ne!(a, c);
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
