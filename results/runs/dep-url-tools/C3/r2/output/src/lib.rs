//! URL helpers for the crawler.
//!
//! This crate offers a small set of functions for working with URLs as plain
//! strings, built on top of the [`url`] crate's WHATWG-compliant parser:
//!
//! - [`normalize`] produces a canonical form of an absolute URL, suitable for
//!   deduplicating crawl frontiers.
//! - [`join`] resolves a (possibly relative) link against the page it was
//!   found on, exactly as a browser would.
//! - [`same_origin`] checks whether two URLs share scheme, host and port.
//!
//! All functions accept anything string-like and report unparseable input
//! through [`Error`], which carries the offending input and the reason.
//!
//! # Examples
//!
//! ```
//! # fn main() -> Result<(), urltools::Error> {
//! let canonical = urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?;
//! assert_eq!(canonical, "http://example.com/a/c");
//!
//! let link = urltools::join("https://a.com/x/y", "../z")?;
//! assert_eq!(link, "https://a.com/z");
//!
//! assert!(urltools::same_origin("https://a.com/x", "https://a.com:443/y")?);
//! # Ok(())
//! # }
//! ```
//!
//! # Normalization rules
//!
//! Normalization follows the [WHATWG URL Standard](https://url.spec.whatwg.org/).
//! For the "special" schemes (`http`, `https`, `ws`, `wss`, `ftp`, `file`) this
//! lowercases the scheme and host, converts internationalized hosts to
//! punycode, drops the scheme's default port, resolves `.` and `..` path
//! segments, and percent-encodes characters that must be escaped. For other
//! schemes the host is treated as opaque and its case is preserved.

use std::backtrace::Backtrace;
use std::fmt::{self, Display, Formatter};

use url::Url;

/// Error returned when an input cannot be parsed as a URL.
///
/// The error records which input was rejected and why. The underlying parser
/// error is available through [`std::error::Error::source`].
#[derive(Debug)]
pub struct Error {
    input: String,
    source: url::ParseError,
    backtrace: Backtrace,
}

impl Error {
    fn new(input: &str, source: url::ParseError) -> Self {
        Self {
            input: input.to_owned(),
            source,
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
        self.source == url::ParseError::RelativeUrlWithoutBase
    }
}

impl Display for Error {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "invalid URL {:?}: {}", self.input, self.source)?;
        if self.backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

fn parse(input: &str) -> Result<Url, Error> {
    Url::parse(input).map_err(|e| Error::new(input, e))
}

/// Parses an absolute URL and returns its canonical form.
///
/// See the [crate-level documentation](crate#normalization-rules) for the
/// exact rules applied.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// assert_eq!(
///     urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?,
///     "http://example.com/a/c",
/// );
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns an [`Error`] if `input` is not a valid absolute URL, including when
/// it is a relative reference such as `/path` (see [`Error::is_relative`]).
pub fn normalize(input: impl AsRef<str>) -> Result<String, Error> {
    parse(input.as_ref()).map(String::from)
}

/// Resolves `reference` against the absolute `base` URL, as a browser would.
///
/// `reference` may be relative (`../z`, `?q`, `#frag`, `//host/path`) or
/// absolute, in which case it replaces `base` entirely. The result is
/// normalized like [`normalize`].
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
/// Returns an [`Error`] if `base` is not a valid absolute URL, or if
/// `reference` cannot be resolved against it (for example when it contains an
/// invalid port, or `base` cannot serve as a base, like `mailto:` URLs).
pub fn join(base: impl AsRef<str>, reference: impl AsRef<str>) -> Result<String, Error> {
    let reference = reference.as_ref();
    parse(base.as_ref())?
        .join(reference)
        .map(String::from)
        .map_err(|e| Error::new(reference, e))
}

/// Returns `true` if `a` and `b` share the same scheme, host and port.
///
/// Ports are compared after applying each scheme's default, so
/// `https://a.com` and `https://a.com:443` are the same origin. Paths,
/// queries, fragments and credentials are ignored.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// assert!(urltools::same_origin("http://a.com/x", "http://A.com:80/y")?);
/// assert!(!urltools::same_origin("http://a.com", "https://a.com")?);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// Returns an [`Error`] if either `a` or `b` is not a valid absolute URL.
pub fn same_origin(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<bool, Error> {
    let a = parse(a.as_ref())?;
    let b = parse(b.as_ref())?;
    Ok(a.scheme() == b.scheme()
        && a.host() == b.host()
        && a.port_or_known_default() == b.port_or_known_default())
}
