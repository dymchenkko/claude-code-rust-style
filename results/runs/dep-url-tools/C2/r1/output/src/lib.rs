//! URL helpers for the crawler.
//!
//! This crate offers a small set of functions for working with absolute URLs
//! as the crawler encounters them:
//!
//! - [`normalize`] produces the canonical form of a URL, so that equivalent
//!   spellings compare equal.
//! - [`join`] resolves a (possibly relative) link against the page it was
//!   found on, exactly like a browser does.
//! - [`same_origin`] checks whether two URLs share a scheme, host and port.
//!
//! Parsing follows the [WHATWG URL Standard](https://url.spec.whatwg.org/).
//! Every function reports malformed input through [`Error`], which carries
//! the offending input and the reason it was rejected.
//!
//! # Examples
//!
//! ```
//! # fn main() -> Result<(), urltools::Error> {
//! assert_eq!(
//!     urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?,
//!     "http://example.com/a/c"
//! );
//! assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
//! assert!(urltools::same_origin("https://a.com/x", "https://a.com:443/y")?);
//! # Ok(())
//! # }
//! ```

use std::backtrace::Backtrace;
use std::fmt;

use url::Url;

/// Parses an absolute URL and returns its canonical form.
///
/// The canonical form has a lowercase scheme and host, omits the port when it
/// is the default for the scheme, and has `.` and `..` path segments resolved.
/// Other normalizations defined by the WHATWG URL Standard (such as
/// percent-encoding of disallowed characters and IDNA processing of host
/// names) are applied as well.
///
/// # Errors
///
/// Returns an [`Error`] if `input` is not a valid absolute URL, including when
/// it is a relative reference such as `/a/b`.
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

/// Resolves `reference` against the absolute URL `base`, as a browser does.
///
/// `reference` may be relative (`../z`, `?q=1`, `//cdn.example/x`) or
/// absolute, in which case `base` is ignored apart from being validated. The
/// result is returned in the same canonical form as [`normalize`] produces.
///
/// # Errors
///
/// Returns an [`Error`] if `base` is not a valid absolute URL, or if
/// `reference` cannot be resolved against it. [`Error::input`] tells which of
/// the two was rejected.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::Error> {
/// assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
/// assert_eq!(urltools::join("https://a.com/x/y", "w")?, "https://a.com/x/w");
/// # Ok(())
/// # }
/// ```
pub fn join(base: impl AsRef<str>, reference: impl AsRef<str>) -> Result<String, Error> {
    let reference = reference.as_ref();
    let base = parse(base.as_ref())?;
    base.join(reference)
        .map(String::from)
        .map_err(|cause| Error::new(reference, cause))
}

/// Returns `true` if `a` and `b` have the same scheme, host and port.
///
/// Ports are compared after substituting the scheme's default port, so
/// `https://a.com` and `https://a.com:443` share an origin. Hosts are compared
/// in canonical form, so case differences do not matter.
///
/// URLs without a host (for example `mailto:` or `data:` URLs) never share an
/// origin with any URL, including themselves.
///
/// # Errors
///
/// Returns an [`Error`] if either `a` or `b` is not a valid absolute URL.
/// [`Error::input`] tells which of the two was rejected.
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
pub fn same_origin(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<bool, Error> {
    let a = parse(a.as_ref())?;
    let b = parse(b.as_ref())?;
    Ok(a.host().is_some()
        && a.scheme() == b.scheme()
        && a.host() == b.host()
        && a.port_or_known_default() == b.port_or_known_default())
}

fn parse(input: &str) -> Result<Url, Error> {
    Url::parse(input).map_err(|cause| Error::new(input, cause))
}

/// An error returned when a URL cannot be parsed or resolved.
///
/// The [`Display`](fmt::Display) output contains the rejected input and a
/// human-readable reason. The underlying parser error is available through
/// [`std::error::Error::source`].
pub struct Error {
    input: String,
    cause: url::ParseError,
    backtrace: Backtrace,
}

impl Error {
    fn new(input: &str, cause: url::ParseError) -> Self {
        Self {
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

    /// Returns `true` if the input was a relative reference where an absolute
    /// URL was required.
    #[must_use]
    pub fn is_relative(&self) -> bool {
        self.cause == url::ParseError::RelativeUrlWithoutBase
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when enabled through the
    /// `RUST_BACKTRACE` or `RUST_LIB_BACKTRACE` environment variables.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Debug for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Error")
            .field("input", &self.input)
            .field("cause", &self.cause)
            .finish_non_exhaustive()?;
        if self.backtrace.status() == std::backtrace::BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid URL {:?}: {}", self.input, self.cause)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.cause)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_canonicalizes() {
        let cases = [
            ("HTTP://Example.COM:80/a/./b/../c", "http://example.com/a/c"),
            ("https://example.com:443", "https://example.com/"),
            ("https://example.com:8443/", "https://example.com:8443/"),
            ("http://example.com/a/b/../../..", "http://example.com/"),
            ("http://example.com/a b", "http://example.com/a%20b"),
            ("http://example.com/?q=1#frag", "http://example.com/?q=1#frag"),
            ("http://BÜCHER.example/", "http://xn--bcher-kva.example/"),
        ];
        for (input, expected) in cases {
            assert_eq!(normalize(input).unwrap(), expected, "input: {input}");
        }
    }

    #[test]
    fn normalize_rejects_invalid() {
        let err = normalize("/relative/path").unwrap_err();
        assert!(err.is_relative());
        assert_eq!(err.input(), "/relative/path");

        let err = normalize("http://exa mple.com").unwrap_err();
        assert!(!err.is_relative());
        assert_eq!(
            err.to_string(),
            r#"invalid URL "http://exa mple.com": invalid international domain name"#
        );

        assert!(normalize("").unwrap_err().is_relative());
        assert!(normalize("http://example.com:99999").is_err());
        assert!(normalize("http://").is_err());
    }

    #[test]
    fn join_resolves_like_a_browser() {
        let base = "https://a.com/x/y?q=1#f";
        let cases = [
            ("../z", "https://a.com/z"),
            ("z", "https://a.com/x/z"),
            ("./", "https://a.com/x/"),
            ("/root", "https://a.com/root"),
            ("?p=2", "https://a.com/x/y?p=2"),
            ("#g", "https://a.com/x/y?q=1#g"),
            ("", "https://a.com/x/y?q=1"),
            ("//cdn.b.com/s.js", "https://cdn.b.com/s.js"),
            ("HTTP://Other.com:80/", "http://other.com/"),
            ("../../../../z", "https://a.com/z"),
        ];
        for (reference, expected) in cases {
            assert_eq!(join(base, reference).unwrap(), expected, "ref: {reference}");
        }
    }

    #[test]
    fn join_reports_which_input_failed() {
        let err = join("not a url", "z").unwrap_err();
        assert_eq!(err.input(), "not a url");
        assert!(err.is_relative());

        let err = join("https://a.com/", "http://[::1").unwrap_err();
        assert_eq!(err.input(), "http://[::1");
        assert!(err.to_string().contains("invalid IPv6 address"));
    }

    #[test]
    fn same_origin_compares_scheme_host_port() {
        assert!(same_origin("https://a.com/x", "https://a.com/y?z").unwrap());
        assert!(same_origin("https://a.com", "https://A.COM:443/").unwrap());
        assert!(same_origin("http://a.com:80", "http://a.com").unwrap());
        assert!(same_origin("http://a.com:8080/x", "http://a.com:8080/y").unwrap());

        assert!(!same_origin("http://a.com", "https://a.com").unwrap());
        assert!(!same_origin("http://a.com", "http://b.com").unwrap());
        assert!(!same_origin("http://a.com", "http://www.a.com").unwrap());
        assert!(!same_origin("http://a.com", "http://a.com:8080").unwrap());
        assert!(!same_origin("https://a.com:80", "http://a.com:80").unwrap());
    }

    #[test]
    fn same_origin_without_host_is_never_same() {
        assert!(!same_origin("mailto:a@b.com", "mailto:a@b.com").unwrap());
        assert!(!same_origin("data:text/plain,hi", "data:text/plain,hi").unwrap());
    }

    #[test]
    fn same_origin_reports_invalid_input() {
        let err = same_origin("https://a.com", "/x").unwrap_err();
        assert_eq!(err.input(), "/x");
        assert!(err.is_relative());

        let err = same_origin("http://:80", "https://a.com").unwrap_err();
        assert_eq!(err.input(), "http://:80");
    }

    #[test]
    fn error_exposes_source() {
        let err = normalize("/x").unwrap_err();
        let source = std::error::Error::source(&err).expect("source is set");
        assert_eq!(source.to_string(), "relative URL without a base");
    }

    #[test]
    fn error_is_send_sync() {
        fn assert_send_sync<T: Send + Sync + 'static>() {}
        assert_send_sync::<Error>();
    }
}
