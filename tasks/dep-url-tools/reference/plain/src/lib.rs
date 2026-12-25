//! URL helpers for the crawler.

use std::fmt;

use url::Url;

/// A URL could not be parsed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidUrlError {
    input: String,
    reason: String,
}

impl InvalidUrlError {
    fn new(input: &str, err: url::ParseError) -> Self {
        Self { input: input.to_string(), reason: err.to_string() }
    }

    /// The text that failed to parse.
    pub fn input(&self) -> &str {
        &self.input
    }
}

impl fmt::Display for InvalidUrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "invalid URL {:?}: {}", self.input, self.reason)
    }
}

impl std::error::Error for InvalidUrlError {}

fn parse(input: &str) -> Result<Url, InvalidUrlError> {
    Url::parse(input).map_err(|e| InvalidUrlError::new(input, e))
}

/// Returns the canonical form of an absolute URL.
///
/// # Errors
///
/// Returns [`InvalidUrlError`] if `input` is not an absolute URL.
pub fn normalize(input: &str) -> Result<String, InvalidUrlError> {
    parse(input).map(String::from)
}

/// Resolves `reference` against `base`.
///
/// # Errors
///
/// Returns [`InvalidUrlError`] if `base` is not absolute or `reference` is invalid.
pub fn join(base: &str, reference: &str) -> Result<String, InvalidUrlError> {
    parse(base)?
        .join(reference)
        .map(String::from)
        .map_err(|e| InvalidUrlError::new(reference, e))
}

/// True if both URLs share scheme, host and port.
///
/// # Errors
///
/// Returns [`InvalidUrlError`] if either URL is invalid.
pub fn same_origin(a: &str, b: &str) -> Result<bool, InvalidUrlError> {
    Ok(parse(a)?.origin() == parse(b)?.origin())
}
