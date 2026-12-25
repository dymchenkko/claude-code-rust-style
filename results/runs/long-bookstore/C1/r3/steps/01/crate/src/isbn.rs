//! ISBN-13 parsing and validation.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const ISBN_LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` can only be constructed through [`Isbn::parse`] (or
/// [`str::parse`]), so every value has 13 digits and a valid checksum. It is
/// displayed as its 13 digits without hyphens.
///
/// # Examples
///
/// ```
/// use bookshop::Isbn;
///
/// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
/// assert_eq!(isbn.to_string(), "9780306406157");
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn {
    /// The digit values, each in `0..=9`.
    digits: [u8; ISBN_LEN],
}

impl Isbn {
    /// Parses an ISBN-13 from `text`.
    ///
    /// `text` must contain exactly 13 ASCII digits. Hyphens may appear
    /// anywhere and are ignored. No other characters (including whitespace)
    /// are allowed.
    ///
    /// # Errors
    ///
    /// Returns, checked in this order:
    ///
    /// * [`ParseIsbnError::InvalidCharacter`] if `text` contains a character
    ///   that is neither an ASCII digit nor a hyphen;
    /// * [`ParseIsbnError::InvalidLength`] if `text` does not contain exactly
    ///   13 digits;
    /// * [`ParseIsbnError::InvalidChecksum`] if the check digit is wrong.
    pub fn parse(text: &str) -> Result<Self, ParseIsbnError> {
        let mut digits = [0u8; ISBN_LEN];
        let mut count = 0;
        for (index, ch) in text.char_indices() {
            if ch == '-' {
                continue;
            }
            // `to_digit` accepts only ASCII digits for radix 10.
            let Some(value) = ch.to_digit(10) else {
                return Err(ParseIsbnError::InvalidCharacter { ch, index });
            };
            if count < ISBN_LEN {
                // `value` is at most 9, so the cast cannot truncate.
                digits[count] = value as u8;
            }
            count += 1;
        }
        if count != ISBN_LEN {
            return Err(ParseIsbnError::InvalidLength { digits: count });
        }
        let sum: u32 = digits
            .iter()
            .enumerate()
            .map(|(i, &d)| u32::from(d) * if i % 2 == 0 { 1 } else { 3 })
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(ParseIsbnError::InvalidChecksum);
        }
        Ok(Self { digits })
    }
}

impl FromStr for Isbn {
    type Err = ParseIsbnError;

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

/// The reason a string could not be parsed as an [`Isbn`].
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseIsbnError {
    /// The input did not contain exactly 13 digits.
    InvalidLength {
        /// The number of digits found.
        digits: usize,
    },
    /// The input contained a character other than an ASCII digit or hyphen.
    InvalidCharacter {
        /// The offending character.
        ch: char,
        /// The byte offset of `ch` in the input.
        index: usize,
    },
    /// The input had 13 digits but the check digit was wrong.
    InvalidChecksum,
}

impl fmt::Display for ParseIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { digits } => {
                write!(f, "ISBN-13 must have {ISBN_LEN} digits, found {digits}")
            }
            Self::InvalidCharacter { ch, index } => {
                write!(f, "invalid character {ch:?} in ISBN at byte {index}")
            }
            Self::InvalidChecksum => write!(f, "ISBN checksum is invalid"),
        }
    }
}

impl Error for ParseIsbnError {}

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
    fn parses_with_hyphens_in_any_position() {
        for text in [
            "978-0-306-40615-7",
            "-9780306406157-",
            "97803064--06157",
            "9-7-8-0-3-0-6-4-0-6-1-5-7",
        ] {
            let isbn = Isbn::parse(text).unwrap();
            assert_eq!(isbn.to_string(), "9780306406157", "input {text:?}");
        }
    }

    #[test]
    fn parses_other_valid_isbns() {
        for text in ["978-3-16-148410-0", "9781861972712", "9790000000001"] {
            assert!(Isbn::parse(text).is_ok(), "input {text:?}");
        }
    }

    #[test]
    fn from_str_matches_parse() {
        let isbn: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(isbn, Isbn::parse("9780306406157").unwrap());
    }

    #[test]
    fn rejects_wrong_length() {
        assert_eq!(
            Isbn::parse("978030640615"),
            Err(ParseIsbnError::InvalidLength { digits: 12 })
        );
        assert_eq!(
            Isbn::parse("97803064061570"),
            Err(ParseIsbnError::InvalidLength { digits: 14 })
        );
        assert_eq!(
            Isbn::parse(""),
            Err(ParseIsbnError::InvalidLength { digits: 0 })
        );
        assert_eq!(
            Isbn::parse("---"),
            Err(ParseIsbnError::InvalidLength { digits: 0 })
        );
    }

    #[test]
    fn rejects_invalid_characters() {
        assert_eq!(
            Isbn::parse("978-0-306-4061X-7"),
            Err(ParseIsbnError::InvalidCharacter { ch: 'X', index: 14 })
        );
        assert_eq!(
            Isbn::parse("978 0306406157"),
            Err(ParseIsbnError::InvalidCharacter { ch: ' ', index: 3 })
        );
        // Non-ASCII digits are not accepted.
        assert_eq!(
            Isbn::parse("٩780306406157"),
            Err(ParseIsbnError::InvalidCharacter { ch: '٩', index: 0 })
        );
    }

    #[test]
    fn invalid_character_takes_precedence_over_length() {
        assert!(matches!(
            Isbn::parse("12a"),
            Err(ParseIsbnError::InvalidCharacter { ch: 'a', .. })
        ));
    }

    #[test]
    fn rejects_bad_checksum() {
        assert_eq!(
            Isbn::parse("978-0-306-40615-8"),
            Err(ParseIsbnError::InvalidChecksum)
        );
        assert_eq!(
            Isbn::parse("9780306406156"),
            Err(ParseIsbnError::InvalidChecksum)
        );
    }

    #[test]
    fn equal_isbns_compare_and_hash_equal() {
        let a = Isbn::parse("978-0-306-40615-7").unwrap();
        let b = Isbn::parse("9780306406157").unwrap();
        let c = Isbn::parse("9783161484100").unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert!(a < c);
        let set: HashSet<Isbn> = [a.clone(), b, c].into_iter().collect();
        assert_eq!(set.len(), 2);
        assert!(set.contains(&a));
    }

    #[test]
    fn error_messages_are_descriptive() {
        assert_eq!(
            ParseIsbnError::InvalidLength { digits: 12 }.to_string(),
            "ISBN-13 must have 13 digits, found 12"
        );
        assert_eq!(
            ParseIsbnError::InvalidChecksum.to_string(),
            "ISBN checksum is invalid"
        );
    }
}
