//! URL helpers for the crawler.
//!
//! All parsing follows the WHATWG URL Standard (via the [`url`] crate), which is
//! what browsers implement. Parsing already canonicalises a URL: the scheme and
//! host are lowercased, default ports are dropped and `.`/`..` path segments are
//! resolved.

use std::fmt;

use url::Url;

/// An input that could not be parsed as a URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UrlError {
    /// The string that failed to parse.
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

/// Parses an absolute URL and returns its canonical form.
///
/// The scheme and host are lowercased, default ports are removed and `.`/`..`
/// path segments are resolved.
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

/// Resolves `reference` (absolute or relative) against the absolute URL `base`,
/// the way a browser resolves a link.
///
/// ```
/// assert_eq!(urltools::join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
/// ```
///
/// An error is returned if `base` is not a valid absolute URL, or if `reference`
/// cannot be resolved against it. The error's `input` names the offending string.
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

/// Returns whether `a` and `b` have the same scheme, host and port.
///
/// A missing port is treated as the scheme's default port, so
/// `http://a.com` and `http://a.com:80` are the same origin.
///
/// ```
/// assert!(urltools::same_origin("http://a.com/x", "HTTP://A.com:80/y").unwrap());
/// assert!(!urltools::same_origin("http://a.com", "https://a.com").unwrap());
/// ```
pub fn same_origin(a: &str, b: &str) -> Result<bool, UrlError> {
    let a = parse(a)?;
    let b = parse(b)?;
    Ok(a.scheme() == b.scheme()
        && a.host_str() == b.host_str()
        && a.port_or_known_default() == b.port_or_known_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use url::ParseError;

    #[test]
    fn normalize_example_from_spec() {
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
    fn normalize_adds_root_path_and_keeps_query_and_fragment() {
        assert_eq!(normalize("http://a.com").unwrap(), "http://a.com/");
        assert_eq!(
            normalize("http://a.com/../../p?q=1#Frag").unwrap(),
            "http://a.com/p?q=1#Frag"
        );
    }

    #[test]
    fn normalize_preserves_path_case() {
        assert_eq!(normalize("http://A.com/Path").unwrap(), "http://a.com/Path");
    }

    #[test]
    fn normalize_rejects_relative_url() {
        let err = normalize("/just/a/path").unwrap_err();
        assert_eq!(err.input, "/just/a/path");
        assert_eq!(err.reason, ParseError::RelativeUrlWithoutBase);
        assert!(err.to_string().contains("relative URL without a base"));
    }

    #[test]
    fn normalize_rejects_bad_port_and_host() {
        assert_eq!(
            normalize("http://a.com:99999/").unwrap_err().reason,
            ParseError::InvalidPort
        );
        assert_eq!(normalize("http:///").unwrap_err().reason, ParseError::EmptyHost);
    }

    #[test]
    fn join_example_from_spec() {
        assert_eq!(join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
    }

    #[test]
    fn join_various_references() {
        let base = "https://a.com/x/y?q#f";
        assert_eq!(join(base, "z").unwrap(), "https://a.com/x/z");
        assert_eq!(join(base, "/z").unwrap(), "https://a.com/z");
        assert_eq!(join(base, "?n").unwrap(), "https://a.com/x/y?n");
        assert_eq!(join(base, "#g").unwrap(), "https://a.com/x/y?q#g");
        assert_eq!(join(base, "").unwrap(), "https://a.com/x/y?q");
        assert_eq!(join(base, "//b.com/p").unwrap(), "https://b.com/p");
        assert_eq!(join(base, "HTTP://C.com:80/./p").unwrap(), "http://c.com/p");
    }

    #[test]
    fn join_rejects_invalid_base() {
        let err = join("not a url", "z").unwrap_err();
        assert_eq!(err.input, "not a url");
        assert_eq!(err.reason, ParseError::RelativeUrlWithoutBase);
    }

    #[test]
    fn join_rejects_invalid_reference() {
        let err = join("https://a.com/", "http://b.com:70000/").unwrap_err();
        assert_eq!(err.input, "http://b.com:70000/");
        assert_eq!(err.reason, ParseError::InvalidPort);
    }

    #[test]
    fn join_rejects_relative_against_cannot_be_a_base() {
        let err = join("mailto:x@a.com", "y").unwrap_err();
        assert_eq!(err.reason, ParseError::RelativeUrlWithCannotBeABaseBase);
    }

    #[test]
    fn same_origin_counts_default_ports() {
        assert!(same_origin("http://a.com/x", "http://a.com:80/y").unwrap());
        assert!(same_origin("https://A.COM", "https://a.com:443/q?z").unwrap());
    }

    #[test]
    fn same_origin_differs_on_scheme_host_or_port() {
        assert!(!same_origin("http://a.com", "https://a.com").unwrap());
        assert!(!same_origin("http://a.com", "http://b.a.com").unwrap());
        assert!(!same_origin("http://a.com", "http://a.com:8080").unwrap());
        assert!(!same_origin("https://a.com:80", "https://a.com").unwrap());
    }

    #[test]
    fn same_origin_reports_invalid_input() {
        let err = same_origin("http://a.com", "relative").unwrap_err();
        assert_eq!(err.input, "relative");
        assert_eq!(err.reason, ParseError::RelativeUrlWithoutBase);
    }
}
