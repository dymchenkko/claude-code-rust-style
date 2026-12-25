//! URL helpers for the crawler.
//!
//! All parsing follows the [WHATWG URL Standard] via the [`url`] crate, so
//! results match what a browser would produce.
//!
//! [WHATWG URL Standard]: https://url.spec.whatwg.org/

use std::error::Error as StdError;
use std::fmt;

use url::Url;

/// An error returned when an input string cannot be parsed as a URL.
///
/// Carries the offending input and the underlying [`url::ParseError`]
/// describing why parsing failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    input: String,
    reason: url::ParseError,
}

impl Error {
    fn new(input: &str, reason: url::ParseError) -> Self {
        Self {
            input: input.to_owned(),
            reason,
        }
    }

    /// Returns the input string that failed to parse.
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Returns the reason parsing failed.
    pub fn reason(&self) -> url::ParseError {
        self.reason
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid URL {:?}: {}", self.input, self.reason)
    }
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.reason)
    }
}

/// Parses `input` as an absolute URL.
fn parse(input: &str) -> Result<Url, Error> {
    Url::parse(input).map_err(|e| Error::new(input, e))
}

/// Returns the canonical form of the absolute URL `input`.
///
/// The scheme and host are lowercased, default ports are removed, and `.` and
/// `..` path segments are resolved.
///
/// # Errors
///
/// Returns an [`Error`] if `input` is not a valid absolute URL.
///
/// # Examples
///
/// ```
/// assert_eq!(
///     urltools::normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
///     "http://example.com/a/c",
/// );
/// ```
pub fn normalize(input: &str) -> Result<String, Error> {
    parse(input).map(String::from)
}

/// Resolves `reference` against the absolute URL `base`, as a browser does.
///
/// `reference` may be relative (`../z`, `?q`, `//host/p`) or absolute. The
/// result is in canonical form, as with [`normalize`].
///
/// # Errors
///
/// Returns an [`Error`] if `base` is not a valid absolute URL, or if
/// `reference` cannot be resolved against it.
///
/// # Examples
///
/// ```
/// assert_eq!(
///     urltools::join("https://a.com/x/y", "../z").unwrap(),
///     "https://a.com/z",
/// );
/// ```
pub fn join(base: &str, reference: &str) -> Result<String, Error> {
    let base = parse(base)?;
    base.join(reference)
        .map(String::from)
        .map_err(|e| Error::new(reference, e))
}

/// Returns whether URLs `a` and `b` have the same scheme, host and port.
///
/// A missing port is treated as the scheme's default port, so
/// `http://a.com` and `http://a.com:80` are the same origin. URLs without a
/// host (such as `mailto:` or `data:` URLs) are never the same origin as
/// anything.
///
/// # Errors
///
/// Returns an [`Error`] if either `a` or `b` is not a valid absolute URL.
///
/// # Examples
///
/// ```
/// assert!(urltools::same_origin("http://a.com/x", "HTTP://A.com:80/y").unwrap());
/// assert!(!urltools::same_origin("http://a.com", "https://a.com").unwrap());
/// ```
pub fn same_origin(a: &str, b: &str) -> Result<bool, Error> {
    let a = parse(a)?;
    let b = parse(b)?;
    let (Some(host_a), Some(host_b)) = (a.host(), b.host()) else {
        return Ok(false);
    };
    Ok(a.scheme() == b.scheme()
        && host_a == host_b
        && a.port_or_known_default() == b.port_or_known_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_lowercases_scheme_and_host() {
        assert_eq!(
            normalize("HTTP://Example.COM/Path").unwrap(),
            "http://example.com/Path"
        );
    }

    #[test]
    fn normalize_removes_default_ports() {
        assert_eq!(normalize("http://a.com:80/").unwrap(), "http://a.com/");
        assert_eq!(normalize("https://a.com:443/").unwrap(), "https://a.com/");
    }

    #[test]
    fn normalize_keeps_non_default_ports() {
        assert_eq!(
            normalize("http://a.com:8080/").unwrap(),
            "http://a.com:8080/"
        );
        assert_eq!(normalize("https://a.com:80/").unwrap(), "https://a.com:80/");
    }

    #[test]
    fn normalize_resolves_dot_segments() {
        assert_eq!(
            normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
            "http://example.com/a/c"
        );
        assert_eq!(normalize("http://a.com/../../x").unwrap(), "http://a.com/x");
    }

    #[test]
    fn normalize_adds_root_path() {
        assert_eq!(normalize("http://a.com").unwrap(), "http://a.com/");
    }

    #[test]
    fn normalize_preserves_query_and_fragment() {
        assert_eq!(
            normalize("http://a.com/p?Q=1#Frag").unwrap(),
            "http://a.com/p?Q=1#Frag"
        );
    }

    #[test]
    fn normalize_rejects_relative_url() {
        let err = normalize("/just/a/path").unwrap_err();
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
        assert_eq!(err.input(), "/just/a/path");
    }

    #[test]
    fn normalize_rejects_invalid_port() {
        let err = normalize("http://a.com:99999/").unwrap_err();
        assert_eq!(err.reason(), url::ParseError::InvalidPort);
    }

    #[test]
    fn normalize_rejects_empty_host() {
        let err = normalize("http:///").unwrap_err();
        assert_eq!(err.reason(), url::ParseError::EmptyHost);
    }

    #[test]
    fn error_display_includes_input_and_reason() {
        let err = normalize("nope").unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("\"nope\""), "{msg}");
        assert!(msg.contains("relative URL without a base"), "{msg}");
        assert!(err.source().is_some());
    }

    #[test]
    fn join_resolves_parent_reference() {
        assert_eq!(
            join("https://a.com/x/y", "../z").unwrap(),
            "https://a.com/z"
        );
    }

    #[test]
    fn join_resolves_sibling_reference() {
        assert_eq!(join("https://a.com/x/y", "z").unwrap(), "https://a.com/x/z");
    }

    #[test]
    fn join_resolves_absolute_path_reference() {
        assert_eq!(join("https://a.com/x/y", "/z").unwrap(), "https://a.com/z");
    }

    #[test]
    fn join_resolves_scheme_relative_reference() {
        assert_eq!(
            join("https://a.com/x", "//B.com/y").unwrap(),
            "https://b.com/y"
        );
    }

    #[test]
    fn join_resolves_query_and_fragment_references() {
        assert_eq!(
            join("https://a.com/x?old", "?new").unwrap(),
            "https://a.com/x?new"
        );
        assert_eq!(
            join("https://a.com/x?q", "#f").unwrap(),
            "https://a.com/x?q#f"
        );
    }

    #[test]
    fn join_with_absolute_reference_ignores_base() {
        assert_eq!(
            join("https://a.com/x", "HTTP://B.com:80/./y").unwrap(),
            "http://b.com/y"
        );
    }

    #[test]
    fn join_rejects_invalid_base() {
        let err = join("not a url", "x").unwrap_err();
        assert_eq!(err.input(), "not a url");
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
    }

    #[test]
    fn join_rejects_invalid_reference() {
        let err = join("https://a.com/", "http://b.com:99999/").unwrap_err();
        assert_eq!(err.input(), "http://b.com:99999/");
        assert_eq!(err.reason(), url::ParseError::InvalidPort);
    }

    #[test]
    fn same_origin_counts_default_ports() {
        assert!(same_origin("http://a.com/x", "http://a.com:80/y").unwrap());
        assert!(same_origin("https://a.com:443", "https://a.com").unwrap());
    }

    #[test]
    fn same_origin_ignores_case() {
        assert!(same_origin("HTTP://A.COM/", "http://a.com/").unwrap());
    }

    #[test]
    fn same_origin_differs_by_scheme() {
        assert!(!same_origin("http://a.com", "https://a.com").unwrap());
    }

    #[test]
    fn same_origin_differs_by_host() {
        assert!(!same_origin("http://a.com", "http://b.com").unwrap());
        assert!(!same_origin("http://a.com", "http://www.a.com").unwrap());
    }

    #[test]
    fn same_origin_differs_by_port() {
        assert!(!same_origin("http://a.com", "http://a.com:8080").unwrap());
    }

    #[test]
    fn same_origin_is_false_without_host() {
        assert!(!same_origin("mailto:x@a.com", "mailto:x@a.com").unwrap());
    }

    #[test]
    fn same_origin_rejects_invalid_urls() {
        assert_eq!(
            same_origin("bad", "http://a.com").unwrap_err().input(),
            "bad"
        );
        assert_eq!(
            same_origin("http://a.com", "bad").unwrap_err().input(),
            "bad"
        );
    }
}
