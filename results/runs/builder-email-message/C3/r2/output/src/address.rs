use std::fmt::{self, Display, Formatter};
use std::str::FromStr;

use crate::Error;

/// A validated email address such as `alice@example.com`.
///
/// An address contains exactly one `@` with at least one character on each
/// side. It must also not contain control characters (such as line breaks,
/// which would allow injecting extra header lines) or commas (which separate
/// addresses in a rendered recipient list).
///
/// No further checks are made; in particular, the domain is not resolved and
/// display names (`Alice <alice@example.com>`) are not supported.
///
/// # Examples
///
/// ```
/// use mailcompose::Address;
///
/// let address: Address = "alice@example.com".parse().unwrap();
/// assert_eq!(address.as_str(), "alice@example.com");
///
/// assert!("alice.example.com".parse::<Address>().is_err());
/// assert!("alice@".parse::<Address>().is_err());
/// assert!("a@b@c".parse::<Address>().is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Address(String);

impl Address {
    /// Validates `address` and wraps it.
    ///
    /// # Errors
    ///
    /// Returns an error for which [`Error::is_address`] is `true` if
    /// `address` does not contain exactly one `@`, has nothing before or
    /// after the `@`, or contains a control character or a comma.
    pub fn parse(address: impl Into<String>) -> Result<Self, Error> {
        let address = address.into();
        match validate(&address) {
            Ok(()) => Ok(Self(address)),
            Err(reason) => Err(Error::address(address, reason)),
        }
    }

    /// Returns the address as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the part before the `@`.
    #[must_use]
    pub fn local_part(&self) -> &str {
        self.split().0
    }

    /// Returns the part after the `@`.
    #[must_use]
    pub fn domain(&self) -> &str {
        self.split().1
    }

    /// Consumes the address and returns the underlying string.
    #[must_use]
    pub fn into_string(self) -> String {
        self.0
    }

    fn split(&self) -> (&str, &str) {
        self.0
            .split_once('@')
            .expect("validated address always contains an '@'")
    }
}

/// Checks the address rules, returning a human-readable reason on failure.
fn validate(address: &str) -> Result<(), &'static str> {
    if address.chars().any(char::is_control) {
        return Err("contains a control character");
    }
    if address.contains(',') {
        return Err("contains a comma");
    }
    let Some((local, domain)) = address.split_once('@') else {
        return Err("missing '@'");
    };
    if domain.contains('@') {
        return Err("contains more than one '@'");
    }
    if local.is_empty() {
        return Err("nothing before '@'");
    }
    if domain.is_empty() {
        return Err("nothing after '@'");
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
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

impl TryFrom<&str> for Address {
    type Error = Error;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl TryFrom<String> for Address {
    type Error = Error;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::parse(value)
    }
}

impl From<Address> for String {
    fn from(address: Address) -> Self {
        address.0
    }
}
