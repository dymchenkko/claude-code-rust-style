//! ISBN-13 parsing and validation.

use std::fmt;
use std::str::FromStr;

/// A validated ISBN-13.
///
/// Construct one with [`Isbn::parse`] (or `str::parse`). Every `Isbn` value has
/// exactly 13 digits and a correct checksum. It displays as the 13 digits with
/// no hyphens, e.g. `9780306406157`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn {
    digits: [u8; 13],
}

/// Why a string could not be parsed as an [`Isbn`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum IsbnError {
    /// The input did not contain exactly 13 digits (hyphens are not counted).
    WrongLength {
        /// The number of digits found.
        digits: usize,
    },
    /// The input contained a character that is neither a digit nor a hyphen.
    InvalidCharacter {
        /// The offending character.
        character: char,
        /// Its byte offset in the input.
        position: usize,
    },
    /// The input had 13 digits but the check digit is wrong.
    BadChecksum,
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            IsbnError::WrongLength { digits } => {
                write!(f, "ISBN-13 must have 13 digits, found {digits}")
            }
            IsbnError::InvalidCharacter {
                character,
                position,
            } => write!(
                f,
                "invalid character {character:?} at position {position} in ISBN"
            ),
            IsbnError::BadChecksum => write!(f, "ISBN checksum is incorrect"),
        }
    }
}

impl std::error::Error for IsbnError {}

impl Isbn {
    /// Parses an ISBN-13 from 13 digits, optionally with hyphens anywhere.
    ///
    /// Checks are applied in this order: invalid characters, then length,
    /// then checksum; the first failure is reported.
    ///
    /// ```
    /// use bookshop::{Isbn, IsbnError};
    /// let isbn = Isbn::parse("978-0-306-40615-7").unwrap();
    /// assert_eq!(isbn.to_string(), "9780306406157");
    /// assert_eq!(Isbn::parse("9780306406158"), Err(IsbnError::BadChecksum));
    /// ```
    pub fn parse(text: &str) -> Result<Isbn, IsbnError> {
        let mut digits = Vec::with_capacity(13);
        for (position, character) in text.char_indices() {
            match character {
                '0'..='9' => digits.push(character as u8 - b'0'),
                '-' => {}
                _ => {
                    return Err(IsbnError::InvalidCharacter {
                        character,
                        position,
                    });
                }
            }
        }
        let digits: [u8; 13] = digits
            .try_into()
            .map_err(|d: Vec<u8>| IsbnError::WrongLength { digits: d.len() })?;

        let sum: u32 = digits
            .iter()
            .enumerate()
            .map(|(i, &d)| u32::from(d) * if i % 2 == 0 { 1 } else { 3 })
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(IsbnError::BadChecksum);
        }
        Ok(Isbn { digits })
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
        for d in self.digits {
            write!(f, "{d}")?;
        }
        Ok(())
    }
}
