//! URL helpers for the crawler.
//!
//! All parsing follows the [WHATWG URL Standard] via the [`url`] crate, so
//! results match what a browser would produce.
//!
//! [WHATWG URL Standard]: https://url.spec.whatwg.org/

use std::error::Error;
use std::fmt;

use url::Url;

/// Identifies which argument of a function failed to parse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UrlRole {
    /// The single input URL (as in [`normalize`]).
    Input,
    /// The base URL passed to [`join`].
    Base,
    /// The reference resolved against the base in [`join`].
    Reference,
    /// The first URL passed to [`same_origin`].
    First,
    /// The second URL passed to [`same_origin`].
    Second,
}

impl fmt::Display for UrlRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            UrlRole::Input => "input",
            UrlRole::Base => "base",
            UrlRole::Reference => "reference",
            UrlRole::First => "first",
            UrlRole::Second => "second",
        };
        f.write_str(name)
    }
}

/// Error returned when a URL cannot be parsed.
///
/// Carries the offending text, which argument it came from, and the
/// underlying reason reported by the parser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UrlError {
    role: UrlRole,
    input: String,
    reason: url::ParseError,
}

impl UrlError {
    fn new(role: UrlRole, input: &str, reason: url::ParseError) -> Self {
        Self {
            role,
            input: input.to_owned(),
            reason,
        }
    }

    /// Returns which argument failed to parse.
    pub fn role(&self) -> UrlRole {
        self.role
    }

    /// Returns the text that failed to parse.
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Returns the parser's reason for rejecting the input.
    pub fn reason(&self) -> url::ParseError {
        self.reason
    }
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid {} URL {:?}: {}",
            self.role, self.input, self.reason
        )
    }
}

impl Error for UrlError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(&self.reason)
    }
}

/// Parses `input` as an absolute URL, tagging any failure with `role`.
fn parse(input: &str, role: UrlRole) -> Result<Url, UrlError> {
    Url::parse(input).map_err(|e| UrlError::new(role, input, e))
}

/// Returns the canonical form of the absolute URL `input`.
///
/// The scheme and host are lowercased, default ports are removed, and `.`
/// and `..` path segments are resolved.
///
/// # Errors
///
/// Returns [`UrlError`] if `input` is not a valid absolute URL.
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
    parse(input, UrlRole::Input).map(String::from)
}

/// Resolves `reference` against the absolute URL `base`, as a browser does.
///
/// `reference` may be absolute, in which case it replaces `base` entirely.
/// The result is in the same canonical form produced by [`normalize`].
///
/// # Errors
///
/// Returns [`UrlError`] with role [`UrlRole::Base`] if `base` is not a valid
/// absolute URL, or role [`UrlRole::Reference`] if `reference` cannot be
/// resolved against it (including when `base` cannot act as a base, as with
/// `mailto:` URLs and a relative reference).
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
    let base_url = parse(base, UrlRole::Base)?;
    base_url
        .join(reference)
        .map(String::from)
        .map_err(|e| UrlError::new(UrlRole::Reference, reference, e))
}

/// Reports whether `a` and `b` share the same scheme, host and port.
///
/// An omitted port is treated as the scheme's default port, so
/// `http://a.com` and `http://a.com:80` are the same origin. Host and scheme
/// comparisons are case-insensitive because both URLs are normalized first.
///
/// # Errors
///
/// Returns [`UrlError`] if either argument is not a valid absolute URL.
///
/// # Examples
///
/// ```
/// assert!(urltools::same_origin("http://a.com/x", "HTTP://A.com:80/y").unwrap());
/// assert!(!urltools::same_origin("http://a.com", "https://a.com").unwrap());
/// ```
pub fn same_origin(a: &str, b: &str) -> Result<bool, UrlError> {
    let a = parse(a, UrlRole::First)?;
    let b = parse(b, UrlRole::Second)?;
    Ok(a.scheme() == b.scheme()
        && a.host() == b.host()
        && a.port_or_known_default() == b.port_or_known_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_canonicalizes_example_from_spec() {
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
    fn normalize_does_not_climb_above_root() {
        assert_eq!(
            normalize("http://example.com/../../a").unwrap(),
            "http://example.com/a"
        );
    }

    #[test]
    fn normalize_preserves_path_case_query_and_fragment() {
        assert_eq!(
            normalize("http://EXAMPLE.com/Path?Q=1#Frag").unwrap(),
            "http://example.com/Path?Q=1#Frag"
        );
    }

    #[test]
    fn normalize_rejects_relative_url() {
        let err = normalize("/just/a/path").unwrap_err();
        assert_eq!(err.role(), UrlRole::Input);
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
        let err = normalize("http://:80/").unwrap_err();
        assert_eq!(err.reason(), url::ParseError::EmptyHost);
    }

    #[test]
    fn error_message_includes_role_input_and_reason() {
        let err = normalize("nope").unwrap_err();
        let message = err.to_string();
        assert!(message.contains("input"), "{message}");
        assert!(message.contains("\"nope\""), "{message}");
        assert!(message.contains("relative URL without a base"), "{message}");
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
        assert_eq!(
            join("https://a.com/x/y?q=1", "/z").unwrap(),
            "https://a.com/z"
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
    fn join_resolves_query_and_fragment_only_references() {
        assert_eq!(
            join("https://a.com/x?old", "?new").unwrap(),
            "https://a.com/x?new"
        );
        assert_eq!(
            join("https://a.com/x?q", "#frag").unwrap(),
            "https://a.com/x?q#frag"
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
    fn join_with_empty_reference_drops_fragment() {
        assert_eq!(
            join("https://a.com/x?q#frag", "").unwrap(),
            "https://a.com/x?q"
        );
    }

    #[test]
    fn join_reports_invalid_base() {
        let err = join("not a url", "z").unwrap_err();
        assert_eq!(err.role(), UrlRole::Base);
        assert_eq!(err.input(), "not a url");
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
    }

    #[test]
    fn join_reports_invalid_reference() {
        let err = join("https://a.com/", "http://[::1/").unwrap_err();
        assert_eq!(err.role(), UrlRole::Reference);
        assert_eq!(err.reason(), url::ParseError::InvalidIpv6Address);
    }

    #[test]
    fn join_reports_base_that_cannot_be_a_base() {
        let err = join("mailto:someone@example.com", "z").unwrap_err();
        assert_eq!(err.role(), UrlRole::Reference);
        assert_eq!(
            err.reason(),
            url::ParseError::RelativeUrlWithCannotBeABaseBase
        );
    }

    #[test]
    fn same_origin_ignores_path_query_and_fragment() {
        assert!(same_origin("https://a.com/x?q#f", "https://a.com/y").unwrap());
    }

    #[test]
    fn same_origin_counts_default_ports() {
        assert!(same_origin("http://a.com/", "http://a.com:80/").unwrap());
        assert!(same_origin("https://a.com/", "https://a.com:443/").unwrap());
    }

    #[test]
    fn same_origin_is_case_insensitive_for_scheme_and_host() {
        assert!(same_origin("HTTP://A.COM/", "http://a.com/").unwrap());
    }

    #[test]
    fn same_origin_differs_by_scheme() {
        assert!(!same_origin("http://a.com/", "https://a.com/").unwrap());
    }

    #[test]
    fn same_origin_differs_by_host() {
        assert!(!same_origin("http://a.com/", "http://www.a.com/").unwrap());
    }

    #[test]
    fn same_origin_differs_by_port() {
        assert!(!same_origin("http://a.com/", "http://a.com:8080/").unwrap());
        // 443 is not the default for http.
        assert!(!same_origin("http://a.com/", "http://a.com:443/").unwrap());
    }

    #[test]
    fn same_origin_reports_which_url_is_invalid() {
        let err = same_origin("bad", "http://a.com/").unwrap_err();
        assert_eq!(err.role(), UrlRole::First);

        let err = same_origin("http://a.com/", "http://a.com:x/").unwrap_err();
        assert_eq!(err.role(), UrlRole::Second);
        assert_eq!(err.reason(), url::ParseError::InvalidPort);
    }
}
