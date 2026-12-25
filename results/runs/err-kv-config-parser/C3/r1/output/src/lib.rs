//! Parse a small INI-like configuration format.
//!
//! The format consists of `key = value` pairs, optionally grouped into
//! `[section]`s, with `#` comments:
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
//! # Syntax
//!
//! - Blank lines and lines whose first non-whitespace character is `#` are ignored.
//! - `[section]` starts a section. Whitespace inside the brackets is trimmed.
//! - `key = value` sets a value. Whitespace around the key and the value is
//!   trimmed. The value is everything after the first `=` and may be empty.
//! - Keys and section names contain only ASCII letters, digits, `_` and `-`,
//!   and must not be empty.
//! - Inside a section, a key is stored as `section.key`. Keys before the first
//!   section header are stored as-is.
//! - Setting the same full key twice is an error.
//!
//! Lines may end in `\n` or `\r\n`.
//!
//! # Examples
//!
//! ```
//! let config = kvconf::parse_config("name = demo\n[server]\nport = 8080\n")?;
//!
//! assert_eq!(config.get("name"), Some("demo"));
//! assert_eq!(config.get("server.port"), Some("8080"));
//! assert_eq!(config.len(), 2);
//! # Ok::<(), kvconf::ParseError>(())
//! ```
//!
//! Errors report the 1-based line number and the kind of problem:
//!
//! ```
//! let err = kvconf::parse_config("a = 1\na = 2\n").unwrap_err();
//!
//! assert_eq!(err.line(), 2);
//! assert!(err.is_duplicate_key());
//! ```

use std::backtrace::{Backtrace, BacktraceStatus};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;

/// A parsed configuration: a set of unique keys mapped to string values.
///
/// Create one with [`parse_config`] or via [`str::parse`].
///
/// # Examples
///
/// ```
/// let config: kvconf::Config = "[db]\nurl = postgres://x\n".parse()?;
/// assert_eq!(config.get("db.url"), Some("postgres://x"));
/// assert_eq!(config.get("url"), None);
/// # Ok::<(), kvconf::ParseError>(())
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    entries: BTreeMap<String, String>,
}

impl Config {
    /// Creates an empty configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the value stored under the full `key`, if present.
    ///
    /// Keys inside a section are addressed as `section.key`.
    #[must_use]
    pub fn get(&self, key: impl AsRef<str>) -> Option<&str> {
        self.entries.get(key.as_ref()).map(String::as_str)
    }

    /// Returns the number of keys.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` if the configuration contains no keys.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Iterates over all `(key, value)` pairs, sorted by key.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
}

impl FromStr for Config {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_config(s)
    }
}

/// The kind of problem found while parsing. Kept private; see `ParseError::is_*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    DuplicateKey,
    InvalidKey,
    UnterminatedSection,
    MalformedLine,
}

/// An error returned when configuration text is invalid.
///
/// Use [`line`](Self::line) to locate the offending line and the `is_*`
/// methods to find out what was wrong with it.
#[derive(Debug)]
pub struct ParseError {
    kind: ErrorKind,
    line: usize,
    backtrace: Backtrace,
}

impl ParseError {
    fn new(kind: ErrorKind, line: usize) -> Self {
        Self {
            kind,
            line,
            backtrace: Backtrace::capture(),
        }
    }

    /// Returns the 1-based number of the line containing the problem.
    #[must_use]
    pub fn line(&self) -> usize {
        self.line
    }

    /// Returns `true` if a full key (including its section) was set twice.
    #[must_use]
    pub fn is_duplicate_key(&self) -> bool {
        self.kind == ErrorKind::DuplicateKey
    }

    /// Returns `true` if a key or section name was empty or had disallowed characters.
    #[must_use]
    pub fn is_invalid_key(&self) -> bool {
        self.kind == ErrorKind::InvalidKey
    }

    /// Returns `true` if a section header was missing its closing `]`.
    #[must_use]
    pub fn is_unterminated_section(&self) -> bool {
        self.kind == ErrorKind::UnterminatedSection
    }

    /// Returns `true` if a line was not a comment, section header or `key = value` pair.
    ///
    /// This includes section headers followed by trailing text, such as `[a] b`.
    #[must_use]
    pub fn is_malformed_line(&self) -> bool {
        self.kind == ErrorKind::MalformedLine
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            ErrorKind::DuplicateKey => "duplicate key",
            ErrorKind::InvalidKey => "empty or invalid key",
            ErrorKind::UnterminatedSection => "unterminated section header",
            ErrorKind::MalformedLine => "expected `key = value`, `[section]` or a comment",
        };
        write!(f, "line {}: {what}", self.line)?;
        if self.backtrace.status() == BacktraceStatus::Captured {
            write!(f, "\n{}", self.backtrace)?;
        }
        Ok(())
    }
}

impl std::error::Error for ParseError {}

/// Parses configuration `text` into a [`Config`].
///
/// See the [crate documentation](crate) for the accepted syntax.
///
/// # Examples
///
/// ```
/// let config = kvconf::parse_config("# comment\nname = demo\n")?;
/// assert_eq!(config.get("name"), Some("demo"));
/// # Ok::<(), kvconf::ParseError>(())
/// ```
///
/// # Errors
///
/// Returns a [`ParseError`] for the first invalid line, which is one of:
///
/// - a key that was already set ([`ParseError::is_duplicate_key`]),
/// - an empty key or section name, or one with characters other than ASCII
///   letters, digits, `_` and `-` ([`ParseError::is_invalid_key`]),
/// - a `[section` header without a closing `]` ([`ParseError::is_unterminated_section`]),
/// - any other line that is not blank, a comment, a section header or a
///   `key = value` pair ([`ParseError::is_malformed_line`]).
pub fn parse_config(text: impl AsRef<str>) -> Result<Config, ParseError> {
    let mut entries = BTreeMap::new();
    let mut section: Option<&str> = None;

    for (index, raw) in text.as_ref().lines().enumerate() {
        let line_no = index + 1;
        let line = raw.trim();

        if line.is_empty() || line.starts_with('#') {
            continue;
        }

        if let Some(rest) = line.strip_prefix('[') {
            let Some((name, trailing)) = rest.split_once(']') else {
                return Err(ParseError::new(ErrorKind::UnterminatedSection, line_no));
            };
            if !trailing.is_empty() {
                return Err(ParseError::new(ErrorKind::MalformedLine, line_no));
            }
            let name = name.trim();
            if !is_valid_key(name) {
                return Err(ParseError::new(ErrorKind::InvalidKey, line_no));
            }
            section = Some(name);
            continue;
        }

        let Some((key, value)) = line.split_once('=') else {
            return Err(ParseError::new(ErrorKind::MalformedLine, line_no));
        };
        let key = key.trim();
        if !is_valid_key(key) {
            return Err(ParseError::new(ErrorKind::InvalidKey, line_no));
        }

        let full_key = match section {
            Some(section) => format!("{section}.{key}"),
            None => key.to_owned(),
        };
        if entries.contains_key(&full_key) {
            return Err(ParseError::new(ErrorKind::DuplicateKey, line_no));
        }
        entries.insert(full_key, value.trim().to_owned());
    }

    Ok(Config { entries })
}

fn is_valid_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}
