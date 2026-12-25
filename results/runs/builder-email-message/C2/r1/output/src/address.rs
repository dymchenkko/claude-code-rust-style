//! The validated [`Address`] type.

use std::fmt;
use std::str::FromStr;

use crate::error::{AddressError, AddressProblem};

/// An email address that has passed validation.
///
/// An address is valid when it contains exactly one `@` with text on both
/// sides, and contains no line breaks (`\r` or `\n`), which would let it
/// inject extra header lines into a rendered message.
///
/// No other checks are made: this is not a full RFC 5322 parser.
///
/// # Examples
///
/// ```
/// use mailcompose::Address;
///
/// let address: Address = "alice@example.com".parse()?;
/// assert_eq!(address.as_str(), "alice@example.com");
///
/// assert!("alice.example.com".parse::<Address>().is_err());
/// # Ok::<(), mailcompose::AddressError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Address(String);

impl Address {
    /// Validates `address` and wraps it in an [`Address`].
    ///
    /// # Errors
    ///
    /// Returns an [`AddressError`] if `address` does not contain exactly one
    /// `@`, has nothing before or after the `@`, or contains `\r` or `\n`.
    pub fn new(address: impl Into<String>) -> Result<Self, AddressError> {
        let address = address.into();
        match validate(&address) {
            Ok(()) => Ok(Self(address)),
            Err(problem) => Err(AddressError::new(address, problem)),
        }
    }

    /// Returns the address as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn validate(address: &str) -> Result<(), AddressProblem> {
    if address.contains(['\r', '\n']) {
        return Err(AddressProblem::LineBreak);
    }
    let mut parts = address.split('@');
    let (Some(local), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return Err(AddressProblem::AtCount);
    };
    if local.is_empty() || domain.is_empty() {
        return Err(AddressProblem::EmptyPart);
    }
    Ok(())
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

impl AsRef<str> for Address {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Address {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<Address> for String {
    fn from(address: Address) -> Self {
        address.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_simple_addresses() {
        for ok in ["a@b", "alice@example.com", "first.last+tag@sub.example.org"] {
            assert_eq!(Address::new(ok).unwrap().as_str(), ok);
        }
    }

    #[test]
    fn rejects_wrong_at_count() {
        for bad in ["", "alice", "alice.example.com", "a@b@c", "@@"] {
            let err = Address::new(bad).unwrap_err();
            assert_eq!(err.address(), bad);
        }
    }

    #[test]
    fn rejects_empty_sides() {
        for bad in ["@", "@example.com", "alice@"] {
            assert!(Address::new(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn rejects_line_breaks() {
        for bad in ["a\n@b", "a@b\r\nBcc: x", "a@b\n"] {
            assert!(Address::new(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn conversions_agree() {
        let a = Address::new("a@b").unwrap();
        assert_eq!(a, "a@b".parse().unwrap());
        assert_eq!(a, Address::try_from("a@b").unwrap());
        assert_eq!(a, Address::try_from(String::from("a@b")).unwrap());
        assert_eq!(a.to_string(), "a@b");
        assert_eq!(String::from(a), "a@b");
    }
}
