//! Parse a small INI-like configuration format.
//!
//! The entry point is [`parse_config`], which turns configuration text into a
//! [`Config`] or reports a [`ParseError`] that names the offending line.
//!
//! # Format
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
//! - Blank lines and lines whose first non-whitespace character is `#` are ignored.
//! - `[section]` starts a section. All following keys are stored as
//!   `section.key`, so `port` above is available as `server.port`.
//! - `key = value` sets a value. Whitespace around the key and the value is
//!   trimmed. The value is everything after the first `=` and may be empty or
//!   contain further `=` characters.
//! - Keys and section names consist only of ASCII letters, digits, `_` and `-`,
//!   and must not be empty.
//!
//! A text is rejected if it sets the same full key twice, contains an empty or
//! invalid key or section name, contains an unterminated `[section`, or has a
//! line that is neither blank, a comment, a section header nor a `key = value`
//! pair. Parsing stops at the first problem.
//!
//! Lines are split as by [`str::lines`], so both `\n` and `\r\n` endings work.
//!
//! # Examples
//!
//! ```
//! # fn main() -> Result<(), kvconf::ParseError> {
//! let config = kvconf::parse_config("name = demo\n[server]\nport = 8080\n")?;
//! assert_eq!(config.get("name"), Some("demo"));
//! assert_eq!(config.get("server.port"), Some("8080"));
//! assert_eq!(config.len(), 2);
//! # Ok(())
//! # }
//! ```
//!
//! Handling errors:
//!
//! ```
//! let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
//! assert_eq!(err.line(), 2);
//! assert!(err.is_duplicate_key());
//! ```

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::HashMap;
use std::fmt;
use std::str::FromStr;

/// A parsed configuration: a set of unique keys mapped to string values.
///
/// Keys defined inside a `[section]` are stored with the section prefix,
/// e.g. `server.port`. Create one with [`parse_config`] or [`str::parse`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    entries: HashMap<String, String>,
}

impl Config {
    /// Returns the value stored under the full `key`, if any.
    ///
    /// Keys inside a section must be given with their prefix (`server.port`).
    ///
    /// # Examples
    ///
    /// ```
    /// let config = kvconf::parse_config("[db]\nurl = x").unwrap();
    /// assert_eq!(config.get("db.url"), Some("x"));
    /// assert_eq!(config.get("url"), None);
    /// ```
    #[must_use]
    pub fn get(&self, key: impl AsRef<str>) -> Option<&str> {
        self.entries.get(key.as_ref()).map(String::as_str)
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

/// Parses configuration `text` into a [`Config`].
///
/// See the [crate documentation](crate) for the accepted format.
///
/// # Errors
///
/// Returns a [`ParseError`] for the first invalid line, carrying its 1-based
/// line number. The error reports which problem occurred:
///
/// - [`ParseError::is_duplicate_key`]: a full key was set more than once.
/// - [`ParseError::is_invalid_key`]: a key is empty or has disallowed characters.
/// - [`ParseError::is_invalid_section`]: a section name is empty or has
///   disallowed characters.
/// - [`ParseError::is_unterminated_section`]: a line starts with `[` but has no `]`.
/// - [`ParseError::is_malformed_line`]: any other line that is not blank, a
///   comment, a section header or a `key = value` pair, including text after
///   a section header's closing `]`.
///
/// # Examples
///
/// ```
/// let err = kvconf::parse_config("[server\nport = 1").unwrap_err();
/// assert_eq!(err.line(), 1);
/// assert!(err.is_unterminated_section());
/// ```
pub fn parse_config(text: impl AsRef<str>) -> Result<Config, ParseError> {
    let mut entries = HashMap::new();
    let mut section: Option<&str> = None;

    for (index, raw) in text.as_ref().lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let Some((name, trailing)) = rest.split_once(']') else {
                return Err(ParseError::new(line_no, ErrorKind::UnterminatedSection));
            };
            if !trailing.trim().is_empty() {
                return Err(ParseError::new(line_no, ErrorKind::MalformedLine));
            }
            let name = name.trim();
            if !is_valid_name(name) {
                return Err(ParseError::new(line_no, ErrorKind::InvalidSection));
            }
            section = Some(name);
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(ParseError::new(line_no, ErrorKind::MalformedLine));
        };
        let key = key.trim();
        if !is_valid_name(key) {
            return Err(ParseError::new(line_no, ErrorKind::InvalidKey));
        }

        let full_key = match section {
            Some(section) => format!("{section}.{key}"),
            None => key.to_owned(),
        };
        if entries.contains_key(&full_key) {
            return Err(ParseError::new(line_no, ErrorKind::DuplicateKey));
        }
        entries.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { entries })
}

/// Returns whether `name` is a non-empty run of ASCII alphanumerics, `_` or `-`.
fn is_valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The specific problem behind a [`ParseError`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    DuplicateKey,
    InvalidKey,
    InvalidSection,
    UnterminatedSection,
    MalformedLine,
}

impl ErrorKind {
    fn summary(self) -> &'static str {
        match self {
            Self::DuplicateKey => "duplicate key",
            Self::InvalidKey => "empty or invalid key",
            Self::InvalidSection => "empty or invalid section name",
            Self::UnterminatedSection => "unterminated section header",
            Self::MalformedLine => "expected `key = value`, `[section]` or a comment",
        }
    }
}

/// Error returned when configuration text cannot be parsed.
///
/// Use [`line`](Self::line) to locate the problem and the `is_*` methods to
/// find out what kind of problem it was.
#[derive(Debug)]
pub struct ParseError {
    line: usize,
    kind: ErrorKind,
    backtrace: Backtrace,
}

impl ParseError {
    fn new(line: usize, kind: ErrorKind) -> Self {
        Self {
            line,
            kind,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the 1-based number of the offending line.
    #[must_use]
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns `true` if a full key (including section prefix) was set twice.
    #[must_use]
    pub fn is_duplicate_key(&self) -> bool {
        self.kind == ErrorKind::DuplicateKey
    }

    /// Returns `true` if a key was empty or contained disallowed characters.
    #[must_use]
    pub fn is_invalid_key(&self) -> bool {
        self.kind == ErrorKind::InvalidKey
    }

    /// Returns `true` if a section name was empty or contained disallowed characters.
    #[must_use]
    pub fn is_invalid_section(&self) -> bool {
        self.kind == ErrorKind::InvalidSection
    }

    /// Returns `true` if a section header was missing its closing `]`.
    #[must_use]
    pub fn is_unterminated_section(&self) -> bool {
        self.kind == ErrorKind::UnterminatedSection
    }

    /// Returns `true` if a line matched none of the recognized line forms.
    #[must_use]
    pub fn is_malformed_line(&self) -> bool {
        self.kind == ErrorKind::MalformedLine
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.kind.summary())?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n\nbacktrace:\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}
