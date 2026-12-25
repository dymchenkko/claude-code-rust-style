use std::backtrace::Backtrace;
use std::fmt;
use std::str::FromStr;

/// A validated email address.
///
/// An `Address` always contains exactly one `@`, with at least one character
/// on each side. It also never contains whitespace or control characters, so
/// it cannot break the line structure of a rendered message.
///
/// No further syntax checks (e.g., RFC 5322 conformance or domain lookups)
/// are performed.
///
/// # Examples
///
/// ```
/// use mailcompose::Address;
///
/// let addr = Address::new("alice@example.com")?;
/// assert_eq!(addr.as_str(), "alice@example.com");
///
/// assert!(Address::new("not-an-address").is_err());
/// # Ok::<(), mailcompose::AddressError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address(String);

impl Address {
    /// Validates `addr` and wraps it as an `Address`.
    ///
    /// # Errors
    ///
    /// Returns an [`AddressError`] if `addr` does not contain exactly one `@`,
    /// if either side of the `@` is empty, or if it contains whitespace or
    /// control characters.
    pub fn new(addr: impl Into<String>) -> Result<Self, AddressError> {
        let addr = addr.into();
        match check(&addr) {
            Ok(()) => Ok(Self(addr)),
            Err(reason) => Err(AddressError::new(addr, reason)),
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

fn check(addr: &str) -> Result<(), Reason> {
    if addr.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(Reason::ForbiddenChar);
    }
    let mut parts = addr.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(Reason::AtCount);
    };
    if local.is_empty() || domain.is_empty() {
        return Err(Reason::EmptyPart);
    }
    Ok(())
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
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
        Self::new(s)
    }
}

impl TryFrom<&str> for Address {
    type Error = AddressError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl TryFrom<String> for Address {
    type Error = AddressError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl From<Address> for String {
    fn from(value: Address) -> Self {
        value.0
    }
}

#[derive(Debug, Clone, Copy)]
enum Reason {
    AtCount,
    EmptyPart,
    ForbiddenChar,
}

impl Reason {
    fn describe(self) -> &'static str {
        match self {
            Self::AtCount => "must contain exactly one '@'",
            Self::EmptyPart => "must have text on both sides of '@'",
            Self::ForbiddenChar => "must not contain whitespace or control characters",
        }
    }
}

/// Error returned when a string is not a valid [`Address`].
#[derive(Debug)]
pub struct AddressError {
    input: String,
    reason: Reason,
    backtrace: Backtrace,
}

impl AddressError {
    fn new(input: String, reason: Reason) -> Self {
        Self {
            input,
            reason,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the rejected input.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }
}

impl fmt::Display for AddressError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid email address {:?}: {}",
            self.input,
            self.reason.describe()
        )?;
        if self.backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for AddressError {}
