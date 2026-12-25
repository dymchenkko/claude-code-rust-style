//! ISBN-13 parsing and validation.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` always holds exactly 13 ASCII digits whose checksum is valid:
/// weighting the digits alternately 1 and 3 from the left, their sum is a
/// multiple of 10. Hyphens accepted by [`Isbn::parse`] are not retained, so
/// `978-0-306-40615-7` and `9780306406157` are the same `Isbn`.
///
/// `Isbn` displays as its 13 digits without hyphens. Ordering is by digits,
/// which matches numeric order.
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
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Isbn([u8; LEN]);

impl Isbn {
    /// Parses an ISBN-13 from `text`, ignoring hyphens.
    ///
    /// Hyphens may appear anywhere and in any number; every other character
    /// must be an ASCII digit. No other normalization (such as trimming
    /// whitespace) is performed.
    ///
    /// # Errors
    ///
    /// Returns an [`IsbnError`] when
    ///
    /// - `text` contains a character that is neither a digit nor a hyphen
    ///   ([`IsbnError::is_invalid_char`]); this is checked first,
    /// - the number of digits is not 13 ([`IsbnError::is_invalid_length`]),
    /// - the checksum does not hold ([`IsbnError::is_invalid_checksum`]).
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::Isbn;
    ///
    /// assert!(Isbn::parse("978-0-306-40615-7").is_ok());
    /// assert!(Isbn::parse("978-0-306-40615-8").unwrap_err().is_invalid_checksum());
    /// assert!(Isbn::parse("978-0-306").unwrap_err().is_invalid_length());
    /// assert!(Isbn::parse("978 0 306 40615 7").unwrap_err().is_invalid_char());
    /// ```
    pub fn parse(text: impl AsRef<str>) -> Result<Self, IsbnError> {
        let text = text.as_ref();
        let mut digits = [0_u8; LEN];
        let mut count = 0_usize;

        for (index, ch) in text.char_indices() {
            match ch {
                '-' => {}
                '0'..='9' => {
                    if let Some(slot) = digits.get_mut(count) {
                        // `ch` is an ASCII digit, so this cast is lossless.
                        *slot = ch as u8;
                    }
                    count += 1;
                }
                _ => return Err(IsbnError::new(ErrorKind::Char { ch, index })),
            }
        }

        if count != LEN {
            return Err(IsbnError::new(ErrorKind::Length { digits: count }));
        }

        let sum: u32 = digits
            .iter()
            .zip([1, 3].into_iter().cycle())
            .map(|(&d, weight)| u32::from(d - b'0') * weight)
            .sum();
        if sum % 10 != 0 {
            return Err(IsbnError::new(ErrorKind::Checksum));
        }

        Ok(Self(digits))
    }

    /// Returns the 13 digits as a string slice, without hyphens.
    #[must_use]
    #[expect(
        clippy::missing_panics_doc,
        reason = "cannot panic: construction guarantees ASCII digits"
    )]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("Isbn invariant: holds only ASCII digits")
    }
}

impl fmt::Display for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl fmt::Debug for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Isbn").field(&self.as_str()).finish()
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

impl AsRef<str> for Isbn {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    Char { ch: char, index: usize },
    Length { digits: usize },
    Checksum,
}

/// Error returned when text is not a valid ISBN-13.
///
/// Use [`is_invalid_char`](Self::is_invalid_char),
/// [`is_invalid_length`](Self::is_invalid_length) and
/// [`is_invalid_checksum`](Self::is_invalid_checksum) to find out what went wrong.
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

    /// Returns `true` if the text contained a character other than a digit or hyphen.
    #[must_use]
    pub fn is_invalid_char(&self) -> bool {
        matches!(self.kind, ErrorKind::Char { .. })
    }

    /// Returns `true` if the text did not contain exactly 13 digits.
    #[must_use]
    pub fn is_invalid_length(&self) -> bool {
        matches!(self.kind, ErrorKind::Length { .. })
    }

    /// Returns `true` if the 13 digits failed the checksum.
    #[must_use]
    pub fn is_invalid_checksum(&self) -> bool {
        matches!(self.kind, ErrorKind::Checksum)
    }

    /// Returns the offending character and its byte offset, for invalid-character errors.
    #[must_use]
    pub fn invalid_char(&self) -> Option<(char, usize)> {
        match self.kind {
            ErrorKind::Char { ch, index } => Some((ch, index)),
            _ => None,
        }
    }

    /// Returns the number of digits found, for invalid-length errors.
    #[must_use]
    pub fn digit_count(&self) -> Option<usize> {
        match self.kind {
            ErrorKind::Length { digits } => Some(digits),
            _ => None,
        }
    }
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::Char { ch, index } => {
                write!(f, "invalid character {ch:?} at byte {index} in ISBN")?;
            }
            ErrorKind::Length { digits } => {
                write!(f, "ISBN must have {LEN} digits, found {digits}")?;
            }
            ErrorKind::Checksum => f.write_str("ISBN checksum is invalid")?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for IsbnError {}
