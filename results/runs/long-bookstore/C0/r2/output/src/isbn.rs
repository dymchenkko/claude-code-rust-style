//! ISBN-13 parsing and validation.

use std::fmt;
use std::str::FromStr;

/// A validated ISBN-13.
///
/// Stored as its 13 digits with hyphens removed; two ISBNs written with
/// different hyphenation compare equal. Ordering is lexicographic on the digits.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Isbn {
    // Invariant: exactly 13 ASCII digits with a valid checksum.
    digits: [u8; 13],
}

/// Why a string could not be parsed as an ISBN-13.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IsbnError {
    /// A character other than a digit or hyphen was found.
    InvalidCharacter {
        /// The offending character.
        ch: char,
        /// Its byte offset in the input.
        position: usize,
    },
    /// After removing hyphens, the input did not have exactly 13 digits.
    WrongLength {
        /// The number of digits found.
        digits: usize,
    },
    /// The 13 digits do not satisfy the ISBN-13 checksum.
    BadChecksum,
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IsbnError::InvalidCharacter { ch, position } => {
                write!(f, "invalid character {ch:?} at position {position} in ISBN")
            }
            IsbnError::WrongLength { digits } => {
                write!(f, "ISBN must have 13 digits, found {digits}")
            }
            IsbnError::BadChecksum => write!(f, "ISBN checksum is invalid"),
        }
    }
}

impl std::error::Error for IsbnError {}

impl Isbn {
    /// Parses an ISBN-13 from 13 digits, optionally with hyphens anywhere.
    ///
    /// Errors are checked in this order: invalid characters, then length,
    /// then checksum.
    pub fn parse(text: &str) -> Result<Isbn, IsbnError> {
        let mut digits = [0u8; 13];
        let mut count = 0usize;
        for (position, ch) in text.char_indices() {
            match ch {
                '-' => {}
                '0'..='9' => {
                    if count < 13 {
                        digits[count] = ch as u8;
                    }
                    count += 1;
                }
                _ => return Err(IsbnError::InvalidCharacter { ch, position }),
            }
        }
        if count != 13 {
            return Err(IsbnError::WrongLength { digits: count });
        }
        let sum: u32 = digits
            .iter()
            .enumerate()
            .map(|(i, &d)| u32::from(d - b'0') * if i % 2 == 0 { 1 } else { 3 })
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(IsbnError::BadChecksum);
        }
        Ok(Isbn { digits })
    }

    /// The 13 digits, without hyphens.
    pub fn as_str(&self) -> &str {
        // Invariant guarantees ASCII digits.
        std::str::from_utf8(&self.digits).expect("ISBN digits are ASCII")
    }
}

impl FromStr for Isbn {
    type Err = IsbnError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Isbn::parse(s)
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Isbn({})", self.as_str())
    }
}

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
            "978-0306406157",
            "-9780306406157-",
            "9-7-8-0-3-0-6-4-0-6-1-5-7",
            "978--0306406157",
        ] {
            let isbn = Isbn::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(isbn.to_string(), "9780306406157", "{text}");
        }
    }

    #[test]
    fn hyphenation_does_not_affect_equality_or_hash() {
        let a = Isbn::parse("978-0-306-40615-7").unwrap();
        let b = Isbn::parse("9780306406157").unwrap();
        assert_eq!(a, b);
        let set: HashSet<Isbn> = [a, b].into_iter().collect();
        assert_eq!(set.len(), 1);
        assert_eq!(a.clone(), b);
    }

    #[test]
    fn other_valid_isbns() {
        // Checksum digit 0 and other real-world ISBNs.
        for text in ["9780000000002", "978-3-16-148410-0", "9781861972712"] {
            assert!(Isbn::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn rejects_bad_checksum() {
        assert_eq!(Isbn::parse("9780306406158"), Err(IsbnError::BadChecksum));
        assert_eq!(
            Isbn::parse("978-0-306-40615-0"),
            Err(IsbnError::BadChecksum)
        );
    }

    #[test]
    fn rejects_wrong_length() {
        assert_eq!(
            Isbn::parse("978030640615"),
            Err(IsbnError::WrongLength { digits: 12 })
        );
        assert_eq!(
            Isbn::parse("97803064061570"),
            Err(IsbnError::WrongLength { digits: 14 })
        );
        assert_eq!(Isbn::parse(""), Err(IsbnError::WrongLength { digits: 0 }));
        assert_eq!(
            Isbn::parse("---"),
            Err(IsbnError::WrongLength { digits: 0 })
        );
        // ISBN-10 is not accepted.
        assert_eq!(
            Isbn::parse("0-306-40615-2"),
            Err(IsbnError::WrongLength { digits: 10 })
        );
    }

    #[test]
    fn rejects_invalid_characters() {
        assert_eq!(
            Isbn::parse("978 0306406157"),
            Err(IsbnError::InvalidCharacter {
                ch: ' ',
                position: 3
            })
        );
        assert_eq!(
            Isbn::parse("978030640615X"),
            Err(IsbnError::InvalidCharacter {
                ch: 'X',
                position: 12
            })
        );
        // Non-ASCII digits are not digits for ISBN purposes.
        assert!(matches!(
            Isbn::parse("978030640615٧"),
            Err(IsbnError::InvalidCharacter { ch: '٧', .. })
        ));
    }

    #[test]
    fn invalid_character_reported_before_length() {
        assert!(matches!(
            Isbn::parse("12a"),
            Err(IsbnError::InvalidCharacter {
                ch: 'a',
                position: 2
            })
        ));
    }

    #[test]
    fn from_str_works() {
        let isbn: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(isbn.as_str(), "9780306406157");
    }

    #[test]
    fn errors_display() {
        assert!(IsbnError::BadChecksum.to_string().contains("checksum"));
        assert!(
            IsbnError::WrongLength { digits: 3 }
                .to_string()
                .contains('3')
        );
    }
}
