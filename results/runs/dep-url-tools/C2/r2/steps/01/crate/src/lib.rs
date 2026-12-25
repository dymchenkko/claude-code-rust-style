//! URL helpers for the crawler.
//!
//! Small utilities to canonicalize URLs, resolve relative references and
//! compare origins. All functions accept anything that is `AsRef<str>` and
//! return owned [`String`]s, so no third-party types appear in the public API.
//!
//! Parsing follows the [WHATWG URL Standard](https://url.spec.whatwg.org/),
//! i.e. inputs are interpreted the same way a browser would.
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
//! assert!(urltools::same_origin("https://a.com", "https://a.com:443/x")?);
//! # Ok(())
//! # }
//! ```

use std::backtrace::Backtrace;
use std::error::Error as StdError;
use std::fmt;

use url::Url;

/// Which argument of a function failed to parse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Input,
    Base,
    Reference,
    First,
    Second,
}

impl Role {
    fn as_str(self) -> &'static str {
        match self {
            Self::Input => "URL",
            Self::Base => "base URL",
            Self::Reference => "reference",
            Self::First => "first URL",
            Self::Second => "second URL",
        }
    }
}

/// An error returned when a URL cannot be parsed or resolved.
///
/// The [`Display`](fmt::Display) output contains the offending input and the
/// reason it was rejected, e.g.
/// `invalid base URL "http://[::1": invalid IPv6 address`.
///
/// Use [`UrlError::input`] to get the rejected string and
/// [`UrlError::is_relative`] to tell apart "this is a relative URL where an
/// absolute one was required" from other syntax problems.
pub struct UrlError {
    role: Role,
    input: String,
    source: url::ParseError,
    backtrace: Backtrace,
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

    /// Returns the string that failed to parse.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// Returns `true` if the input was a relative URL where an absolute URL
    /// was required, or the base URL cannot serve as a base (e.g. `mailto:`).
    #[must_use]
    pub fn is_relative(&self) -> bool {
        matches!(
            self.source,
            url::ParseError::RelativeUrlWithoutBase
                | url::ParseError::RelativeUrlWithCannotBeABaseBase
        )
    }

    /// Returns `true` if the host part of the input was invalid
    /// (empty host, bad IPv4/IPv6 address, or an invalid domain).
    #[must_use]
    pub fn is_invalid_host(&self) -> bool {
        matches!(
            self.source,
            url::ParseError::EmptyHost
                | url::ParseError::IdnaError
                | url::ParseError::InvalidIpv4Address
                | url::ParseError::InvalidIpv6Address
                | url::ParseError::InvalidDomainCharacter
        )
    }

    /// Returns `true` if the port part of the input was invalid.
    #[must_use]
    pub fn is_invalid_port(&self) -> bool {
        matches!(self.source, url::ParseError::InvalidPort)
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated if enabled via `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`.
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Debug for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UrlError")
            .field("role", &self.role)
            .field("input", &self.input)
            .field("reason", &self.source)
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid {} {:?}: {}",
            self.role.as_str(),
            self.input,
            self.source
        )
    }
}

impl StdError for UrlError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(&self.source)
    }
}

fn parse(role: Role, input: &str) -> Result<Url, UrlError> {
    Url::parse(input).map_err(|e| UrlError::new(role, input, e))
}

/// Parses an absolute URL and returns its canonical form.
///
/// The scheme and host are lowercased, default ports (e.g. `:80` for `http`)
/// are removed, `.` and `..` path segments are resolved, and characters are
/// percent-encoded as required by the URL Standard. Special URLs with an
/// empty path get a `/` path.
///
/// # Errors
///
/// Returns a [`UrlError`] if `input` is not a valid absolute URL, for example
/// when it is relative (`/a/b`), has an invalid host or an out-of-range port.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// assert_eq!(
///     urltools::normalize("HTTP://Example.COM:80/a/./b/../c")?,
///     "http://example.com/a/c",
/// );
/// assert!(urltools::normalize("/relative/path").is_err());
/// # Ok(())
/// # }
/// ```
pub fn normalize(input: impl AsRef<str>) -> Result<String, UrlError> {
    parse(Role::Input, input.as_ref()).map(String::from)
}

/// Resolves a possibly relative `reference` against an absolute `base` URL,
/// the way a browser resolves links.
///
/// If `reference` is itself absolute it replaces `base` entirely. The result
/// is in canonical form, as returned by [`normalize`].
///
/// # Errors
///
/// Returns a [`UrlError`] if `base` is not a valid absolute URL, if `base`
/// cannot be used as a base (such as `mailto:x@y.com`), or if `reference`
/// is not a valid URL reference.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// assert_eq!(urltools::join("https://a.com/x/y", "../z")?, "https://a.com/z");
/// assert_eq!(urltools::join("https://a.com/x/y", "?q=1")?, "https://a.com/x/y?q=1");
/// # Ok(())
/// # }
/// ```
pub fn join(base: impl AsRef<str>, reference: impl AsRef<str>) -> Result<String, UrlError> {
    let reference = reference.as_ref();
    let base = parse(Role::Base, base.as_ref())?;
    base.join(reference)
        .map(String::from)
        .map_err(|e| UrlError::new(Role::Reference, reference, e))
}

/// Returns whether two absolute URLs have the same scheme, host and port.
///
/// Default ports are taken into account, so `https://a.com` and
/// `https://a.com:443` are the same origin. Host comparison happens after
/// normalization, so it is case-insensitive.
///
/// Unlike the browser notion of origin, URLs without a host (e.g. `file:` or
/// `mailto:`) are compared purely by scheme, host and port as well, so two
/// `file:///` URLs are considered the same origin.
///
/// # Errors
///
/// Returns a [`UrlError`] if either `a` or `b` is not a valid absolute URL.
///
/// # Examples
///
/// ```
/// # fn main() -> Result<(), urltools::UrlError> {
/// assert!(urltools::same_origin("https://a.com/x", "HTTPS://A.com:443/y")?);
/// assert!(!urltools::same_origin("https://a.com", "http://a.com")?);
/// # Ok(())
/// # }
/// ```
pub fn same_origin(a: impl AsRef<str>, b: impl AsRef<str>) -> Result<bool, UrlError> {
    let a = parse(Role::First, a.as_ref())?;
    let b = parse(Role::Second, b.as_ref())?;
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
    fn normalize_removes_default_ports_only() {
        assert_eq!(normalize("https://a.com:443/").unwrap(), "https://a.com/");
        assert_eq!(
            normalize("https://a.com:8443/").unwrap(),
            "https://a.com:8443/"
        );
        assert_eq!(normalize("http://a.com:443/").unwrap(), "http://a.com:443/");
    }

    #[test]
    fn normalize_adds_root_path_and_keeps_query_fragment() {
        assert_eq!(normalize("http://a.com").unwrap(), "http://a.com/");
        assert_eq!(
            normalize("http://a.com/p?Q=1#Frag").unwrap(),
            "http://a.com/p?Q=1#Frag"
        );
    }

    #[test]
    fn normalize_dot_dot_above_root_is_clamped() {
        assert_eq!(normalize("http://a.com/../../x").unwrap(), "http://a.com/x");
    }

    #[test]
    fn normalize_accepts_string_types() {
        let owned = String::from("http://A.com");
        assert_eq!(normalize(&owned).unwrap(), "http://a.com/");
        assert_eq!(normalize(owned).unwrap(), "http://a.com/");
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
    fn normalize_rejects_bad_port_and_host() {
        let err = normalize("http://a.com:99999/").unwrap_err();
        assert!(err.is_invalid_port());
        assert!(!err.is_relative());

        let err = normalize("http://[::1/").unwrap_err();
        assert!(err.is_invalid_host());

        let err = normalize("http:///").unwrap_err();
        assert!(err.is_invalid_host());
    }

    #[test]
    fn normalize_rejects_empty() {
        assert!(normalize("").unwrap_err().is_relative());
    }

    #[test]
    fn error_exposes_source() {
        let err = normalize("nope").unwrap_err();
        assert!(StdError::source(&err).is_some());
    }

    #[test]
    fn join_relative_references() {
        let base = "https://a.com/x/y";
        assert_eq!(join(base, "../z").unwrap(), "https://a.com/z");
        assert_eq!(join(base, "z").unwrap(), "https://a.com/x/z");
        assert_eq!(join(base, "/z").unwrap(), "https://a.com/z");
        assert_eq!(join(base, "?q").unwrap(), "https://a.com/x/y?q");
        assert_eq!(join(base, "#f").unwrap(), "https://a.com/x/y#f");
        assert_eq!(join(base, "").unwrap(), "https://a.com/x/y");
    }

    #[test]
    fn join_scheme_relative_and_absolute() {
        let base = "https://a.com/x/y";
        assert_eq!(join(base, "//b.com/p").unwrap(), "https://b.com/p");
        assert_eq!(join(base, "HTTP://B.com:80/").unwrap(), "http://b.com/");
    }

    #[test]
    fn join_normalizes_base() {
        assert_eq!(
            join("HTTPS://A.COM:443/x/", "y").unwrap(),
            "https://a.com/x/y"
        );
    }

    #[test]
    fn join_reports_bad_base() {
        let err = join("x/y", "z").unwrap_err();
        assert!(err.is_relative());
        assert_eq!(err.input(), "x/y");
        assert!(err.to_string().starts_with("invalid base URL"));
    }

    #[test]
    fn join_reports_cannot_be_a_base() {
        let err = join("mailto:a@b.com", "x").unwrap_err();
        assert!(err.is_relative());
        assert_eq!(err.input(), "x");
        assert!(err.to_string().starts_with("invalid reference"));
    }

    #[test]
    fn join_reports_bad_reference() {
        let err = join("https://a.com/", "http://[::1/").unwrap_err();
        assert!(err.is_invalid_host());
        assert_eq!(err.input(), "http://[::1/");
    }

    #[test]
    fn same_origin_default_ports_and_case() {
        assert!(same_origin("https://a.com/x", "https://a.com:443/y").unwrap());
        assert!(same_origin("http://A.COM", "http://a.com:80").unwrap());
    }

    #[test]
    fn same_origin_differences() {
        assert!(!same_origin("https://a.com", "http://a.com").unwrap());
        assert!(!same_origin("https://a.com", "https://b.com").unwrap());
        assert!(!same_origin("https://a.com", "https://a.com:8443").unwrap());
        assert!(!same_origin("https://a.com", "https://sub.a.com").unwrap());
    }

    #[test]
    fn same_origin_ip_hosts() {
        assert!(same_origin("http://[::1]:80/", "http://[0:0::1]/").unwrap());
        assert!(!same_origin("http://127.0.0.1/", "http://localhost/").unwrap());
    }

    #[test]
    fn same_origin_reports_which_url_is_invalid() {
        let err = same_origin("https://a.com", "nope").unwrap_err();
        assert!(err.to_string().starts_with("invalid second URL"));
        let err = same_origin("nope", "https://a.com").unwrap_err();
        assert!(err.to_string().starts_with("invalid first URL"));
    }
}
