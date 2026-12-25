//! ISBN-13 parsing and validation.

use std::backtrace::Backtrace;
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

/// Number of digits in an ISBN-13.
const LEN: usize = 13;

/// A validated ISBN-13.
///
/// An `Isbn` always holds exactly 13 ASCII digits whose checksum is valid.
/// It is created with [`Isbn::parse`] (or [`str::parse`]), and displays as
/// its 13 digits without hyphens.
///
/// Two ISBNs are equal when their digits are equal, regardless of how the
/// original text was hyphenated. Ordering is lexicographic by digit.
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Isbn {
    /// ASCII digits, `b'0'..=b'9'`.
    digits: [u8; LEN],
}

impl Isbn {
    /// Parses an ISBN-13 from `text`, ignoring hyphens.
    ///
    /// Hyphens may appear anywhere in the input and are discarded. The
    /// remaining characters must be exactly 13 ASCII digits whose weighted
    /// sum (weights alternating 1 and 3, starting from the left) is a
    /// multiple of 10.
    ///
    /// # Examples
    ///
    /// ```
    /// use bookshop::Isbn;
    ///
    /// assert!(Isbn::parse("978-0-306-40615-7").is_ok());
    /// assert!(Isbn::parse("9780306406158").unwrap_err().is_checksum());
    /// ```
    ///
    /// # Errors
    ///
    /// Returns an [`IsbnError`] if the input
    ///
    /// - contains a character other than an ASCII digit or hyphen
    ///   ([`IsbnError::is_invalid_char`]),
    /// - does not contain exactly 13 digits ([`IsbnError::is_length`]), or
    /// - has an incorrect check digit ([`IsbnError::is_checksum`]).
    ///
    /// Checks are performed in that order, so input such as `"12x"` reports
    /// the invalid character rather than the wrong length.
    pub fn parse(text: impl AsRef<str>) -> Result<Self, IsbnError> {
        let text = text.as_ref();

        if let Some((position, ch)) = text
            .chars()
            .enumerate()
            .find(|&(_, c)| c != '-' && !c.is_ascii_digit())
        {
            return Err(IsbnError::new(ErrorKind::InvalidChar { ch, position }));
        }

        let count = text.bytes().filter(u8::is_ascii_digit).count();
        if count != LEN {
            return Err(IsbnError::new(ErrorKind::Length { found: count }));
        }

        let mut digits = [0_u8; LEN];
        for (slot, byte) in digits
            .iter_mut()
            .zip(text.bytes().filter(u8::is_ascii_digit))
        {
            *slot = byte;
        }

        let sum: u32 = digits
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let weight = if i % 2 == 0 { 1 } else { 3 };
                weight * u32::from(d - b'0')
            })
            .sum();
        if !sum.is_multiple_of(10) {
            return Err(IsbnError::new(ErrorKind::Checksum));
        }

        Ok(Self { digits })
    }

    /// Returns the 13 digits as a string slice, without hyphens.
    #[must_use]
    #[expect(
        clippy::missing_panics_doc,
        reason = "cannot panic: `parse` only stores ASCII digits"
    )]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.digits).expect("Isbn digits are always ASCII")
    }
}

impl Display for Isbn {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Isbn {
    type Err = IsbnError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl AsRef<str> for Isbn {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

/// Why an ISBN failed to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    InvalidChar { ch: char, position: usize },
    Length { found: usize },
    Checksum,
}

/// An error returned when text is not a valid ISBN-13.
///
/// Use [`is_invalid_char`](Self::is_invalid_char),
/// [`is_length`](Self::is_length) and [`is_checksum`](Self::is_checksum) to
/// find out what went wrong.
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

    /// Returns `true` if the input contained a character that is neither a digit nor a hyphen.
    #[must_use]
    pub fn is_invalid_char(&self) -> bool {
        matches!(self.kind, ErrorKind::InvalidChar { .. })
    }

    /// Returns `true` if the input did not contain exactly 13 digits.
    #[must_use]
    pub fn is_length(&self) -> bool {
        matches!(self.kind, ErrorKind::Length { .. })
    }

    /// Returns `true` if the input had 13 digits but an incorrect check digit.
    #[must_use]
    pub fn is_checksum(&self) -> bool {
        matches!(self.kind, ErrorKind::Checksum)
    }

    /// Returns the offending character and its zero-based character index, if any.
    #[must_use]
    pub fn invalid_char(&self) -> Option<(char, usize)> {
        match self.kind {
            ErrorKind::InvalidChar { ch, position } => Some((ch, position)),
            _ => None,
        }
    }

    /// Returns the number of digits found, if the length was wrong.
    #[must_use]
    pub fn digit_count(&self) -> Option<usize> {
        match self.kind {
            ErrorKind::Length { found } => Some(found),
            _ => None,
        }
    }
}

impl Display for IsbnError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self.kind {
            ErrorKind::InvalidChar { ch, position } => {
                write!(f, "invalid character {ch:?} at position {position} in ISBN")?;
            }
            ErrorKind::Length { found } => {
                write!(f, "ISBN must have {LEN} digits, found {found}")?;
            }
            ErrorKind::Checksum => f.write_str("ISBN check digit is incorrect")?,
        }
        write_backtrace(f, &self.backtrace)
    }
}

impl std::error::Error for IsbnError {}

/// Appends a captured backtrace to an error message, if one was captured.
pub(crate) fn write_backtrace(f: &mut Formatter<'_>, backtrace: &Backtrace) -> fmt::Result {
    if backtrace.status() == std::backtrace::BacktraceStatus::Captured {
        write!(f, "\n\nbacktrace:\n{backtrace}")?;
    }
    Ok(())
}
