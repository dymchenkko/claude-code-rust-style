//! ISBN-13 parsing and validation.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const LEN: usize = 13;

/// A validated ISBN-13.
///
/// Stored as its 13 digits with any hyphens removed, so two ISBNs written with
/// different hyphenation compare (and hash) equal. Displays as the bare 13 digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn {
    /// ASCII digits `b'0'..=b'9'`.
    digits: [u8; LEN],
}

/// Why a string could not be parsed as an ISBN-13.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum IsbnError {
    /// The input contained a character that is neither an ASCII digit nor a hyphen.
    /// `position` is the zero-based character index within the input.
    InvalidCharacter { character: char, position: usize },
    /// The input did not contain exactly 13 digits (hyphens are not counted).
    WrongLength { digits: usize },
    /// The digits are well-formed but the check digit does not match.
    BadChecksum,
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IsbnError::InvalidCharacter {
                character,
                position,
            } => write!(
                f,
                "invalid character {character:?} at position {position} in ISBN"
            ),
            IsbnError::WrongLength { digits } => {
                write!(f, "ISBN must have {LEN} digits, found {digits}")
            }
            IsbnError::BadChecksum => write!(f, "ISBN check digit is incorrect"),
        }
    }
}

impl Error for IsbnError {}

impl Isbn {
    /// Parses an ISBN-13 from 13 digits, optionally with hyphens in any positions.
    ///
    /// Errors are checked in this order: invalid characters, then length, then checksum.
    /// No other characters (including whitespace) are accepted.
    pub fn parse(text: &str) -> Result<Isbn, IsbnError> {
        let mut digits = [0u8; LEN];
        let mut count = 0usize;
        for (position, character) in text.chars().enumerate() {
            match character {
                '-' => {}
                '0'..='9' => {
                    if count < LEN {
                        digits[count] = character as u8;
                    }
                    count += 1;
                }
                _ => {
                    return Err(IsbnError::InvalidCharacter {
                        character,
                        position,
                    });
                }
            }
        }
        if count != LEN {
            return Err(IsbnError::WrongLength { digits: count });
        }
        let sum: u32 = digits
            .iter()
            .enumerate()
            .map(|(i, d)| u32::from(d - b'0') * if i % 2 == 0 { 1 } else { 3 })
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
        f.pad(self.as_str())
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
    use std::collections::HashSet;

    #[test]
    fn parses_plain_digits() {
        let isbn = Isbn::parse("9780306406157").unwrap();
        assert_eq!(isbn.to_string(), "9780306406157");
    }

    #[test]
    fn parses_hyphenated_and_prints_without_hyphens() {
        let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
        assert_eq!(isbn.to_string(), "9780306406157");
        assert_eq!(isbn.as_str(), "9780306406157");
    }

    #[test]
    fn hyphens_in_any_position() {
        for text in [
            "-9780306406157",
            "9780306406157-",
            "97803064--06157",
            "9-7-8-0-3-0-6-4-0-6-1-5-7",
        ] {
            assert_eq!(
                Isbn::parse(text).unwrap().as_str(),
                "9780306406157",
                "{text}"
            );
        }
    }

    #[test]
    fn other_valid_isbns() {
        for text in ["978-3-16-148410-0", "9780262033848", "979-10-90636-07-1"] {
            assert!(Isbn::parse(text).is_ok(), "{text}");
        }
    }

    #[test]
    fn rejects_wrong_length() {
        assert_eq!(Isbn::parse(""), Err(IsbnError::WrongLength { digits: 0 }));
        assert_eq!(
            Isbn::parse("---"),
            Err(IsbnError::WrongLength { digits: 0 })
        );
        assert_eq!(
            Isbn::parse("978030640615"),
            Err(IsbnError::WrongLength { digits: 12 })
        );
        assert_eq!(
            Isbn::parse("97803064061570"),
            Err(IsbnError::WrongLength { digits: 14 })
        );
        // A valid ISBN-10 is not accepted.
        assert_eq!(
            Isbn::parse("0-306-40615-2"),
            Err(IsbnError::WrongLength { digits: 10 })
        );
    }

    #[test]
    fn rejects_invalid_characters() {
        assert_eq!(
            Isbn::parse("978030640615X"),
            Err(IsbnError::InvalidCharacter {
                character: 'X',
                position: 12
            })
        );
        assert_eq!(
            Isbn::parse(" 9780306406157"),
            Err(IsbnError::InvalidCharacter {
                character: ' ',
                position: 0
            })
        );
        assert_eq!(
            Isbn::parse("978 0306406157"),
            Err(IsbnError::InvalidCharacter {
                character: ' ',
                position: 3
            })
        );
        // Non-ASCII digits are rejected; position counts characters, not bytes.
        assert_eq!(
            Isbn::parse("é978030640615٧"),
            Err(IsbnError::InvalidCharacter {
                character: 'é',
                position: 0
            })
        );
        assert_eq!(
            Isbn::parse("978030640615٧"),
            Err(IsbnError::InvalidCharacter {
                character: '٧',
                position: 12
            })
        );
    }

    #[test]
    fn invalid_character_reported_before_length() {
        assert!(matches!(
            Isbn::parse("12a"),
            Err(IsbnError::InvalidCharacter { .. })
        ));
    }

    #[test]
    fn rejects_bad_checksum() {
        assert_eq!(Isbn::parse("9780306406158"), Err(IsbnError::BadChecksum));
        assert_eq!(
            Isbn::parse("978-0-306-40615-0"),
            Err(IsbnError::BadChecksum)
        );
        // Transposed adjacent digits.
        assert_eq!(Isbn::parse("9780360406157"), Err(IsbnError::BadChecksum));
    }

    #[test]
    fn equality_and_hash_ignore_hyphenation() {
        let a = Isbn::parse("978-0-306-40615-7").unwrap();
        let b = Isbn::parse("9780306406157").unwrap();
        let c = Isbn::parse("978-3-16-148410-0").unwrap();
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(a.clone(), a);
        let set: HashSet<Isbn> = [a, b, c].into_iter().collect();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn from_str_matches_parse() {
        let isbn: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(isbn, Isbn::parse("9780306406157").unwrap());
        assert_eq!(
            "bad".parse::<Isbn>(),
            Err(IsbnError::InvalidCharacter {
                character: 'b',
                position: 0
            })
        );
    }

    #[test]
    fn errors_display() {
        assert_eq!(
            IsbnError::BadChecksum.to_string(),
            "ISBN check digit is incorrect"
        );
        assert_eq!(
            IsbnError::WrongLength { digits: 12 }.to_string(),
            "ISBN must have 13 digits, found 12"
        );
    }
}
