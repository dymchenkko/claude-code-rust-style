//! URL helpers for the crawler.
//!
//! This crate wraps the [`url`](https://docs.rs/url) crate (a WHATWG URL Standard
//! implementation) with a few small, string-in/string-out helpers:
//!
//! - [`normalize`] turns an absolute URL into its canonical form.
//! - [`join`] resolves a (possibly relative) reference against a base URL.
//! - [`same_origin`] checks whether two URLs share scheme, host and port.
//!
//! All functions report malformed input through [`UrlError`], which says which
//! input was rejected and why.
//!
//! # Examples
//!
//! ```
//! # fn main() -> Result<(), urltools::UrlError> {
//! assert_eq!(urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?, "http://example.com/a/c");
//! assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
//! assert!(urltools::same_origin("http://a.com/x", "http://A.com:80/y")?);
//! # Ok(())
//! # }
//! ```

mod error;

pub use error::{InputRole, UrlError};

use url::Url;

/// Parses an absolute URL and returns its canonical form.
///
/// Canonicalization follows the WHATWG URL Standard, which means, among other things:
///
/// - the scheme and host are lowercased (international hosts are converted to Punycode),
/// - the port is removed when it is the scheme's default (e.g. `:80` for `http`),
/// - `.` and `..` path segments are resolved,
/// - an empty path on `http`/`https` URLs becomes `/`,
/// - characters that are not allowed in a URL are percent-encoded.
///
/// # Errors
///
/// Returns a [`UrlError`] with role [`InputRole::Url`] if `input` is not a valid
/// absolute URL (for example a relative reference such as `/a/b`, or an invalid
/// host or port).
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// assert_eq!(urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?, "http://example.com/a/c");
/// assert!(urltools::normalize("/relative/path").is_err());
/// # Ok(())
/// # }
/// ```
pub fn normalize(input: impl AsRef<str>) -> Result<String, UrlError> {
    parse(input.as_ref(), InputRole::Url).map(String::from)
}

/// Resolves `reference` against the absolute URL `base`, the way a browser does.
///
/// `reference` may be absolute (in which case it replaces `base`), scheme-relative
/// (`//host/path`), path-absolute (`/path`), path-relative (`../path`), or just a
/// query or fragment. The result is returned in canonical form, as with [`normalize`].
///
/// # Errors
///
/// Returns a [`UrlError`] if:
///
/// - `base` is not a valid absolute URL (role [`InputRole::Base`]), or
/// - `reference` cannot be resolved against `base` (role [`InputRole::Reference`]),
///   e.g. because it contains an invalid port, or because `base` cannot serve as a
///   base (such as `mailto:` URLs) and `reference` is relative.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
/// assert_eq!(urltools::join("https://a.com/x/y", "?q=1")?, "https://a.com/x/y?q=1");
/// assert_eq!(urltools::join("https://a.com/x/y", "//b.com/w")?, "https://b.com/w");
/// # Ok(())
/// # }
/// ```
pub fn join(base: impl AsRef<str>, reference: impl AsRef<str>) -> Result<String, UrlError> {
    let reference = reference.as_ref();
    let base = parse(base.as_ref(), InputRole::Base)?;
    base.join(reference)
        .map(String::from)
        .map_err(|e| UrlError::new(InputRole::Reference, reference, e))
}

/// Returns `true` if `a` and `b` have the same scheme, host and port.
///
/// Both URLs are canonicalized first, so differences in letter case and explicit
/// default ports do not matter: `http://A.com` and `http://a.com:80/x` are the same
/// origin, while `http://a.com` and `https://a.com` or `http://a.com:8080` are not.
///
/// URLs without a host (such as `mailto:` or `data:` URLs) have no meaningful
/// origin, so they are never considered the same origin as anything, mirroring
/// the "opaque origin" rule browsers use.
///
/// # Errors
///
/// Returns a [`UrlError`] if either input is not a valid absolute URL. The error's
/// role is [`InputRole::First`] for `a` and [`InputRole::Second`] for `b`.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// assert!(urltools::same_origin("http://a.com/x", "HTTP://A.COM:80/y")?);
/// assert!(!urltools::same_origin("http://a.com", "https://a.com")?);
/// # Ok(())
/// # }
/// ```
pub fn same_origin(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<bool, UrlError> {
    let a = parse(a.as_ref(), InputRole::First)?;
    let b = parse(b.as_ref(), InputRole::Second)?;

    let (Some(host_a), Some(host_b)) = (a.host(), b.host()) else {
        return Ok(false);
    };

    Ok(a.scheme() == b.scheme()
        && host_a == host_b
        && a.port_or_known_default() == b.port_or_known_default())
}

fn parse(input: &str, role: InputRole) -> Result<Url, UrlError> {
    Url::parse(input).map_err(|e| UrlError::new(role, input, e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_canonicalizes() {
        assert_eq!(
            normalize("HTTP://Example.COM:80/a/./b/../c").unwrap(),
            "http://example.com/a/c"
        );
    }

    #[test]
    fn normalize_rejects_relative() {
        let err = normalize("a/b").unwrap_err();
        assert_eq!(err.role(), InputRole::Url);
        assert!(err.is_relative_without_base());
    }

    #[test]
    fn join_resolves_relative() {
        assert_eq!(join("https://a.com/x/y", "../z").unwrap(), "https://a.com/z");
    }

    #[test]
    fn same_origin_counts_default_ports() {
        assert!(same_origin("https://a.com", "https://a.com:443/p").unwrap());
    }
}
