//! ISBN-13 parsing and validation.

use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const LEN: usize = 13;

/// A validated ISBN-13.
///
/// Construct one with [`Isbn::parse`] (or `str::parse`). It displays as its
/// 13 digits with no hyphens.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn {
    /// ASCII digits, hyphens removed.
    digits: [u8; LEN],
}

/// Why a string could not be parsed as an ISBN-13.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum IsbnError {
    /// The input contained a character other than an ASCII digit or a hyphen.
    /// `index` is the byte offset of the character in the input.
    InvalidCharacter { character: char, index: usize },
    /// The input did not contain exactly 13 digits (hyphens are not counted).
    WrongLength { digits: usize },
    /// The input had 13 digits but the check digit did not match.
    BadChecksum,
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IsbnError::InvalidCharacter { character, index } => {
                write!(
                    f,
                    "invalid character {character:?} at index {index} in ISBN"
                )
            }
            IsbnError::WrongLength { digits } => {
                write!(f, "ISBN must have {LEN} digits, found {digits}")
            }
            IsbnError::BadChecksum => write!(f, "ISBN check digit is incorrect"),
        }
    }
}

impl std::error::Error for IsbnError {}

impl Isbn {
    /// Parses an ISBN-13 from 13 digits, optionally separated by hyphens in
    /// any positions (e.g. `978-0-306-40615-7`).
    ///
    /// Checks are applied in this order: invalid characters, then digit
    /// count, then checksum.
    pub fn parse(text: &str) -> Result<Isbn, IsbnError> {
        let mut digits = [0u8; LEN];
        let mut count = 0;
        for (index, character) in text.char_indices() {
            match character {
                '-' => {}
                '0'..='9' => {
                    if count < LEN {
                        digits[count] = character as u8;
                    }
                    count += 1;
                }
                _ => return Err(IsbnError::InvalidCharacter { character, index }),
            }
        }
        if count != LEN {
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
        // Only ASCII digits are ever stored.
        std::str::from_utf8(&self.digits).expect("ISBN digits are ASCII")
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Isbn {
    type Err = IsbnError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Isbn::parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn hyphenated_and_plain_forms_are_equal() {
        assert_eq!(
            Isbn::parse("978-0-306-40615-7").unwrap(),
            Isbn::parse("9780306406157").unwrap()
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
    }

    #[test]
    fn rejects_invalid_characters() {
        assert_eq!(
            Isbn::parse("978030640615X"),
            Err(IsbnError::InvalidCharacter {
                character: 'X',
                index: 12
            })
        );
        assert_eq!(
            Isbn::parse("978 0306406157"),
            Err(IsbnError::InvalidCharacter {
                character: ' ',
                index: 3
            })
        );
        // Non-ASCII digits are not accepted.
        assert!(matches!(
            Isbn::parse("978030640615٧"),
            Err(IsbnError::InvalidCharacter {
                character: '٧', ..
            })
        ));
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
    fn accepts_other_valid_isbns() {
        for text in ["9780000000002", "0000000000000", "9781861972712"] {
            assert!(Isbn::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn from_str_matches_parse() {
        let isbn: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(isbn, Isbn::parse("9780306406157").unwrap());
        assert_eq!(
            "bad".parse::<Isbn>().unwrap_err(),
            Isbn::parse("bad").unwrap_err()
        );
    }

    #[test]
    fn hash_and_clone() {
        use std::collections::HashSet;
        let a = Isbn::parse("9780306406157").unwrap();
        let b = Isbn::parse("978-0-306-40615-7").unwrap();
        let set: HashSet<Isbn> = [a.clone(), b].into_iter().collect();
        assert_eq!(set.len(), 1);
        assert!(set.contains(&a));
    }

    #[test]
    fn errors_display() {
        assert_eq!(
            IsbnError::WrongLength { digits: 3 }.to_string(),
            "ISBN must have 13 digits, found 3"
        );
    }
}
