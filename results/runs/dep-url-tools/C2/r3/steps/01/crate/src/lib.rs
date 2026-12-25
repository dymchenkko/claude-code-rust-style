//! URL helpers for the crawler.
//!
//! This crate wraps the [`url`](https://docs.rs/url) crate with a small set of
//! string-in, string-out helpers:
//!
//! - [`normalize`] canonicalizes an absolute URL.
//! - [`join`] resolves a reference against a base URL, as a browser does.
//! - [`same_origin`] checks whether two URLs share scheme, host and port.
//!
//! All functions parse according to the [WHATWG URL Standard]. Inputs that
//! cannot be parsed are reported as a [`UrlError`] describing which input was
//! rejected and why.
//!
//! # Examples
//!
//! ```
//! # fn main() -> Result<(), urltools::UrlError> {
//! assert_eq!(
//!     urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?,
//!     "http://example.com/a/c",
//! );
//! assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
//! assert!(urltools::same_origin("https://a.com/x", "https://a.com:443/y")?);
//! # Ok(())
//! # }
//! ```
//!
//! [WHATWG URL Standard]: https://url.spec.whatwg.org/

use std::backtrace::Backtrace;
use std::fmt;

use url::Url;

/// An error raised when a URL cannot be parsed.
///
/// The [`Display`](fmt::Display) output names the offending input and the
/// reason it was rejected, e.g.
/// `invalid base URL "a.com/x": relative URL without a base`.
#[derive(Debug)]
pub struct UrlError {
    role: Role,
    input: String,
    source: url::ParseError,
    backtrace: Backtrace,
}

/// Which argument of a helper failed to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Url,
    Base,
    Reference,
}

impl UrlError {
    fn new(role: Role, input: &str, source: url::ParseError) -> Self {
        Self {
            role,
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

    /// Returns a human-readable reason the input was rejected.
    #[must_use]
    pub fn reason(&self) -> String {
        self.source.to_string()
    }

    /// Returns `true` if the error was caused by the base URL passed to [`join`].
    #[must_use]
    pub fn is_base(&self) -> bool {
        self.role == Role::Base
    }

    /// Returns `true` if the error was caused by the reference passed to [`join`].
    #[must_use]
    pub fn is_reference(&self) -> bool {
        self.role == Role::Reference
    }

    /// Returns `true` if the input was a relative URL where an absolute one was required.
    #[must_use]
    pub fn is_relative(&self) -> bool {
        self.source == url::ParseError::RelativeUrlWithoutBase
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.role {
            Role::Url => "URL",
            Role::Base => "base URL",
            Role::Reference => "URL reference",
        };
        write!(f, "invalid {what} {:?}: {}", self.input, self.source)
    }
}

impl std::error::Error for UrlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

fn parse(role: Role, input: &str) -> Result<Url, UrlError> {
    Url::parse(input).map_err(|e| UrlError::new(role, input, e))
}

/// Returns the canonical form of an absolute URL.
///
/// The scheme and host are lowercased, default ports are removed, and `.` and
/// `..` path segments are resolved. Other canonicalizations required by the
/// WHATWG URL Standard (such as percent-encoding and IDNA host processing) are
/// applied as well.
///
/// # Errors
///
/// Returns a [`UrlError`] if `input` is not a valid absolute URL, including
/// when it is a relative reference such as `/path`.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// let url = urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?;
/// assert_eq!(url, "http://example.com/a/c");
/// # Ok(())
/// # }
/// ```
pub fn normalize(input: impl AsRef<str>) -> Result<String, UrlError> {
    parse(Role::Url, input.as_ref()).map(String::from)
}

/// Resolves a possibly relative `reference` against an absolute `base` URL.
///
/// Resolution follows browser semantics: `reference` may be absolute,
/// scheme-relative (`//host/path`), path-absolute (`/path`), path-relative
/// (`../path`), a query (`?q`) or a fragment (`#f`). The result is
/// normalized as by [`normalize`].
///
/// # Errors
///
/// Returns a [`UrlError`] if `base` is not a valid absolute URL
/// ([`UrlError::is_base`]) or if `reference` cannot be resolved against it
/// ([`UrlError::is_reference`]).
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
/// # Ok(())
/// # }
/// ```
pub fn join(base: impl AsRef<str>, reference: impl AsRef<str>) -> Result<String, UrlError> {
    let reference = reference.as_ref();
    parse(Role::Base, base.as_ref())?
        .join(reference)
        .map(String::from)
        .map_err(|e| UrlError::new(Role::Reference, reference, e))
}

/// Returns `true` if both URLs have the same scheme, host and port.
///
/// Default ports are taken into account, so `https://a.com` and
/// `https://a.com:443` are the same origin. Comparison follows the WHATWG
/// origin rules: URLs whose scheme has no host-based origin (such as
/// `file:`, `data:` or `mailto:`) have an opaque origin and never match
/// another URL, not even themselves.
///
/// # Errors
///
/// Returns a [`UrlError`] if either `a` or `b` is not a valid absolute URL.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// assert!(urltools::same_origin("https://a.com/x", "https://A.com:443/y")?);
/// assert!(!urltools::same_origin("https://a.com", "http://a.com")?);
/// # Ok(())
/// # }
/// ```
pub fn same_origin(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<bool, UrlError> {
    let a = parse(Role::Url, a.as_ref())?;
    let b = parse(Role::Url, b.as_ref())?;
    Ok(a.origin() == b.origin())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_spec_example() {
        assert_eq!(
            normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
            "http://example.com/a/c"
        );
    }

    #[test]
    fn normalize_removes_default_ports_only() {
        assert_eq!(normalize("https://a.com:443/").unwrap(), "https://a.com/");
        assert_eq!(normalize("http://a.com:8080/").unwrap(), "http://a.com:8080/");
        assert_eq!(normalize("https://a.com:80/").unwrap(), "https://a.com:80/");
    }

    #[test]
    fn normalize_adds_root_path_and_keeps_query_fragment() {
        assert_eq!(normalize("http://a.com").unwrap(), "http://a.com/");
        assert_eq!(
            normalize("http://a.com/p?q=1#frag").unwrap(),
            "http://a.com/p?q=1#frag"
        );
    }

    #[test]
    fn normalize_does_not_climb_above_root() {
        assert_eq!(normalize("http://a.com/../../x").unwrap(), "http://a.com/x");
    }

    #[test]
    fn normalize_rejects_relative() {
        let err = normalize("/a/b").unwrap_err();
        assert!(err.is_relative());
        assert_eq!(err.input(), "/a/b");
        assert_eq!(
            err.to_string(),
            "invalid URL \"/a/b\": relative URL without a base"
        );
    }

    #[test]
    fn normalize_rejects_garbage() {
        let err = normalize("http://exa mple.com/").unwrap_err();
        assert!(!err.is_relative());
        assert!(!err.reason().is_empty());
        assert!(err.to_string().contains("exa mple.com"));
        assert!(normalize("").is_err());
        assert!(normalize("http://a.com:99999/").is_err());
    }

    #[test]
    fn join_spec_example() {
        assert_eq!(join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
    }

    #[test]
    fn join_reference_kinds() {
        let base = "https://a.com/x/y?q#f";
        assert_eq!(join(base, "z").unwrap(), "https://a.com/x/z");
        assert_eq!(join(base, "/z").unwrap(), "https://a.com/z");
        assert_eq!(join(base, "//b.com/z").unwrap(), "https://b.com/z");
        assert_eq!(join(base, "?r").unwrap(), "https://a.com/x/y?r");
        assert_eq!(join(base, "#g").unwrap(), "https://a.com/x/y?q#g");
        assert_eq!(join(base, "").unwrap(), "https://a.com/x/y?q");
        assert_eq!(join(base, "HTTP://B.com:80/./w").unwrap(), "http://b.com/w");
    }

    #[test]
    fn join_reports_bad_base() {
        let err = join("a.com/x", "y").unwrap_err();
        assert!(err.is_base());
        assert!(!err.is_reference());
        assert!(err.is_relative());
        assert_eq!(err.input(), "a.com/x");
        assert!(err.to_string().starts_with("invalid base URL \"a.com/x\""));
    }

    #[test]
    fn join_reports_bad_reference() {
        let err = join("https://a.com/", "http://[::1").unwrap_err();
        assert!(err.is_reference());
        assert!(!err.is_base());
        assert_eq!(err.input(), "http://[::1");
        assert!(err.to_string().starts_with("invalid URL reference"));
    }

    #[test]
    fn same_origin_default_ports_and_case() {
        assert!(same_origin("https://a.com/x", "https://a.com:443/y").unwrap());
        assert!(same_origin("HTTP://A.COM", "http://a.com:80/").unwrap());
    }

    #[test]
    fn same_origin_differences() {
        assert!(!same_origin("https://a.com", "http://a.com").unwrap());
        assert!(!same_origin("https://a.com", "https://b.a.com").unwrap());
        assert!(!same_origin("https://a.com", "https://a.com:8443").unwrap());
        assert!(!same_origin("http://a.com:80", "http://a.com:443").unwrap());
    }

    #[test]
    fn same_origin_opaque_never_matches() {
        assert!(!same_origin("file:///tmp/a", "file:///tmp/a").unwrap());
        assert!(!same_origin("mailto:x@a.com", "mailto:x@a.com").unwrap());
    }

    #[test]
    fn same_origin_reports_invalid_input() {
        let err = same_origin("https://a.com", "not a url").unwrap_err();
        assert_eq!(err.input(), "not a url");
        assert!(same_origin("::", "https://a.com").is_err());
    }

    #[test]
    fn error_exposes_source() {
        use std::error::Error as _;
        let err = normalize("/x").unwrap_err();
        assert!(err.source().is_some());
        let _ = err.backtrace();
    }

    #[test]
    fn accepts_owned_strings() {
        let s = String::from("http://A.com");
        assert_eq!(normalize(&s).unwrap(), "http://a.com/");
        assert_eq!(normalize(s).unwrap(), "http://a.com/");
    }
}
