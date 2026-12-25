//! Error type for the URL helpers.

use std::backtrace::Backtrace;
use std::fmt;

/// Identifies which argument of a helper function was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum InputRole {
    /// The single URL passed to [`normalize`](crate::normalize).
    Url,
    /// The base URL passed to [`join`](crate::join).
    Base,
    /// The reference passed to [`join`](crate::join).
    Reference,
    /// The first URL passed to [`same_origin`](crate::same_origin).
    First,
    /// The second URL passed to [`same_origin`](crate::same_origin).
    Second,
}

impl fmt::Display for InputRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Url => "URL",
            Self::Base => "base URL",
            Self::Reference => "reference",
            Self::First => "first URL",
            Self::Second => "second URL",
        })
    }
}

/// An input could not be parsed or resolved as a URL.
///
/// The [`Display`](fmt::Display) output names the offending input and the reason,
/// e.g. ``invalid base URL `http://[::1`: invalid IPv6 address``.
/// Use [`role`](Self::role), [`input`](Self::input) and [`reason`](Self::reason)
/// to inspect the error programmatically.
pub struct UrlError {
    role: InputRole,
    input: String,
    cause: url::ParseError,
    backtrace: Backtrace,
}

impl UrlError {
    pub(crate) fn new(role: InputRole, input: &str, cause: url::ParseError) -> Self {
        Self {
            role,
            input: input.to_owned(),
            cause,
            backtrace: Backtrace::capture(),
        }
    }

    /// Which argument was rejected.
    #[must_use]
    pub fn role(&self) -> InputRole {
        self.role
    }

    /// The rejected input, exactly as it was passed in.
    #[must_use]
    pub fn input(&self) -> &str {
        &self.input
    }

    /// A human-readable explanation of why the input was rejected.
    #[must_use]
    pub fn reason(&self) -> String {
        self.cause.to_string()
    }

    /// Returns `true` if the input was a relative reference where an absolute
    /// URL was required, or was relative to a base that cannot be a base
    /// (such as a `mailto:` URL).
    #[must_use]
    pub fn is_relative_without_base(&self) -> bool {
        matches!(
            self.cause,
            url::ParseError::RelativeUrlWithoutBase
                | url::ParseError::RelativeUrlWithCannotBeABaseBase
        )
    }

    /// Returns `true` if the host part of the input was empty or invalid.
    #[must_use]
    pub fn is_invalid_host(&self) -> bool {
        matches!(
            self.cause,
            url::ParseError::EmptyHost
                | url::ParseError::IdnaError
                | url::ParseError::InvalidIpv4Address
                | url::ParseError::InvalidIpv6Address
                | url::ParseError::InvalidDomainCharacter
        )
    }

    /// Returns `true` if the port part of the input was invalid or out of range.
    #[must_use]
    pub fn is_invalid_port(&self) -> bool {
        matches!(self.cause, url::ParseError::InvalidPort)
    }

    /// The backtrace captured when the error was created.
    ///
    /// Only populated when backtraces are enabled (e.g. via `RUST_BACKTRACE=1`).
    #[must_use]
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Display for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid {} `{}`: {}", self.role, self.input, self.cause)
    }
}

impl fmt::Debug for UrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UrlError")
            .field("role", &self.role)
            .field("input", &self.input)
            .field("reason", &self.reason())
            .field("backtrace", &self.backtrace)
            .finish()
    }
}

impl std::error::Error for UrlError {}
