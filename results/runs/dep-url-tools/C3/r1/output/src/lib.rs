//! URL helpers for the crawler.
//!
//! This crate offers three operations on URL strings, all following the
//! [WHATWG URL Standard](https://url.spec.whatwg.org/) (the same rules browsers use):
//!
//! - [`normalize`] turns an absolute URL into its canonical form,
//! - [`join`] resolves a possibly relative reference against an absolute base,
//! - [`same_origin`] checks whether two URLs share scheme, host and port.
//!
//! Inputs are plain strings and results are returned as [`String`]s. Any input
//! that is not a valid URL is reported as an [`Error`] that names the offending
//! input and the reason it was rejected.
//!
//! # Examples
//!
//! ```
//! # fn main() -> Result<(), urltools::Error> {
//! assert_eq!(urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?, "http://example.com/a/c");
//! assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
//! assert!(urltools::same_origin("https://a.com/x", "https://a.com:443/y")?);
//! # Ok(())
//! # }
//! ```

use std::backtrace::Backtrace;
use std::fmt::{self, Display, Formatter};

use url::Url;

/// Which argument of an operation an [`Error`] refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Input,
    Base,
    Reference,
}

impl Display for Role {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Input => "URL",
            Self::Base => "base URL",
            Self::Reference => "reference",
        })
    }
}

/// An input could not be parsed or resolved as a URL.
///
/// The [`Display`] output names the rejected input and the reason, e.g.
/// ``invalid URL `http://[::1`: invalid IPv6 address``.
#[derive(Debug)]
pub struct Error {
    role: Role,
    input: String,
    cause: url::ParseError,
    backtrace: Backtrace,
}

impl Error {
    fn new(role: Role, input: &str, cause: url::ParseError) -> Self {
        Self {
            role,
            input: input.to_owned(),
            cause,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the input string that was rejected.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Returns a human-readable reason why the input was rejected.
    #[must_use]
    pub fn reason(&self) -> String {
        self.cause.to_string()
    }

    /// Returns `true` if the base URL of [`join`] was at fault.
    #[must_use]
    pub fn is_base(&self) -> bool {
        self.role == Role::Base
    }

    /// Returns `true` if the input was a relative URL where an absolute one is required.
    #[must_use]
    pub fn is_relative(&self) -> bool {
        self.cause == url::ParseError::RelativeUrlWithoutBase
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "invalid {} `{}`: {}", self.role, self.input, self.cause)?;
        if self.backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

fn parse(role: Role, input: &str) -> Result<Url, Error> {
    Url::parse(input).map_err(|e| Error::new(role, input, e))
}

/// Returns the canonical form of the absolute URL `input`.
///
/// Scheme and host are lowercased, default ports (e.g. `:80` for `http`) are
/// dropped and `.`/`..` path segments are resolved. Other WHATWG
/// canonicalizations apply as well: an empty path on special schemes becomes
/// `/`, and characters outside the allowed set are percent-encoded.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// assert_eq!(urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?, "http://example.com/a/c");
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns an [`Error`] if `input` is not a valid URL, including when it is
/// relative (see [`Error::is_relative`]).
pub fn normalize(input: impl AsRef<str>) -> Result<String, Error> {
    Ok(parse(Role::Input, input.as_ref())?.into())
}

/// Resolves `reference` against the absolute URL `base`, as a browser would.
///
/// `reference` may be absolute, in which case it replaces `base`, or relative
/// (`../z`, `/path`, `?q`, `#frag`, `//host/path`). The result is normalized
/// as by [`normalize`].
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns an [`Error`] if `base` is not a valid absolute URL (see
/// [`Error::is_base`]), or if `reference` cannot be resolved against it, e.g.
/// because it is malformed or `base` cannot have relative references
/// (such as `mailto:` URLs).
pub fn join(base: impl AsRef<str>, reference: impl AsRef<str>) -> Result<String, Error> {
    let reference = reference.as_ref();
    let base = parse(Role::Base, base.as_ref())?;
    let joined = base
        .join(reference)
        .map_err(|e| Error::new(Role::Reference, reference, e))?;
    Ok(joined.into())
}

/// Returns whether the absolute URLs `a` and `b` share scheme, host and port.
///
/// Comparison happens on the normalized URLs, so scheme and host are
/// case-insensitive and an omitted port equals the scheme's default port
/// (`http://a.com` and `http://a.com:80` are same-origin). Paths, queries,
/// fragments and credentials are ignored.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// assert!(urltools::same_origin("http://A.com/x", "http://a.com:80/y")?);
/// assert!(!urltools::same_origin("http://a.com", "https://a.com")?);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns an [`Error`] if either `a` or `b` is not a valid absolute URL.
pub fn same_origin(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<bool, Error> {
    let a = parse(Role::Input, a.as_ref())?;
    let b = parse(Role::Input, b.as_ref())?;
    Ok(a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default())
}
