//! Parsing and validation of ISBN-13 identifiers.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

/// The number of digits in an ISBN-13.
const ISBN_LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` can only be constructed through [`Isbn::parse`] (or
/// [`str::parse`]), so every value holds exactly 13 ASCII digits with a valid
/// checksum. It displays as those 13 digits, without hyphens.
///
/// Ordering compares the digits lexicographically, which is the same as
/// comparing them numerically.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn {
    // Invariant: exactly `ISBN_LEN` ASCII digits with a valid checksum.
    digits: String,
}

impl Isbn {
    /// Parses an ISBN-13 from `text`.
    ///
    /// The input must contain exactly 13 ASCII digits. Hyphens may appear
    /// anywhere and are ignored; no other characters (including whitespace)
    /// are allowed. The digits, weighted alternately 1 and 3 from the left,
    /// must sum to a multiple of 10.
    ///
    /// # Errors
    ///
    /// Checks are applied in this order, and the first failure is returned:
    ///
    /// - [`IsbnError::InvalidCharacter`] if `text` contains anything other
    ///   than ASCII digits and hyphens.
    /// - [`IsbnError::WrongLength`] if there are not exactly 13 digits.
    /// - [`IsbnError::BadChecksum`] if the checksum does not hold.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::Isbn;
    ///
    /// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    /// assert_eq!(isbn.to_string(), "9780306406157");
    /// ```
    pub fn parse(text: &str) -> Result<Self, IsbnError> {
        let mut digits = String::with_capacity(ISBN_LEN);
        for (position, character) in text.chars().enumerate() {
            match character {
                '0'..='9' => digits.push(character),
                '-' => {}
                _ => return Err(IsbnError::InvalidCharacter { character, position }),
            }
        }
        if digits.len() != ISBN_LEN {
            return Err(IsbnError::WrongLength { digits: digits.len() });
        }
        let sum: u32 = digits
            .bytes()
            .enumerate()
            .map(|(i, b)| {
                let digit = u32::from(b - b'0');
                if i % 2 == 0 { digit } else { 3 * digit }
            })
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(IsbnError::BadChecksum);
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
    type Err = IsbnError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

/// The reason an ISBN failed to parse.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum IsbnError {
    /// The input did not contain exactly 13 digits.
    WrongLength {
        /// The number of digits found, excluding hyphens.
        digits: usize,
    },
    /// The input contained a character that is neither an ASCII digit nor a
    /// hyphen.
    InvalidCharacter {
        /// The offending character.
        character: char,
        /// The zero-based index of the character in the input, counted in
        /// `char`s.
        position: usize,
    },
    /// The digits were well formed but the checksum did not hold.
    BadChecksum,
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WrongLength { digits } => {
                write!(f, "ISBN must have {ISBN_LEN} digits, found {digits}")
            }
            Self::InvalidCharacter { character, position } => {
                write!(f, "invalid character {character:?} at position {position} in ISBN")
            }
            Self::BadChecksum => f.write_str("ISBN checksum is invalid"),
        }
    }
}

impl Error for IsbnError {}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn parses_plain_digits() {
        let isbn = Isbn::parse("9780306406157").unwrap();
        assert_eq!(isbn.as_str(), "9780306406157");
    }

    #[test]
    fn parses_with_hyphens_in_any_position() {
        for text in [
            "978-0-306-40615-7",
            "-9780306406157-",
            "9--7803064061-57",
            "9-7-8-0-3-0-6-4-0-6-1-5-7",
        ] {
            let isbn = Isbn::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"));
            assert_eq!(isbn.as_str(), "9780306406157", "input {text}");
        }
    }

    #[test]
    fn displays_digits_without_hyphens() {
        let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
        assert_eq!(isbn.to_string(), "9780306406157");
    }

    #[test]
    fn parses_via_from_str() {
        let isbn: Isbn = "978-0-306-40615-7".parse().unwrap();
        assert_eq!(isbn, Isbn::parse("9780306406157").unwrap());
    }

    #[test]
    fn accepts_other_valid_isbns() {
        // Checksum digit of 0, and a 979 prefix.
        for text in ["9780000000002", "9791234567896", "0000000000000"] {
            assert!(Isbn::parse(text).is_ok(), "input {text}");
        }
    }

    #[test]
    fn rejects_bad_checksum() {
        assert_eq!(Isbn::parse("9780306406158"), Err(IsbnError::BadChecksum));
        assert_eq!(Isbn::parse("978-0-306-40615-0"), Err(IsbnError::BadChecksum));
    }

    #[test]
    fn rejects_swapped_adjacent_digits() {
        // Weighting by 1 and 3 catches most transpositions.
        assert_eq!(Isbn::parse("9780360406157"), Err(IsbnError::BadChecksum));
    }

    #[test]
    fn rejects_wrong_length() {
        assert_eq!(Isbn::parse("978030640615"), Err(IsbnError::WrongLength { digits: 12 }));
        assert_eq!(Isbn::parse("97803064061570"), Err(IsbnError::WrongLength { digits: 14 }));
        assert_eq!(Isbn::parse(""), Err(IsbnError::WrongLength { digits: 0 }));
        assert_eq!(Isbn::parse("-------------"), Err(IsbnError::WrongLength { digits: 0 }));
    }

    #[test]
    fn rejects_isbn_10() {
        assert_eq!(Isbn::parse("0-306-40615-2"), Err(IsbnError::WrongLength { digits: 10 }));
    }

    #[test]
    fn rejects_invalid_characters() {
        assert_eq!(
            Isbn::parse("978030640615X"),
            Err(IsbnError::InvalidCharacter { character: 'X', position: 12 })
        );
        assert_eq!(
            Isbn::parse("978 0306406157"),
            Err(IsbnError::InvalidCharacter { character: ' ', position: 3 })
        );
        assert_eq!(
            Isbn::parse(" 9780306406157"),
            Err(IsbnError::InvalidCharacter { character: ' ', position: 0 })
        );
    }

    #[test]
    fn rejects_non_ascii_digits() {
        // Arabic-Indic digit three; position is counted in chars, not bytes.
        assert_eq!(
            Isbn::parse("é٣"),
            Err(IsbnError::InvalidCharacter { character: 'é', position: 0 })
        );
        assert_eq!(
            Isbn::parse("978٣"),
            Err(IsbnError::InvalidCharacter { character: '٣', position: 3 })
        );
    }

    #[test]
    fn invalid_character_takes_precedence_over_length() {
        assert_eq!(
            Isbn::parse("12a"),
            Err(IsbnError::InvalidCharacter { character: 'a', position: 2 })
        );
    }

    #[test]
    fn equal_isbns_compare_and_hash_equal() {
        let a = Isbn::parse("978-0-306-40615-7").unwrap();
        let b = Isbn::parse("9780306406157").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.clone(), b);
        let set: HashSet<Isbn> = [a, b].into_iter().collect();
        assert_eq!(set.len(), 1);
    }

    #[test]
    fn isbns_are_ordered_numerically() {
        let low = Isbn::parse("9780000000002").unwrap();
        let high = Isbn::parse("9780306406157").unwrap();
        assert!(low < high);
    }

    #[test]
    fn errors_have_messages() {
        assert_eq!(
            IsbnError::WrongLength { digits: 12 }.to_string(),
            "ISBN must have 13 digits, found 12"
        );
        assert_eq!(
            IsbnError::InvalidCharacter { character: 'X', position: 4 }.to_string(),
            "invalid character 'X' at position 4 in ISBN"
        );
        assert_eq!(IsbnError::BadChecksum.to_string(), "ISBN checksum is invalid");
    }
}
