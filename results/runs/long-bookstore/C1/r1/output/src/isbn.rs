//! ISBN-13 parsing and validation.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const ISBN_LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` can only be constructed through [`Isbn::parse`] (or
/// [`str::parse`]), so every value holds 13 digits with a valid checksum.
/// It displays as its 13 digits without hyphens.
///
/// Ordering compares the digits lexicographically, which is the same as
/// comparing the ISBNs as numbers.
///
/// # Examples
///
/// ```
/// use bookshop::Isbn;
///
/// let isbn = Isbn::parse("978-0-306-40615-7")?;
/// assert_eq!(isbn.to_string(), "9780306406157");
/// # Ok::<(), bookshop::ParseIsbnError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Isbn {
    /// Each element is a digit value in `0..=9`.
    digits: [u8; ISBN_LEN],
}

impl Isbn {
    /// Parses an ISBN-13 from `text`.
    ///
    /// `text` must consist of ASCII digits and hyphens only. Hyphens may
    /// appear in any position and are ignored. Exactly 13 digits must remain,
    /// and they must satisfy the ISBN-13 checksum: weighting the digits
    /// alternately 1 and 3 from the left, their sum is a multiple of 10.
    ///
    /// # Errors
    ///
    /// Checks are applied in this order, and the first failure is returned:
    ///
    /// * [`ParseIsbnError::InvalidCharacter`] if `text` contains a character
    ///   other than an ASCII digit or a hyphen (including whitespace).
    /// * [`ParseIsbnError::InvalidLength`] if the number of digits is not 13.
    /// * [`ParseIsbnError::InvalidChecksum`] if the checksum does not hold.
    pub fn parse(text: &str) -> Result<Self, ParseIsbnError> {
        let mut digits = Vec::with_capacity(ISBN_LEN);
        for (index, character) in text.char_indices() {
            match character {
                '-' => {}
                '0'..='9' => digits.push(character as u8 - b'0'),
                _ => {
                    return Err(ParseIsbnError::InvalidCharacter { character, index });
                }
            }
        }

        let digits: [u8; ISBN_LEN] =
            digits
                .try_into()
                .map_err(|digits: Vec<u8>| ParseIsbnError::InvalidLength {
                    digit_count: digits.len(),
                })?;

        if !checksum(&digits).is_multiple_of(10) {
            return Err(ParseIsbnError::InvalidChecksum);
        }
        Ok(Self { digits })
    }
}

/// Returns the weighted digit sum used by the ISBN-13 checksum.
fn checksum(digits: &[u8; ISBN_LEN]) -> u32 {
    digits
        .iter()
        .enumerate()
        .map(|(i, &digit)| {
            let weight = if i % 2 == 0 { 1 } else { 3 };
            u32::from(digit) * weight
        })
        .sum()
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for digit in &self.digits {
            write!(f, "{digit}")?;
        }
        Ok(())
    }
}

impl FromStr for Isbn {
    type Err = ParseIsbnError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::parse(text)
    }
}

/// The reason an ISBN failed to parse.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ParseIsbnError {
    /// The input did not contain exactly 13 digits (hyphens excluded).
    InvalidLength {
        /// The number of digits found.
        digit_count: usize,
    },
    /// The input contained a character that is neither a digit nor a hyphen.
    InvalidCharacter {
        /// The offending character.
        character: char,
        /// Byte offset of the character in the input.
        index: usize,
    },
    /// The input had 13 digits but the checksum did not hold.
    InvalidChecksum,
}

impl fmt::Display for ParseIsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLength { digit_count } => {
                write!(f, "ISBN must have {ISBN_LEN} digits, found {digit_count}")
            }
            Self::InvalidCharacter { character, index } => {
                write!(f, "invalid character {character:?} in ISBN at byte {index}")
            }
            Self::InvalidChecksum => write!(f, "ISBN checksum is invalid"),
        }
    }
}

impl Error for ParseIsbnError {}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn parses_plain_digits() {
        let isbn = Isbn::parse("9780306406157").unwrap();
        assert_eq!(isbn.to_string(), "9780306406157");
    }

    #[test]
    fn parses_with_standard_hyphens() {
        let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
        assert_eq!(isbn.to_string(), "9780306406157");
    }

    #[test]
    fn hyphens_in_any_position_are_ignored() {
        for text in [
            "-9780306406157",
            "9780306406157-",
            "97-80--306406-157",
            "9-7-8-0-3-0-6-4-0-6-1-5-7",
        ] {
            assert_eq!(
                Isbn::parse(text).unwrap().to_string(),
                "9780306406157",
                "input: {text}"
            );
        }
    }

    #[test]
    fn hyphenation_does_not_affect_equality() {
        assert_eq!(
            Isbn::parse("978-0-306-40615-7").unwrap(),
            Isbn::parse("9780306406157").unwrap()
        );
    }

    #[test]
    fn accepts_check_digit_zero() {
        assert!(Isbn::parse("9780000000040").is_ok());
        assert!(Isbn::parse("0000000000000").is_ok());
    }

    #[test]
    fn rejects_too_few_digits() {
        assert_eq!(
            Isbn::parse("978030640615"),
            Err(ParseIsbnError::InvalidLength { digit_count: 12 })
        );
    }

    #[test]
    fn rejects_too_many_digits() {
        assert_eq!(
            Isbn::parse("97803064061570"),
            Err(ParseIsbnError::InvalidLength { digit_count: 14 })
        );
    }

    #[test]
    fn rejects_empty_and_hyphen_only_input() {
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
    fn hyphens_do_not_count_toward_length() {
        assert_eq!(
            Isbn::parse("978-0-306-40615"),
            Err(ParseIsbnError::InvalidLength { digit_count: 12 })
        );
    }

    #[test]
    fn rejects_non_digit_characters() {
        assert_eq!(
            Isbn::parse("978030640615X"),
            Err(ParseIsbnError::InvalidCharacter {
                character: 'X',
                index: 12
            })
        );
    }

    #[test]
    fn rejects_whitespace() {
        assert_eq!(
            Isbn::parse(" 9780306406157"),
            Err(ParseIsbnError::InvalidCharacter {
                character: ' ',
                index: 0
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
    fn rejects_non_ascii_digits() {
        // U+0663 ARABIC-INDIC DIGIT THREE is numeric but not an ASCII digit.
        let text = "978\u{0663}306406157";
        assert_eq!(
            Isbn::parse(text),
            Err(ParseIsbnError::InvalidCharacter {
                character: '\u{0663}',
                index: 3
            })
        );
    }

    #[test]
    fn invalid_character_is_reported_before_length() {
        assert!(matches!(
            Isbn::parse("12a"),
            Err(ParseIsbnError::InvalidCharacter { character: 'a', .. })
        ));
    }

    #[test]
    fn rejects_bad_checksum() {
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
    fn detects_transposed_adjacent_digits() {
        // Swapping the 4th and 5th digits ("03" -> "30") changes the sum by 6.
        assert_eq!(
            Isbn::parse("9783006406157"),
            Err(ParseIsbnError::InvalidChecksum)
        );
    }

    #[test]
    fn from_str_matches_parse() {
        let parsed: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(parsed, Isbn::parse("9780306406157").unwrap());
        assert_eq!(
            "123".parse::<Isbn>(),
            Err(ParseIsbnError::InvalidLength { digit_count: 3 })
        );
    }

    #[test]
    fn clone_compare_and_hash() {
        let a = Isbn::parse("9780306406157").unwrap();
        let b = Isbn::parse("9781566199094").unwrap();
        let a_clone = a.clone();
        assert_eq!(a, a_clone);
        assert_ne!(a, b);
        assert!(a < b);

        let set: HashSet<Isbn> = [a, a_clone, b].into_iter().collect();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn errors_have_messages() {
        assert_eq!(
            ParseIsbnError::InvalidLength { digit_count: 3 }.to_string(),
            "ISBN must have 13 digits, found 3"
        );
        assert_eq!(
            ParseIsbnError::InvalidCharacter {
                character: 'x',
                index: 2
            }
            .to_string(),
            "invalid character 'x' in ISBN at byte 2"
        );
        assert_eq!(
            ParseIsbnError::InvalidChecksum.to_string(),
            "ISBN checksum is invalid"
        );
    }
}
