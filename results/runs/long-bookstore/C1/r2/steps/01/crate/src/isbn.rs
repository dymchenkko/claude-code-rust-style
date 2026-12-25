//! Parsing and representation of ISBN-13 identifiers.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// The number of digits in an ISBN-13.
const ISBN_LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` always holds exactly 13 ASCII digits with a valid checksum. It
/// displays as those digits without hyphens.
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
    /// The 13 ASCII digits, without hyphens.
    digits: String,
}

impl Isbn {
    /// Parses an ISBN-13 from `text`.
    ///
    /// The text must contain exactly 13 ASCII digits. Hyphens may appear
    /// anywhere and are ignored; any other character is rejected. Weighting
    /// the digits alternately 1 and 3 from the left, their sum must be a
    /// multiple of 10.
    ///
    /// # Errors
    ///
    /// Checks are applied in this order:
    ///
    /// - [`ParseIsbnError::InvalidCharacter`] if `text` contains a character
    ///   other than an ASCII digit or a hyphen.
    /// - [`ParseIsbnError::InvalidLength`] if `text` does not contain exactly
    ///   13 digits.
    /// - [`ParseIsbnError::InvalidChecksum`] if the checksum does not hold.
    pub fn parse(text: &str) -> Result<Self, ParseIsbnError> {
        let mut digits = String::with_capacity(ISBN_LEN);
        for (index, character) in text.char_indices() {
            match character {
                '0'..='9' => digits.push(character),
                '-' => {}
                _ => return Err(ParseIsbnError::InvalidCharacter { character, index }),
            }
        }

        if digits.len() != ISBN_LEN {
            return Err(ParseIsbnError::InvalidLength {
                digit_count: digits.len(),
            });
        }

        let sum: u32 = digits
            .bytes()
            .enumerate()
            .map(|(position, byte)| {
                let value = u32::from(byte - b'0');
                if position.is_multiple_of(2) {
                    value
                } else {
                    value * 3
                }
            })
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(ParseIsbnError::InvalidChecksum);
        }

        Ok(Self { digits })
    }

    /// Returns the 13 digits of this ISBN, without hyphens.
    pub fn as_str(&self) -> &str {
        &self.digits
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.digits)
    }
}

impl FromStr for Isbn {
    type Err = ParseIsbnError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// The reason text could not be parsed as an [`Isbn`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseIsbnError {
    /// The text contained a character that is neither an ASCII digit nor a
    /// hyphen.
    InvalidCharacter {
        /// The offending character.
        character: char,
        /// The byte offset of the character within the input text.
        index: usize,
    },
    /// The text did not contain exactly 13 digits.
    InvalidLength {
        /// The number of digits found, ignoring hyphens.
        digit_count: usize,
    },
    /// The text had 13 digits, but the checksum did not hold.
    InvalidChecksum,
}

impl fmt::Display for ParseIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCharacter { character, index } => {
                write!(f, "invalid character {character:?} at byte {index} in ISBN")
            }
            Self::InvalidLength { digit_count } => {
                write!(f, "ISBN must have {ISBN_LEN} digits, found {digit_count}")
            }
            Self::InvalidChecksum => f.write_str("ISBN checksum is invalid"),
        }
    }
}

impl Error for ParseIsbnError {}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashSet;

    #[test]
    fn parse_accepts_plain_digits() {
        let isbn = Isbn::parse("9780306406157").unwrap();
        assert_eq!(isbn.as_str(), "9780306406157");
    }

    #[test]
    fn parse_accepts_hyphens_in_any_position() {
        for text in [
            "978-0-306-40615-7",
            "-9780306406157-",
            "97803064061-57",
            "9--7-8-0-3-0-6-4-0-6-1-5-7",
        ] {
            let isbn = Isbn::parse(text).unwrap();
            assert_eq!(isbn.as_str(), "9780306406157", "input: {text}");
        }
    }

    #[test]
    fn parse_accepts_other_valid_isbns() {
        assert!(Isbn::parse("978-3-16-148410-0").is_ok());
        assert!(Isbn::parse("979-10-90636-07-1").is_ok());
        assert!(Isbn::parse("0000000000000").is_ok());
    }

    #[test]
    fn parse_rejects_too_few_digits() {
        assert_eq!(
            Isbn::parse("978030640615"),
            Err(ParseIsbnError::InvalidLength { digit_count: 12 })
        );
    }

    #[test]
    fn parse_rejects_too_many_digits() {
        assert_eq!(
            Isbn::parse("97803064061570"),
            Err(ParseIsbnError::InvalidLength { digit_count: 14 })
        );
    }

    #[test]
    fn parse_rejects_empty_and_hyphen_only_input() {
        assert_eq!(
            Isbn::parse(""),
            Err(ParseIsbnError::InvalidLength { digit_count: 0 })
        );
        assert_eq!(
            Isbn::parse("---"),
            Err(ParseIsbnError::InvalidLength { digit_count: 0 })
        );
    }

    #[test]
    fn parse_does_not_count_hyphens_toward_length() {
        // 12 digits plus a hyphen is 13 characters but still too short.
        assert_eq!(
            Isbn::parse("978-030640615"),
            Err(ParseIsbnError::InvalidLength { digit_count: 12 })
        );
    }

    #[test]
    fn parse_rejects_non_digit_characters() {
        assert_eq!(
            Isbn::parse("978030640615X"),
            Err(ParseIsbnError::InvalidCharacter {
                character: 'X',
                index: 12
            })
        );
        assert_eq!(
            Isbn::parse("978 0 306 40615 7"),
            Err(ParseIsbnError::InvalidCharacter {
                character: ' ',
                index: 3
            })
        );
    }

    #[test]
    fn parse_rejects_non_ascii_digits() {
        // U+0663 ARABIC-INDIC DIGIT THREE is a Unicode digit but not ASCII.
        assert_eq!(
            Isbn::parse("978\u{0663}306406157"),
            Err(ParseIsbnError::InvalidCharacter {
                character: '\u{0663}',
                index: 3
            })
        );
    }

    #[test]
    fn parse_reports_invalid_character_before_length() {
        assert!(matches!(
            Isbn::parse("12a"),
            Err(ParseIsbnError::InvalidCharacter { character: 'a', .. })
        ));
    }

    #[test]
    fn parse_rejects_bad_checksum() {
        assert_eq!(
            Isbn::parse("9780306406158"),
            Err(ParseIsbnError::InvalidChecksum)
        );
        assert_eq!(
            Isbn::parse("978-0-306-40615-0"),
            Err(ParseIsbnError::InvalidChecksum)
        );
    }

    #[test]
    fn parse_rejects_swapped_adjacent_digits() {
        // Swapping 0 and 3 changes the weighted sum, so the checksum fails.
        assert_eq!(
            Isbn::parse("9783006406157"),
            Err(ParseIsbnError::InvalidChecksum)
        );
    }

    #[test]
    fn display_prints_digits_without_hyphens() {
        let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
        assert_eq!(isbn.to_string(), "9780306406157");
    }

    #[test]
    fn from_str_matches_parse() {
        let isbn: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(isbn, Isbn::parse("9780306406157").unwrap());
        assert!("bad".parse::<Isbn>().is_err());
    }

    #[test]
    fn isbns_compare_equal_regardless_of_hyphenation() {
        let plain = Isbn::parse("9780306406157").unwrap();
        let hyphenated = Isbn::parse("978-0-306-40615-7").unwrap();
        assert_eq!(plain, hyphenated);

        let set: HashSet<Isbn> = [plain.clone(), hyphenated].into_iter().collect();
        assert_eq!(set.len(), 1);
        assert!(set.contains(&plain));
    }

    #[test]
    fn isbns_order_by_digits() {
        let lower = Isbn::parse("978-0-306-40615-7").unwrap();
        let higher = Isbn::parse("978-3-16-148410-0").unwrap();
        assert!(lower < higher);
    }

    #[test]
    fn errors_have_readable_messages() {
        assert_eq!(
            ParseIsbnError::InvalidLength { digit_count: 12 }.to_string(),
            "ISBN must have 13 digits, found 12"
        );
        assert_eq!(
            ParseIsbnError::InvalidCharacter {
                character: 'X',
                index: 4
            }
            .to_string(),
            "invalid character 'X' at byte 4 in ISBN"
        );
        assert_eq!(
            ParseIsbnError::InvalidChecksum.to_string(),
            "ISBN checksum is invalid"
        );
    }
}
