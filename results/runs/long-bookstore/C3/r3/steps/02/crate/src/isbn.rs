//! ISBN-13 parsing and validation.

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt;
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const DIGITS: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` always holds exactly 13 ASCII digits with a valid checksum. It
/// displays as those 13 digits without hyphens, and orders and compares by
/// that digit string.
///
/// # Examples
///
/// ```
/// use bookshop::Isbn;
///
/// let a = Isbn::parse("978-0-306-40615-7").unwrap();
/// let b: Isbn = "9780306406157".parse().unwrap();
/// assert_eq!(a, b);
/// assert_eq!(a.as_str(), "9780306406157");
/// ```
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Isbn([u8; DIGITS]);

impl Isbn {
    /// Parses an ISBN-13 from `text`, ignoring hyphens anywhere in the input.
    ///
    /// After removing hyphens, the input must consist of exactly 13 ASCII
    /// digits. Weighting the digits alternately 1 and 3 starting from the
    /// left, their weighted sum must be a multiple of 10.
    ///
    /// # Errors
    ///
    /// Returns an [`IsbnError`] if
    ///
    /// - `text` contains a character other than an ASCII digit or `-`
    ///   ([`IsbnError::is_invalid_char`]),
    /// - the number of digits is not 13 ([`IsbnError::is_wrong_length`]), or
    /// - the checksum does not hold ([`IsbnError::is_bad_checksum`]).
    ///
    /// Invalid characters are reported before length, and length before the
    /// checksum.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::Isbn;
    ///
    /// assert!(Isbn::parse("978-0306406157").is_ok());
    /// assert!(Isbn::parse("9780306406158").unwrap_err().is_bad_checksum());
    /// assert!(Isbn::parse("978030640615").unwrap_err().is_wrong_length());
    /// assert!(Isbn::parse("978 0306406157").unwrap_err().is_invalid_char());
    /// ```
    pub fn parse(text: impl AsRef<str>) -> Result<Self, IsbnError> {
        let text = text.as_ref();

        if let Some((position, ch)) = text
            .chars()
            .enumerate()
            .find(|&(_, c)| !c.is_ascii_digit() && c != '-')
        {
            return Err(IsbnError::new(ErrorKind::InvalidChar { ch, position }));
        }

        let mut digits = [0_u8; DIGITS];
        let mut count = 0_usize;
        for b in text.bytes().filter(u8::is_ascii_digit) {
            if let Some(slot) = digits.get_mut(count) {
                *slot = b;
            }
            count += 1;
        }
        if count != DIGITS {
            return Err(IsbnError::new(ErrorKind::WrongLength { digits: count }));
        }

        let sum: u32 = digits
            .iter()
            .zip([1, 3].into_iter().cycle())
            .map(|(&d, weight)| u32::from(d - b'0') * weight)
            .sum();
        if sum % 10 != 0 {
            return Err(IsbnError::new(ErrorKind::BadChecksum));
        }

        Ok(Self(digits))
    }

    /// Returns the 13 digits of this ISBN, without hyphens.
    ///
    /// # Panics
    ///
    /// Only if the internal invariant that an `Isbn` holds ASCII digits is
    /// broken, which would be a bug in this crate.
    #[must_use]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0).expect("Isbn holds only ASCII digits by construction")
    }
}

impl fmt::Debug for Isbn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Isbn").field(&self.as_str()).finish()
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
    InvalidChar { ch: char, position: usize },
    WrongLength { digits: usize },
    BadChecksum,
}

/// The error returned when text is not a valid ISBN-13.
///
/// Use the `is_*` methods to find out which validation step failed.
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

    /// Returns `true` if the input contained a character other than a digit or `-`.
    #[must_use]
    pub fn is_invalid_char(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidChar { .. })
    }

    /// Returns `true` if the input did not contain exactly 13 digits.
    #[must_use]
    pub fn is_wrong_length(&self) -> bool {
        matches!(self.kind, ErrorKind::WrongLength { .. })
    }

    /// Returns `true` if the input had 13 digits but an incorrect check digit.
    #[must_use]
    pub fn is_bad_checksum(&self) -> bool {
        matches!(self.kind, ErrorKind::BadChecksum)
    }

    /// Returns the first invalid character and its zero-based character index.
    ///
    /// Returns `None` unless [`is_invalid_char`](Self::is_invalid_char) is `true`.
    #[must_use]
    pub fn invalid_char(&self) -> Option<(char, usize)> {
        match self.kind {
            ErrorKind::InvalidChar { ch, position } => Some((ch, position)),
            _ => None,
        }
    }

    /// Returns how many digits the input contained.
    ///
    /// Returns `None` unless [`is_wrong_length`](Self::is_wrong_length) is `true`.
    #[must_use]
    pub fn digit_count(&self) -> Option<usize> {
        match self.kind {
            ErrorKind::WrongLength { digits } => Some(digits),
            _ => None,
        }
    }
}

impl fmt::Display for IsbnError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::InvalidChar { ch, position } => write!(
                f,
                "invalid ISBN: unexpected character {ch:?} at position {position}"
            )?,
            ErrorKind::WrongLength { digits } => {
                write!(f, "invalid ISBN: expected {DIGITS} digits, found {digits}")?;
            }
            ErrorKind::BadChecksum => f.write_str("invalid ISBN: checksum mismatch")?,
        }
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for IsbnError {}
