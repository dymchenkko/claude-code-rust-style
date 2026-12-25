//! URL helpers for the crawler.
//!
//! All parsing follows the WHATWG URL Standard (the same rules browsers use),
//! via the [`url`] crate.

use std::error::Error;
use std::fmt;

use url::Url;

/// Error returned when an input cannot be parsed as a URL.
///
/// It records which input failed and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlError {
    input: String,
    reason: url::ParseError,
}

impl UrlError {
    /// The string that failed to parse.
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Why the input failed to parse.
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

fn parse(input: &str) -> Result<Url, UrlError> {
    Url::parse(input).map_err(|reason| UrlError {
        input: input.to_owned(),
        reason,
    })
}

/// Parses an absolute URL and returns its canonical form.
///
/// The scheme and host are lowercased, default ports are removed and
/// `.`/`..` path segments are resolved.
///
/// ```
/// assert_eq!(
///     urltools::normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
///     "http://example.com/a/c",
/// );
/// ```
pub fn normalize(input: &str) -> Result<String, UrlError> {
    parse(input).map(String::from)
}

/// Resolves a possibly relative `reference` against the absolute URL `base`,
/// the way a browser does.
///
/// If `reference` is itself absolute it replaces `base`. Fails if `base` is
/// not a valid absolute URL or the reference cannot be resolved against it.
///
/// ```
/// assert_eq!(urltools::join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
/// ```
pub fn join(base: &str, reference: &str) -> Result<String, UrlError> {
    let base_url = parse(base)?;
    base_url
        .join(reference)
        .map(String::from)
        .map_err(|reason| UrlError {
            input: reference.to_owned(),
            reason,
        })
}

/// Returns whether two absolute URLs have the same scheme, host and port.
///
/// An omitted port counts as the scheme's default port, so
/// `http://a.com` and `http://a.com:80` are the same origin.
///
/// Returns an error if either input is not a valid URL, so that callers can
/// tell "different origin" apart from "could not parse".
///
/// ```
/// assert!(urltools::same_origin("http://a.com/x", "http://A.com:80/y").unwrap());
/// assert!(!urltools::same_origin("http://a.com", "https://a.com").unwrap());
/// ```
pub fn same_origin(a: &str, b: &str) -> Result<bool, UrlError> {
    let a = parse(a)?;
    let b = parse(b)?;
    Ok(a.scheme() == b.scheme()
        && a.host() == b.host()
        && a.port_or_known_default() == b.port_or_known_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_example_from_spec() {
        assert_eq!(
            normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
            "http://example.com/a/c"
        );
    }

    #[test]
    fn normalize_removes_default_https_port_and_keeps_others() {
        assert_eq!(normalize("https://a.com:443/").unwrap(), "https://a.com/");
        assert_eq!(normalize("https://a.com:8443/").unwrap(), "https://a.com:8443/");
        assert_eq!(normalize("http://a.com:443/").unwrap(), "http://a.com:443/");
    }

    #[test]
    fn normalize_keeps_query_and_fragment() {
        assert_eq!(
            normalize("http://A.com/p/../q?x=1#Frag").unwrap(),
            "http://a.com/q?x=1#Frag"
        );
    }

    #[test]
    fn normalize_adds_root_path() {
        assert_eq!(normalize("http://a.com").unwrap(), "http://a.com/");
    }

    #[test]
    fn normalize_dotdot_does_not_escape_root() {
        assert_eq!(normalize("http://a.com/../../x").unwrap(), "http://a.com/x");
    }

    #[test]
    fn normalize_rejects_relative_url_with_reason() {
        let err = normalize("/just/a/path").unwrap_err();
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
        assert_eq!(err.input(), "/just/a/path");
        assert!(err.to_string().contains("/just/a/path"));
    }

    #[test]
    fn normalize_rejects_invalid_port_and_empty_host() {
        assert_eq!(
            normalize("http://a.com:99999/").unwrap_err().reason(),
            url::ParseError::InvalidPort
        );
        assert_eq!(
            normalize("http:///").unwrap_err().reason(),
            url::ParseError::EmptyHost
        );
    }

    #[test]
    fn join_example_from_spec() {
        assert_eq!(join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
    }

    #[test]
    fn join_relative_forms() {
        let base = "https://a.com/x/y?q=1";
        assert_eq!(join(base, "z").unwrap(), "https://a.com/x/z");
        assert_eq!(join(base, "/z").unwrap(), "https://a.com/z");
        assert_eq!(join(base, "?r=2").unwrap(), "https://a.com/x/y?r=2");
        assert_eq!(join(base, "#f").unwrap(), "https://a.com/x/y?q=1#f");
        assert_eq!(join(base, "").unwrap(), "https://a.com/x/y?q=1");
        assert_eq!(join(base, "//b.com/p").unwrap(), "https://b.com/p");
    }

    #[test]
    fn join_absolute_reference_replaces_base() {
        assert_eq!(
            join("https://a.com/x", "HTTP://B.com:80/./p").unwrap(),
            "http://b.com/p"
        );
    }

    #[test]
    fn join_rejects_invalid_base() {
        let err = join("not a url", "z").unwrap_err();
        assert_eq!(err.input(), "not a url");
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
    }

    #[test]
    fn join_rejects_invalid_reference() {
        let err = join("https://a.com/", "http://[::1").unwrap_err();
        assert_eq!(err.input(), "http://[::1");
        assert_eq!(err.reason(), url::ParseError::InvalidIpv6Address);
    }

    #[test]
    fn same_origin_counts_default_ports() {
        assert!(same_origin("http://a.com/x", "http://a.com:80/y").unwrap());
        assert!(same_origin("https://a.com:443", "https://a.com").unwrap());
    }

    #[test]
    fn same_origin_ignores_case_path_query_fragment() {
        assert!(same_origin("HTTP://A.COM/x?1#a", "http://a.com/y?2#b").unwrap());
    }

    #[test]
    fn same_origin_differs_on_scheme_host_or_port() {
        assert!(!same_origin("http://a.com", "https://a.com").unwrap());
        assert!(!same_origin("http://a.com", "http://b.com").unwrap());
        assert!(!same_origin("http://a.com", "http://www.a.com").unwrap());
        assert!(!same_origin("http://a.com", "http://a.com:8080").unwrap());
        // Explicit port 443 on http is not the default.
        assert!(!same_origin("http://a.com", "http://a.com:443").unwrap());
    }

    #[test]
    fn same_origin_reports_invalid_input() {
        let err = same_origin("http://a.com", "relative/path").unwrap_err();
        assert_eq!(err.input(), "relative/path");
        assert_eq!(err.reason(), url::ParseError::RelativeUrlWithoutBase);
    }
}
