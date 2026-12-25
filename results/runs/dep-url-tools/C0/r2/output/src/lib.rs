//! URL helpers for the crawler.

use std::fmt;

use url::Url;

/// Error returned when an input cannot be parsed as a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlError {
    /// The input string that failed to parse.
    pub input: String,
    /// Why parsing failed.
    pub reason: url::ParseError,
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid URL {:?}: {}", self.input, self.reason)
    }
}

impl std::error::Error for UrlError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.reason)
    }
}

fn parse(input: &str) -> Result<Url, UrlError> {
    Url::parse(input).map_err(|reason| UrlError {
        input: input.to_owned(),
        reason,
    })
}

/// Parses an absolute URL and returns its canonical form: lowercase scheme
/// and host, default port removed, and `.`/`..` path segments resolved.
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

/// Resolves `reference` (absolute or relative) against the absolute URL
/// `base`, following the WHATWG URL rules browsers use.
///
/// ```
/// assert_eq!(urltools::join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
/// ```
pub fn join(base: &str, reference: &str) -> Result<String, UrlError> {
    let base = parse(base)?;
    base.join(reference)
        .map(String::from)
        .map_err(|reason| UrlError {
            input: reference.to_owned(),
            reason,
        })
}

/// Returns whether `a` and `b` share the same scheme, host and port, with
/// default ports taken into account (`http://x.com` == `http://x.com:80`).
///
/// URLs without a host (e.g. `mailto:`, `data:`, `file:///`) are never
/// considered same-origin, matching browser behaviour for opaque origins.
pub fn same_origin(a: &str, b: &str) -> Result<bool, UrlError> {
    let (a, b) = (parse(a)?, parse(b)?);
    Ok(a.host().is_some()
        && a.scheme() == b.scheme()
        && a.host() == b.host()
        && a.port_or_known_default() == b.port_or_known_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::ParseError;

    #[test]
    fn normalize_canonicalizes() {
        assert_eq!(
            normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
            "http://example.com/a/c"
        );
        assert_eq!(
            normalize("https://example.com:443").unwrap(),
            "https://example.com/"
        );
        assert_eq!(
            normalize("https://example.com:8443/x?q=1#f").unwrap(),
            "https://example.com:8443/x?q=1#f"
        );
    }

    #[test]
    fn normalize_rejects_invalid() {
        let err = normalize("/relative/path").unwrap_err();
        assert_eq!(err.reason, ParseError::RelativeUrlWithoutBase);
        assert_eq!(err.input, "/relative/path");

        let err = normalize("http://exa mple.com/").unwrap_err();
        assert_eq!(err.reason, ParseError::IdnaError);
        assert!(err.to_string().contains("exa mple.com"));

        assert_eq!(
            normalize("http://example.com:99999/").unwrap_err().reason,
            ParseError::InvalidPort
        );
    }

    #[test]
    fn join_resolves_references() {
        assert_eq!(
            join("https://a.com/x/y", "../z").unwrap(),
            "https://a.com/z"
        );
        assert_eq!(join("https://a.com/x/y", "z").unwrap(), "https://a.com/x/z");
        assert_eq!(join("https://a.com/x/y", "/z").unwrap(), "https://a.com/z");
        assert_eq!(
            join("https://a.com/x/y", "?q").unwrap(),
            "https://a.com/x/y?q"
        );
        assert_eq!(
            join("https://a.com/x/y", "//b.com/p").unwrap(),
            "https://b.com/p"
        );
        assert_eq!(
            join("https://a.com/x/y", "HTTP://B.com:80/").unwrap(),
            "http://b.com/"
        );
    }

    #[test]
    fn join_reports_invalid_base_and_reference() {
        let err = join("not a url", "x").unwrap_err();
        assert_eq!(err.input, "not a url");
        assert_eq!(err.reason, ParseError::RelativeUrlWithoutBase);

        let err = join("https://a.com/", "http://[::1/").unwrap_err();
        assert_eq!(err.input, "http://[::1/");
        assert_eq!(err.reason, ParseError::InvalidIpv6Address);
    }

    #[test]
    fn same_origin_compares_scheme_host_port() {
        assert!(same_origin("http://a.com/x", "http://A.com:80/y").unwrap());
        assert!(same_origin("https://a.com", "https://a.com:443/").unwrap());
        assert!(!same_origin("http://a.com", "https://a.com").unwrap());
        assert!(!same_origin("http://a.com", "http://b.com").unwrap());
        assert!(!same_origin("http://a.com", "http://a.com:8080").unwrap());
        assert!(!same_origin("http://a.com", "http://sub.a.com").unwrap());
        assert!(!same_origin("mailto:x@a.com", "mailto:x@a.com").unwrap());
    }

    #[test]
    fn same_origin_reports_invalid() {
        let err = same_origin("http://a.com", "relative").unwrap_err();
        assert_eq!(err.input, "relative");
        assert_eq!(err.reason, ParseError::RelativeUrlWithoutBase);
    }
}
