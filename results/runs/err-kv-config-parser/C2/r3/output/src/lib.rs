//! Parse a small INI-like configuration format.
//!
//! ```text
//! # comment
//! name = demo
//!
//! [server]
//! host = 127.0.0.1
//! port = 8080
//! ```
//!
//! # Format
//!
//! - Blank lines and lines whose first non-space character is `#` are ignored.
//! - `[section]` starts a section. Section names use the same characters as keys.
//! - `key = value` sets a value. Whitespace around the key and value is trimmed. The value is
//!   the rest of the line (it may contain `=`) and may be empty.
//! - Keys contain only ASCII letters, digits, `_` and `-`.
//! - Inside a section, a key is stored as `section.key`.
//!
//! # Examples
//!
//! ```
//! let config = kvconf::parse_config("name = demo\n[server]\nport = 8080\n")?;
//! assert_eq!(config.get("name"), Some("demo"));
//! assert_eq!(config.get("server.port"), Some("8080"));
//! assert_eq!(config.len(), 2);
//! # Ok::<(), kvconf::ParseError>(())
//! ```
//!
//! Invalid input yields a [`ParseError`] carrying the 1-based line number and the kind of
//! problem:
//!
//! ```
//! let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
//! assert_eq!(err.line(), 2);
//! assert!(err.is_duplicate_key());
//! ```

use std::backtrace::Backtrace;
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// A parsed configuration: a map from full keys to values.
///
/// Keys inside a section are stored as `section.key`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    entries: HashMap<String, String>,
}

impl Config {
    /// Returns the value for the full key `key`, if present.
    ///
    /// Keys defined inside a section are looked up as `section.key`.
    ///
    /// # Examples
    ///
    /// ```
    /// let config = kvconf::parse_config("[server]\nhost = localhost")?;
    /// assert_eq!(config.get("server.host"), Some("localhost"));
    /// assert_eq!(config.get("host"), None);
    /// # Ok::<(), kvconf::ParseError>(())
    /// ```
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.get(key).map(String::as_str)
    }

    /// Returns the number of keys in the configuration.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the configuration contains no keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

impl FromStr for Config {
    type Err = ParseError;

    /// Parses a configuration; equivalent to [`parse_config`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_config(s)
    }
}

/// Parses configuration text into a [`Config`].
///
/// # Errors
///
/// Returns a [`ParseError`] for the first invalid line. Use [`ParseError::line`] for the
/// 1-based line number and the `is_*` methods to find out what went wrong:
///
/// - [`ParseError::is_malformed_line`]: the line is not a comment, section header or
///   `key = value` pair (this includes text after a section's closing `]`).
/// - [`ParseError::is_invalid_key`]: a key is empty or has characters other than ASCII
///   letters, digits, `_` and `-`.
/// - [`ParseError::is_invalid_section_name`]: a section name is empty or has invalid characters.
/// - [`ParseError::is_unterminated_section`]: a section header is missing its closing `]`.
/// - [`ParseError::is_duplicate_key`]: the same full key is set more than once.
pub fn parse_config(text: &str) -> Result<Config, ParseError> {
    let mut entries = HashMap::new();
    let mut section: Option<&str> = None;

    for (index, raw) in text.lines().enumerate() {
        let line_number = index + 1;
        let line = raw.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let Some((name, trailing)) = rest.split_once(']') else {
                return Err(ParseError::new(ErrorKind::UnterminatedSection, line_number));
            };
            if !trailing.trim().is_empty() {
                return Err(ParseError::new(ErrorKind::MalformedLine, line_number));
            }
            let name = name.trim();
            if !is_valid_name(name) {
                return Err(ParseError::new(ErrorKind::InvalidSectionName, line_number));
            }
            section = Some(name);
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(ParseError::new(ErrorKind::MalformedLine, line_number));
        };
        let key = key.trim();
        if !is_valid_name(key) {
            return Err(ParseError::new(ErrorKind::InvalidKey, line_number));
        }

        let full_key = match section {
            Some(section) => format!("{section}.{key}"),
            None => key.to_owned(),
        };
        if entries.contains_key(&full_key) {
            return Err(ParseError::new(ErrorKind::DuplicateKey, line_number));
        }
        entries.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { entries })
}

fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// An error returned when configuration text is invalid.
///
/// Carries the 1-based line number of the offending line ([`ParseError::line`]) and the kind
/// of problem, queried through the `is_*` methods. New kinds of problems may be added in
/// future versions, so callers should not assume one of the `is_*` methods always returns
/// `true`.
pub struct ParseError {
    kind: ErrorKind,
    line: usize,
    backtrace: Backtrace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    MalformedLine,
    InvalidKey,
    InvalidSectionName,
    UnterminatedSection,
    DuplicateKey,
}

impl ParseError {
    fn new(kind: ErrorKind, line: usize) -> Self {
        Self {
            kind,
            line,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the 1-based line number where the problem was found.
    #[must_use]
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns `true` if the line is not a comment, section header or `key = value` pair.
    #[must_use]
    pub fn is_malformed_line(&self) -> bool {
        self.kind == ErrorKind::MalformedLine
    }

    /// Returns `true` if a key is empty or contains invalid characters.
    #[must_use]
    pub fn is_invalid_key(&self) -> bool {
        self.kind == ErrorKind::InvalidKey
    }

    /// Returns `true` if a section name is empty or contains invalid characters.
    #[must_use]
    pub fn is_invalid_section_name(&self) -> bool {
        self.kind == ErrorKind::InvalidSectionName
    }

    /// Returns `true` if a section header is missing its closing `]`.
    #[must_use]
    pub fn is_unterminated_section(&self) -> bool {
        self.kind == ErrorKind::UnterminatedSection
    }

    /// Returns `true` if the same full key was set more than once.
    #[must_use]
    pub fn is_duplicate_key(&self) -> bool {
        self.kind == ErrorKind::DuplicateKey
    }

    /// Returns the backtrace captured when the error was created.
    ///
    /// The backtrace is only populated when enabled through `RUST_BACKTRACE` or
    /// `RUST_LIB_BACKTRACE`; see [`Backtrace::capture`].
    pub fn backtrace(&self) -> &Backtrace {
        &self.backtrace
    }
}

impl fmt::Debug for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseError")
            .field("kind", &self.kind)
            .field("line", &self.line)
            .finish_non_exhaustive()
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let problem = match self.kind {
            ErrorKind::MalformedLine => "expected `key = value`, a `[section]` header or a comment",
            ErrorKind::InvalidKey => {
                "invalid key: keys must be non-empty and contain only ASCII letters, digits, `_` and `-`"
            }
            ErrorKind::InvalidSectionName => {
                "invalid section name: names must be non-empty and contain only ASCII letters, digits, `_` and `-`"
            }
            ErrorKind::UnterminatedSection => "unterminated section header: missing `]`",
            ErrorKind::DuplicateKey => "duplicate key",
        };
        write!(f, "line {}: {problem}", self.line)
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_is_send_sync_static() {
        fn assert_traits<T: Send + Sync + 'static + std::error::Error>() {}
        fn assert_config<T: Send + Sync + 'static>() {}
        assert_traits::<ParseError>();
        assert_config::<Config>();
    }

    #[test]
    fn valid_names() {
        assert!(is_valid_name("a-B_9"));
        assert!(!is_valid_name(""));
        assert!(!is_valid_name("a.b"));
        assert!(!is_valid_name("a b"));
        assert!(!is_valid_name("é"));
    }
}
