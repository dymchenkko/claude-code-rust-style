use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

/// An email address with exactly one `@` and text on both sides.
///
/// An `Address` can only be created through validation, so every `Address`
/// value satisfies these rules:
///
/// - it contains exactly one `@`,
/// - the parts before and after the `@` are both non-empty,
/// - it contains no whitespace or control characters.
///
/// The last rule keeps an address from breaking the line-based header layout
/// of a rendered [`Message`](crate::Message). No further RFC 5322 checks are
/// made; for example, the domain is not required to contain a dot.
///
/// # Examples
///
/// ```
/// use mailcompose::Address;
///
/// # fn main() -> Result<(), mailcompose::AddressError> {
/// let address = Address::parse("alice@example.com")?;
/// assert_eq!(address.as_str(), "alice@example.com");
///
/// assert!(Address::parse("not-an-address").is_err());
/// assert!(Address::parse("a@b@c").is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address(String);

impl Address {
    /// Parses `s` into an address.
    ///
    /// # Errors
    ///
    /// Returns an [`AddressError`] if `s` does not contain exactly one `@`,
    /// if either side of the `@` is empty, or if `s` contains whitespace or
    /// control characters.
    pub fn parse(s: impl AsRef<str>) -> Result<Self, AddressError> {
        let s = s.as_ref();
        match check(s) {
            Ok(()) => Ok(Self(s.to_owned())),
            Err(kind) => Err(AddressError::new(kind, s)),
        }
    }

    /// Returns the address as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the address and returns the underlying string.
    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }
}

fn check(s: &str) -> Result<(), ErrorKind> {
    if s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(ErrorKind::InvalidChar);
    }
    let mut parts = s.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(ErrorKind::AtCount);
    };
    if local.is_empty() {
        return Err(ErrorKind::EmptyLocal);
    }
    if domain.is_empty() {
        return Err(ErrorKind::EmptyDomain);
    }
    Ok(())
}

impl Display for Address {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl AsRef<str> for Address {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl FromStr for Address {
    type Err = AddressError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<&str> for Address {
    type Error = AddressError;

    fn try_from(s: &str) -> Result<Self, Self::Error> {
        Self::parse(s)
    }
}

impl TryFrom<String> for Address {
    type Error = AddressError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        match check(&s) {
            Ok(()) => Ok(Self(s)),
            Err(kind) => Err(AddressError::new(kind, &s)),
        }
    }
}

impl From<Address> for String {
    fn from(address: Address) -> Self {
        address.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    AtCount,
    EmptyLocal,
    EmptyDomain,
    InvalidChar,
}

/// The error returned when a string is not a valid [`Address`].
///
/// The [`Display`] output describes the problem but does not include the
/// rejected input, since that is likely to be personal data. Use
/// [`AddressError::input`] to get it.
#[derive(Debug)]
pub struct AddressError {
    kind: ErrorKind,
    input: String,
    backtrace: Backtrace,
}

impl AddressError {
    fn new(kind: ErrorKind, input: &str) -> Self {
        Self {
            kind,
            input: input.to_owned(),
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the string that failed to parse.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }
}

impl Display for AddressError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let reason = match self.kind {
            ErrorKind::AtCount => "it must contain exactly one '@'",
            ErrorKind::EmptyLocal => "the part before '@' is empty",
            ErrorKind::EmptyDomain => "the part after '@' is empty",
            ErrorKind::InvalidChar => "it contains whitespace or control characters",
        };
        write!(f, "invalid email address: {reason}")?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for AddressError {}
