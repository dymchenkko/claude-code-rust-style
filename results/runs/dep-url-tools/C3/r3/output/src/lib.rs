//! URL helpers for the crawler.
//!
//! All functions take URLs as strings, parse them following the
//! [WHATWG URL Standard](https://url.spec.whatwg.org/) (the same rules browsers
//! use), and return plain `String`s or `bool`s. Parsing is done by the
//! [`url`](https://docs.rs/url) crate.
//!
//! - [`normalize`] produces the canonical form of an absolute URL.
//! - [`join`] resolves a possibly relative reference against a base URL.
//! - [`same_origin`] checks whether two URLs share scheme, host and port.
//!
//! Any input that cannot be parsed yields an [`Error`] that names the
//! offending input and the reason it was rejected.
//!
//! # Examples
//!
//! ```
//! # fn main() -> Result<(), urltools::Error> {
//! assert_eq!(urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?, "http://example.com/a/c");
//! assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
//! assert!(urltools::same_origin("https://a.com", "https://a.com:443/page")?);
//! # Ok(())
//! # }
//! ```

use std::backtrace::{Backtrace, BacktraceStatus};
use std::fmt::{self, Display, Formatter};

use url::Url;

/// An input string could not be parsed as a URL.
///
/// The [`Display`] output names the rejected input and the reason, e.g.
/// ``invalid URL `foo`: relative URL without a base``. The underlying parser
/// error is available through [`std::error::Error::source`].
#[derive(Debug)]
pub struct Error {
    input: String,
    reason: url::ParseError,
    backtrace: Backtrace,
}

impl Error {
    fn new(input: &str, reason: url::ParseError) -> Self {
        Self {
            input: input.to_owned(),
            reason,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the input string that failed to parse.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Returns `true` if the input was relative but an absolute URL was required.
    #[must_use]
    pub fn is_relative(&self) -> bool {
        self.reason == url::ParseError::RelativeUrlWithoutBase
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "invalid URL `{}`: {}", self.input, self.reason)?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.reason)
    }
}

fn parse(input: &str) -> Result<Url, Error> {
    Url::parse(input).map_err(|e| Error::new(input, e))
}

/// Returns the canonical form of the absolute URL `input`.
///
/// Scheme and host are lowercased, the port is dropped when it is the
/// scheme's default, and `.`/`..` path segments are resolved. Other
/// canonicalizations of the URL Standard apply as well, such as
/// percent-encoding of disallowed characters and adding a `/` path to
/// URLs with an empty path.
///
/// # Errors
///
/// Returns an [`Error`] if `input` is not a valid absolute URL, including
/// when it is a relative reference (see [`Error::is_relative`]).
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// let url = urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?;
/// assert_eq!(url, "http://example.com/a/c");
/// # Ok(())
/// # }
/// ```
pub fn normalize(input: impl AsRef<str>) -> Result<String, Error> {
    parse(input.as_ref()).map(String::from)
}

/// Resolves `reference` against the absolute URL `base`, as a browser would.
///
/// `reference` may be relative (`../z`, `?q=1`, `//host/path`) or absolute,
/// in which case it replaces `base` entirely. The result is in canonical form,
/// like the output of [`normalize`].
///
/// # Errors
///
/// Returns an [`Error`] if `base` is not a valid absolute URL, or if
/// `reference` cannot be resolved against it. The error's
/// [`input`](Error::input) tells which of the two was rejected.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
/// assert_eq!(urltools::join("https://a.com/x/y", "https://b.com/")?, "https://b.com/");
/// # Ok(())
/// # }
/// ```
pub fn join(base: impl AsRef<str>, reference: impl AsRef<str>) -> Result<String, Error> {
    let reference = reference.as_ref();
    parse(base.as_ref())?
        .join(reference)
        .map(String::from)
        .map_err(|e| Error::new(reference, e))
}

/// Returns `true` if `a` and `b` have the same scheme, host and port.
///
/// Default ports are taken into account, so `https://a.com` and
/// `https://a.com:443` are the same origin. Scheme and host are compared in
/// canonical (lowercase) form. Two URLs without a host (e.g. `file:` URLs)
/// count as the same origin if their schemes and ports match.
///
/// # Errors
///
/// Returns an [`Error`] if either `a` or `b` is not a valid absolute URL.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// assert!(urltools::same_origin("https://a.com/x", "HTTPS://A.com:443/y")?);
/// assert!(!urltools::same_origin("https://a.com", "http://a.com")?);
/// # Ok(())
/// # }
/// ```
pub fn same_origin(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<bool, Error> {
    let a = parse(a.as_ref())?;
    let b = parse(b.as_ref())?;
    Ok(a.scheme() == b.scheme()
        && a.host() == b.host()
        && a.port_or_known_default() == b.port_or_known_default())
}
