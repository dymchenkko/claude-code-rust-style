//! URL helpers for the crawler.
//!
//! All functions accept URLs as strings and return owned `String`s. Parsing
//! follows the [WHATWG URL Standard] (via the [`url`] crate), so results match
//! what a browser would produce.
//!
//! [WHATWG URL Standard]: https://url.spec.whatwg.org/

use std::error::Error;
use std::fmt;

use url::Url;

/// An error returned when an input cannot be parsed as a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlError {
    input: String,
    reason: url::ParseError,
}

impl UrlError {
    /// Returns the input string that failed to parse.
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Returns the underlying reason the input was rejected.
    pub fn reason(&self) -> url::ParseError {
        self.reason
    }
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid URL {:?}: {}", self.input, self.reason)
    }
}

impl Error for UrlError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.reason)
    }
}

/// Parses `input` as an absolute URL, attaching the input to any error.
fn parse_absolute(input: &str) -> Result<Url, UrlError> {
    Url::parse(input).map_err(|reason| UrlError {
        input: input.to_owned(),
        reason,
    })
}

/// Returns the canonical form of the absolute URL `input`.
///
/// The scheme and host are lowercased, default ports are removed and `.` /
/// `..` path segments are resolved.
///
/// # Errors
///
/// Returns a [`UrlError`] if `input` is not a valid absolute URL.
///
/// # Examples
///
/// ```
/// assert_eq!(
///     urltools::normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
///     "http://example.com/a/c",
/// );
/// ```
pub fn normalize(input: &str) -> Result<String, UrlError> {
    parse_absolute(input).map(String::from)
}

/// Resolves `reference` against the absolute URL `base`, as a browser does.
///
/// `reference` may be relative (such as `../z` or `?q=1`) or absolute, in
/// which case it replaces `base` entirely. The result is in canonical form.
///
/// # Errors
///
/// Returns a [`UrlError`] if `base` is not a valid absolute URL, or if
/// `reference` cannot be resolved against it. The error's
/// [`input`](UrlError::input) identifies which argument was rejected.
///
/// # Examples
///
/// ```
/// assert_eq!(
///     urltools::join("https://a.com/x/y", "../z").unwrap(),
///     "https://a.com/z",
/// );
/// ```
pub fn join(base: &str, reference: &str) -> Result<String, UrlError> {
    let base_url = parse_absolute(base)?;
    base_url
        .join(reference)
        .map(String::from)
        .map_err(|reason| UrlError {
            input: reference.to_owned(),
            reason,
        })
}

/// Returns whether the absolute URLs `a` and `b` share a scheme, host and port.
///
/// An omitted port is treated as the scheme's default, so
/// `https://a.com` and `https://a.com:443` are the same origin. Hosts are
/// compared after canonicalization, so comparison is case-insensitive for
/// special schemes such as `http` and `https`.
///
/// # Errors
///
/// Returns a [`UrlError`] if either input is not a valid absolute URL.
///
/// # Examples
///
/// ```
/// assert!(urltools::same_origin("https://a.com/x", "HTTPS://A.com:443/y").unwrap());
/// assert!(!urltools::same_origin("http://a.com", "https://a.com").unwrap());
/// ```
pub fn same_origin(a: &str, b: &str) -> Result<bool, UrlError> {
    let a = parse_absolute(a)?;
    let b = parse_absolute(b)?;
    Ok(a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_canonicalizes_scheme_host_port_and_path() {
        assert_eq!(
            normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
            "http://example.com/a/c"
        );
    }

    #[test]
    fn normalize_removes_default_https_port() {
        assert_eq!(
            normalize("https://example.com:443/").unwrap(),
            "https://example.com/"
        );
    }

    #[test]
    fn normalize_keeps_non_default_port() {
        assert_eq!(
            normalize("http://example.com:8080/").unwrap(),
            "http://example.com:8080/"
        );
    }

    #[test]
    fn normalize_adds_root_path() {
        assert_eq!(
            normalize("http://example.com").unwrap(),
            "http://example.com/"
        );
    }

    #[test]
    fn normalize_does_not_climb_above_root() {
        assert_eq!(
            normalize("http://example.com/../../a").unwrap(),
            "http://example.com/a"
        );
    }

    #[test]
    fn normalize_preserves_query_and_fragment() {
        assert_eq!(
            normalize("http://example.com/a?b=c#d").unwrap(),
            "http://example.com/a?b=c#d"
        );
    }

    #[test]
    fn normalize_rejects_relative_url() {
        let err = normalize("/just/a/path").unwrap_err();
        assert_eq!(err.input(), "/just/a/path");
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
    }

    #[test]
    fn normalize_rejects_invalid_port() {
        let err = normalize("http://example.com:99999/").unwrap_err();
        assert_eq!(err.reason(), url::ParseError::InvalidPort);
    }

    #[test]
    fn normalize_rejects_empty_host() {
        let err = normalize("http:///").unwrap_err();
        assert_eq!(err.reason(), url::ParseError::EmptyHost);
    }

    #[test]
    fn error_message_includes_input_and_reason() {
        let err = normalize("http://example.com:99999/").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("http://example.com:99999/"), "{message}");
        assert!(message.contains("invalid port number"), "{message}");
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
    fn join_resolves_query_and_fragment_references() {
        assert_eq!(
            join("https://a.com/x/y?old", "?q=1").unwrap(),
            "https://a.com/x/y?q=1"
        );
        assert_eq!(
            join("https://a.com/x/y?q", "#frag").unwrap(),
            "https://a.com/x/y?q#frag"
        );
    }

    #[test]
    fn join_resolves_scheme_relative_reference() {
        assert_eq!(
            join("https://a.com/x", "//b.com/y").unwrap(),
            "https://b.com/y"
        );
    }

    #[test]
    fn join_with_absolute_reference_replaces_base() {
        assert_eq!(
            join("https://a.com/x", "HTTP://B.com:80/./y").unwrap(),
            "http://b.com/y"
        );
    }

    #[test]
    fn join_rejects_relative_base() {
        let err = join("x/y", "z").unwrap_err();
        assert_eq!(err.input(), "x/y");
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
    }

    #[test]
    fn join_rejects_invalid_reference() {
        let err = join("https://a.com/", "http://[::1").unwrap_err();
        assert_eq!(err.input(), "http://[::1");
        assert_eq!(err.reason(), url::ParseError::InvalidIpv6Address);
    }

    #[test]
    fn same_origin_ignores_path_query_and_fragment() {
        assert!(same_origin("https://a.com/x?y#z", "https://a.com/other").unwrap());
    }

    #[test]
    fn same_origin_counts_default_ports() {
        assert!(same_origin("https://a.com", "https://a.com:443").unwrap());
        assert!(same_origin("http://a.com:80", "http://a.com").unwrap());
    }

    #[test]
    fn same_origin_is_case_insensitive_for_scheme_and_host() {
        assert!(same_origin("HTTPS://A.COM/", "https://a.com/").unwrap());
    }

    #[test]
    fn same_origin_differs_by_scheme() {
        assert!(!same_origin("http://a.com", "https://a.com").unwrap());
    }

    #[test]
    fn same_origin_differs_by_host() {
        assert!(!same_origin("https://a.com", "https://b.a.com").unwrap());
    }

    #[test]
    fn same_origin_differs_by_port() {
        assert!(!same_origin("https://a.com", "https://a.com:8443").unwrap());
    }

    #[test]
    fn same_origin_reports_which_input_is_invalid() {
        let err = same_origin("https://a.com", "not a url").unwrap_err();
        assert_eq!(err.input(), "not a url");
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
    }
}
